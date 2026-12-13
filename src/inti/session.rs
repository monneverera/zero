//! Sesi disimpan sebagai JSON (pindah ke SQLite saat memori masuk di T3).
use crate::llm::Message;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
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
        Self {
            id: now_ms().to_string(),
            title: None,
            messages: vec![],
            input_tokens: 0,
            output_tokens: 0,
            cached_tokens: 0,
            cost_usd: 0.0,
        }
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
        Ok(fs::remove_file(
            home.join("sessions").join(format!("{id}.json")),
        )?)
    }

    pub fn fork(&self) -> Self {
        let mut s = self.clone();
        s.id = format!("{}-fork", now_ms());
        s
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
                let found = s
                    .messages
                    .iter()
                    .find(|m| m.role == "user")
                    .and_then(|m| m.content.clone());
                let first = s.title.clone().or(found)?;
                Some((id, first.replace('\n', " ").chars().take(60).collect()))
            })
            .collect();
        out.sort_by(|a, b| b.0.cmp(&a.0));
        out
    }
}

/// Log audit: satu baris JSON per aksi.
pub fn audit(home: &Path, session: &str, tool: &str, args: &str, outcome: &str) {
    let args: String = args.chars().take(500).collect();
    let line = serde_json::json!({
        "ts_ms": now_ms() as u64, "session": session, "tool": tool, "args": args, "outcome": outcome
    });
    let _ = fs::create_dir_all(home);
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(home.join("audit.jsonl"))
    {
        let _ = writeln!(f, "{line}");
    }
}
