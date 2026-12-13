//! Config TOML: global (~/.zero/config.toml) + per project (.zero/config.toml).
//! Config project hanya boleh MEMPERKETAT, karena bisa datang dari repo orang lain.
use crate::permission::Mode;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelegramConfig {
    pub allowed_chats: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserConfig {
    pub enabled: bool,
    pub engine: String,
    pub headed: bool,
    pub session: String,
    pub executable_path: Option<PathBuf>,
    pub agent_browser_path: Option<PathBuf>,
    pub profile: Option<PathBuf>,
    pub browser_args: Option<String>,
    pub timeout_secs: u64,
    pub max_snapshot_chars: usize,
    pub screenshot_dir: Option<PathBuf>,
    pub auto_highlight: bool,
    pub allowed_domains: Vec<String>,
    pub blocked_domains: Vec<String>,
}

impl Default for BrowserConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            engine: "brave".into(),
            headed: false,
            session: "zero".into(),
            executable_path: None,
            agent_browser_path: None,
            profile: None,
            browser_args: Some("--disable-blink-features=AutomationControlled".into()),
            timeout_secs: 30,
            max_snapshot_chars: 12_000,
            screenshot_dir: None,
            auto_highlight: true,
            allowed_domains: Vec::new(),
            blocked_domains: Vec::new(),
        }
    }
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
    pub search: Option<SearchConfig>,
    /// Mode persetujuan: manual | smart | yolo | off
    pub approval: Mode,
    /// Profil yang dipakai /moa.
    pub moa: Vec<String>,
    /// Folder tambahan dari --project; tidak dibaca dari file config.
    #[serde(skip)]
    pub folders: Vec<PathBuf>,
    #[serde(default)]
    pub computer: bool,
    /// Browser automation; details in [browser].
    #[serde(default)]
    pub browser: BrowserConfig,
    /// Bebas akses semua folder (false = kunci ke folder kerja + folders).
    pub unrestricted_fs: bool,
    pub api_port: u16,
    pub telegram: Option<TelegramConfig>,
    pub mcp: BTreeMap<String, McpServer>,
    pub hooks: Vec<Hook>,
    pub permissions: BTreeMap<String, Permission>,
    /// Ganti perintah language server per ekstensi (hanya config global).
    pub lsp: BTreeMap<String, Vec<String>>,
    pub profiles: BTreeMap<String, Profile>,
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
            search: None,
            approval: Mode::Smart,
            moa: Vec::new(),
            folders: Vec::new(),
            computer: true,
            browser: BrowserConfig::default(),
            unrestricted_fs: true,
            api_port: 7717,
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
    dirs::home_dir()
        .map(|h| h.join(".zero"))
        .ok_or_else(|| anyhow!("folder home tidak ditemukan"))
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

/// Model terakhir yang dipilih lewat /model, disimpan per (profil, model).
pub fn last_model(home: &Path) -> Option<(String, String)> {
    let text = fs::read_to_string(home.join("last_model")).ok()?;
    let mut lines = text.lines();
    let profile = lines.next()?.trim();
    let model = lines.next()?.trim();
    (!profile.is_empty() && !model.is_empty()).then(|| (profile.to_string(), model.to_string()))
}

pub fn set_last_model(home: &Path, profile: &str, model: &str) -> std::io::Result<()> {
    fs::create_dir_all(home)?;
    fs::write(home.join("last_model"), format!("{profile}\n{model}"))
}

impl Config {
    /// Muat config global dari TOML; unknown/missing fields mengambil default serde.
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
        let server = tool
            .strip_prefix("mcp__")
            .and_then(|rest| rest.split("__").next());
        let by_server = server.and_then(|s| self.permissions.get(&format!("mcp__{s}")));
        self.permissions
            .get(tool)
            .or(by_server)
            .copied()
            .unwrap_or(match tool {
                "clarify" | "iot_list" | "iot_read" | "read_file" | "list_dir" | "find_files"
                | "search_text" | "todo_write" | "git_read" | "repo_map" | "process_log"
                | "history_search" | "skill_load" | "view_image" | "note_add" | "note_search"
                | "set_workdir" | "tool_list" | "task_add" | "task_list" | "task_done"
                | "expense_add" | "expense_summary" | "github_read" | "subagent"
                | "window_list" | "system_info" => Permission::Allow,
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
    fn browser_config_defaults_and_legacy_config() {
        let c: Config = toml::from_str("default_profile='default'").unwrap();
        assert!(!c.browser.enabled);
        assert_eq!(c.browser.engine, "brave");
        assert!(!c.browser.headed);
        let c: Config = toml::from_str("default_profile='default'\n[browser]\nenabled=true\nengine='chrome'\nheaded=true\nsession='work'\ntimeout_secs=17\nallowed_domains=['example.com']").unwrap();
        assert!(c.browser.enabled && c.browser.headed);
        assert_eq!(c.browser.engine, "chrome");
        assert_eq!(c.browser.session, "work");
        assert_eq!(c.browser.timeout_secs, 17);
        assert_eq!(c.browser.allowed_domains, ["example.com"]);
    }

    #[test]
    fn last_profile_roundtrip() {
        let dir = std::env::temp_dir().join(format!("zero-lp-{}", std::process::id()));
        assert_eq!(last_profile(&dir), None);
        set_last_profile(&dir, "claude").unwrap();
        assert_eq!(last_profile(&dir).as_deref(), Some("claude"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn last_model_roundtrip() {
        let dir = std::env::temp_dir().join(format!("zero-lm-{}", std::process::id()));
        assert_eq!(last_model(&dir), None);
        set_last_model(&dir, "default", "gpt-4o").unwrap();
        assert_eq!(last_model(&dir), Some(("default".into(), "gpt-4o".into())));
        let _ = fs::remove_dir_all(&dir);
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
