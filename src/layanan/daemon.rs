//! Daemon: jadwal, pemantau file, pengingat, API lokal, dan bot Telegram.
use crate::{
    assistant, computer, config, iot, runner,
    session::{now_ms, Session},
    telegram,
};
use anyhow::{anyhow, bail, Context, Result};
use chrono::Local;
use ignore::WalkBuilder;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Mutex,
};

#[derive(Debug, Clone, Deserialize)]
pub struct Job {
    pub name: String,
    pub prompt: String,
    pub cwd: Option<PathBuf>,
    /// "30m" atau "2h".
    pub every: Option<String>,
    /// "07:00".
    pub daily: Option<String>,
    /// Jalankan kalau isi folder/file ini berubah.
    pub watch: Option<PathBuf>,
    /// Boleh dipicu lewat POST /hook/<name>.
    #[serde(default)]
    pub webhook: bool,
    #[serde(default)]
    pub allow: Vec<String>,
}

#[derive(Default, Deserialize)]
struct Jobs {
    #[serde(default)]
    job: Vec<Job>,
}

pub const EXAMPLE: &str = r#"# Aksi yang butuh izin hanya jalan kalau namanya ada di "allow".
[[job]]
name = "ringkasan-harian"
daily = "07:00"
prompt = "Buat ringkasan harian: to-do yang belum selesai, catatan terbaru, dan pengeluaran bulan ini."

# [[job]]
# name = "cek-test"
# watch = 'C:\proyek\app\src'
# cwd = 'C:\proyek\app'
# prompt = "Jalankan test dan laporkan yang gagal."
# allow = ["check"]
"#;

pub fn jobs(home: &Path) -> Result<Vec<Job>> {
    let path = home.join("jobs.toml");
    if !path.exists() {
        return Ok(vec![]);
    }
    let parsed: Jobs = toml::from_str(&fs::read_to_string(path)?).context("jobs.toml rusak")?;
    Ok(parsed.job)
}

pub fn paused_jobs(home: &Path) -> Vec<String> {
    fs::read(home.join("jobs-paused.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn pause_job(home: &Path, name: &str, on: bool) -> Result<()> {
    if !jobs(home)?.iter().any(|j| j.name == name) {
        bail!("job '{name}' tidak ada");
    }
    let mut list = paused_jobs(home);
    list.retain(|n| n != name);
    if on {
        list.push(name.to_string());
    }
    fs::write(home.join("jobs-paused.json"), serde_json::to_vec(&list)?)?;
    Ok(())
}

fn interval(s: &str) -> Option<u64> {
    let s = s.trim();
    let (n, unit) = match s.strip_suffix('m') {
        Some(n) => (n, 60),
        None => (s.strip_suffix('h')?, 3600),
    };
    let secs = n.parse::<u64>().ok()?.checked_mul(unit)?;
    (secs >= 60).then_some(secs)
}

/// Ringkasan isi folder: (jumlah file, waktu ubah terbaru, total ukuran).
fn snapshot(path: &Path) -> (u64, u128, u64) {
    let mut out = (0, 0, 0);
    let walk = WalkBuilder::new(path)
        .require_git(false)
        .filter_entry(|e| {
            !matches!(
                e.file_name().to_str(),
                Some(".git" | ".zero" | "target" | "node_modules")
            )
        })
        .build();
    for entry in walk.flatten().take(20_000) {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_file() {
            out.0 += 1;
            out.2 += meta.len();
            let t = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            out.1 = out.1.max(t.map_or(0, |d| d.as_millis()));
        }
    }
    out
}

struct Daemon {
    home: PathBuf,
    root: PathBuf,
    gate: Arc<Mutex<()>>,
}

impl Daemon {
    async fn alert(&self, title: &str, message: &str) {
        computer::notify(&self.home, title, message).await;
        let chats = config::Config::load_global()
            .ok()
            .and_then(|c| c.telegram)
            .map(|t| t.allowed_chats);
        for chat in chats.unwrap_or_default() {
            let _ = telegram::send(chat, &format!("{title}\n{message}")).await;
        }
    }

    async fn run_job(&self, job: &Job) -> String {
        if crate::orkestrasi::paused(&self.home) || paused_jobs(&self.home).contains(&job.name) {
            println!("job {} dilewati (dijeda)", job.name);
            return "dijeda".into();
        }
        let root = job.cwd.clone().unwrap_or_else(|| self.root.clone());
        let _guard = self.gate.lock().await;
        println!(
            "{} menjalankan job {}",
            Local::now().format("%H:%M"),
            job.name
        );
        let result = runner::run(
            root,
            None,
            Session::default(),
            job.prompt.clone(),
            job.allow.clone(),
        )
        .await;
        let output = match result {
            Ok(d) if d.ok => d.output,
            Ok(d) => format!("tidak selesai: {}", d.output),
            Err(e) => format!("gagal: {e:#}"),
        };
        let dir = self.home.join("jobs-log");
        let _ = fs::create_dir_all(&dir);
        let safe: String = job
            .name
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-')
            .collect();
        let _ = fs::write(dir.join(format!("{safe}-{}.md", now_ms())), &output);
        self.alert(&format!("zero: {}", job.name), &output).await;
        output
    }

    async fn schedule(&self) {
        let state_path = self.home.join("jobs-state.json");
        let mut state: HashMap<String, String> = fs::read(&state_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut watched: HashMap<String, (u64, u128, u64)> = HashMap::new();
        loop {
            for text in assistant::due_reminders(&self.home) {
                self.alert("zero", &text).await;
            }
            let list = jobs(&self.home).unwrap_or_else(|e| {
                eprintln!("{e:#}");
                vec![]
            });
            for job in list {
                let now = Local::now();
                let mut due = false;
                if let Some(secs) = job.every.as_deref().and_then(interval) {
                    let key = format!("every:{}", job.name);
                    let stamp = now.timestamp();
                    match state.get(&key).and_then(|s| s.parse::<i64>().ok()) {
                        Some(last) if stamp - last < secs as i64 => {}
                        last => {
                            due |= last.is_some();
                            state.insert(key, stamp.to_string());
                        }
                    }
                }
                if let Some(at) = &job.daily {
                    let key = format!("daily:{}", job.name);
                    let today = now.format("%Y-%m-%d").to_string();
                    if now.format("%H:%M").to_string() >= *at && state.get(&key) != Some(&today) {
                        due = true;
                        state.insert(key, today);
                    }
                }
                if let Some(path) = &job.watch {
                    let snap = snapshot(path);
                    if watched
                        .insert(job.name.clone(), snap)
                        .is_some_and(|old| old != snap)
                    {
                        due = true;
                    }
                }
                if due {
                    self.run_job(&job).await;
                    // Perubahan yang dibuat job sendiri tidak memicu ulang.
                    if let Some(path) = &job.watch {
                        watched.insert(job.name.clone(), snapshot(path));
                    }
                }
            }
            let _ = fs::write(&state_path, serde_json::to_vec(&state).unwrap_or_default());
            tokio::time::sleep(Duration::from_secs(20)).await;
        }
    }
}

/// Token API lokal, dibuat sekali.
pub fn api_token(home: &Path) -> Result<String> {
    let path = home.join("api_token");
    if let Ok(t) = fs::read_to_string(&path) {
        if t.trim().len() >= 32 {
            return Ok(t.trim().to_string());
        }
    }
    let random = || {
        use std::hash::{BuildHasher, Hasher};
        // RandomState diberi seed acak oleh OS.
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(now_ms());
        h.finish()
    };
    let token: String = (0..4).map(|_| format!("{:016x}", random())).collect();
    fs::create_dir_all(home)?;
    fs::write(path, &token)?;
    Ok(token)
}

/// (method, path, header, body)
async fn read_request(
    stream: &mut TcpStream,
) -> Result<(String, String, HashMap<String, String>, Vec<u8>)> {
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    let end = loop {
        let n = stream.read(&mut buf).await?;
        if n == 0 {
            bail!("koneksi tertutup");
        }
        data.extend_from_slice(&buf[..n]);
        if let Some(p) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break p;
        }
        if data.len() > 16_000 {
            bail!("header terlalu besar");
        }
    };
    let head = String::from_utf8_lossy(&data[..end]).into_owned();
    let mut lines = head.lines();
    let mut first = lines
        .next()
        .ok_or_else(|| anyhow!("kosong"))?
        .split_whitespace();
    let method = first.next().unwrap_or("").to_string();
    let path = first.next().unwrap_or("").to_string();
    let headers: HashMap<String, String> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
        .collect();
    let length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if length > 1_000_000 {
        bail!("body terlalu besar");
    }
    let mut body = data[end + 4..].to_vec();
    while body.len() < length {
        let n = stream.read(&mut buf).await?;
        if n == 0 {
            bail!("body terputus");
        }
        body.extend_from_slice(&buf[..n]);
    }
    Ok((method, path, headers, body))
}

async fn handle(d: Arc<Daemon>, token: String, mut stream: TcpStream) -> Result<()> {
    let (method, path, headers, body) =
        tokio::time::timeout(Duration::from_secs(10), read_request(&mut stream)).await??;
    let expected = format!("Bearer {token}");
    let (status, reply) = if headers.get("authorization") != Some(&expected) {
        ("401 Unauthorized", json!({"error": "token salah"}))
    } else if method == "GET" && path == "/status" {
        let names: Vec<String> = jobs(&d.home)?.into_iter().map(|j| j.name).collect();
        ("200 OK", json!({"ok": true, "jobs": names}))
    } else if method == "POST" && path == "/run" {
        let v: Value = serde_json::from_slice(&body)?;
        let prompt = v["prompt"]
            .as_str()
            .ok_or_else(|| anyhow!("'prompt' wajib"))?
            .to_string();
        let _guard = d.gate.lock().await;
        let done = runner::run(d.root.clone(), None, Session::default(), prompt, vec![]).await?;
        ("200 OK", json!({"ok": done.ok, "output": done.output}))
    } else if method == "POST" && path.starts_with("/hook/") {
        let name = path.trim_start_matches("/hook/").to_string();
        match jobs(&d.home)?
            .into_iter()
            .find(|j| j.webhook && j.name == name)
        {
            Some(job) => {
                let d = d.clone();
                tokio::spawn(async move {
                    d.run_job(&job).await;
                });
                ("202 Accepted", json!({"ok": true}))
            }
            None => (
                "404 Not Found",
                json!({"error": "job tidak ada atau webhook = false"}),
            ),
        }
    } else {
        ("404 Not Found", json!({"error": "tidak ada"}))
    };
    let text = reply.to_string();
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
    stream.write_all(response.as_bytes()).await?;
    Ok(())
}

pub async fn run(root: PathBuf) -> Result<()> {
    let home = config::home()?;
    let cfg = config::Config::load(&root)?;
    let gate = Arc::new(Mutex::new(()));
    let d = Arc::new(Daemon {
        home: home.clone(),
        root: root.clone(),
        gate: gate.clone(),
    });
    let token = api_token(&home)?;
    let listener = TcpListener::bind(("127.0.0.1", cfg.api_port))
        .await
        .with_context(|| format!("port {} dipakai (daemon sudah jalan?)", cfg.api_port))?;
    println!(
        "daemon aktif. API http://127.0.0.1:{} (token di {})",
        cfg.api_port,
        home.join("api_token").display()
    );
    let api = d.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let (d, token) = (api.clone(), token.clone());
            tokio::spawn(async move {
                if let Err(e) = handle(d, token, stream).await {
                    eprintln!("api: {e:#}");
                }
            });
        }
    });
    if cfg.telegram.is_some() {
        tokio::spawn(async move {
            if let Err(e) = telegram::serve(root, gate).await {
                eprintln!("telegram: {e:#}");
            }
        });
    }
    match iot::load(&home) {
        Ok(reg) if !reg.device.is_empty() => {
            println!(
                "memantau {} perangkat, {} aturan",
                reg.device.len(),
                reg.rule.len()
            );
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
            tokio::spawn(iot::monitor(reg, tx));
            let alerter = d.clone();
            tokio::spawn(async move {
                while let Some(text) = rx.recv().await {
                    alerter.alert("zero IoT", &text).await;
                }
            });
        }
        Ok(_) => {}
        Err(e) => eprintln!("{e:#}"),
    }
    tokio::select! {
        _ = d.schedule() => {}
        _ = tokio::signal::ctrl_c() => println!("daemon berhenti"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jobs_and_intervals() {
        assert_eq!(interval("30m"), Some(1800));
        assert_eq!(interval("2h"), Some(7200));
        assert_eq!(interval("5s"), None);
        assert_eq!(interval(""), None);
        let j: Jobs = toml::from_str(EXAMPLE).unwrap();
        assert_eq!(j.job[0].name, "ringkasan-harian");
    }
}
