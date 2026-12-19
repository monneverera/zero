//! Otomasi browser lewat CLI `agent-browser` (logika dari CONHEngine): snapshot accessibility tree dengan ref @eN,
//! klik/ketik lewat ref, screenshot, eval. Profil browser dan sesi dipertahankan antar perintah.
use crate::{lsp::find_program, tools::scrub_env};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserCfg {
    pub enabled: bool,
    pub engine: String,
    pub headed: bool,
    pub session: String,
    /// Kosong = cari Brave, Chrome, lalu Edge.
    pub executable_path: String,
    /// Kosong = cari `agent-browser` otomatis.
    pub agent_browser_path: String,
    /// Kosong = ~/.zero/browser_profile.
    pub profile: String,
    pub browser_args: String,
    pub timeout: u64,
    pub max_snapshot_chars: usize,
    pub screenshot_dir: String,
    pub auto_highlight: bool,
    pub allowed_domains: Vec<String>,
    pub blocked_domains: Vec<String>,
}

impl Default for BrowserCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            engine: "brave".into(),
            // Default tampil supaya kelihatan apa yang dikerjakan agent; /browser headless untuk menyembunyikan.
            headed: true,
            session: "zero".into(),
            executable_path: String::new(),
            agent_browser_path: String::new(),
            profile: String::new(),
            browser_args: "--disable-blink-features=AutomationControlled".into(),
            timeout: 30,
            max_snapshot_chars: 12_000,
            screenshot_dir: String::new(),
            auto_highlight: true,
            allowed_domains: Vec::new(),
            blocked_domains: Vec::new(),
        }
    }
}

pub const TOOLS: &[&str] = &[
    "browser_navigate",
    "browser_snapshot",
    "browser_click",
    "browser_type",
    "browser_highlight",
    "browser_press",
    "browser_scroll",
    "browser_back",
    "browser_forward",
    "browser_reload",
    "browser_eval",
    "browser_screenshot",
    "browser_get_text",
    "browser_wait",
    "browser_close",
];

pub fn handles(name: &str) -> bool {
    TOOLS.contains(&name)
}

/// "e1" -> "@e1"; selector lain dibiarkan.
pub fn normalize_target(target: &str) -> String {
    let t = target.trim();
    let digits = t.get(1..).unwrap_or("");
    if t.len() > 1 && t.starts_with(['e', 'E']) && digits.chars().all(|c| c.is_ascii_digit()) {
        format!("@{}", t.to_lowercase())
    } else {
        t.to_string()
    }
}

fn glob_in(dir: &Path, prefix: &str, suffix: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            n.starts_with(prefix) && n.ends_with(suffix)
        })
        .collect();
    v.sort();
    v
}

fn find_node(home: &Path) -> Option<PathBuf> {
    if let Some(p) = find_program("node") {
        return Some(p);
    }
    let mut candidates = vec![
        home.join("bin").join("node.exe"),
        PathBuf::from(r"C:\Program Files\nodejs\node.exe"),
        PathBuf::from(r"C:\Program Files (x86)\nodejs\node.exe"),
    ];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        for d in glob_in(&Path::new(&local).join("hermes").join("tools"), "node-", "") {
            candidates.push(d.join("node.exe"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Script JS dijalankan lewat exe di sebelahnya, atau node.
fn script_cmd(script: &Path, home: &Path) -> Option<Vec<String>> {
    let js = script.extension().is_some_and(|e| matches!(e.to_string_lossy().to_lowercase().as_str(), "js" | "cjs" | "mjs"));
    if !js {
        return Some(vec![script.display().to_string()]);
    }
    let dir = script.parent()?;
    if let Some(exe) = glob_in(dir, "agent-browser", ".exe").into_iter().find(|p| p.is_file()) {
        return Some(vec![exe.display().to_string()]);
    }
    find_node(home).map(|n| vec![n.display().to_string(), script.display().to_string()])
}

/// Cari urutan token untuk menjalankan agent-browser.
pub fn resolve_agent_browser_cmd(custom: &str, home: &Path) -> Option<Vec<String>> {
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        if p.is_file() {
            return script_cmd(&p, home);
        }
    }
    for name in ["agent-browser.exe", "agent-browser-win32-x64.exe", "agent-browser.cmd"] {
        let p = home.join("bin").join(name);
        if p.is_file() {
            return Some(vec![p.display().to_string()]);
        }
    }
    if let Some(found) = find_program("agent-browser") {
        return script_cmd(&found, home);
    }
    if let Some(user) = dirs::home_dir() {
        let base = user.join(".agent-browser");
        for sub in std::iter::once(base.clone()).chain(glob_in(&base, "", "").into_iter().filter(|p| p.is_dir())) {
            if let Some(exe) = glob_in(&sub, "agent-browser", ".exe").into_iter().next() {
                return Some(vec![exe.display().to_string()]);
            }
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        for tool in glob_in(&Path::new(&local).join("hermes").join("tools"), "agent-browser-", "") {
            if let Some(exe) = glob_in(&tool.join("bin"), "agent-browser", ".exe").into_iter().next() {
                return Some(vec![exe.display().to_string()]);
            }
        }
    }
    None
}

/// Cari browser Chromium: Brave, Chrome, lalu Edge.
pub fn find_browser_executable(custom: &str) -> Option<String> {
    if !custom.is_empty() && Path::new(custom).is_file() {
        return Some(custom.to_string());
    }
    let user = dirs::home_dir().unwrap_or_default();
    let local = |rest: &str| user.join("AppData").join("Local").join(rest).display().to_string();
    let candidates = [
        r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe".to_string(),
        local(r"BraveSoftware\Brave-Browser\Application\brave.exe"),
        r"C:\Program Files\Google\Chrome\Application\chrome.exe".to_string(),
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe".to_string(),
        local(r"Google\Chrome\Application\chrome.exe"),
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".to_string(),
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe".to_string(),
    ];
    if let Some(p) = candidates.into_iter().find(|p| Path::new(p).is_file()) {
        return Some(p);
    }
    ["brave", "brave-browser", "chrome", "google-chrome", "chromium", "chromium-browser", "msedge"]
        .into_iter()
        .find_map(find_program)
        .map(|p| p.display().to_string())
}

pub struct Browser {
    cfg: BrowserCfg,
    cmd: Vec<String>,
    exe: Option<String>,
    home: PathBuf,
}

fn clip(snap: &str, limit: usize) -> String {
    let total = snap.chars().count();
    if total <= limit {
        return snap.to_string();
    }
    let head: String = snap.chars().take(limit).collect();
    format!("{head}\n... [snapshot dipotong, {} karakter lagi]", total - limit)
}

impl Browser {
    pub fn new(cfg: &BrowserCfg, home: &Path) -> Result<Self> {
        let cmd = resolve_agent_browser_cmd(&cfg.agent_browser_path, home)
            .ok_or_else(|| anyhow!("agent-browser CLI tidak ditemukan di sistem"))?;
        Ok(Self { cfg: cfg.clone(), cmd, exe: find_browser_executable(&cfg.executable_path), home: home.to_path_buf() })
    }

    pub fn describe(&self) -> String {
        format!(
            "mode: {} · agent-browser: {} · browser: {}",
            if self.cfg.headed { "headed (tampil)" } else { "headless (tersembunyi)" },
            self.cmd.last().cloned().unwrap_or_default(),
            self.exe.as_deref().unwrap_or("bawaan agent-browser")
        )
    }

    pub fn headed(&self) -> bool {
        self.cfg.headed
    }

    /// Berlaku untuk peluncuran berikutnya; sesi yang sedang jalan harus ditutup dulu.
    pub fn set_headed(&mut self, headed: bool) {
        self.cfg.headed = headed;
    }

    fn profile(&self) -> String {
        if self.cfg.profile.is_empty() {
            self.home.join("browser_profile").display().to_string()
        } else {
            self.cfg.profile.clone()
        }
    }

    async fn run_cli(&self, args: &[&str]) -> Result<String> {
        let mut cmd = Command::new(&self.cmd[0]);
        cmd.args(&self.cmd[1..]);
        if !self.cfg.session.is_empty() {
            cmd.args(["--session", &self.cfg.session]);
        }
        cmd.args(["--profile", &self.profile()]);
        if !self.cfg.browser_args.is_empty() {
            cmd.args(["--args", &self.cfg.browser_args]);
        }
        if let Some(exe) = &self.exe {
            cmd.args(["--executable-path", exe]);
        }
        if self.cfg.headed {
            cmd.arg("--headed");
        }
        cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        scrub_env(&mut cmd);
        let secs = self.cfg.timeout.max(1);
        let child = cmd.spawn().context("gagal menjalankan perintah browser")?;
        let out = match tokio::time::timeout(Duration::from_secs(secs), child.wait_with_output()).await {
            Ok(r) => r.context("gagal menjalankan perintah browser")?,
            Err(_) => bail!("Aksi browser timeout setelah {secs}s: {}", args.join(" ")),
        };
        let mut all = String::from_utf8_lossy(&out.stdout).into_owned();
        let err = String::from_utf8_lossy(&out.stderr);
        if !err.is_empty() {
            all.push('\n');
            all.push_str(&err);
        }
        // Buang peringatan teknis daemon.
        let cleaned = all
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .filter(|l| !(l.starts_with('⚠') && l.contains("ignored: daemon already running")))
            .filter(|l| !l.starts_with("⚠ --executable-path ignored:"))
            .collect::<Vec<_>>()
            .join("\n");
        if !out.status.success() {
            bail!("{}", if cleaned.is_empty() { format!("Proses keluar dengan status {}", out.status.code().unwrap_or(-1)) } else { cleaned });
        }
        Ok(cleaned)
    }

    fn check_domain(&self, url: &str) -> Result<()> {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            bail!("URL harus diawali dengan http:// atau https://");
        }
        let host = reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_lowercase)).unwrap_or_default();
        if self.cfg.blocked_domains.iter().any(|d| host.contains(&d.to_lowercase())) {
            bail!("Domain '{host}' diblokir oleh kebijakan keamanan.");
        }
        let allowed = &self.cfg.allowed_domains;
        if !allowed.is_empty() && !allowed.iter().any(|d| host.contains(&d.to_lowercase())) {
            bail!("Domain '{host}' di luar domain yang diizinkan: {allowed:?}");
        }
        Ok(())
    }

    async fn highlight_quiet(&self, target: &str) {
        if self.cfg.auto_highlight {
            let _ = self.run_cli(&["highlight", &normalize_target(target)]).await;
        }
    }

    pub async fn snapshot(&self, interactive: bool, compact: bool) -> Result<String> {
        let mut args = vec!["snapshot"];
        if interactive {
            args.push("-i");
        }
        if compact {
            args.push("-c");
        }
        self.run_cli(&args).await
    }

    /// Hasil tool. Pemanggil bertanggung jawab atas izin; domain dicek di sini.
    pub async fn run(&self, name: &str, args: &Value) -> Result<String> {
        let s = |k: &str| args[k].as_str();
        let need = |k: &str| s(k).ok_or_else(|| anyhow!("argumen '{k}' wajib"));
        let limit = self.cfg.max_snapshot_chars;
        Ok(match name {
            "browser_navigate" => {
                let url = need("url")?;
                self.check_domain(url)?;
                self.run_cli(&["open", url]).await?;
                let cur = self.run_cli(&["get", "url"]).await.unwrap_or_else(|_| url.to_string());
                let title = self.run_cli(&["get", "title"]).await.unwrap_or_else(|_| cur.clone());
                let snap = self.snapshot(true, true).await.unwrap_or_else(|_| "(snapshot tidak tersedia)".into());
                format!("Navigasi berhasil ke: {cur}\nJudul: {title}\nURL: {cur}\n\n[Elemen Interaktif]:\n{}", clip(&snap, limit))
            }
            "browser_snapshot" => {
                let snap = self.snapshot(args["interactive_only"].as_bool().unwrap_or(true), args["compact"].as_bool().unwrap_or(true)).await?;
                if snap.is_empty() {
                    "(halaman kosong atau tidak ada elemen yang sesuai)".into()
                } else {
                    clip(&snap, limit)
                }
            }
            "browser_click" => {
                let t = need("target")?;
                self.highlight_quiet(t).await;
                let r = self.run_cli(&["click", &normalize_target(t)]).await?;
                if r.is_empty() { format!("OK: elemen '{t}' diklik.") } else { r }
            }
            "browser_type" => {
                let (t, text) = (need("target")?, need("text")?);
                self.highlight_quiet(t).await;
                let verb = if args["clear"].as_bool().unwrap_or(true) { "fill" } else { "type" };
                let r = self.run_cli(&[verb, &normalize_target(t), text]).await?;
                if args["press_enter"].as_bool().unwrap_or(false) {
                    self.run_cli(&["press", "Enter"]).await?;
                }
                if r.is_empty() { format!("OK: teks dimasukkan ke '{t}'.") } else { r }
            }
            "browser_highlight" => {
                let t = need("target")?;
                let r = self.run_cli(&["highlight", &normalize_target(t)]).await?;
                if r.is_empty() { format!("OK: elemen '{t}' disorot visual.") } else { r }
            }
            "browser_press" => {
                let k = need("key")?;
                let r = self.run_cli(&["press", k]).await?;
                if r.is_empty() { format!("OK: tombol '{k}' ditekan.") } else { r }
            }
            "browser_scroll" => {
                let dir = s("direction").unwrap_or("down");
                if !matches!(dir, "up" | "down" | "left" | "right") {
                    bail!("Arah scroll tidak valid: {dir}");
                }
                let amount = args["amount"].as_i64().unwrap_or(500);
                let r = self.run_cli(&["scroll", dir, &amount.to_string()]).await?;
                if r.is_empty() { format!("OK: gulir {dir} {amount}px.") } else { r }
            }
            "browser_back" | "browser_forward" | "browser_reload" => {
                let verb = name.trim_start_matches("browser_");
                let r = self.run_cli(&[verb]).await?;
                if !r.is_empty() {
                    r
                } else {
                    match verb {
                        "back" => "OK: kembali ke halaman sebelumnya.".into(),
                        "forward" => "OK: maju ke halaman berikutnya.".into(),
                        _ => "OK: halaman dimuat ulang.".into(),
                    }
                }
            }
            "browser_eval" => self.run_cli(&["eval", need("script")?]).await?,
            "browser_screenshot" => {
                let path = match s("path").filter(|p| !p.is_empty()) {
                    Some(p) => PathBuf::from(p),
                    None => {
                        let dir = if self.cfg.screenshot_dir.is_empty() { self.home.join("screenshots") } else { PathBuf::from(&self.cfg.screenshot_dir) };
                        dir.join(format!("screenshot_{}.png", chrono::Local::now().timestamp_millis()))
                    }
                };
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                let file = path.display().to_string();
                let mut cli = vec!["screenshot"];
                if args["annotate"].as_bool().unwrap_or(false) {
                    cli.push("--annotate");
                }
                cli.push(&file);
                self.run_cli(&cli).await?;
                format!("OK: screenshot disimpan ke '{file}'.")
            }
            "browser_get_text" => {
                let mut cli = vec!["get".to_string(), "text".to_string()];
                if let Some(t) = s("target").filter(|t| !t.is_empty()) {
                    cli.push(normalize_target(t));
                }
                let refs: Vec<&str> = cli.iter().map(String::as_str).collect();
                let r = self.run_cli(&refs).await?;
                if r.is_empty() { "(teks kosong)".into() } else { r }
            }
            "browser_wait" => {
                let t = need("target_or_ms")?;
                let r = self.run_cli(&["wait", t]).await?;
                if r.is_empty() { format!("OK: selesai menunggu '{t}'.") } else { r }
            }
            "browser_close" => {
                let r = self.run_cli(&["close"]).await?;
                if r.is_empty() { "OK: browser ditutup.".into() } else { r }
            }
            other => bail!("bukan tool browser: {other}"),
        })
    }
}

pub fn schemas() -> Vec<Value> {
    let s = |d: &str| json!({"type": "string", "description": d});
    let tool = |name: &str, about: &str, props: Value, required: &[&str]| {
        json!({"type": "function", "function": {"name": name, "description": about,
            "parameters": {"type": "object", "properties": props, "required": required}}})
    };
    let target = "Ref ID elemen dari snapshot (misal '@e1' atau 'e1') atau CSS selector";
    vec![
        tool(
            "browser_navigate",
            "Buka URL di peramban. Mengembalikan judul halaman dan snapshot elemen interaktif (@e1, @e2, dst).",
            json!({"url": s("URL target (wajib http:// atau https://)")}),
            &["url"],
        ),
        tool(
            "browser_snapshot",
            "Ambil snapshot accessibility tree halaman saat ini dengan ID referensi @eN untuk aksi klik/ketik.",
            json!({"interactive_only": {"type": "boolean", "description": "true: hanya elemen interaktif; false: seluruh tree"},
                   "compact": {"type": "boolean", "description": "true: buang elemen struktural kosong"}}),
            &[],
        ),
        tool("browser_click", "Klik elemen pada halaman browser aktif dengan ref ID snapshot atau selector.", json!({"target": s(target)}), &["target"]),
        tool(
            "browser_type",
            "Ketik teks ke field input, search bar, textarea, atau form. SELALU pakai tool ini untuk mengisi teks atau form, bukan eval JS.",
            json!({"target": s(target), "text": s("Teks yang dimasukkan"),
                   "clear": {"type": "boolean", "description": "Kosongkan field dulu (default true)"},
                   "press_enter": {"type": "boolean", "description": "Tekan Enter setelah selesai"}}),
            &["target", "text"],
        ),
        tool("browser_highlight", "Beri kotak sorotan visual pada elemen.", json!({"target": s(target)}), &["target"]),
        tool("browser_press", "Kirim penekanan tombol keyboard ke peramban (Enter, Tab, Escape, ArrowDown, ...).", json!({"key": s("Nama tombol")}), &["key"]),
        tool(
            "browser_scroll",
            "Gulir halaman.",
            json!({"direction": {"type": "string", "enum": ["up", "down", "left", "right"]}, "amount": {"type": "integer", "description": "Pixel (default 500)"}}),
            &[],
        ),
        tool("browser_back", "Kembali ke halaman sebelumnya.", json!({}), &[]),
        tool("browser_forward", "Maju ke halaman berikutnya.", json!({}), &[]),
        tool("browser_reload", "Muat ulang halaman aktif.", json!({}), &[]),
        tool(
            "browser_eval",
            "Jalankan ekspresi JavaScript di halaman aktif. Jangan dipakai untuk mengetik atau mengklik; pakai browser_type dan browser_click.",
            json!({"script": s("Ekspresi JavaScript")}),
            &["script"],
        ),
        tool(
            "browser_screenshot",
            "Ambil screenshot halaman web saat ini.",
            json!({"path": s("Path tujuan (.png/.jpg); kosong = folder screenshots"),
                   "annotate": {"type": "boolean", "description": "Beri kotak dan nomor [N] pada elemen interaktif"}}),
            &[],
        ),
        tool(
            "browser_get_text",
            "Ekstrak teks dari seluruh halaman atau elemen tertentu.",
            json!({"target": s("Ref ID atau selector (opsional)")}),
            &[],
        ),
        tool(
            "browser_wait",
            "Tunggu elemen muncul atau jeda waktu.",
            json!({"target_or_ms": s("Selector ('@e1', '#content') atau durasi milidetik ('2000')")}),
            &["target_or_ms"],
        ),
        tool("browser_close", "Tutup sesi peramban.", json!({}), &[]),
    ]
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// agent-browser palsu: mencatat argumen dan membalas sesuai perintah.
    fn fake(tag: &str, body: &str) -> (Browser, PathBuf) {
        let dir = std::env::temp_dir().join(format!("zero-br-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("agent-browser");
        let text = format!("#!/bin/sh\necho \"$@\" >> \"$(dirname \"$0\")/log\"\n{body}\n");
        std::fs::write(&script, text).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let cfg = BrowserCfg { agent_browser_path: script.display().to_string(), timeout: 2, ..Default::default() };
        (Browser::new(&cfg, &dir).unwrap(), dir)
    }

    const OK: &str = r#"case "$*" in
 *"get url"*) echo "https://example.com/halaman";;
 *"get title"*) echo "Contoh";;
 *snapshot*) echo '- link "Lagi" [ref=e1]';;
 *"click @bad"*) echo "elemen tidak ditemukan" >&2; exit 1;;
 *) ;;
esac"#;

    fn log(dir: &Path) -> String {
        std::fs::read_to_string(dir.join("log")).unwrap_or_default()
    }

    #[tokio::test]
    async fn navigate_builds_cli_and_reports_snapshot() {
        let (b, dir) = fake("nav", OK);
        let out = b.run("browser_navigate", &json!({"url": "https://example.com"})).await.unwrap();
        assert!(out.contains("Navigasi berhasil ke: https://example.com/halaman"), "{out}");
        assert!(out.contains("Judul: Contoh") && out.contains("[ref=e1]"), "{out}");
        let l = log(&dir);
        assert!(l.contains("--session zero --profile"), "{l}");
        assert!(l.contains("--args --disable-blink-features=AutomationControlled"), "{l}");
        assert!(l.contains("open https://example.com") && l.contains("snapshot -i -c"), "{l}");
    }

    #[tokio::test]
    async fn click_normalizes_ref_and_surfaces_errors() {
        let (b, dir) = fake("click", OK);
        assert!(b.run("browser_click", &json!({"target": "e3"})).await.unwrap().starts_with("OK: elemen 'e3' diklik"));
        let l = log(&dir);
        assert!(l.contains("highlight @e3") && l.contains("click @e3"), "{l}");
        let err = b.run("browser_click", &json!({"target": "@bad"})).await.unwrap_err().to_string();
        assert!(err.contains("elemen tidak ditemukan"), "{err}");
    }

    #[tokio::test]
    async fn type_fills_or_appends_and_presses_enter() {
        let (b, dir) = fake("type", OK);
        b.run("browser_type", &json!({"target": "e2", "text": "halo", "press_enter": true})).await.unwrap();
        b.run("browser_type", &json!({"target": "e2", "text": "lagi", "clear": false})).await.unwrap();
        let l = log(&dir);
        assert!(l.contains("fill @e2 halo") && l.contains("press Enter") && l.contains("type @e2 lagi"), "{l}");
    }

    #[tokio::test]
    async fn domain_policy_is_enforced() {
        let (mut b, _) = fake("dom", OK);
        b.cfg.blocked_domains = vec!["evil.com".into()];
        assert!(b.run("browser_navigate", &json!({"url": "https://www.evil.com/x"})).await.is_err());
        assert!(b.run("browser_navigate", &json!({"url": "file:///etc/passwd"})).await.is_err());
        b.cfg.allowed_domains = vec!["example.com".into()];
        assert!(b.run("browser_navigate", &json!({"url": "https://lain.org"})).await.is_err());
        assert!(b.run("browser_navigate", &json!({"url": "https://example.com"})).await.is_ok());
    }

    #[tokio::test]
    async fn long_snapshot_is_clipped_and_slow_command_times_out() {
        let (mut b, _) = fake("clip", "case \"$*\" in *snapshot*) printf 'x%.0s' $(seq 1 100);; esac");
        b.cfg.max_snapshot_chars = 40;
        let out = b.run("browser_snapshot", &json!({})).await.unwrap();
        assert!(out.contains("[snapshot dipotong, 60 karakter lagi]"), "{out}");
        let (b, _) = fake("slow", "sleep 5");
        let err = b.run("browser_wait", &json!({"target_or_ms": "100"})).await.unwrap_err().to_string();
        assert!(err.contains("timeout setelah 2s"), "{err}");
    }

    #[tokio::test]
    async fn misc_commands_map_to_cli() {
        let (b, dir) = fake("misc", OK);
        assert!(b.run("browser_scroll", &json!({"direction": "sideways"})).await.is_err());
        b.run("browser_scroll", &json!({"direction": "up", "amount": 200})).await.unwrap();
        b.run("browser_back", &json!({})).await.unwrap();
        let shot = dir.join("hasil").join("a.png");
        let out = b.run("browser_screenshot", &json!({"path": shot.display().to_string(), "annotate": true})).await.unwrap();
        assert!(out.contains("a.png"));
        assert_eq!(b.run("browser_get_text", &json!({})).await.unwrap(), "(teks kosong)");
        let l = log(&dir);
        assert!(l.contains("scroll up 200") && l.contains(" back") && l.contains("screenshot --annotate"), "{l}");
        assert!(l.contains("get text"), "{l}");
    }

    #[test]
    fn normalizes_targets_and_lists_every_tool() {
        assert_eq!(normalize_target("E12"), "@e12");
        assert_eq!(normalize_target("@e1"), "@e1");
        assert_eq!(normalize_target("#login"), "#login");
        assert_eq!(normalize_target("e"), "e");
        assert_eq!(normalize_target("email"), "email");
        let names: Vec<String> = schemas().iter().map(|t| t["function"]["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, TOOLS);
    }

    #[test]
    fn missing_cli_is_an_error() {
        let cfg = BrowserCfg { agent_browser_path: "/tidak/ada".into(), ..Default::default() };
        let home = std::env::temp_dir().join("zero-br-none");
        if resolve_agent_browser_cmd("", &home).is_none() {
            assert!(Browser::new(&cfg, &home).is_err());
        }
    }
}
