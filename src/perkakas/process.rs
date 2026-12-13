//! Proses background (server, watcher) dengan log di memori.
use crate::tools::{build_shell, kill_tree, scrub_env};
use anyhow::{anyhow, Result};
use std::{
    collections::{BTreeMap, VecDeque},
    path::Path,
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio_util::sync::CancellationToken;

const MAX_LINES: usize = 2000;

#[derive(Clone)]
struct Proc {
    command: String,
    pid: Option<u32>,
    log: Arc<Mutex<VecDeque<String>>>,
    status: Arc<Mutex<Option<String>>>,
    stop: CancellationToken,
}

#[derive(Clone, Default)]
pub struct Processes {
    list: Arc<Mutex<BTreeMap<u32, Proc>>>,
}

async fn pump(reader: impl AsyncRead + Unpin, log: Arc<Mutex<VecDeque<String>>>) {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    while matches!(reader.read_until(b'\n', &mut buf).await, Ok(n) if n > 0) {
        let line: String = String::from_utf8_lossy(&buf)
            .trim_end()
            .chars()
            .take(500)
            .collect();
        buf.clear();
        if let Ok(mut l) = log.lock() {
            l.push_back(line);
            if l.len() > MAX_LINES {
                l.pop_front();
            }
        }
    }
}

impl Processes {
    pub fn start(&self, root: &Path, command: &str, shell: Option<&str>) -> Result<u32> {
        let mut cmd = build_shell(command, shell);
        cmd.current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        scrub_env(&mut cmd);
        let mut child = cmd.spawn()?;
        let proc = Proc {
            command: command.to_string(),
            pid: child.id(),
            log: Arc::default(),
            status: Arc::default(),
            stop: CancellationToken::new(),
        };
        if let Some(out) = child.stdout.take() {
            tokio::spawn(pump(out, proc.log.clone()));
        }
        if let Some(err) = child.stderr.take() {
            tokio::spawn(pump(err, proc.log.clone()));
        }
        let watch = proc.clone();
        tokio::spawn(async move {
            let exited = tokio::select! {
                r = child.wait() => Some(r),
                _ = watch.stop.cancelled() => None,
            };
            let text = match exited {
                Some(Ok(s)) => format!("selesai ({s})"),
                Some(Err(e)) => format!("error: {e}"),
                None => {
                    if let Some(pid) = watch.pid {
                        kill_tree(pid).await;
                    }
                    let _ = child.kill().await;
                    "dihentikan".to_string()
                }
            };
            if let Ok(mut s) = watch.status.lock() {
                *s = Some(text);
            };
        });
        let mut list = self.list.lock().map_err(|_| anyhow!("lock"))?;
        let id = list.keys().last().map_or(1, |k| k + 1);
        list.insert(id, proc);
        Ok(id)
    }

    fn get(&self, id: u32) -> Result<Proc> {
        self.list
            .lock()
            .ok()
            .and_then(|l| l.get(&id).cloned())
            .ok_or_else(|| anyhow!("proses {id} tidak ada"))
    }

    fn state(p: &Proc) -> String {
        p.status
            .lock()
            .ok()
            .and_then(|s| s.clone())
            .unwrap_or_else(|| "berjalan".into())
    }

    pub fn list(&self) -> String {
        let Ok(list) = self.list.lock() else {
            return String::new();
        };
        if list.is_empty() {
            return "tidak ada proses".into();
        }
        list.iter()
            .map(|(id, p)| format!("#{id} [{}] {}", Self::state(p), p.command))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn log(&self, id: u32, lines: usize) -> Result<String> {
        let p = self.get(id)?;
        let log = p.log.lock().map_err(|_| anyhow!("lock"))?;
        let tail: Vec<&str> = log
            .iter()
            .skip(log.len().saturating_sub(lines))
            .map(String::as_str)
            .collect();
        Ok(format!("#{id} [{}]\n{}", Self::state(&p), tail.join("\n")))
    }

    pub async fn stop(&self, id: u32) -> Result<String> {
        let p = self.get(id)?;
        p.stop.cancel();
        for _ in 0..50 {
            if p.status.lock().is_ok_and(|s| s.is_some()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Ok(format!("#{id} {}", Self::state(&p)))
    }

    pub async fn stop_all(&self) {
        let ids: Vec<u32> = self
            .list
            .lock()
            .map(|l| l.keys().copied().collect())
            .unwrap_or_default();
        for id in ids {
            let _ = self.stop(id).await;
        }
    }
}
