//! Config TOML: global (~/.zero/config.toml) + per project (.zero/config.toml).
//! Config project hanya boleh MEMPERKETAT, karena bisa datang dari repo orang lain.
use crate::{browser::BrowserCfg, computer::ComputerCfg};
use crate::permission::Mode;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Permission {
    Allow,
    Ask,
    Deny,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub fallback: Option<String>,
    #[serde(default)]
    pub temperature: Option<f32>,
    #[serde(default)]
    pub max_tokens: Option<u32>,
    /// USD per 1 juta token.
    #[serde(default)]
    pub price_input: Option<f64>,
    #[serde(default)]
    pub price_output: Option<f64>,
    /// Ukuran konteks model (token); dipakai untuk ringkas otomatis.
    #[serde(default)]
    pub context_window: Option<u64>,
    /// Matikan kalau provider menolak `stream_options`.
    #[serde(default = "yes")]
    pub stream_usage: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchConfig {
    /// tavily | brave | searxng | 9router | model
    pub provider: String,
    /// Untuk 9router dan model: nama model/provider pencarian.
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct McpServer {
    /// Server stdio: program beserta argumennya.
    pub command: Vec<String>,
    /// Server HTTP.
    pub url: Option<String>,
    pub env: BTreeMap<String, String>,
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hook {
    /// pre_tool | post_tool
    pub event: String,
    /// Regex nama tool; kosong = semua.
    #[serde(default)]
    pub matcher: Option<String>,
    pub command: String,
    /// Hook dari plugin Claude Code: hanya exit 2 yang membatalkan tool (exit lain cuma peringatan).
    #[serde(default)]
    pub claude_exit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelegramConfig {
    pub allowed_chats: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub default_profile: String,
    pub max_steps: usize,
    pub request_timeout_secs: u64,
    pub shell_timeout_secs: u64,
    pub max_tool_output: usize,
    pub budget_usd: Option<f64>,
    /// Ingatkan model memverifikasi setelah mengubah file.
    pub verify: bool,
    /// dark | light | mono
    pub theme: String,
    /// false = tidak membaca atau menulis memori.
    pub memory: bool,
    /// Profil murah untuk tugas ringan (meringkas konteks).
    pub light_profile: Option<String>,
    /// Batas langkah tiap subagent (default 20; orchestrator boleh memberi angka lebih kecil).
    pub subagent_steps: usize,
    /// Jumlah subagent yang jalan paralel (default 4; orchestrator boleh memberi angka lebih kecil).
    pub subagent_parallel: usize,
    pub search: Option<SearchConfig>,
    /// Mode persetujuan: manual | smart | yolo | off
    pub approval: Mode,
    /// Profil yang dipakai /moa.
    pub moa: Vec<String>,
    /// Folder tambahan dari --project; tidak dibaca dari file config.
    #[serde(skip)]
    pub folders: Vec<PathBuf>,
    /// Kontrol komputer (Windows). Config lama `computer = true/false` tetap terbaca.
    #[serde(deserialize_with = "de_computer")]
    pub computer: ComputerCfg,
    /// Otomasi browser lewat agent-browser.
    pub browser: BrowserCfg,
    /// Bebas akses semua folder (false = kunci ke folder kerja + folders).
    pub unrestricted_fs: bool,
    pub api_port: u16,
    /// Snapshot seluruh folder kerja tiap giliran (butuh git) supaya /undo juga membatalkan perubahan lewat shell.
    pub full_checkpoint: bool,
    pub telegram: Option<TelegramConfig>,
    pub mcp: BTreeMap<String, McpServer>,
    pub hooks: Vec<Hook>,
    pub permissions: BTreeMap<String, Permission>,
    /// Ganti perintah language server per ekstensi (hanya config global).
    pub lsp: BTreeMap<String, Vec<String>>,
    pub profiles: BTreeMap<String, Profile>,
}

fn de_computer<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ComputerCfg, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Flag(bool),
        Full(ComputerCfg),
    }
    Ok(match Raw::deserialize(d)? {
        Raw::Flag(enabled) => ComputerCfg { enabled, ..Default::default() },
        Raw::Full(c) => c,
    })
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_profile: "default".into(),
            max_steps: 40,
            request_timeout_secs: 120,
            shell_timeout_secs: 120,
            max_tool_output: 20_000,
            budget_usd: None,
            verify: true,
            theme: "dark".into(),
            memory: true,
            light_profile: None,
            subagent_steps: 20,
            subagent_parallel: 4,
            search: None,
            approval: Mode::Smart,
            moa: Vec::new(),
            folders: Vec::new(),
            computer: ComputerCfg::default(),
            browser: BrowserCfg::default(),
            unrestricted_fs: true,
            api_port: 7717,
            full_checkpoint: true,
            telegram: None,
            mcp: BTreeMap::new(),
            hooks: Vec::new(),
            lsp: BTreeMap::new(),
            permissions: BTreeMap::new(),
            profiles: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProjectConfig {
    pub max_steps: Option<usize>,
    pub budget_usd: Option<f64>,
    pub approval: Option<Mode>,
    pub unrestricted_fs: Option<bool>,
    pub permissions: BTreeMap<String, Permission>,
}

pub fn home() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("ZERO_HOME") {
        return Ok(PathBuf::from(dir));
    }
    dirs::home_dir().map(|h| h.join(".zero")).ok_or_else(|| anyhow!("folder home tidak ditemukan"))
}

pub fn path() -> Result<PathBuf> {
    Ok(home()?.join("config.toml"))
}

/// Profil terakhir yang dipilih lewat /model (file kecil terpisah, config.toml tidak ditulis ulang).
pub fn last_profile(home: &Path) -> Option<String> {
    let s = fs::read_to_string(home.join("last_profile")).ok()?;
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

pub fn set_last_profile(home: &Path, name: &str) -> std::io::Result<()> {
    fs::create_dir_all(home)?;
    fs::write(home.join("last_profile"), name)
}

/// Mode browser terakhir dari /browser: Some(true) = headed (tampil), Some(false) = headless.
pub fn browser_mode(home: &Path) -> Option<bool> {
    match fs::read_to_string(home.join("browser_mode")).ok()?.trim() {
        "headed" => Some(true),
        "headless" => Some(false),
        _ => None,
    }
}

pub fn set_browser_mode(home: &Path, headed: bool) -> std::io::Result<()> {
    fs::create_dir_all(home)?;
    fs::write(home.join("browser_mode"), if headed { "headed" } else { "headless" })
}

/// Model pilihan dari daftar endpoint untuk profil `profile` (kalau bukan model bawaan profil).
pub fn last_model(home: &Path, profile: &str) -> Option<String> {
    let s = fs::read_to_string(home.join("last_model")).ok()?;
    let (p, m) = s.trim().split_once('\t')?;
    (p == profile && !m.trim().is_empty()).then(|| m.trim().to_string())
}

/// Simpan pilihan terakhir: profil, dan model kalau berbeda dari bawaan profil.
pub fn set_last_choice(home: &Path, profile: &str, model: Option<&str>) -> std::io::Result<()> {
    set_last_profile(home, profile)?;
    match model {
        Some(m) => fs::write(home.join("last_model"), format!("{profile}\t{m}")),
        None => match fs::remove_file(home.join("last_model")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

impl Config {
    pub fn load_global() -> Result<Self> {
        let p = path()?;
        if !p.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(&p)?;
        toml::from_str(&text).with_context(|| format!("config rusak: {}", p.display()))
    }

    pub fn load(project_root: &Path) -> Result<Self> {
        let mut cfg = Self::load_global()?;
        crate::plugins::apply(&mut cfg, &home()?);
        let p = project_root.join(".zero").join("config.toml");
        if p.exists() && path()? != p {
            let text = fs::read_to_string(&p)?;
            let project: ProjectConfig =
                toml::from_str(&text).with_context(|| format!("config rusak: {}", p.display()))?;
            cfg.apply_project(project);
        }
        Ok(cfg)
    }

    pub fn apply_project(&mut self, p: ProjectConfig) {
        if let Some(steps) = p.max_steps {
            self.max_steps = self.max_steps.min(steps);
        }
        if let Some(b) = p.budget_usd {
            self.budget_usd = Some(self.budget_usd.map_or(b, |g| g.min(b)));
        }
        // Project hanya boleh memperketat.
        if let Some(mode) = p.approval {
            self.approval = self.approval.min(mode);
        }
        if let Some(false) = p.unrestricted_fs {
            self.unrestricted_fs = false;
        }
        for (tool, perm) in p.permissions {
            let strict = self.permission(&tool).max(perm);
            self.permissions.insert(tool, strict);
        }
    }

    pub fn save(&self) -> Result<()> {
        fs::create_dir_all(home()?)?;
        fs::write(path()?, toml::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn permission(&self, tool: &str) -> Permission {
        // "mcp__server" berlaku untuk semua tool server itu.
        let server = tool.strip_prefix("mcp__").and_then(|rest| rest.split("__").next());
        let by_server = server.and_then(|s| self.permissions.get(&format!("mcp__{s}")));
        self.permissions.get(tool).or(by_server).copied().unwrap_or(match tool {
            "clarify" | "iot_list" | "iot_read" | "read_file" | "list_dir" | "find_files" | "search_text" | "todo_write" | "git_read" | "repo_map"
            | "process_log" | "history_search" | "skill_load" | "view_image" | "note_add" | "note_search"
            | "set_workdir" | "tool_list" | "computer_status" | "computer_screenshot" | "computer_ui_tree" | "computer_disarm"
            | "browser_navigate" | "browser_snapshot" | "browser_highlight" | "browser_scroll" | "browser_back" | "browser_forward"
            | "browser_reload" | "browser_screenshot" | "browser_get_text" | "browser_wait" | "browser_close" | "task_add" | "task_list" | "task_done" | "expense_add" | "expense_summary" | "github_read" | "subagent" | "window_list" | "system_info" => {
                Permission::Allow
            }
            _ => Permission::Ask,
        })
    }

    pub fn profile(&self, name: &str) -> Result<&Profile> {
        self.profiles
            .get(name)
            .ok_or_else(|| anyhow!("profil '{name}' tidak ada. Jalankan: zero setup"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_profile_roundtrip() {
        let dir = std::env::temp_dir().join(format!("zero-lp-{}", std::process::id()));
        assert_eq!(last_profile(&dir), None);
        set_last_profile(&dir, "claude").unwrap();
        assert_eq!(last_profile(&dir).as_deref(), Some("claude"));
        assert_eq!(last_model(&dir, "claude"), None);
        set_last_choice(&dir, "claude", Some("claude-x:8b")).unwrap();
        assert_eq!(last_model(&dir, "claude").as_deref(), Some("claude-x:8b"));
        assert_eq!(last_model(&dir, "lain"), None, "model hanya berlaku untuk profilnya");
        assert_eq!(browser_mode(&dir), None);
        set_browser_mode(&dir, false).unwrap();
        assert_eq!(browser_mode(&dir), Some(false));
        set_browser_mode(&dir, true).unwrap();
        assert_eq!(browser_mode(&dir), Some(true));
        set_last_choice(&dir, "claude", None).unwrap();
        assert_eq!(last_model(&dir, "claude"), None);
        assert_eq!(last_profile(&dir).as_deref(), Some("claude"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_computer_flag_and_new_tables_both_parse() {
        let off: Config = toml::from_str("computer = false").unwrap();
        assert!(!off.computer.enabled && off.computer.require_arm);
        let on: Config = toml::from_str("computer = true").unwrap();
        assert!(on.computer.enabled);
        let full: Config = toml::from_str(
            "[computer]\nrequire_arm = false\nvision = true\n[browser]\nallowed_domains = [\"example.com\"]\nheaded = true\n",
        )
        .unwrap();
        assert!(!full.computer.require_arm && full.computer.vision && full.computer.enabled);
        assert!(full.browser.headed && full.browser.allowed_domains == ["example.com"] && full.browser.session == "zero");
        let back: Config = toml::from_str(&toml::to_string_pretty(&full).unwrap()).unwrap();
        assert_eq!(back.browser.allowed_domains, full.browser.allowed_domains);
    }

    #[test]
    fn computer_tools_default_permissions() {
        let c = Config::default();
        assert_eq!(c.permission("computer_screenshot"), Permission::Allow);
        assert_eq!(c.permission("browser_snapshot"), Permission::Allow);
        assert_eq!(c.permission("computer_act"), Permission::Ask);
        assert_eq!(c.permission("browser_click"), Permission::Ask);
        assert_eq!(c.permission("browser_eval"), Permission::Ask);
    }

    #[test]
    fn project_cannot_loosen() {
        let mut cfg = Config::default();
        cfg.permissions.insert("shell".into(), Permission::Deny);
        let p: ProjectConfig = toml::from_str(
            "max_steps = 999\n[permissions]\nshell = \"allow\"\nwrite_file = \"allow\"\nread_file = \"deny\"",
        )
        .unwrap();
        cfg.apply_project(p);
        assert_eq!(cfg.permission("shell"), Permission::Deny);
        assert_eq!(cfg.permission("write_file"), Permission::Ask);
        assert_eq!(cfg.permission("read_file"), Permission::Deny);
        assert_eq!(cfg.max_steps, 40);
    }
}
