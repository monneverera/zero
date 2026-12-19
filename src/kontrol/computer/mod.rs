//! Computer use (Windows): screenshot, pohon UI, mouse dan keyboard, jendela. Logika dari CONHEngine:
//! izin berbatas (arm), blocklist jendela dan hotkey, rate limit, kursor fisik user dikembalikan setelah aksi.
pub mod backend;
mod cursor;
pub mod guard;
mod shot;
pub mod uia;
#[cfg(any(windows, winck))]
mod win;

use crate::tools::scrub_env;
use anyhow::{anyhow, bail, Result};
use backend::{default_backend, Backend};
use base64::Engine;
use cursor::Cursor;
use guard::{norm_keys, Guard};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ComputerCfg {
    pub enabled: bool,
    /// false: aksi jalan tanpa computer_arm.
    pub require_arm: bool,
    /// Overlay kursor agent lewat cua-driver (opsional, hanya visual).
    pub virtual_cursor: bool,
    /// true kalau model menerima gambar.
    pub vision: bool,
    pub screenshot_max_width: i32,
    pub screenshot_quality: u8,
    pub action_delay: f64,
    pub launch_wait: f64,
    pub arm_minutes_max: i64,
    pub max_actions_per_arm: u32,
    pub allow_unknown_window: bool,
    pub blocked_windows: Vec<String>,
    pub private_windows: Vec<String>,
    pub blocked_hotkeys: Vec<String>,
    pub apps: BTreeMap<String, String>,
    pub uia_max_elements: usize,
    /// Kosong = cari `cua-driver` di PATH.
    pub cua_driver_path: String,
}

impl Default for ComputerCfg {
    fn default() -> Self {
        let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        Self {
            enabled: true,
            require_arm: true,
            virtual_cursor: true,
            vision: false,
            screenshot_max_width: 1280,
            screenshot_quality: 70,
            action_delay: 0.15,
            launch_wait: 1.0,
            arm_minutes_max: 30,
            max_actions_per_arm: 100,
            allow_unknown_window: false,
            blocked_windows: list(&[
                "powershell",
                "command prompt",
                "cmd.exe",
                "windows terminal",
                "terminal",
                "regedit",
                "registry editor",
                "task manager",
            ]),
            private_windows: list(&["keepass", "bitwarden", "1password", "lastpass", "dashlane", "password", "bank"]),
            blocked_hotkeys: list(&["win+r", "win+x", "ctrl+alt+delete", "ctrl+shift+esc"]),
            apps: [("notepad", "notepad.exe"), ("calc", "calc.exe"), ("explorer", "explorer.exe")]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            uia_max_elements: 80,
            cua_driver_path: String::new(),
        }
    }
}

pub const TOOLS: &[&str] =
    &["computer_arm", "computer_disarm", "computer_status", "computer_screenshot", "computer_ui_tree", "computer_act", "computer_window"];

pub fn handles(name: &str) -> bool {
    TOOLS.contains(&name)
}

/// Tool computer hanya ditawarkan di Windows.
pub fn available(cfg: &ComputerCfg) -> bool {
    cfg.enabled && cfg!(windows)
}

/// computer_arm selalu minta persetujuan user (kecuali require_arm = false).
pub fn needs_confirm(cfg: &ComputerCfg, name: &str) -> bool {
    name == "computer_arm" && cfg.require_arm
}

fn tool(name: &str, description: &str, props: Value, required: &[&str]) -> Value {
    json!({"type": "function", "function": {"name": name, "description": description,
        "parameters": {"type": "object", "properties": props, "required": required}}})
}

pub fn schemas() -> Vec<Value> {
    let int = |d: &str| json!({"type": "integer", "description": d});
    let text = |d: &str| json!({"type": "string", "description": d});
    vec![
        tool(
            "computer_arm",
            "Aktifkan computer use untuk jendela waktu terbatas. Selalu minta persetujuan user. Tanpa ini semua aksi mouse/keyboard ditolak.",
            json!({"minutes": int("Durasi izin (menit)"), "max_actions": int("Batas jumlah aksi")}),
            &[],
        ),
        tool("computer_disarm", "Matikan computer use sekarang (tanpa konfirmasi).", json!({}), &[]),
        tool(
            "computer_status",
            "Status computer use: izin, ukuran layar, ruang koordinat aksi, jendela aktif dan jendela lain.",
            json!({}),
            &[],
        ),
        tool(
            "computer_screenshot",
            "Screenshot layar utama. Koordinat untuk computer_act memakai ukuran gambar yang dilaporkan di sini.",
            json!({}),
            &[],
        ),
        tool(
            "computer_ui_tree",
            "Daftar elemen interaktif di jendela aktif (Windows UI Automation), tanpa perlu vision. \
             Klik dengan computer_act action=ui_click id=N. Untuk browser, pakai screenshot atau tool browser_*.",
            json!({"max_elements": int("Maksimum elemen")}),
            &[],
        ),
        tool(
            "computer_act",
            "Aksi mouse/keyboard. Butuh computer_arm aktif. Koordinat di ruang screenshot terakhir. \
             click/double_click/right_click/move: x,y. drag: x,y,x2,y2. scroll: x,y,amount. type: text. key: keys. \
             ui_click: id. wait: seconds.",
            json!({
                "action": {"type": "string", "enum": ["click", "double_click", "right_click", "move", "drag", "scroll", "type", "key", "ui_click", "wait"]},
                "x": int("X di ruang screenshot"), "y": int("Y di ruang screenshot"),
                "x2": int("drag: X tujuan"), "y2": int("drag: Y tujuan"),
                "text": text("type: teks (maks 500 karakter)"),
                "keys": text("key: mis. enter, ctrl+s, alt+tab"),
                "amount": int("scroll: positif=atas, negatif=bawah"),
                "id": int("ui_click: id dari computer_ui_tree"),
                "seconds": {"type": "number", "description": "wait: detik (maks 10)"},
            }),
            &["action"],
        ),
        tool(
            "computer_window",
            "Pindah fokus jendela, buka aplikasi dari allowlist config, atau buka URL. Butuh computer_arm aktif.",
            json!({
                "action": {"type": "string", "enum": ["focus", "open_app", "open_url"]},
                "target": text("focus: potongan judul; open_app: nama dari [computer].apps; open_url: URL http(s)"),
            }),
            &["action", "target"],
        ),
    ]
}

struct Tree {
    title: String,
    items: Vec<uia::Item>,
}

pub struct State {
    cfg: ComputerCfg,
    home: PathBuf,
    backend: Option<Arc<dyn Backend>>,
    guard: Guard,
    tree: Option<Tree>,
    cursor: Option<Cursor>,
    cursor_tried: bool,
    epoch: Instant,
}

async fn blocking<T: Send + 'static>(b: &Arc<dyn Backend>, f: impl FnOnce(&dyn Backend) -> T + Send + 'static) -> Result<T> {
    let b = b.clone();
    tokio::task::spawn_blocking(move || f(b.as_ref())).await.map_err(|e| anyhow!("{e}"))
}

impl State {
    pub fn new(cfg: &ComputerCfg, home: &Path) -> Self {
        Self {
            cfg: cfg.clone(),
            home: home.to_path_buf(),
            backend: None,
            guard: Guard::new(cfg),
            tree: None,
            cursor: None,
            cursor_tried: false,
            epoch: Instant::now(),
        }
    }

    #[cfg(test)]
    fn with_backend(cfg: &ComputerCfg, home: &Path, backend: Arc<dyn Backend>) -> Self {
        let mut s = Self::new(cfg, home);
        s.backend = Some(backend);
        s
    }

    fn now(&self) -> f64 {
        self.epoch.elapsed().as_secs_f64()
    }

    fn be(&mut self) -> Result<Arc<dyn Backend>> {
        if self.backend.is_none() {
            self.backend = Some(default_backend()?);
        }
        Ok(self.backend.clone().expect("backend baru diisi"))
    }

    fn to_screen(&self, b: &dyn Backend, x: i64, y: i64) -> Result<(i32, i32)> {
        let (sw, sh) = b.size();
        let (tw, th) = shot::shot_size(sw, sh, self.cfg.screenshot_max_width);
        if !(0..tw as i64).contains(&x) || !(0..th as i64).contains(&y) {
            bail!("koordinat ({x},{y}) di luar ruang aksi {tw}x{th}");
        }
        Ok(((x as f64 * sw as f64 / tw as f64).round() as i32, (y as f64 * sh as f64 / th as f64).round() as i32))
    }

    async fn settle(&self) {
        tokio::time::sleep(Duration::from_secs_f64(self.cfg.action_delay)).await;
    }

    /// Gerakkan overlay kursor agent kalau tersedia.
    fn show_cursor(&mut self, x: i32, y: i32) {
        if !self.cfg.virtual_cursor {
            return;
        }
        if !self.cursor_tried {
            self.cursor_tried = true;
            self.cursor = Cursor::start(&self.cfg.cua_driver_path);
        }
        if let Some(c) = self.cursor.as_mut() {
            if !c.move_to(x, y) {
                self.cursor = None;
            }
        }
    }

    /// (teks, data URL gambar).
    pub async fn run(&mut self, name: &str, args: &Value) -> Result<(String, Vec<String>)> {
        let text = match name {
            "computer_arm" => {
                self.be()?; // gagal cepat kalau tidak didukung
                let minutes = args["minutes"].as_i64().unwrap_or(5);
                let max = args["max_actions"].as_i64().unwrap_or(30);
                let now = self.now();
                self.guard.arm(now, minutes, max)
            }
            "computer_disarm" => self.guard.disarm(),
            "computer_status" => self.status().await?,
            "computer_screenshot" => return self.screenshot().await,
            "computer_ui_tree" => self.ui_tree(args["max_elements"].as_u64()).await?,
            "computer_act" => self.act(args).await?,
            "computer_window" => self.window(args).await?,
            other => bail!("bukan tool computer: {other}"),
        };
        Ok((text, Vec::new()))
    }

    async fn status(&mut self) -> Result<String> {
        let b = self.be()?;
        let (sw, sh) = b.size();
        let (tw, th) = shot::shot_size(sw, sh, self.cfg.screenshot_max_width);
        let title = b.active_window_title();
        let all = blocking(&b, |b| b.list_windows()).await?;
        let others: Vec<String> = all.into_iter().filter(|w| Some(w) != title.as_ref()).take(15).collect();
        Ok([
            self.guard.status(self.now()),
            format!("layar: {sw}x{sh}; ruang koordinat aksi: {tw}x{th}"),
            format!("vision: {}", if self.cfg.vision { "on" } else { "off" }),
            format!("jendela aktif: {:?}", title.unwrap_or_default()),
            format!("jendela lain: {}", if others.is_empty() { "-".into() } else { others.join("; ") }),
        ]
        .join("\n"))
    }

    async fn screenshot(&mut self) -> Result<(String, Vec<String>)> {
        let b = self.be()?;
        let title = b.active_window_title();
        if self.guard.is_private(title.as_deref()) {
            return Ok((format!("DENIED: jendela aktif '{}' ditandai privat; screenshot tidak diambil.", title.unwrap_or_default()), vec![]));
        }
        let (sw, sh) = b.size();
        let (tw, th) = shot::shot_size(sw, sh, self.cfg.screenshot_max_width);
        let quality = self.cfg.screenshot_quality;
        let jpeg = blocking(&b, move |b| b.grab().and_then(|img| shot::encode_jpeg(img, tw as u32, th as u32, quality))).await??;
        let dir = self.home.join("screenshots");
        std::fs::create_dir_all(&dir)?;
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
        let file = dir.join(format!("{stamp}.jpg"));
        std::fs::write(&file, &jpeg)?;
        shot::prune(&dir, 20);
        let head = format!(
            "Screenshot {tw}x{th} (layar asli {sw}x{sh}). Koordinat aksi memakai ruang {tw}x{th}. Jendela aktif: {:?}. File: {}",
            title.unwrap_or_default(),
            file.display()
        );
        if self.cfg.vision {
            let url = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(&jpeg));
            Ok((head, vec![url]))
        } else {
            Ok((format!("{head}\nvision nonaktif: pakai computer_ui_tree untuk melihat elemen."), vec![]))
        }
    }

    async fn ui_tree(&mut self, max: Option<u64>) -> Result<String> {
        let b = self.be()?;
        let title = b.active_window_title();
        if self.guard.is_private(title.as_deref()) {
            return Ok(format!("DENIED: jendela aktif '{}' ditandai privat.", title.unwrap_or_default()));
        }
        let cap = self.cfg.uia_max_elements;
        let n = (max.map_or(cap, |m| m as usize)).min(cap * 2);
        let raw = blocking(&b, |b| b.ui_elements()).await??;
        let items = uia::rank_elements(&raw, b.size(), n);
        let title = title.unwrap_or_default();
        let head = format!("Jendela: {title:?}");
        let out = if items.is_empty() {
            format!("{head}\n(tidak ada elemen interaktif terdeteksi; coba computer_screenshot)")
        } else {
            let lines: Vec<String> = items.iter().map(|i| format!("{}. [{}] {}", i.id, i.kind, i.name)).collect();
            format!("{head}\n{}", lines.join("\n"))
        };
        self.tree = Some(Tree { title, items });
        Ok(out)
    }

    async fn act(&mut self, args: &Value) -> Result<String> {
        let action = args["action"].as_str().ok_or_else(|| anyhow!("action wajib"))?.to_string();
        let b = self.be()?;
        if action == "wait" {
            let s = args["seconds"].as_f64().unwrap_or(1.0).clamp(0.0, 10.0);
            tokio::time::sleep(Duration::from_secs_f64(s)).await;
            return Ok(format!("OK: menunggu {s}s"));
        }
        let required: &[&str] = match action.as_str() {
            "click" | "double_click" | "right_click" | "move" => &["x", "y"],
            "drag" => &["x", "y", "x2", "y2"],
            "scroll" => &["x", "y", "amount"],
            "type" => &["text"],
            "key" => &["keys"],
            "ui_click" => &["id"],
            other => bail!("action '{other}' tidak dikenal"),
        };
        let missing: Vec<&str> = required.iter().copied().filter(|k| args[*k].is_null()).collect();
        if !missing.is_empty() {
            bail!("'{action}' butuh: {}", missing.join(", "));
        }
        let int = |k: &str| args[k].as_i64().unwrap_or(0);

        let keys = (action == "key").then(|| args["keys"].as_str().unwrap_or("")).filter(|k| !k.is_empty());
        let title = b.active_window_title();
        let now = self.now();
        let wait = match self.guard.check(now, title.as_deref(), keys, false) {
            Ok(w) => w,
            Err(e) => return Ok(format!("DENIED: {e}")),
        };
        if wait > 0.0 {
            tokio::time::sleep(Duration::from_secs_f64(wait)).await;
        }
        // Failsafe: mouse di pojok kiri-atas menghentikan semuanya.
        if matches!(b.cursor_pos(), Some((x, y)) if x <= 0 && y <= 0) {
            self.guard.disarm();
            return Ok("ABORT: failsafe (mouse di pojok kiri-atas). computer use dinonaktifkan.".into());
        }
        let orig = if self.cfg.virtual_cursor { b.cursor_pos() } else { None };
        let restore = |b: &Arc<dyn Backend>| {
            if let Some((ox, oy)) = orig {
                b.set_cursor_pos(ox, oy);
            }
        };

        match action.as_str() {
            "click" | "double_click" | "right_click" | "move" => {
                let (px, py) = self.to_screen(b.as_ref(), int("x"), int("y"))?;
                self.show_cursor(px, py);
                if action != "move" {
                    let (right, clicks) = (action == "right_click", if action == "double_click" { 2 } else { 1 });
                    let r = b.click(px, py, right, clicks);
                    tokio::time::sleep(Duration::from_millis(80)).await;
                    restore(&b);
                    r?;
                }
            }
            "drag" => {
                let (ax, ay) = self.to_screen(b.as_ref(), int("x"), int("y"))?;
                let (bx, by) = self.to_screen(b.as_ref(), int("x2"), int("y2"))?;
                self.show_cursor(ax, ay);
                let r = blocking(&b, move |b| b.drag(ax, ay, bx, by)).await?;
                self.show_cursor(bx, by);
                restore(&b);
                r?;
            }
            "scroll" => {
                let (px, py) = self.to_screen(b.as_ref(), int("x"), int("y"))?;
                self.show_cursor(px, py);
                let r = b.scroll(px, py, int("amount") as i32);
                restore(&b);
                r?;
            }
            "type" => {
                let text = args["text"].as_str().unwrap_or("").to_string();
                if text.chars().count() > 500 {
                    bail!("teks maks 500 karakter per aksi");
                }
                blocking(&b, move |b| b.type_text(&text)).await??;
            }
            "key" => {
                let keys = norm_keys(args["keys"].as_str().unwrap_or("")).map_err(|e| anyhow!(e))?;
                b.press(&keys)?;
            }
            "ui_click" => {
                let id = int("id") as u32;
                let tree = self.tree.as_ref().ok_or_else(|| anyhow!("panggil computer_ui_tree dulu"))?;
                if Some(tree.title.as_str()) != title.as_deref() {
                    bail!("jendela aktif berubah sejak computer_ui_tree; panggil lagi");
                }
                let hit = tree.items.iter().find(|i| i.id == id).cloned().ok_or_else(|| anyhow!("id {id} tidak ada"))?;
                self.show_cursor(hit.x, hit.y);
                let r = b.click(hit.x, hit.y, false, 1);
                restore(&b);
                r?;
            }
            _ => unreachable!("action sudah divalidasi"),
        }
        self.settle().await;
        Ok(format!(
            "OK {action}. Jendela aktif: {:?}. Sisa aksi: {}",
            b.active_window_title().unwrap_or_default(),
            self.guard.remaining
        ))
    }

    async fn window(&mut self, args: &Value) -> Result<String> {
        let b = self.be()?;
        let action = args["action"].as_str().unwrap_or("");
        let target = args["target"].as_str().ok_or_else(|| anyhow!("target wajib"))?.to_string();
        if !matches!(action, "focus" | "open_app" | "open_url") {
            bail!("action '{action}' tidak dikenal");
        }
        let now = self.now();
        let title = b.active_window_title();
        if let Err(e) = self.guard.check(now, title.as_deref(), None, true) {
            return Ok(format!("DENIED: {e}"));
        }
        match action {
            "focus" => {
                let t = target.clone();
                let ok = blocking(&b, move |b| b.focus_window(&t)).await?;
                self.settle().await;
                return Ok(if ok { format!("OK: fokus ke '{target}'") } else { format!("ERROR: jendela '{target}' tidak ditemukan") });
            }
            "open_app" => {
                let apps: BTreeMap<String, String> = self.cfg.apps.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect();
                let Some(cmd) = apps.get(&target.to_lowercase()) else {
                    let names: Vec<&str> = apps.keys().map(String::as_str).collect();
                    bail!("app '{target}' tidak ada di [computer].apps (tersedia: {})", names.join(", "));
                };
                b.open_app(cmd)?;
            }
            _ => {
                if !(target.starts_with("http://") || target.starts_with("https://")) {
                    bail!("hanya http/https");
                }
                b.open_url(&target)?;
            }
        }
        tokio::time::sleep(Duration::from_secs_f64(self.cfg.launch_wait)).await;
        Ok(format!("OK: {action} '{target}'. Jendela aktif: {:?}", b.active_window_title().unwrap_or_default()))
    }
}

pub async fn notify(_home: &Path, title: &str, message: &str) {
    println!("[{title}] {message}");
    if !cfg!(windows) {
        return;
    }
    const SCRIPT: &str = "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
        $n = New-Object Windows.Forms.NotifyIcon; $n.Icon = [Drawing.SystemIcons]::Information; $n.Visible = $true; \
        $n.ShowBalloonTip(8000, $env:ZERO_TITLE, $env:ZERO_MESSAGE, 'Info'); Start-Sleep -Seconds 6; $n.Dispose()";
    let short: String = message.chars().take(200).collect();
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("ZERO_TITLE", title)
        .env("ZERO_MESSAGE", short)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    scrub_env(&mut cmd);
    let _ = tokio::time::timeout(Duration::from_secs(20), cmd.status()).await;
}

#[cfg(test)]
mod tests {
    use super::backend::fake::Fake;
    use super::*;

    fn cfg() -> ComputerCfg {
        ComputerCfg { virtual_cursor: true, action_delay: 0.0, launch_wait: 0.0, cua_driver_path: "/tidak/ada".into(), ..Default::default() }
    }

    fn home(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zero-comp-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    async fn act(s: &mut State, args: Value) -> String {
        s.run("computer_act", &args).await.map(|r| r.0).unwrap_or_else(|e| format!("ERROR: {e}"))
    }

    #[tokio::test]
    async fn denied_until_armed_then_maps_coordinates_and_restores_cursor() {
        let fake = Fake::new("Notepad");
        let mut s = State::with_backend(&cfg(), &home("a"), fake.clone());
        assert!(act(&mut s, json!({"action": "click", "x": 10, "y": 10})).await.starts_with("DENIED"));
        s.run("computer_arm", &json!({"minutes": 5, "max_actions": 10})).await.unwrap();
        let out = act(&mut s, json!({"action": "click", "x": 100, "y": 50})).await;
        assert!(out.starts_with("OK click"), "{out}");
        // Layar 2560x1440, ruang aksi 1280x720: koordinat dikali 2. Kursor user kembali ke (700,500).
        assert_eq!(fake.calls(), vec!["click 200,100 right=false n=1", "cursor 700,500"]);
        assert!(out.contains("Sisa aksi: 9"), "{out}");
    }

    #[tokio::test]
    async fn rejects_bad_input_without_spending_quota() {
        let fake = Fake::new("Notepad");
        let mut s = State::with_backend(&cfg(), &home("b"), fake.clone());
        s.run("computer_arm", &json!({"max_actions": 3})).await.unwrap();
        assert!(act(&mut s, json!({"action": "click", "x": 1})).await.contains("butuh: y"));
        assert!(act(&mut s, json!({"action": "click", "x": 5000, "y": 5})).await.contains("di luar ruang aksi 1280x720"));
        assert!(act(&mut s, json!({"action": "type", "text": "x".repeat(501)})).await.contains("maks 500"));
        assert!(act(&mut s, json!({"action": "terbang"})).await.contains("tidak dikenal"));
        assert!(act(&mut s, json!({"action": "key", "keys": "ctrl+s"})).await.starts_with("OK key"));
        assert!(fake.calls().contains(&"press ctrl+s".to_string()));
    }

    #[tokio::test]
    async fn blocked_window_and_hotkey_are_denied() {
        let fake = Fake::new("Windows Terminal");
        let mut s = State::with_backend(&cfg(), &home("c"), fake.clone());
        s.run("computer_arm", &json!({})).await.unwrap();
        let out = act(&mut s, json!({"action": "type", "text": "rm -rf"})).await;
        assert!(out.starts_with("DENIED") && out.contains("diblokir"), "{out}");
        *fake.title.lock().unwrap() = Some("Notepad".into());
        assert!(act(&mut s, json!({"action": "key", "keys": "win+r"})).await.starts_with("DENIED"));
        assert!(!fake.calls().iter().any(|c| c.starts_with("type")));
    }

    #[tokio::test]
    async fn failsafe_corner_disarms() {
        let fake = Fake::new("Notepad");
        let mut s = State::with_backend(&cfg(), &home("d"), fake.clone());
        s.run("computer_arm", &json!({})).await.unwrap();
        *fake.cursor.lock().unwrap() = (0, 0);
        assert!(act(&mut s, json!({"action": "click", "x": 10, "y": 10})).await.starts_with("ABORT"));
        *fake.cursor.lock().unwrap() = (500, 500);
        assert!(act(&mut s, json!({"action": "click", "x": 10, "y": 10})).await.starts_with("DENIED"), "harus arm ulang");
    }

    #[tokio::test]
    async fn ui_tree_then_ui_click_checks_window() {
        let fake = Fake::new("Notepad");
        fake.elements.lock().unwrap().push(uia::Raw {
            kind: "Button".into(),
            name: Some("Simpan".into()),
            left: 100,
            top: 100,
            right: 200,
            bottom: 140,
            enabled: Some(true),
            ..Default::default()
        });
        let mut s = State::with_backend(&cfg(), &home("e"), fake.clone());
        s.run("computer_arm", &json!({})).await.unwrap();
        assert!(act(&mut s, json!({"action": "ui_click", "id": 1})).await.contains("computer_ui_tree dulu"));
        let tree = s.run("computer_ui_tree", &json!({})).await.unwrap().0;
        assert!(tree.contains("1. [Button] Simpan"), "{tree}");
        assert!(act(&mut s, json!({"action": "ui_click", "id": 9})).await.contains("id 9 tidak ada"));
        assert!(act(&mut s, json!({"action": "ui_click", "id": 1})).await.starts_with("OK ui_click"));
        assert!(fake.calls().contains(&"click 150,120 right=false n=1".to_string()));
        *fake.title.lock().unwrap() = Some("Calculator".into());
        assert!(act(&mut s, json!({"action": "ui_click", "id": 1})).await.contains("berubah"));
    }

    #[tokio::test]
    async fn window_tool_uses_allowlist() {
        let fake = Fake::new("Windows Terminal");
        let mut s = State::with_backend(&cfg(), &home("f"), fake.clone());
        s.run("computer_arm", &json!({})).await.unwrap();
        let win = |a: &str, t: &str| json!({"action": a, "target": t});
        // Pindah fokus boleh dari jendela yang diblokir (itu gunanya).
        assert!(s.run("computer_window", &win("focus", "notepad")).await.unwrap().0.starts_with("OK: fokus"));
        assert!(s.run("computer_window", &win("focus", "zzz")).await.unwrap().0.starts_with("ERROR"));
        assert!(s.run("computer_window", &win("open_app", "Calc")).await.unwrap().0.starts_with("OK: open_app"));
        assert!(s.run("computer_window", &win("open_app", "cmd")).await.is_err());
        assert!(s.run("computer_window", &win("open_url", "file:///c:/x")).await.is_err());
        assert!(s.run("computer_window", &win("open_url", "https://example.com")).await.unwrap().0.starts_with("OK"));
        assert!(fake.calls().contains(&"open_app calc.exe".to_string()));
    }

    #[tokio::test]
    async fn screenshot_respects_vision_and_privacy() {
        let fake = Fake::new("Notepad");
        let mut s = State::with_backend(&cfg(), &home("g"), fake.clone());
        let (text, imgs) = s.run("computer_screenshot", &json!({})).await.unwrap();
        assert!(imgs.is_empty() && text.contains("1280x720") && text.contains("vision nonaktif"), "{text}");
        let mut s = State::with_backend(&ComputerCfg { vision: true, ..cfg() }, &home("g2"), fake.clone());
        let (_, imgs) = s.run("computer_screenshot", &json!({})).await.unwrap();
        assert!(imgs[0].starts_with("data:image/jpeg;base64,"));
        *fake.title.lock().unwrap() = Some("Bitwarden".into());
        let (text, imgs) = s.run("computer_screenshot", &json!({})).await.unwrap();
        assert!(text.starts_with("DENIED") && imgs.is_empty());
    }

    #[tokio::test]
    async fn status_lists_windows() {
        let fake = Fake::new("Notepad");
        let mut s = State::with_backend(&cfg(), &home("h"), fake);
        let out = s.run("computer_status", &json!({})).await.unwrap().0;
        assert!(out.contains("layar: 2560x1440") && out.contains("jendela lain: Calculator"), "{out}");
    }

    #[test]
    fn only_arm_needs_confirmation() {
        let c = ComputerCfg::default();
        assert!(needs_confirm(&c, "computer_arm") && !needs_confirm(&c, "computer_act"));
        assert!(!needs_confirm(&ComputerCfg { require_arm: false, ..c }, "computer_arm"));
        assert_eq!(schemas().len(), TOOLS.len());
    }
}
