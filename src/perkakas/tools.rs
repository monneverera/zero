//! Tool bawaan. Tool file dibatasi ke folder kerja; shell TIDAK (makanya wajib izin).
use crate::{checkpoint, docs, git, lsp::Lsp, process::Processes, redact::MASK, repomap};
use anyhow::{anyhow, bail, Context, Result};
use globset::Glob;
use ignore::WalkBuilder;
use regex::Regex;
use serde_json::{json, Value};
use similar::TextDiff;
use std::{
    fs,
    path::{Component, Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

const MAX_FILE: u64 = 2_000_000;

#[derive(Clone)]
pub struct Tools {
    pub root: PathBuf,
    /// Folder project lain yang boleh diakses tool file lewat path lengkap.
    pub extra: Vec<PathBuf>,
    /// Jika true, tool file bisa mengakses semua folder (tidak terkunci ke root/extra).
    pub unrestricted: bool,
    pub shell_timeout: Duration,
    pub processes: Processes,
    pub lsp: Lsp,
    /// (folder checkpoint, nomor giliran); diisi agent tiap giliran.
    pub checkpoint: Option<(PathBuf, u64)>,
}

/// Perintah build/test/lint sesuai jenis project.
fn check_command(root: &Path, kind: &str) -> Result<String> {
    if !["build", "test", "lint"].contains(&kind) {
        bail!("kind harus build, test, atau lint");
    }
    let has = |f: &str| root.join(f).is_file();
    let cmd = if has("Cargo.toml") {
        if kind == "lint" {
            "cargo clippy --all-targets".into()
        } else {
            format!("cargo {kind}")
        }
    } else if has("package.json") {
        if kind == "test" {
            "npm test".into()
        } else {
            format!("npm run {kind}")
        }
    } else if has("go.mod") {
        match kind {
            "lint" => "go vet ./...".into(),
            k => format!("go {k} ./..."),
        }
    } else if has("pyproject.toml") || has("requirements.txt") {
        match kind {
            "test" => "python -m pytest".into(),
            "lint" => "python -m ruff check .".into(),
            _ => "python -m compileall -q .".into(),
        }
    } else {
        bail!("jenis project tidak dikenali; pakai tool shell");
    };
    Ok(cmd)
}

pub fn is_read_only(name: &str) -> bool {
    matches!(
        name,
        "read_file"
            | "list_dir"
            | "find_files"
            | "search_text"
            | "git_read"
            | "repo_map"
            | "process_log"
    )
}

fn tool(name: &str, description: &str, props: Value, required: &[&str]) -> Value {
    json!({"type": "function", "function": {"name": name, "description": description,
        "parameters": {"type": "object", "properties": props, "required": required}}})
}

pub fn schemas() -> Value {
    let s = json!({"type": "string"});
    let n = json!({"type": "integer"});
    json!([
        tool("read_file", "Baca file teks, PDF, atau DOCX dengan nomor baris.", json!({"path": s, "offset": n, "limit": n}), &["path"]),
        tool("list_dir", "Daftar isi folder.", json!({"path": s}), &[]),
        tool("find_files", "Cari file dengan pola glob, misal **/*.rs.", json!({"pattern": s, "path": s}), &["pattern"]),
        tool("search_text", "Cari isi file dengan regex.", json!({"pattern": s, "path": s}), &["pattern"]),
        tool("write_file", "Buat atau timpa file.", json!({"path": s, "content": s}), &["path", "content"]),
        tool("edit_file", "Ganti teks persis di file. old_string harus unik kecuali replace_all.",
            json!({"path": s, "old_string": s, "new_string": s, "replace_all": {"type": "boolean"}}),
            &["path", "old_string", "new_string"]),
        tool("shell", "Jalankan perintah di folder kerja. shell: powershell (default) atau cmd di Windows.",
            json!({"command": s, "shell": s, "timeout_secs": n}), &["command"]),
        tool("repo_map", "Peta repo: daftar file dan simbol utamanya.", json!({"path": s}), &[]),
        tool("git_read", "Git baca. action: status, diff, log, show, branches, worktrees.",
            json!({"action": s, "rev": s, "staged": {"type": "boolean"}, "paths": {"type": "array", "items": s}}), &["action"]),
        tool("git_write", "Git tulis. action: commit (message, paths), branch_create, switch, worktree_add (name).",
            json!({"action": s, "message": s, "name": s, "paths": {"type": "array", "items": s}}), &["action"]),
        tool("check", "Jalankan build, test, atau lint sesuai jenis project.", json!({"kind": s}), &["kind"]),
        tool("lsp", "Language server. action: diagnostics, definition, references. definition/references butuh line dan symbol.",
            json!({"action": s, "path": s, "line": n, "symbol": s}), &["action", "path"]),
        tool("process_start", "Jalankan proses lama di background (server, watcher).", json!({"command": s, "shell": s}), &["command"]),
        tool("process_log", "Log proses background. Tanpa id: daftar proses.", json!({"id": n, "lines": n}), &[]),
        tool("process_stop", "Hentikan proses background.", json!({"id": n}), &["id"]),
        tool("todo_write", "Perbarui daftar tugas. Kirim seluruh daftar, tiap item diawali [ ] atau [x].",
            json!({"items": {"type": "array", "items": s}}), &["items"]),
    ])
}

fn arg<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args[key]
        .as_str()
        .ok_or_else(|| anyhow!("argumen '{key}' wajib berupa string"))
}

fn read_text(path: &Path) -> Result<String> {
    let meta = fs::metadata(path).with_context(|| format!("tidak bisa buka {}", path.display()))?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        bail!("bukan file biasa atau lebih dari {MAX_FILE} byte");
    }
    fs::read_to_string(path).context("bukan teks UTF-8")
}

fn diff(path: &str, old: &str, new: &str) -> String {
    TextDiff::from_lines(old, new)
        .unified_diff()
        .context_radius(3)
        .header(&format!("lama/{path}"), &format!("baru/{path}"))
        .to_string()
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                if !matches!(
                    out.components().next_back(),
                    Some(Component::Prefix(_) | Component::RootDir) | None
                ) {
                    out.pop();
                }
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

impl Tools {
    pub fn new(root: PathBuf, shell_timeout: Duration, lsp: Lsp) -> Self {
        Self {
            root,
            extra: Vec::new(),
            unrestricted: false,
            shell_timeout,
            processes: Processes::default(),
            lsp,
            checkpoint: None,
        }
    }

    pub fn in_workspace(&self, path: &str) -> bool {
        let Ok(full) = self.resolve(path) else {
            return false;
        };
        let norm_full = normalize_path(&full);
        std::iter::once(&self.root)
            .chain(&self.extra)
            .any(|base| norm_full.starts_with(normalize_path(base)))
    }

    /// Path harus tetap di dalam folder kerja kecuali `unrestricted` aktif.
    pub fn resolve(&self, path: &str) -> Result<PathBuf> {
        if self.unrestricted {
            let expanded = if path == "~" {
                dirs::home_dir().ok_or_else(|| anyhow!("folder home tidak ditemukan"))?
            } else if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\"))
            {
                dirs::home_dir()
                    .ok_or_else(|| anyhow!("folder home tidak ditemukan"))?
                    .join(rest)
            } else {
                let p = Path::new(path);
                if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    self.root.join(p)
                }
            };
            return Ok(normalize_path(&expanded));
        }
        let outside = || anyhow!("di luar folder kerja: {path}");
        let p = Path::new(path);
        let base = if p.is_absolute() {
            std::iter::once(&self.root)
                .chain(&self.extra)
                .find(|b| p.starts_with(b))
                .ok_or_else(outside)?
        } else {
            &self.root
        };
        let rel = if p.is_absolute() {
            p.strip_prefix(base).map_err(|_| outside())?
        } else {
            p
        };
        let mut clean = PathBuf::new();
        for c in rel.components() {
            match c {
                Component::Normal(x) => clean.push(x),
                Component::CurDir => {}
                Component::ParentDir => {
                    if !clean.pop() {
                        return Err(outside());
                    }
                }
                _ => return Err(outside()),
            }
        }
        let full = base.join(clean);
        let mut existing = full.as_path();
        while existing.symlink_metadata().is_err() {
            existing = existing.parent().ok_or_else(outside)?;
        }
        let real = fs::canonicalize(existing).map_err(|_| outside())?;
        if !real.starts_with(fs::canonicalize(base)?) {
            return Err(outside());
        }
        Ok(full)
    }

    /// (path, isi lama, isi baru) untuk write_file dan edit_file.
    fn plan_change(&self, name: &str, args: &Value) -> Result<(PathBuf, String, String)> {
        let path = self.resolve(arg(args, "path")?)?;
        if name == "write_file" {
            let old = if path.exists() {
                read_text(&path).unwrap_or_default()
            } else {
                String::new()
            };
            return Ok((path, old, arg(args, "content")?.to_string()));
        }
        let old = read_text(&path)?;
        let mut from = arg(args, "old_string")?.to_string();
        let mut to = arg(args, "new_string")?.to_string();
        if from.is_empty() {
            bail!("old_string kosong");
        }
        if old.contains("\r\n") && !from.contains('\r') {
            from = from.replace('\n', "\r\n");
            to = to.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        let count = old.matches(&from).count();
        let all = args["replace_all"].as_bool().unwrap_or(false);
        if count == 0 {
            bail!("old_string tidak ditemukan");
        }
        if count > 1 && !all {
            bail!("old_string muncul {count} kali; perjelas atau pakai replace_all");
        }
        let new = old.replace(&from, &to);
        Ok((path, old, new))
    }

    /// Teks yang ditampilkan ke user sebelum menyetujui.
    pub fn preview(&self, name: &str, args: &Value) -> Result<String> {
        Ok(match name {
            "write_file" | "edit_file" => {
                let (_, old, new) = self.plan_change(name, args)?;
                diff(arg(args, "path")?, &old, &new)
            }
            "shell" | "process_start" => {
                format!(
                    "[{}]\n{}",
                    args["shell"].as_str().unwrap_or("default"),
                    arg(args, "command")?
                )
            }
            "check" => check_command(&self.root, arg(args, "kind")?)?,
            "git_write" => git::preview(&self.root, args)?,
            _ => serde_json::to_string_pretty(args)?,
        })
    }

    pub async fn run(
        &self,
        name: &str,
        args: &Value,
        cancel: &CancellationToken,
    ) -> Result<String> {
        let id = || args["id"].as_u64().map(|i| i as u32);
        match name {
            "shell" => return self.shell(args, cancel).await,
            "check" => {
                let command = check_command(&self.root, arg(args, "kind")?)?;
                let args = json!({"command": command, "timeout_secs": 900});
                return Ok(format!("$ {command}\n{}", self.shell(&args, cancel).await?));
            }
            "process_start" => {
                let n = self.processes.start(
                    &self.root,
                    arg(args, "command")?,
                    args["shell"].as_str(),
                )?;
                tokio::time::sleep(Duration::from_secs(1)).await;
                return self.processes.log(n, 20);
            }
            "process_log" => {
                return match id() {
                    Some(i) => self
                        .processes
                        .log(i, args["lines"].as_u64().unwrap_or(100) as usize),
                    None => Ok(self.processes.list()),
                };
            }
            "process_stop" => {
                return self
                    .processes
                    .stop(id().ok_or_else(|| anyhow!("'id' wajib"))?)
                    .await
            }
            "lsp" => {
                let path = self.resolve(arg(args, "path")?)?;
                return tokio::select! {
                    r = self.lsp.run(&self.root, &path, args) => r,
                    _ = cancel.cancelled() => Err(anyhow!("dibatalkan")),
                };
            }
            _ => {}
        }
        let (me, name, args) = (self.clone(), name.to_string(), args.clone());
        let job = tokio::task::spawn_blocking(move || me.run_sync(&name, &args));
        tokio::select! {
            r = job => r?,
            _ = cancel.cancelled() => Err(anyhow!("dibatalkan")),
        }
    }

    fn walk(&self, start: &Path) -> impl Iterator<Item = PathBuf> {
        WalkBuilder::new(start)
            .hidden(false)
            .require_git(false)
            .filter_entry(|e| {
                !matches!(
                    e.file_name().to_str(),
                    Some(".git" | ".zero" | "target" | "node_modules")
                )
            })
            .build()
            .flatten()
            .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
            .map(|e| e.into_path())
    }

    fn rel(&self, p: &Path) -> String {
        p.strip_prefix(&self.root)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/")
    }

    fn run_sync(&self, name: &str, args: &Value) -> Result<String> {
        match name {
            "read_file" => {
                let path = self.resolve(arg(args, "path")?)?;
                let text = match docs::extract(&path)? {
                    Some(t) => t,
                    None => read_text(&path)?,
                };
                let offset = args["offset"].as_u64().unwrap_or(1).max(1) as usize;
                let limit = args["limit"].as_u64().unwrap_or(400) as usize;
                let total = text.lines().count();
                let body: String = text
                    .lines()
                    .enumerate()
                    .skip(offset - 1)
                    .take(limit)
                    .map(|(i, l)| format!("{:>5}| {l}\n", i + 1))
                    .collect();
                Ok(format!("{body}({total} baris)"))
            }
            "list_dir" => {
                let dir = self.resolve(args["path"].as_str().unwrap_or("."))?;
                let mut items: Vec<String> = fs::read_dir(dir)?
                    .flatten()
                    .map(|e| {
                        let slash = if e.path().is_dir() { "/" } else { "" };
                        format!("{}{slash}", e.file_name().to_string_lossy())
                    })
                    .collect();
                items.sort();
                Ok(items.join("\n"))
            }
            "find_files" => {
                let glob = Glob::new(arg(args, "pattern")?)?.compile_matcher();
                let start = self.resolve(args["path"].as_str().unwrap_or("."))?;
                let hits: Vec<String> = self
                    .walk(&start)
                    .map(|p| self.rel(&p))
                    .filter(|p| glob.is_match(p))
                    .take(500)
                    .collect();
                Ok(if hits.is_empty() {
                    "tidak ada".into()
                } else {
                    hits.join("\n")
                })
            }
            "search_text" => {
                let re = Regex::new(arg(args, "pattern")?)?;
                let start = self.resolve(args["path"].as_str().unwrap_or("."))?;
                let mut hits = Vec::new();
                'files: for file in self.walk(&start) {
                    let Ok(text) = read_text(&file) else { continue };
                    for (i, line) in text.lines().enumerate().filter(|(_, l)| re.is_match(l)) {
                        let line: String = line.chars().take(200).collect();
                        hits.push(format!("{}:{}: {line}", self.rel(&file), i + 1));
                        if hits.len() >= 200 {
                            break 'files;
                        }
                    }
                }
                Ok(if hits.is_empty() {
                    "tidak ada".into()
                } else {
                    hits.join("\n")
                })
            }
            "repo_map" => {
                let start = self.resolve(args["path"].as_str().unwrap_or("."))?;
                let mut files: Vec<(String, PathBuf)> = self
                    .walk(&start)
                    .take(2000)
                    .map(|p| (self.rel(&p), p))
                    .collect();
                files.sort();
                Ok(repomap::build(&files, 16_000))
            }
            "git_read" => git::read(&self.root, args),
            "git_write" => git::write(&self.root, args),
            "write_file" | "edit_file" => {
                let (path, old, new) = self.plan_change(name, args)?;
                if new.matches(MASK).count() > old.matches(MASK).count() {
                    bail!("isi mengandung {MASK}; menulisnya akan menghapus rahasia asli");
                }
                if let Some((dir, turn)) = &self.checkpoint {
                    let before = fs::read(&path).ok();
                    checkpoint::record(dir, *turn, &path, before.as_deref(), new.as_bytes())?;
                }
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&path, &new)?;
                Ok(format!("tersimpan\n{}", diff(&self.rel(&path), &old, &new)))
            }
            "todo_write" => Ok("daftar tugas diperbarui".into()),
            _ => bail!("tool tidak dikenal: {name}"),
        }
    }

    async fn shell(&self, args: &Value, cancel: &CancellationToken) -> Result<String> {
        let command = arg(args, "command")?;
        let limit = args["timeout_secs"]
            .as_u64()
            .map(Duration::from_secs)
            .unwrap_or(self.shell_timeout)
            .min(Duration::from_secs(1800));
        let mut cmd = build_shell(command, args["shell"].as_str());
        cmd.current_dir(&self.root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        scrub_env(&mut cmd);
        let child = cmd.spawn()?;
        let pid = child.id();
        let output = child.wait_with_output();
        tokio::pin!(output);
        let why = tokio::select! {
            r = &mut output => {
                let o = r?;
                return Ok(format!(
                    "exit: {}\n{}{}",
                    o.status.code().map_or("?".to_string(), |c| c.to_string()),
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr),
                ));
            }
            _ = tokio::time::sleep(limit) => "timeout",
            _ = cancel.cancelled() => "dibatalkan",
        };
        if let Some(pid) = pid {
            kill_tree(pid).await;
        }
        bail!("perintah {why}")
    }
}

/// Jangan bocorkan API key zero ke proses anak.
pub(crate) fn scrub_env(cmd: &mut Command) {
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_uppercase()
            .starts_with("ZERO_API_KEY")
        {
            cmd.env_remove(key);
        }
    }
}

#[cfg(windows)]
pub(crate) fn build_shell(command: &str, shell: Option<&str>) -> Command {
    if shell == Some("cmd") {
        let mut c = Command::new("cmd.exe");
        c.raw_arg(format!("/S /C \"{command}\""));
        c
    } else {
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-NonInteractive", "-Command"]);
        c.arg(format!(
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; {command}"
        ));
        c
    }
}

#[cfg(not(windows))]
pub(crate) fn build_shell(command: &str, _shell: Option<&str>) -> Command {
    let mut c = Command::new("sh");
    c.args(["-c", command]).process_group(0);
    c
}

pub(crate) async fn kill_tree(pid: u32) {
    #[cfg(windows)]
    let mut c = {
        let mut c = Command::new("taskkill");
        c.args(["/T", "/F", "/PID", &pid.to_string()]);
        c
    };
    #[cfg(not(windows))]
    let mut c = {
        let mut c = Command::new("kill");
        c.args(["-KILL", "--", &format!("-{pid}")]);
        c
    };
    let _ = c.stdout(Stdio::null()).stderr(Stdio::null()).status().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::now_ms;

    fn tools(tag: &str) -> Tools {
        let root = std::env::temp_dir().join(format!("zero-{tag}-{}", now_ms()));
        fs::create_dir_all(&root).unwrap();
        Tools::new(root, Duration::from_secs(5), Lsp::default())
    }

    #[test]
    fn blocks_escape() {
        let t = tools("escape");
        assert!(t.resolve("../x").is_err());
        assert!(t.resolve("a/../../x").is_err());
        assert!(t.resolve("a/b.txt").is_ok());
    }

    #[test]
    fn unrestricted_allows_outside_and_tracks_workspace() {
        let mut t = tools("unrestricted");
        t.unrestricted = true;
        assert!(t.resolve("../x").is_ok());
        assert!(t.resolve("a/b.txt").is_ok());
        assert!(t.in_workspace("a/b.txt"));
        assert!(!t.in_workspace("../x"));
    }

    #[test]
    fn edit_needs_unique_match_and_keeps_crlf() {
        let t = tools("edit");
        fs::write(t.root.join("a.txt"), "x\r\ny\r\nx\r\n").unwrap();
        let bad = json!({"path": "a.txt", "old_string": "x", "new_string": "z"});
        assert!(t.run_sync("edit_file", &bad).is_err());
        let ok = json!({"path": "a.txt", "old_string": "x\ny", "new_string": "z\ny"});
        t.run_sync("edit_file", &ok).unwrap();
        assert_eq!(
            fs::read_to_string(t.root.join("a.txt")).unwrap(),
            "z\r\ny\r\nx\r\n"
        );
    }
}
