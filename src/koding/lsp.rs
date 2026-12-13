//! Client LSP minimal: diagnostics, definition, references.
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex as StdMutex,
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::{oneshot, Mutex},
};

type Waiting = Arc<StdMutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;
/// uri ternormalisasi -> (versi terbit, daftar diagnostik)
type Diags = Arc<StdMutex<HashMap<String, (u64, Vec<Value>)>>>;

struct Server {
    stdin: Arc<Mutex<ChildStdin>>,
    waiting: Waiting,
    diags: Diags,
    next: AtomicU64,
    opened: Mutex<HashMap<String, i64>>,
    _child: Child,
}

#[derive(Clone, Default)]
pub struct Lsp {
    servers: Arc<Mutex<HashMap<String, Arc<Server>>>>,
    custom: Arc<BTreeMap<String, Vec<String>>>,
}

fn defaults(ext: &str) -> Option<(&'static str, &'static [&'static str])> {
    Some(match ext {
        "rs" => ("rust", &["rust-analyzer"]),
        "py" => ("python", &["pyright-langserver", "--stdio"]),
        "ts" | "tsx" => ("typescript", &["typescript-language-server", "--stdio"]),
        "js" | "jsx" => ("javascript", &["typescript-language-server", "--stdio"]),
        "go" => ("go", &["gopls"]),
        "c" | "h" | "cpp" | "hpp" => ("cpp", &["clangd"]),
        "lua" | "luau" => ("lua", &["lua-language-server"]),
        _ => return None,
    })
}

/// Cari di PATH saja (bukan folder kerja), termasuk .cmd hasil `npm i -g`.
pub fn find_program(name: &str) -> Option<PathBuf> {
    let direct = Path::new(name);
    if direct.is_absolute() {
        return direct.is_file().then(|| direct.to_path_buf());
    }
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|d| d.is_absolute())
        .flat_map(|d| exts.iter().map(move |e| d.join(format!("{name}{e}"))))
        .find(|p| p.is_file())
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| b.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn uri(path: &Path) -> String {
    let mut s = path.to_string_lossy().replace('\\', "/");
    if let Some(rest) = s.strip_prefix("//?/") {
        s = rest.to_string();
    }
    if !s.starts_with('/') {
        s.insert(0, '/');
    }
    let mut out = String::from("file://");
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn key(uri: &str) -> String {
    let d = decode(uri);
    if cfg!(windows) {
        d.to_lowercase()
    } else {
        d
    }
}

async fn send(stdin: &Mutex<ChildStdin>, msg: &Value) -> Result<()> {
    let body = msg.to_string();
    let mut w = stdin.lock().await;
    w.write_all(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes())
        .await?;
    w.flush().await?;
    Ok(())
}

async fn read_message(r: &mut BufReader<ChildStdout>) -> Option<Value> {
    let mut len = 0usize;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).await.ok()? == 0 {
            return None;
        }
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            len = v.trim().parse().ok()?;
        }
    }
    if len == 0 || len > 20_000_000 {
        return None;
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body).await.ok()?;
    serde_json::from_slice(&body).ok()
}

async fn reader(
    mut out: BufReader<ChildStdout>,
    stdin: Arc<Mutex<ChildStdin>>,
    waiting: Waiting,
    diags: Diags,
) {
    while let Some(msg) = read_message(&mut out).await {
        let method = msg["method"].as_str();
        match (msg.get("id"), method) {
            // Permintaan dari server: jawab kosong supaya tidak menggantung.
            (Some(id), Some(m)) => {
                let result = if m == "workspace/configuration" {
                    json!(vec![
                        Value::Null;
                        msg["params"]["items"].as_array().map_or(0, Vec::len)
                    ])
                } else {
                    Value::Null
                };
                let _ = send(
                    &stdin,
                    &json!({"jsonrpc": "2.0", "id": id, "result": result}),
                )
                .await;
            }
            (Some(id), None) => {
                let tx = id.as_u64().and_then(|i| waiting.lock().ok()?.remove(&i));
                if let Some(tx) = tx {
                    let r = match msg.get("error") {
                        Some(e) => Err(e.to_string()),
                        None => Ok(msg["result"].clone()),
                    };
                    let _ = tx.send(r);
                }
            }
            (None, Some("textDocument/publishDiagnostics")) => {
                if let (Some(u), Ok(mut d)) = (msg["params"]["uri"].as_str(), diags.lock()) {
                    let slot = d.entry(key(u)).or_default();
                    slot.0 += 1;
                    slot.1 = msg["params"]["diagnostics"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                }
            }
            _ => {}
        }
    }
    if let Ok(mut w) = waiting.lock() {
        w.clear();
    };
}

impl Server {
    async fn start(command: &[String], root: &Path) -> Result<Arc<Self>> {
        let program = find_program(&command[0]).ok_or_else(|| {
            anyhow!(
                "language server '{}' belum terpasang / tidak ada di PATH",
                command[0]
            )
        })?;
        let mut cmd = Command::new(program);
        cmd.args(&command[1..])
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        crate::tools::scrub_env(&mut cmd);
        let mut child = cmd.spawn()?;
        let stdin = Arc::new(Mutex::new(
            child.stdin.take().ok_or_else(|| anyhow!("tanpa stdin"))?,
        ));
        let stdout = BufReader::new(child.stdout.take().ok_or_else(|| anyhow!("tanpa stdout"))?);
        let waiting = Waiting::default();
        let diags = Diags::default();
        tokio::spawn(reader(
            stdout,
            stdin.clone(),
            waiting.clone(),
            diags.clone(),
        ));
        let server = Arc::new(Self {
            stdin,
            waiting,
            diags,
            next: AtomicU64::new(1),
            opened: Mutex::default(),
            _child: child,
        });
        server
            .request(
                "initialize",
                json!({
                    "processId": std::process::id(),
                    "rootUri": uri(root),
                    "workspaceFolders": [{"uri": uri(root), "name": "root"}],
                    "capabilities": {"textDocument": {"publishDiagnostics": {}}}
                }),
            )
            .await?;
        server.notify("initialized", json!({})).await?;
        Ok(server)
    }

    async fn notify(&self, method: &str, params: Value) -> Result<()> {
        send(
            &self.stdin,
            &json!({"jsonrpc": "2.0", "method": method, "params": params}),
        )
        .await
    }

    async fn request(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.waiting
            .lock()
            .map_err(|_| anyhow!("lock"))?
            .insert(id, tx);
        send(
            &self.stdin,
            &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        )
        .await?;
        match tokio::time::timeout(Duration::from_secs(60), rx).await {
            Ok(Ok(r)) => r.map_err(|e| anyhow!(e)),
            Ok(Err(_)) => bail!("language server berhenti"),
            Err(_) => bail!("language server tidak menjawab"),
        }
    }

    async fn sync(&self, path: &Path, language: &str, text: &str) -> Result<String> {
        let u = uri(path);
        let mut opened = self.opened.lock().await;
        if let Some(version) = opened.get_mut(&u) {
            *version += 1;
            let params = json!({"textDocument": {"uri": u, "version": *version}, "contentChanges": [{"text": text}]});
            self.notify("textDocument/didChange", params).await?;
        } else {
            let doc = json!({"uri": u, "languageId": language, "version": 1, "text": text});
            self.notify("textDocument/didOpen", json!({"textDocument": doc}))
                .await?;
            opened.insert(u.clone(), 1);
        }
        self.notify("textDocument/didSave", json!({"textDocument": {"uri": u}}))
            .await?;
        Ok(u)
    }

    /// Tunggu terbitan baru, lalu sampai tenang 3 detik (maksimal 45 detik).
    async fn wait_diags(&self, k: &str, after: u64) -> Option<Vec<Value>> {
        let start = Instant::now();
        let mut seen = after;
        let mut since = Instant::now();
        while start.elapsed() < Duration::from_secs(45) {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let version = self.diags.lock().ok()?.get(k).map_or(0, |d| d.0);
            if version != seen {
                seen = version;
                since = Instant::now();
            } else if seen != after && since.elapsed() > Duration::from_secs(3) {
                break;
            }
        }
        (seen != after)
            .then(|| self.diags.lock().ok()?.get(k).map(|d| d.1.clone()))
            .flatten()
    }
}

impl Lsp {
    pub fn new(custom: BTreeMap<String, Vec<String>>) -> Self {
        Self {
            servers: Arc::default(),
            custom: Arc::new(custom),
        }
    }

    pub async fn run(&self, root: &Path, path: &Path, args: &Value) -> Result<String> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let (language, command) =
            defaults(ext).ok_or_else(|| anyhow!("belum ada LSP untuk .{ext}"))?;
        let command: Vec<String> = match self.custom.get(ext) {
            Some(c) if !c.is_empty() => c.clone(),
            _ => command.iter().map(|s| s.to_string()).collect(),
        };
        let server = {
            let mut servers = self.servers.lock().await;
            match servers.get(&command[0]) {
                Some(s) => s.clone(),
                None => {
                    let s = Server::start(&command, root).await?;
                    servers.insert(command[0].clone(), s.clone());
                    s
                }
            }
        };
        let text = std::fs::read_to_string(path)?;
        let before = server
            .diags
            .lock()
            .map(|d| d.get(&key(&uri(path))).map_or(0, |x| x.0))
            .unwrap_or(0);
        let u = server.sync(path, language, &text).await?;
        let action = args["action"].as_str().unwrap_or("diagnostics");
        if action == "diagnostics" {
            let Some(list) = server.wait_diags(&key(&u), before).await else {
                return Ok(
                    "belum ada diagnostik (server mungkin masih indexing, coba lagi)".into(),
                );
            };
            if list.is_empty() {
                return Ok("tidak ada diagnostik".into());
            }
            return Ok(list
                .iter()
                .take(100)
                .map(|d| {
                    let level = ["", "error", "warning", "info", "hint"]
                        [d["severity"].as_u64().unwrap_or(1).min(4) as usize];
                    let line = d["range"]["start"]["line"].as_u64().unwrap_or(0) + 1;
                    format!("{line}: {level}: {}", d["message"].as_str().unwrap_or(""))
                })
                .collect::<Vec<_>>()
                .join("\n"));
        }
        let line = args["line"]
            .as_u64()
            .ok_or_else(|| anyhow!("'line' wajib"))?
            .max(1) as usize;
        let symbol = args["symbol"]
            .as_str()
            .ok_or_else(|| anyhow!("'symbol' wajib"))?;
        let source = text
            .lines()
            .nth(line - 1)
            .ok_or_else(|| anyhow!("baris di luar file"))?;
        let byte = source
            .find(symbol)
            .ok_or_else(|| anyhow!("'{symbol}' tidak ada di baris {line}"))?;
        let column = source[..byte].encode_utf16().count();
        let method = match action {
            "definition" => "textDocument/definition",
            "references" => "textDocument/references",
            other => bail!("action tidak dikenal: {other}"),
        };
        let mut params = json!({"textDocument": {"uri": u}, "position": {"line": line - 1, "character": column}});
        if action == "references" {
            params["context"] = json!({"includeDeclaration": true});
        }
        // Server yang masih indexing menjawab error atau kosong.
        let mut result = Value::Null;
        for attempt in 0..5 {
            match server.request(method, params.clone()).await {
                Ok(v) if !v.is_null() && v.as_array().map_or(true, |a| !a.is_empty()) => {
                    result = v;
                    break;
                }
                Err(e) if attempt == 4 => return Err(e),
                _ => tokio::time::sleep(Duration::from_secs(3)).await,
            }
        }
        let items = match result {
            Value::Array(a) => a,
            Value::Null => vec![],
            one => vec![one],
        };
        let base = key(&uri(root));
        let hits: Vec<String> = items
            .iter()
            .take(100)
            .filter_map(|l| {
                let target = l["uri"].as_str().or_else(|| l["targetUri"].as_str())?;
                let range = if l["range"].is_object() {
                    &l["range"]
                } else {
                    &l["targetSelectionRange"]
                };
                let full = decode(target);
                let shown = if key(target).starts_with(&base) {
                    full.get(base.len() + 1..).unwrap_or(&full).to_string()
                } else {
                    full.clone()
                };
                Some(format!("{shown}:{}", range["start"]["line"].as_u64()? + 1))
            })
            .collect();
        Ok(if hits.is_empty() {
            "tidak ditemukan".into()
        } else {
            hits.join("\n")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_roundtrip() {
        let u = uri(Path::new("/tmp/a b/x.rs"));
        assert_eq!(u, "file:///tmp/a%20b/x.rs");
        assert_eq!(decode(&u), "file:///tmp/a b/x.rs");
    }
}
