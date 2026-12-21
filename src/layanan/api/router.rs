//! Router API untuk frontend: sesi, pesan, stream SSE, persetujuan, model,
//! riwayat, tool, dan lampiran file.
//!
//! Semua endpoint butuh header `Authorization: Bearer <api_token>`
//! (token di `~/.zero/api_token`), kecuali `OPTIONS` (CORS preflight).
use super::{
    chat::{self, TurnOpts},
    http::{self, Request},
    sse,
    state::{Chat, Chats},
};
use crate::{assistant, config, permission::Mode, session::Session};
use anyhow::Result;
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};
use tokio::net::TcpStream;

pub struct Api {
    pub root: PathBuf,
    pub home: PathBuf,
    pub token: String,
    pub chats: Arc<Chats>,
}

impl Api {
    /// Tangani satu koneksi: baca request, cek token, arahkan ke handler.
    pub async fn handle(self: Arc<Self>, mut stream: TcpStream) {
        let req = match http::read_request(&mut stream).await {
            Ok(r) => r,
            Err(_) => return,
        };
        // CORS preflight tidak butuh token.
        if req.method == "OPTIONS" {
            let _ = http::empty(&mut stream, "204 No Content").await;
            return;
        }
        if req.bearer() != Some(self.token.as_str()) {
            let _ = http::json(&mut stream, "401 Unauthorized", &json!({ "error": "token salah" })).await;
            return;
        }
        let seg: Vec<String> = req.path.trim_matches('/').split('/').filter(|s| !s.is_empty()).map(String::from).collect();
        // Stream SSE memegang koneksi sampai klien pergi, jadi ditangani sebelum routing biasa.
        if req.method == "GET" && seg.len() == 3 && seg[0] == "sessions" && seg[2] == "stream" {
            self.stream_sse(&seg[1], stream).await;
            return;
        }
        if let Err(e) = self.route(req, &mut stream).await {
            let _ = http::json(&mut stream, "400 Bad Request", &json!({ "error": format!("{e:#}") })).await;
        }
    }

    /// Buka stream SSE untuk satu sesi: kirim riwayat pendek, lalu event live.
    async fn stream_sse(&self, id: &str, stream: TcpStream) {
        let (tx, rx) = sse::channel();
        match self.chat(id).await {
            Some(chat) => {
                for msg in chat.replay.lock().await.iter().cloned().collect::<Vec<_>>() {
                    tx.send(msg);
                }
                chat.sse.lock().await.add(tx);
            }
            None => {
                tx.event("error", json!({ "message": "sesi tidak ada" }));
                tx.close();
            }
        }
        sse::serve(stream, rx).await.ok();
    }

    async fn route(&self, req: Request, stream: &mut TcpStream) -> Result<()> {
        let seg: Vec<&str> = req.path.trim_matches('/').split('/').filter(|s| !s.is_empty()).collect();
        let method = req.method.as_str();
        match (method, seg.as_slice()) {
            ("GET", ["health"]) => http::json(stream, "200 OK", &json!({ "ok": true, "zero": env!("CARGO_PKG_VERSION") })).await?,
            ("GET", ["models"]) => http::json(stream, "200 OK", &self.models()).await?,
            ("GET", ["tools"]) => http::json(stream, "200 OK", &crate::tools::schemas()).await?,

            ("GET", ["sessions"]) => http::json(stream, "200 OK", &json!(self.list_sessions())).await?,
            ("POST", ["sessions"]) => {
                let chat = self.new_session().await;
                http::json(stream, "200 OK", &self.chat_json(&chat).await).await?;
            }
            ("GET", ["sessions", id]) => match self.chat(id).await {
                Some(c) => http::json(stream, "200 OK", &self.chat_json(&c).await).await?,
                None => http::json(stream, "404 Not Found", &json!({ "error": "sesi tidak ada" })).await?,
            },
            ("DELETE", ["sessions", id]) => {
                if let Some(c) = self.chats.remove(id).await {
                    c.finish().await;
                }
                let _ = Session::delete(&self.home, id);
                http::json(stream, "200 OK", &json!({ "ok": true })).await?;
            }

            ("GET", ["sessions", id, "history"]) => match self.chat(id).await {
                Some(c) => {
                    let session = c.session.lock().await.clone();
                    let h = chat::session_history(&session);
                    http::json(stream, "200 OK", &json!(h)).await?
                }
                None => http::json(stream, "404 Not Found", &json!({ "error": "sesi tidak ada" })).await?,
            },
            ("GET", ["sessions", id, "status"]) => match self.chat(id).await {
                Some(c) => http::json(stream, "200 OK", &c.snapshot_status().await).await?,
                None => http::json(stream, "404 Not Found", &json!({ "error": "sesi tidak ada" })).await?,
            },
            ("GET", ["sessions", id, "pending"]) => match self.chat(id).await {
                Some(c) => http::json(stream, "200 OK", &self.pending_json(&c).await).await?,
                None => http::json(stream, "404 Not Found", &json!({ "error": "sesi tidak ada" })).await?,
            },

            ("POST", ["sessions", id, "message"]) => {
                let Some(chat) = self.chat(id).await else {
                    http::json(stream, "404 Not Found", &json!({ "error": "sesi tidak ada" })).await?;
                    return Ok(());
                };
                let v = req.json().map_err(anyhow::Error::msg)?;
                let mut text = v["text"].as_str().unwrap_or("").trim().to_string();
                if text.is_empty() {
                    http::json(stream, "400 Bad Request", &json!({ "error": "pesan kosong" })).await?;
                    return Ok(());
                }
                // Lampiran: path file (relatif root atau absolut). Gambar dikirim
                // sebagai `@path` supaya agent melampirkannya; teks dibaca langsung.
                let files: Vec<String> = v["files"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                for f in files {
                    let p = if std::path::Path::new(&f).is_absolute() { PathBuf::from(&f) } else { self.root.join(&f) };
                    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp") {
                        text.push_str(&format!("\n@{f}"));
                    } else if let Ok(content) = std::fs::read_to_string(&p) {
                        text.push_str(&format!("\n\n--- lampiran: {f} ---\n{content}"));
                    } else {
                        text.push_str(&format!("\n[lampiran tidak terbaca: {f}]"));
                    }
                }
                // Setelan per giliran mengikuti request terbaru (profil & mode).
                let opts = TurnOpts {
                    profile: v["profile"].as_str().map(String::from),
                    mode: super::router::parse_mode(&v)?,
                    root: self.root.clone(),
                    // System prompt tambahan dari klien (mis. format UI engine); tidak disimpan.
                    extra: v["extra"].as_str().map(|s| s.chars().take(20_000).collect()),
                };
                chat.set_opts(opts).await;
                chat.queue.lock().await.push_back(text);
                let _ = chat.work.send(());
                let queued = chat.queue.lock().await.len();
                http::json(stream, "200 OK", &json!({ "ok": true, "queued": queued })).await?
            }
            ("POST", ["sessions", id, "stop"]) => {
                let Some(chat) = self.chat(id).await else {
                    http::json(stream, "404 Not Found", &json!({ "error": "sesi tidak ada" })).await?;
                    return Ok(());
                };
                chat.queue.lock().await.clear();
                if let Some(c) = chat.cancel.lock().await.take() {
                    c.cancel();
                }
                // Kartu yang masih menunggu jawaban ikut dibatalkan, kalau tidak
                // ia muncul lagi saat klien menyambung ulang stream.
                for p in chat.pending.lock().await.drain(..) {
                    if let Some(reply) = p.reply {
                        let _ = reply.send(crate::agent::Answer::Reject);
                    }
                }
                if let Some(mut a) = chat.ask.lock().await.take() {
                    if let Some(reply) = a.reply.take() {
                        let _ = reply.send(Vec::new());
                    }
                }
                http::json(stream, "200 OK", &json!({ "ok": true })).await?
            }
            ("POST", ["sessions", id, "rewind"]) => {
                let Some(chat) = self.chat(id).await else {
                    http::json(stream, "404 Not Found", &json!({ "error": "sesi tidak ada" })).await?;
                    return Ok(());
                };
                if *chat.busy.lock().await {
                    http::json(stream, "409 Conflict", &json!({ "error": "masih ada giliran berjalan" })).await?;
                    return Ok(());
                }
                let v = req.json().map_err(anyhow::Error::msg)?;
                let Some(keep) = v["len"].as_u64().map(|n| n as usize) else {
                    http::json(stream, "400 Bad Request", &json!({ "error": "len wajib" })).await?;
                    return Ok(());
                };
                let mut session = chat.session.lock().await;
                // len = jumlah pesan yang DITAMPILKAN; sesi menyimpan lebih banyak (tool, penanda).
                let raw = chat::raw_len(&session, keep);
                session.truncate(raw);
                let kept = chat::session_history(&session).len();
                chat.title.lock().await.clone_from(&session.title);
                let _ = session.save(&self.home);
                http::json(stream, "200 OK", &json!({ "ok": true, "len": kept })).await?
            }
            ("POST", ["sessions", id, "approve"]) => {
                let Some(chat) = self.chat(id).await else {
                    http::json(stream, "404 Not Found", &json!({ "error": "sesi tidak ada" })).await?;
                    return Ok(());
                };
                let v = req.json().map_err(anyhow::Error::msg)?;
                let aid = v["id"].as_str().unwrap_or("");
                let answer = match v["decision"].as_str().unwrap_or("reject") {
                    "always" => crate::agent::Answer::Always,
                    "once" => crate::agent::Answer::Once,
                    _ => crate::agent::Answer::Reject,
                };
                let mut pending = chat.pending.lock().await;
                // Cocokkan id: kartu lama yang sudah diganti tidak boleh
                // menjawab permintaan yang sedang menunggu.
                match pending.iter().position(|p| p.id == aid) {
                    Some(i) => {
                        if let Some(reply) = pending[i].reply.take() {
                            let _ = reply.send(answer);
                        }
                        pending.remove(i);
                        http::json(stream, "200 OK", &json!({ "ok": true })).await?
                    }
                    None => http::json(stream, "404 Not Found", &json!({ "error": "persetujuan tidak ada" })).await?,
                }
            }
            ("POST", ["sessions", id, "answer"]) => {
                let Some(chat) = self.chat(id).await else {
                    http::json(stream, "404 Not Found", &json!({ "error": "sesi tidak ada" })).await?;
                    return Ok(());
                };
                let v = req.json().map_err(anyhow::Error::msg)?;
                let answers: Vec<crate::agent::AskA> = v["answers"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .map(|a| crate::agent::AskA {
                        picked: a["picked"].as_array().map(|p| p.iter().filter_map(|x| x.as_u64().map(|n| n as usize)).collect()).unwrap_or_default(),
                        text: a["text"].as_str().unwrap_or("").to_string(),
                    })
                    .collect();
                let mut slot = chat.ask.lock().await;
                let qid = v["id"].as_str().unwrap_or("");
                // Id harus cocok: kartu pertanyaan lama tidak boleh menjawab yang baru.
                if slot.as_ref().is_some_and(|a| a.id != qid) {
                    drop(slot);
                    http::json(stream, "409 Conflict", &json!({ "error": "pertanyaan sudah berganti" })).await?;
                    return Ok(());
                }
                match slot.take() {
                    Some(mut ask) => {
                        if let Some(reply) = ask.reply.take() {
                            let _ = reply.send(answers);
                        }
                        http::json(stream, "200 OK", &json!({ "ok": true })).await?
                    }
                    None => http::json(stream, "404 Not Found", &json!({ "error": "tidak ada pertanyaan" })).await?,
                }
            }

            ("GET", ["files"]) => {
                // Baca kembali file lampiran untuk pratinjau: ?path=<path lengkap>
                let want = req.query_param("path").unwrap_or_default();
                if want.is_empty() {
                    anyhow::bail!("path kosong")
                }
                let file = std::path::PathBuf::from(&want);
                // Hanya diizinkan di folder yang memang dipakai untuk lampiran/hasil kerja.
                let mut roots = vec![self.root.clone(), std::env::current_dir()?, std::env::temp_dir()];
                roots.push(self.root.join("lampiran"));
                let canonical = file.canonicalize()?;
                let ok = roots.iter().any(|r| {
                    r.canonicalize()
                        .map(|c| canonical.starts_with(c))
                        .unwrap_or(false)
                });
                if !ok {
                    anyhow::bail!("path di luar folder yang diizinkan")
                }
                let data = std::fs::read(&canonical)?;
                let mime = match canonical
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "png" => "image/png",
                    "jpg" | "jpeg" => "image/jpeg",
                    "gif" => "image/gif",
                    "webp" => "image/webp",
                    "svg" => "image/svg+xml",
                    "pdf" => "application/pdf",
                    "json" => "application/json",
                    "md" => "text/markdown",
                    "txt" | "log" => "text/plain",
                    _ => "application/octet-stream",
                };
                http::bytes(stream, "200 OK", mime, &data).await?
            }
            ("POST", ["files"]) => {
                // Body mentah (biner), nama & folder lewat query: ?name=foto.png&dir=lampiran
                let name = req.query_param("name").unwrap_or("file.bin");
                let dir = req.query_param("dir").unwrap_or("uploads");
                let safe_name: String = name
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || "-_. ".contains(c) { c } else { '_' })
                    .collect();
                let dest_dir = super::router::resolve_dir(&self.root, dir);
                std::fs::create_dir_all(&dest_dir)?;
                let path = dest_dir.join(safe_name.trim());
                std::fs::write(&path, &req.body)?;
                http::json(stream, "200 OK", &json!({ "ok": true, "path": path.display().to_string() })).await?
            }

            ("GET", ["tasks"]) => http::json(stream, "200 OK", &json!(assistant::run(&self.home, "task_list", &json!({})).unwrap_or_default())).await?,
            ("GET", ["notes"]) => http::json(stream, "200 OK", &json!(assistant::run(&self.home, "note_search", &json!({ "query": "" })).unwrap_or_default())).await?,
            ("GET", ["expenses"]) => {
                let month = req.query_param("month").unwrap_or("");
                http::json(stream, "200 OK", &json!(assistant::run(&self.home, "expense_summary", &json!({ "month": month })).unwrap_or_default())).await?
            }

            _ => http::json(stream, "404 Not Found", &json!({ "error": format!("tidak ada: {method} {}", req.path) })).await?,
        }
        Ok(())
    }

    /// Sesi dari memori; kalau belum ada, muat dari disk (atau 404).
    async fn chat(&self, id: &str) -> Option<Arc<Chat>> {
        if let Some(c) = self.chats.get(id).await {
            return Some(c);
        }
        let session = Session::load(&self.home, id).ok()?;
        Some(self.adopt(id.to_string(), session).await)
    }

    async fn new_session(&self) -> Arc<Chat> {
        let session = Session::default();
        self.adopt(session.id.clone(), session).await
    }

    async fn adopt(&self, id: String, session: Session) -> Arc<Chat> {
        if let Some(c) = self.chats.get(&id).await {
            return c;
        }
        let (chat, rx) = Chat::new(id.clone(), session);
        self.chats.insert(chat.clone()).await;
        let worker = tokio::spawn(chat::worker(chat.clone(), self.chats.clone(), rx, self.root.clone()));
        self.chats.add_worker(worker).await;
        chat
    }

    async fn chat_json(&self, chat: &Arc<Chat>) -> Value {
        let session = chat.session.lock().await;
        json!({
            "id": chat.id,
            "title": chat.title.lock().await.clone().or_else(|| session.title.clone()),
            "messages": chat::session_history(&session),
            "status": chat.snapshot_status().await,
            "busy": *chat.busy.lock().await,
            "queued": chat.queue.lock().await.len(),
            "pending": self.pending_json(chat).await,
        })
    }

    async fn pending_json(&self, chat: &Arc<Chat>) -> Value {
        let pending: Vec<Value> = chat.pending.lock().await.iter()
            .map(|p| json!({ "id": p.id, "title": p.title, "detail": p.detail, "risky": p.risky }))
            .collect();
        let ask = chat.ask.lock().await.as_ref().map(|a| json!({ "id": a.id, "questions": a.questions }));
        json!({ "approvals": pending, "ask": ask })
    }

    fn list_sessions(&self) -> Vec<Value> {
        let mut out: Vec<Value> = Session::list(&self.home)
            .into_iter()
            .map(|(id, title)| {
                // Metadata tambahan dari file sesi; kalau gagal dibaca, cukup id + judul.
                let s = Session::load(&self.home, &id).ok();
                let messages = s.as_ref().map(|s| s.messages.len()).unwrap_or(0);
                let updated = std::fs::metadata(self.home.join("sessions").join(format!("{id}.json")))
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or_else(|| id.parse::<u64>().unwrap_or(0));
                json!({ "id": id, "title": title, "messages": messages, "updated": updated })
            })
            .collect();
        out.sort_by(|a, b| b["updated"].as_u64().cmp(&a["updated"].as_u64()));
        out
    }

    /// Profil LLM dari config global (nama, model, endpoint).
    fn models(&self) -> Value {
        let cfg = config::Config::load_global().unwrap_or_default();
        let list: Vec<Value> = cfg
            .profiles
            .iter()
            .map(|(name, p)| {
                json!({
                    "id": name,
                    "name": name,
                    "model": config::last_model(&self.home, name).unwrap_or_else(|| p.model.clone()),
                    "base_url": p.base_url,
                })
            })
            .collect();
        json!({ "profiles": list, "default": cfg.default_profile, "last": config::last_profile(&self.home) })
    }
}

/// Folder kerja default API: folder tempat server dijalankan.
pub fn default_root() -> Result<PathBuf> {
    Ok(std::env::current_dir()?)
}

/// Port API dari config zero (bisa diganti env ZERO_API_PORT).
pub fn port(cfg: &config::Config) -> u16 {
    std::env::var("ZERO_API_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(cfg.api_port)
}

/// Path relatif di bawah root; path absolut dibiarkan.
pub fn resolve_dir(root: &std::path::Path, dir: &str) -> PathBuf {
    let p = std::path::Path::new(dir);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    }
}

/// Mode persetujuan dari body request; kosong = ikut config, invalid = error.
pub fn parse_mode(v: &Value) -> Result<Option<Mode>> {
    match v["mode"].as_str() {
        None | Some("") => Ok(None),
        Some(m) => match Mode::parse(m) {
            Some(mode) if mode != Mode::Off => Ok(Some(mode)),
            _ => anyhow::bail!("mode: manual, smart, atau yolo"),
        },
    }
}
