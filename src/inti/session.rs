//! Sesi disimpan sebagai JSON (pindah ke SQLite saat memori masuk di T3).
use crate::llm::Message;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path, time::{SystemTime, UNIX_EPOCH}};

pub fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    pub messages: Vec<Message>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    #[serde(default)]
    pub cached_tokens: u64,
    pub cost_usd: f64,
}

impl Default for Session {
    fn default() -> Self {
        Self { id: now_ms().to_string(), title: None, messages: vec![], input_tokens: 0, output_tokens: 0, cached_tokens: 0, cost_usd: 0.0 }
    }
}

impl Session {
    pub fn save(&self, home: &Path) -> Result<()> {
        if self.messages.is_empty() {
            return Ok(());
        }
        let dir = home.join("sessions");
        fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!("{}.tmp", self.id));
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, dir.join(format!("{}.json", self.id)))?;
        Ok(())
    }

    pub fn load(home: &Path, id: &str) -> Result<Self> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            bail!("id sesi tidak valid");
        }
        let path = home.join("sessions").join(format!("{id}.json"));
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }

    pub fn delete(home: &Path, id: &str) -> Result<()> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            bail!("id sesi tidak valid");
        }
        Ok(fs::remove_file(home.join("sessions").join(format!("{id}.json")))?)
    }

    pub fn fork(&self) -> Self {
        let mut s = self.clone();
        s.id = format!("{}-fork", now_ms());
        s
    }

    /// Potong riwayat sampai `len` pesan (dipakai regenerate/edit: mulai ulang dari titik itu).
    /// Judul dikosongkan kalau pesan pertamanya ikut terpotong, supaya judul lama tidak menyesatkan.
    pub fn truncate(&mut self, len: usize) {
        let len = len.min(self.messages.len());
        let first_user_gone = self
            .messages
            .iter()
            .take(len)
            .all(|m| m.role != "user");
        self.messages.truncate(len);
        if first_user_gone {
            self.title = None;
        }
    }

    /// (id, pesan pertama), terbaru dulu.
    pub fn list(home: &Path) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = fs::read_dir(home.join("sessions"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let id = name.strip_suffix(".json")?.to_string();
                let s = Session::load(home, &id).ok()?;
                let found = s.messages.iter().find(|m| m.role == "user").and_then(|m| m.content.clone());
                let first = s.title.clone().or(found)?;
                Some((id, first.replace('\n', " ").chars().take(60).collect()))
            })
            .collect();
        out.sort_by(|a, b| b.0.cmp(&a.0));
        out
    }
}

/// Catat aktivitas tool dan tingkat keparahannya ke log watchdog JSONL.
pub fn watchdog(home: &Path, session: &str, tool: &str, args: &str, outcome: &str, ok: bool) -> Result<()> {
    let args: String = args.chars().take(500).collect();
    let outcome: String = outcome.chars().take(2000).collect();
    let level = if outcome.starts_with("CRITICAL:") || outcome.starts_with("FATAL:") {
        "CRITICAL"
    } else if outcome.starts_with("WARN:") {
        "WARN"
    } else if !ok || outcome.starts_with("ERROR:") {
        "ERROR"
    } else {
        "INFO"
    };
    let line = serde_json::json!({
        "ts_ms": now_ms() as u64,
        "session": session,
        "event": "tool_call",
        "level": level,
        "tool": tool,
        "args": args,
        "outcome": outcome
    });
    fs::create_dir_all(home)?;
    let mut file = fs::OpenOptions::new().create(true).append(true).open(home.join("audit.jsonl"))?;
    writeln!(file, "{line}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_drops_tail_and_stale_title() {
        use crate::llm::Message;
        let mut s = Session::default();
        s.title = Some("judul lama".into());
        s.messages = vec![
            Message::new("user", "halo"),
            Message::new("assistant", "hai"),
            Message::new("user", "lagi"),
            Message::new("assistant", "ok"),
        ];
        s.truncate(3);
        assert_eq!(s.messages.len(), 3);
        assert_eq!(s.title.as_deref(), Some("judul lama"), "pesan user pertama masih ada");
        s.truncate(0);
        assert!(s.messages.is_empty());
        assert_eq!(s.title, None, "judul dibuang saat riwayat kosong");
        s.truncate(99);
        assert!(s.messages.is_empty(), "len lebih besar dari isi tidak menambah pesan");
    }

    #[test]
    fn watchdog_records_tool_action_and_severity() {
        let home = std::env::temp_dir().join(format!("zero-watchdog-{}", now_ms()));
        watchdog(&home, "session-1", "shell", "echo test", "ERROR: gagal", false).unwrap();
        watchdog(&home, "session-1", "process_start", "serve", "CRITICAL: berhenti", false).unwrap();
        watchdog(&home, "session-1", "read_file", "src/lib.rs", "dibaca", true).unwrap();
        watchdog(&home, "session-1", "shell", "echo warn", "WARN: output perlu diperiksa", true).unwrap();
        let contents = fs::read_to_string(home.join("audit.jsonl")).unwrap();
        let events: Vec<serde_json::Value> = contents.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        let levels: Vec<_> = events.iter().map(|e| e["level"].as_str().unwrap()).collect();
        assert_eq!(levels, ["ERROR", "CRITICAL", "INFO", "WARN"]);
        assert_eq!(events[0]["event"], "tool_call");
        assert_eq!(events[0]["tool"], "shell");
        assert_eq!(events[0]["session"], "session-1");
        fs::remove_dir_all(home).unwrap();
    }
}
