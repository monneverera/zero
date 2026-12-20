//! Papan kanban: tugas, dependensi, heartbeat, lampiran.
use super::write_atomic;
use crate::session::now_ms;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const STALE_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Todo,
    Doing,
    Review,
    Done,
    Failed,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub id: u32,
    pub title: String,
    pub detail: String,
    pub deps: Vec<u32>,
    pub status: Status,
    /// true = mengubah file, jadi tidak boleh paralel dengan tugas lain.
    pub write: bool,
    /// Peran subagent/worker: riset (default), rangkum, atau edit.
    pub role: String,
    /// Batas langkah dari orchestrator; None = pakai config.
    pub steps: Option<usize>,
    /// Jumlah subagent paralel untuk tugas ini; None = pakai config.
    pub parallel: Option<usize>,
    pub attachments: Vec<PathBuf>,
    pub result: String,
    pub attempts: u32,
    pub heartbeat_ms: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    pub tasks: Vec<Task>,
    next: u32,
}

fn now() -> u64 {
    now_ms() as u64
}

impl Board {
    fn file(home: &Path) -> PathBuf {
        home.join("board.json")
    }

    pub fn load(home: &Path) -> Result<Self> {
        match fs::read(Self::file(home)) {
            Ok(data) => serde_json::from_slice(&data).context("board.json rusak"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save(&self, home: &Path) -> Result<()> {
        Ok(write_atomic(&Self::file(home), &serde_json::to_vec_pretty(self)?)?)
    }

    pub fn add(&mut self, title: &str, detail: &str, deps: Vec<u32>, write: bool) -> Result<u32> {
        self.add_with(title, detail, deps, write, "riset", None, None)
    }

    /// Tambah tugas dengan peran dan batas dari orchestrator.
    #[allow(clippy::too_many_arguments)]
    pub fn add_with(
        &mut self,
        title: &str,
        detail: &str,
        deps: Vec<u32>,
        write: bool,
        role: &str,
        steps: Option<usize>,
        parallel: Option<usize>,
    ) -> Result<u32> {
        if title.trim().is_empty() {
            bail!("judul tugas kosong");
        }
        // Dependensi hanya ke tugas yang sudah ada, jadi tidak mungkin melingkar.
        if let Some(bad) = deps.iter().find(|d| !self.tasks.iter().any(|t| t.id == **d)) {
            bail!("dependensi #{bad} tidak ada");
        }
        self.next += 1;
        self.tasks.push(Task {
            id: self.next,
            title: title.chars().take(200).collect(),
            detail: detail.chars().take(4000).collect(),
            deps,
            write,
            role: role.to_string(),
            steps,
            parallel,
            ..Task::default()
        });
        Ok(self.next)
    }

    pub fn get_mut(&mut self, id: u32) -> Result<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id == id).ok_or_else(|| anyhow!("tugas #{id} tidak ada"))
    }

    /// Tugas todo yang semua dependensinya sudah selesai.
    pub fn ready(&self) -> Vec<Task> {
        let done = |id: &u32| self.tasks.iter().any(|t| t.id == *id && t.status == Status::Done);
        self.tasks.iter().filter(|t| t.status == Status::Todo && t.deps.iter().all(done)).cloned().collect()
    }

    /// Tugas yang ditinggal mati (heartbeat basi) dikembalikan ke todo.
    pub fn revive(&mut self) {
        let t = now();
        for task in &mut self.tasks {
            let busy = matches!(task.status, Status::Doing | Status::Review);
            if busy && t.saturating_sub(task.heartbeat_ms) > STALE_MS {
                task.status = Status::Todo;
            }
        }
    }

    pub fn beat(&mut self, ids: &[u32]) {
        for task in self.tasks.iter_mut().filter(|t| ids.contains(&t.id)) {
            task.heartbeat_ms = now();
        }
    }

    pub fn render(&self) -> String {
        if self.tasks.is_empty() {
            return "papan kosong".into();
        }
        let mut out = String::new();
        for t in &self.tasks {
            let deps = if t.deps.is_empty() { String::new() } else { format!("  (butuh {:?})", t.deps) };
            let files = if t.attachments.is_empty() { String::new() } else { format!("  📎{}", t.attachments.len()) };
            let limits = match (t.steps, t.parallel) {
                (None, None) => String::new(),
                (s, p) => format!(
                    "  {{{}{}}}",
                    s.map(|n| format!("{n} langkah")).unwrap_or_default(),
                    p.map(|n| format!(" par {n}")).unwrap_or_default()
                ),
            };
            out.push_str(&format!("#{} [{:?}] {}{deps}{files}  <{}>{limits}\n", t.id, t.status, t.title, t.role));
        }
        out
    }
}

/// Kunci supaya dua orchestrator tidak mengerjakan papan yang sama.
pub struct Lock(PathBuf);

impl Lock {
    pub fn acquire(home: &Path) -> Result<Self> {
        fs::create_dir_all(home)?;
        let path = home.join("board.lock");
        let age = fs::metadata(&path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if age.is_some_and(|a| a.as_millis() as u64 > STALE_MS) {
            let _ = fs::remove_file(&path);
        }
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|_| anyhow!("papan sedang dikerjakan proses lain"))?;
        Ok(Self(path))
    }

    pub fn refresh(&self) {
        let _ = fs::write(&self.0, "");
        // Menulis file kosong ke file kosong tidak selalu mengubah mtime.
        if let Ok(f) = fs::OpenOptions::new().write(true).open(&self.0) {
            let _ = f.set_modified(std::time::SystemTime::now());
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deps_gate_ready_tasks() {
        let mut b = Board::default();
        let a = b.add("a", "", vec![], false).unwrap();
        let c = b.add("b", "", vec![a], true).unwrap();
        assert!(b.add("c", "", vec![99], false).is_err());
        assert_eq!(b.ready().len(), 1);
        b.get_mut(a).unwrap().status = Status::Done;
        assert_eq!(b.ready()[0].id, c);
        b.get_mut(c).unwrap().status = Status::Doing;
        b.revive();
        assert_eq!(b.ready().len(), 1);
    }
}
