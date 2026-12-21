//! Worker per sesi: menjalankan satu giliran agent pada satu waktu, meneruskan
//! event agent ke klien SSE, dan menjembatani persetujuan tool / pertanyaan.
use super::state::{Ask, Chat, Chats, Pending};
use crate::{
    agent::{Agent, Answer, Control, Event},
    config,
    llm::{HttpLlm, Message},
    permission::Mode,
    session::Session,
};
use anyhow::Result;
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Setelan satu giliran dari request frontend.
#[derive(Clone)]
pub struct TurnOpts {
    /// Profil LLM; None = default config.
    pub profile: Option<String>,
    /// Mode persetujuan tool; None = config.
    pub mode: Option<Mode>,
    /// Folder kerja agent.
    pub root: PathBuf,
    /// Tambahan system prompt untuk giliran ini saja (mis. format UI engine).
    pub extra: Option<String>,
}

impl Default for TurnOpts {
    fn default() -> Self {
        Self { profile: None, mode: None, root: std::env::current_dir().unwrap_or_default(), extra: None }
    }
}

/// Jalankan worker satu sesi sampai server berhenti. Sesi tetap hidup antar pesan.
pub async fn worker(chat: Arc<Chat>, chats: Arc<Chats>, mut rx: mpsc::UnboundedReceiver<()>, root: PathBuf) {
    while rx.recv().await.is_some() {
        let Some(prompt) = chat.queue.lock().await.pop_front() else { continue };
        *chat.busy.lock().await = true;
        let cancel = CancellationToken::new();
        *chat.cancel.lock().await = Some(cancel.clone());
        let queued = chat.queue.lock().await.len();
        chat.emit("busy", json!({ "busy": true, "queued": queued })).await;
        // Setelan dibaca per giliran supaya model/mode terbaru dari frontend dipakai.
        let mut opts = chat.opts().await;
        opts.root = root.clone();
        // Prompt tambahan (mis. format UI engine) hanya untuk giliran yang memintanya.
        if opts.extra.is_some() {
            chat.clear_extra().await;
        }
        if let Err(e) = turn(&chat, &chats, prompt, opts, cancel).await {
            chat.emit("error", json!({ "message": format!("{e:#}") })).await;
        }
        *chat.busy.lock().await = false;
        *chat.cancel.lock().await = None;
        let queued = chat.queue.lock().await.len();
        chat.emit("busy", json!({ "busy": false, "queued": queued })).await;
        chat.emit("idle", json!({})).await;
        // Pesan bisa masuk di antara pop_front dan recv berikutnya; bangunkan diri sendiri.
        if !chat.queue.lock().await.is_empty() {
            let _ = chat.work.send(());
        }
        // Sesi sudah dihapus dari daftar: worker berhenti.
        if chats.get(&chat.id).await.is_none() {
            break;
        }
    }
}

/// Satu giliran penuh: siapkan agent dari sesi, jalankan, teruskan event ke SSE.
async fn turn(chat: &Arc<Chat>, _chats: &Arc<Chats>, prompt: String, opts: TurnOpts, cancel: CancellationToken) -> Result<()> {
    let session = chat.session.lock().await.clone();
    let cfg = config::Config::load(&opts.root)?;
    let profile = opts.profile.clone().unwrap_or_else(|| cfg.default_profile.clone());
    cfg.profile(&profile)?;
    let llm = Arc::new(HttpLlm::new(cfg.request_timeout_secs)?);
    let (tx, mut events) = mpsc::unbounded_channel();
    let mut agent = Agent::new(cfg, llm, opts.root.clone(), config::home()?, session, profile.clone(), tx);
    // API lokal = tanpa orang di depan layar. unattended memaksa mode manual,
    // jadi mode dari frontend dipasang sesudahnya.
    agent.set_unattended();
    if let Some(mode) = opts.mode {
        agent.set_mode(mode);
    }
    // System prompt tambahan hanya berlaku untuk giliran ini.
    if let Some(extra) = &opts.extra {
        agent.set_extra_prompt(extra.clone());
    }

    chat.emit("turn_start", json!({ "prompt": prompt, "profile": profile })).await;
    // Replay hanya untuk giliran ini, supaya reconnect tidak mengulang percakapan lama.
    chat.replay.lock().await.clear();

    let ctl = Control { cancel: cancel.clone(), ..Control::default() };
    let mut handle = tokio::spawn(async move {
        let ok = agent.run_user_turn(prompt, &ctl).await;
        agent.shutdown().await;
        (ok, agent.into_session())
    });

    let mut final_session: Option<Session> = None;
    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                chat.emit("notice", json!({ "text": "dihentikan" })).await;
                // Agent berhenti sendiri karena token dibatalkan; beri waktu lalu paksa.
                match tokio::time::timeout(std::time::Duration::from_secs(15), &mut handle).await {
                    Ok(Ok((_, session))) => final_session = Some(session),
                    _ => handle.abort(),
                }
                break;
            }
            ev = events.recv() => {
                let Some(ev) = ev else {
                    // Agent selesai dan kanal event ditutup sebelum cabang handle terbaca.
                    if let Ok((ok, session)) = handle.await {
                        final_session = Some(session);
                        chat.emit("turn_end", json!({ "ok": ok })).await;
                    }
                    break;
                };
                handle_event(chat, ev).await;
            }
            res = &mut handle => {
                match res {
                    Ok((ok, session)) => {
                        final_session = Some(session);
                        chat.emit("turn_end", json!({ "ok": ok })).await;
                    }
                    Err(e) => chat.emit("error", json!({ "message": format!("agent berhenti: {e}") })).await,
                }
                // Sisa event yang belum terbaca tetap diteruskan (teks akhir tidak hilang).
                while let Ok(ev) = events.try_recv() {
                    handle_event(chat, ev).await;
                }
                break;
            }
        }
    }
    if let Some(session) = final_session {
        // Simpan hasil giliran: tanpa ini sesi di disk berhenti di pesan user
        // (agent tidak menyimpan sendiri saat dipakai lewat API).
        if let Err(e) = session.save(&config::home()?) {
            chat.emit("notice", json!({ "text": format!("gagal menyimpan sesi: {e}") })).await;
        }
        *chat.session.lock().await = session;
    }
    // Persetujuan/pertanyaan yang belum dijawab dibatalkan supaya agent tidak menunggu selamanya.
    for p in chat.pending.lock().await.drain(..) {
        if let Some(reply) = p.reply {
            let _ = reply.send(Answer::Reject);
        }
    }
    if let Some(mut a) = chat.ask.lock().await.take() {
        if let Some(reply) = a.reply.take() {
            let _ = reply.send(Vec::new());
        }
    }
    Ok(())
}

/// Terjemahkan satu event agent jadi event SSE (+ antrean approval/ask).
async fn handle_event(chat: &Arc<Chat>, ev: Event) {
    match ev {
        Event::Delta(t) => chat.emit_text(&t).await,
        Event::Thought(t) => chat.emit("thought", json!({ "text": t })).await,
        Event::Approval { title, detail, risky, reply } => {
            let id = chat.next_id("approval");
            chat.emit("approval", json!({ "id": id, "title": title, "detail": detail, "risky": risky })).await;
            chat.pending.lock().await.push(Pending { id, title, detail, risky, reply: Some(reply) });
        }
        Event::Ask { questions, reply } => {
            let id = chat.next_id("ask");
            let data: Vec<Value> = questions
                .iter()
                .map(|q| json!({ "question": q.question, "options": q.options, "multi": q.multi }))
                .collect();
            chat.emit("ask", json!({ "id": id, "questions": data })).await;
            *chat.ask.lock().await = Some(Ask { id, questions: Value::Array(data), reply: Some(reply) });
        }
        Event::SecretInput { prompt, reply } => {
            // API tidak punya jalur input rahasia; jawab kosong daripada menggantung.
            chat.emit("notice", json!({ "text": format!("input rahasia diminta ({prompt}) - dilewati lewat API") })).await;
            let _ = reply.send(None);
        }
        Event::Status(s) => {
            let v = serde_json::to_value(&s).unwrap_or_default();
            *chat.status.lock().await = v.clone();
            if chat.title.lock().await.is_none() {
                if let Some(t) = &s.session_title {
                    *chat.title.lock().await = Some(t.clone());
                }
            }
            chat.emit("status", v).await;
        }
        Event::Notice(t) => chat.emit("notice", json!({ "text": t })).await,
        Event::Tool(t) => chat.emit("tool", json!({ "name": t })).await,
        Event::ToolResult { ok, preview } => chat.emit("tool_result", json!({ "ok": ok, "preview": preview })).await,
        Event::Todos(v) => chat.emit("todos", json!(v)).await,
        Event::Mcp(v) => chat.emit("mcp", json!(v)).await,
        Event::History(h) => chat.emit("history", json!(h)).await,
        Event::Done => {}
    }
}

/// Riwayat sesi untuk frontend: hanya pesan user/assistant yang bisa ditampilkan.
pub fn session_history(session: &Session) -> Vec<Value> {
    session
        .messages
        .iter()
        .filter_map(displayable)
        .map(|m| {
            let text = m.content.clone().unwrap_or_default();
            let mut v = json!({ "role": m.role, "text": text, "tools": Vec::<String>::new() });
            if !m.tool_calls.is_empty() {
                v["tools"] = json!(m.tool_calls.iter().map(|c| c.function.name.clone()).collect::<Vec<_>>());
            }
            v
        })
        .collect()
}

/// Pesan yang ikut tampil di frontend, atau None kalau disembunyikan.
fn displayable(m: &Message) -> Option<&Message> {
    if m.role != "user" && m.role != "assistant" {
        return None;
    }
    let text = m.content.as_deref().unwrap_or("");
    // Penanda internal agent tidak perlu tampil di UI.
    if text.starts_with("[verifikasi otomatis]") || text.starts_with("[gambar dari tool]") {
        return None;
    }
    // Assistant kosong tanpa tool tidak ada isinya untuk ditampilkan.
    if text.is_empty() && m.tool_calls.is_empty() {
        return None;
    }
    Some(m)
}

/// Jumlah pesan mentah yang setara dengan `keep` pesan tampilan (untuk rewind).
///
/// Frontend hanya melihat sebagian pesan, jadi index dari frontend dipetakan ke
/// posisi mentah di sini. Pesan tersembunyi tepat sesudah titik potong ikut
/// dipertahankan supaya pasangan tool_call + hasil tool tidak terputus.
pub fn raw_len(session: &Session, keep: usize) -> usize {
    let mut shown = 0;
    let mut cut = session.messages.len();
    for (i, m) in session.messages.iter().enumerate() {
        if shown == keep {
            cut = i;
            break;
        }
        if displayable(m).is_some() {
            shown += 1;
        }
    }
    if shown < keep {
        return session.messages.len();
    }
    // Jangan potong di tengah pasangan tool: tarik melewati pesan tersembunyi.
    while cut < session.messages.len() && displayable(&session.messages[cut]).is_none() {
        cut += 1;
    }
    cut
}

/// Tambah pesan user ke sesi (dipakai saat mengantre sebelum giliran jalan).
pub fn push_user(session: &mut Session, text: &str) {
    session.messages.push(Message::new("user", text));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::{FunctionCall, ToolCall};

    fn tool_call() -> Message {
        let mut m = Message::new("assistant", "");
        m.tool_calls = vec![ToolCall {
            id: "c1".into(),
            kind: "function".into(),
            function: FunctionCall { name: "shell".into(), arguments: "{}".into() },
            extra_content: None,
        }];
        m
    }

    #[test]
    fn raw_len_maps_display_index_and_keeps_pairs() {
        let mut s = Session::default();
        s.messages = vec![
            Message::new("user", "halo"),          // 0 tampil
            tool_call(),                           // 1 tampil (membawa nama tool)
            Message::tool("c1", "ok"),              // 2 disembunyikan
            Message::new("assistant", "hai"),      // 3 tampil
            Message::new("user", "lagi"),          // 4 tampil
            Message::new("assistant", "[verifikasi otomatis] cek"), // 5 disembunyikan
            Message::new("assistant", "selesai"),  // 6 tampil
        ];
        assert_eq!(session_history(&s).len(), 5);
        // Potong sebelum pesan tampil ke-1 ("hai") tetap menyimpan pesan tool.
        assert_eq!(raw_len(&s, 1), 1);
        // Titik potong jatuh di hasil tool (tersembunyi): tarik melewatinya.
        assert_eq!(raw_len(&s, 2), 3);
        assert_eq!(raw_len(&s, 3), 4);
        // Penanda verifikasi tersembunyi ikut terbuang.
        assert_eq!(raw_len(&s, 4), 6);
        // Lebih dari isi: tidak memotong apa pun.
        assert_eq!(raw_len(&s, 99), 7);
    }
}
