//! Plugin: ~/.zero/plugins/<nama>/.
//! Dua bentuk diterima, boleh dicampur:
//! - format zero: plugin.toml (hooks, mcp), skills/, commands/
//! - format Claude Code: .claude-plugin/plugin.json, .mcp.json, hooks/hooks.json, skills/, commands/
//!   (agents/ dan event hook selain Pre/PostToolUse dilewati).
//! Penanda di folder plugin: `.off` = nonaktif total, `.pending` = skill dan perintah aktif,
//! tapi hook dan MCP (kode yang jalan di komputer) menunggu `/plugins on <nama>`.

use crate::config::{Config, Hook, McpServer};
use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use tokio::process::Command;

const OFF: &str = ".off";
const PENDING: &str = ".pending";

#[derive(Default, Deserialize)]
#[serde(default)]
struct Manifest {
    description: String,
    hooks: Vec<Hook>,
    mcp: BTreeMap<String, McpServer>,
}

fn all_dirs(home: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> =
        fs::read_dir(home.join("plugins")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    v.sort();
    v
}

/// Plugin yang aktif (tidak `.off`): sumber skill dan perintah.
pub fn dirs(home: &Path) -> Vec<PathBuf> {
    all_dirs(home).into_iter().filter(|d| !d.join(OFF).exists()).collect()
}

fn manifest(dir: &Path) -> Option<Result<Manifest, toml::de::Error>> {
    fs::read_to_string(dir.join("plugin.toml")).ok().map(|t| toml::from_str(&t))
}

fn json_file(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

fn subst(s: &str, dir: &str) -> String {
    s.replace("${CLAUDE_PLUGIN_ROOT}", dir).replace("{dir}", dir)
}

/// `.mcp.json` Claude Code: `{"mcpServers": {...}}` atau langsung `{nama: {...}}`.
pub fn claude_mcp(json: &Value, dir: &str) -> BTreeMap<String, McpServer> {
    let servers = json.get("mcpServers").unwrap_or(json);
    let mut out = BTreeMap::new();
    for (name, v) in servers.as_object().into_iter().flatten() {
        let strings = |key: &str| -> BTreeMap<String, String> {
            v[key]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, x)| x.as_str().map(|s| (k.clone(), subst(s, dir))))
                .collect()
        };
        let mut server = McpServer { env: strings("env"), headers: strings("headers"), ..Default::default() };
        if let Some(cmd) = v["command"].as_str() {
            server.command.push(subst(cmd, dir));
            server.command.extend(v["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str()).map(|a| subst(a, dir)));
        } else if let Some(url) = v["url"].as_str() {
            server.url = Some(subst(url, dir));
        } else {
            continue;
        }
        out.insert(name.clone(), server);
    }
    out
}

fn map_tool(name: &str) -> String {
    match name.trim() {
        "Bash" => "shell",
        "Read" => "read_file",
        "Write" => "write_file",
        "Edit" | "MultiEdit" => "edit_file",
        "Glob" => "find_files",
        "Grep" => "search_text",
        "LS" => "list_dir",
        "WebFetch" => "web_fetch",
        "WebSearch" => "web_search",
        other => other,
    }
    .to_string()
}

/// "Bash|Edit" -> "shell|edit_file"; kosong atau "*" -> semua tool.
fn map_matcher(m: &str) -> Option<String> {
    let m = m.trim();
    if m.is_empty() || m == "*" {
        return None;
    }
    Some(m.split('|').map(map_tool).collect::<Vec<_>>().join("|"))
}

/// `hooks/hooks.json` Claude Code. Kembalikan hook yang bisa dipakai dan nama event yang dilewati.
pub fn claude_hooks(json: &Value, dir: &str) -> (Vec<Hook>, Vec<String>) {
    let events = json.get("hooks").unwrap_or(json);
    let (mut hooks, mut skipped) = (Vec::new(), Vec::new());
    for (event, groups) in events.as_object().into_iter().flatten() {
        let mine = match event.as_str() {
            "PreToolUse" => "pre_tool",
            "PostToolUse" => "post_tool",
            other => {
                skipped.push(other.to_string());
                continue;
            }
        };
        for group in groups.as_array().into_iter().flatten() {
            let matcher = map_matcher(group["matcher"].as_str().unwrap_or(""));
            for h in group["hooks"].as_array().into_iter().flatten() {
                if h["type"].as_str().unwrap_or("command") != "command" {
                    continue;
                }
                let Some(cmd) = h["command"].as_str() else { continue };
                hooks.push(Hook { event: mine.into(), matcher: matcher.clone(), command: subst(cmd, dir), claude_exit: true });
            }
        }
    }
    (hooks, skipped)
}

/// Isi kode (hook dan MCP) satu plugin, dari kedua format.
struct Code {
    hooks: Vec<Hook>,
    mcp: BTreeMap<String, McpServer>,
    skipped: Vec<String>,
    broken: Option<String>,
}

fn code_of(dir: &Path) -> Code {
    let here = dir.display().to_string();
    let mut code = Code { hooks: Vec::new(), mcp: BTreeMap::new(), skipped: Vec::new(), broken: None };
    match manifest(dir) {
        Some(Ok(m)) => {
            for mut hook in m.hooks {
                hook.command = subst(&hook.command, &here);
                code.hooks.push(hook);
            }
            for (name, mut server) in m.mcp {
                for part in &mut server.command {
                    *part = subst(part, &here);
                }
                code.mcp.insert(name, server);
            }
        }
        Some(Err(e)) => code.broken = Some(format!("plugin.toml rusak: {e}")),
        None => {}
    }
    if let Some(j) = json_file(&dir.join(".mcp.json")) {
        for (k, v) in claude_mcp(&j, &here) {
            code.mcp.entry(k).or_insert(v);
        }
    }
    if let Some(j) = json_file(&dir.join(".claude-plugin/plugin.json")) {
        if j["mcpServers"].is_object() {
            for (k, v) in claude_mcp(&j, &here) {
                code.mcp.entry(k).or_insert(v);
            }
        }
        if j["hooks"].is_object() {
            let (h, s) = claude_hooks(&j, &here);
            code.hooks.extend(h);
            code.skipped.extend(s);
        }
    }
    if let Some(j) = json_file(&dir.join("hooks/hooks.json")) {
        let (h, s) = claude_hooks(&j, &here);
        code.hooks.extend(h);
        code.skipped.extend(s);
    }
    code
}

/// Tambahkan hook dan MCP dari plugin yang aktif dan sudah dipercaya.
pub fn apply(config: &mut Config, home: &Path) {
    for dir in dirs(home) {
        if dir.join(PENDING).exists() {
            continue;
        }
        let code = code_of(&dir);
        if code.broken.is_some() {
            continue;
        }
        config.hooks.extend(code.hooks);
        for (name, server) in code.mcp {
            config.mcp.entry(name).or_insert(server);
        }
    }
}

fn count_entries(dir: &Path, sub: &str, files: bool) -> usize {
    fs::read_dir(dir.join(sub))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| if files { e.path().extension().is_some_and(|x| x == "md") } else { e.path().join("SKILL.md").is_file() })
        .count()
}

fn description_of(dir: &Path) -> String {
    if let Some(Ok(m)) = manifest(dir) {
        if !m.description.is_empty() {
            return m.description;
        }
    }
    json_file(&dir.join(".claude-plugin/plugin.json"))
        .and_then(|j| j["description"].as_str().map(str::to_string))
        .unwrap_or_default()
}

fn summary(dir: &Path) -> String {
    let code = code_of(dir);
    let mut parts = vec![
        format!("skill {}", count_entries(dir, "skills", false)),
        format!("perintah {}", count_entries(dir, "commands", true)),
        format!("hook {}", code.hooks.len()),
        format!("mcp {}", code.mcp.len()),
    ];
    let agents = count_entries(dir, "agents", true);
    if agents > 0 {
        parts.push(format!("{agents} agent dilewati"));
    }
    if !code.skipped.is_empty() {
        parts.push(format!("event hook dilewati: {}", code.skipped.join(", ")));
    }
    parts.join(", ")
}

pub fn list(home: &Path) -> Vec<String> {
    all_dirs(home)
        .iter()
        .map(|d| {
            let name = d.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let state = if d.join(OFF).exists() {
                "  [nonaktif]"
            } else if d.join(PENDING).exists() {
                "  [hook/MCP menunggu: /plugins on]"
            } else {
                ""
            };
            if let Some(e) = code_of(d).broken {
                return format!("{name}  {e}");
            }
            let about = description_of(d);
            format!("{name}{state}  {}{}({})", about, if about.is_empty() { "" } else { " " }, summary(d))
        })
        .collect()
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 60
        && name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn plugin_dir(home: &Path, name: &str) -> Result<PathBuf> {
    if !valid_name(name) {
        bail!("nama plugin '{name}' tidak valid");
    }
    let dir = home.join("plugins").join(name);
    if !dir.is_dir() {
        bail!("plugin '{name}' tidak ada");
    }
    Ok(dir)
}

pub fn remove(home: &Path, name: &str) -> Result<String> {
    fs::remove_dir_all(plugin_dir(home, name)?)?;
    Ok(format!("plugin {name} dihapus (skill dan perintahnya hilang sekarang; hook/MCP berhenti setelah zero dibuka ulang)"))
}

pub fn set_enabled(home: &Path, name: &str, on: bool) -> Result<String> {
    let dir = plugin_dir(home, name)?;
    if on {
        for marker in [OFF, PENDING] {
            let _ = fs::remove_file(dir.join(marker));
        }
        let code = code_of(&dir);
        let extra = if code.hooks.is_empty() && code.mcp.is_empty() {
            String::new()
        } else {
            format!("; hook {} dan MCP {} aktif setelah zero dibuka ulang", code.hooks.len(), code.mcp.len())
        };
        Ok(format!("plugin {name} aktif{extra}"))
    } else {
        fs::write(dir.join(OFF), "")?;
        Ok(format!("plugin {name} nonaktif (skill dan perintahnya hilang sekarang; hook/MCP berhenti setelah zero dibuka ulang)"))
    }
}

fn is_git(source: &str) -> bool {
    source.starts_with("http://") || source.starts_with("https://") || source.starts_with("git@") || source.ends_with(".git")
}

/// "owner/repo" -> alamat GitHub, kalau bukan folder lokal.
fn expand(source: &str) -> String {
    let looks_short = !is_git(source)
        && !Path::new(source).exists()
        && source.matches('/').count() == 1
        && !source.starts_with(['.', '/', '~'])
        && !source.contains('\\')
        && !source.contains(':');
    if looks_short {
        format!("https://github.com/{source}")
    } else {
        source.to_string()
    }
}

struct Fetched {
    dir: PathBuf,
    tmp: Option<PathBuf>,
}

impl Drop for Fetched {
    fn drop(&mut self) {
        if let Some(t) = &self.tmp {
            let _ = fs::remove_dir_all(t);
        }
    }
}

async fn fetch(source: &str) -> Result<Fetched> {
    if !is_git(source) {
        return Ok(Fetched { dir: PathBuf::from(source), tmp: None });
    }
    let tmp = std::env::temp_dir().join(format!("zero-plugin-{}-{}", std::process::id(), crate::session::now_ms()));
    let _ = fs::remove_dir_all(&tmp);
    let mut cmd = Command::new("git");
    cmd.args(["clone", "--depth", "1", "--", source]).arg(&tmp);
    crate::tools::no_window(cmd.as_std_mut());
    let out = cmd.output().await.context("git tidak bisa dijalankan")?;
    if !out.status.success() {
        bail!("git clone gagal: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(Fetched { dir: tmp.clone(), tmp: Some(tmp) })
}

fn looks_like_plugin(dir: &Path) -> bool {
    ["plugin.toml", ".claude-plugin/plugin.json", ".mcp.json", "hooks/hooks.json"].iter().any(|f| dir.join(f).is_file())
        || dir.join("skills").is_dir()
        || dir.join("commands").is_dir()
}

/// Entri marketplace Claude Code (`.claude-plugin/marketplace.json`): (nama, folder relatif, keterangan).
fn marketplace(dir: &Path) -> Option<Vec<(String, String, String)>> {
    let j = json_file(&dir.join(".claude-plugin/marketplace.json"))?;
    let root = j["metadata"]["pluginRoot"].as_str().unwrap_or("").trim_matches('/').to_string();
    Some(
        j["plugins"]
            .as_array()?
            .iter()
            .filter_map(|p| {
                let name = p["name"].as_str()?.to_string();
                let rel = p["source"].as_str().map(|s| s.trim_start_matches("./").to_string()).unwrap_or_default();
                let rel = if !rel.is_empty() && !root.is_empty() && !rel.contains('/') { format!("{root}/{rel}") } else { rel };
                Some((name, rel, p["description"].as_str().unwrap_or("").to_string()))
            })
            .collect(),
    )
}

fn safe_rel(rel: &str) -> bool {
    !rel.split(['/', '\\']).any(|p| p == "..") && !Path::new(rel).is_absolute()
}

/// Pasang dari repo git, `owner/repo`, atau folder. Repo marketplace perlu nama plugin.
pub async fn install(home: &Path, source: &str, pick: Option<&str>) -> Result<String> {
    let source = expand(source);
    let fetched = fetch(&source).await?;
    let mut dir = fetched.dir.clone();
    let mut fallback_name = if fetched.tmp.is_some() {
        source.trim_end_matches(".git").trim_end_matches('/').rsplit(['/', ':']).next().unwrap_or("").to_string()
    } else {
        dir.file_name().unwrap_or_default().to_string_lossy().into_owned()
    };

    if let Some(entries) = marketplace(&dir) {
        let chosen = match (pick, entries.len()) {
            (Some(p), _) => entries.iter().find(|e| e.0 == p),
            (None, 1) => entries.first(),
            (None, _) => {
                let list = entries.iter().map(|e| format!("  {}  {}", e.0, e.2)).collect::<Vec<_>>().join("\n");
                return Ok(format!("repo ini marketplace berisi {} plugin. Pilih: /plugins install {source} <nama>\n{list}", entries.len()));
            }
        };
        let Some((name, rel, _)) = chosen else { bail!("plugin '{}' tidak ada di marketplace", pick.unwrap_or("")) };
        if rel.is_empty() || !safe_rel(rel) {
            bail!("plugin '{name}' memakai sumber di luar repo ini; belum didukung, pasang langsung dari repo-nya");
        }
        dir = dir.join(rel);
        fallback_name = name.clone();
    }
    if !looks_like_plugin(&dir) {
        bail!("{} bukan plugin (tidak ada plugin.toml, .claude-plugin/plugin.json, skills/, commands/, .mcp.json atau hooks/)", dir.display());
    }
    let name = json_file(&dir.join(".claude-plugin/plugin.json"))
        .and_then(|j| j["name"].as_str().map(str::to_string))
        .unwrap_or(fallback_name)
        .to_lowercase();
    if !valid_name(&name) {
        bail!("nama plugin '{name}' tidak valid");
    }
    let dest = home.join("plugins").join(&name);
    if dest.exists() {
        bail!("plugin '{name}' sudah ada; hapus dulu dengan /plugins remove {name}");
    }
    crate::custom::copy_dir(&dir, &dest)?;
    let code = code_of(&dest);
    if let Some(e) = &code.broken {
        let _ = fs::remove_dir_all(&dest);
        bail!("{e}");
    }
    let has_code = !code.hooks.is_empty() || !code.mcp.is_empty();
    let mut text = format!("plugin {name} terpasang dari {source}\nisi: {}", summary(&dest));
    if has_code {
        fs::write(dest.join(PENDING), "")?;
        for h in &code.hooks {
            text.push_str(&format!("\n  hook {} {}: {}", h.event, h.matcher.as_deref().unwrap_or("*"), h.command));
        }
        for (n, s) in &code.mcp {
            let how = s.url.clone().unwrap_or_else(|| s.command.join(" "));
            text.push_str(&format!("\n  mcp {n}: {how}"));
        }
        text.push_str(&format!(
            "\nHook dan MCP di atas adalah kode yang jalan di komputer lo, jadi belum aktif. Baca dulu di {}, lalu /plugins on {name}.",
            dest.display()
        ));
    } else {
        text.push_str("\nskill dan perintahnya aktif sekarang.");
    }
    Ok(text)
}

/// Perintah /plugins.
pub async fn command(home: &Path, rest: &str) -> String {
    let mut words = rest.split_whitespace();
    let sub = words.next().unwrap_or("");
    let (arg, extra) = (words.next().unwrap_or(""), words.next());
    let out = match sub {
        "" | "list" => {
            let l = list(home);
            Ok(if l.is_empty() { "belum ada plugin. Pasang: /plugins install <repo-git|owner/repo|folder> [nama]".into() } else { l.join("\n") })
        }
        "install" if !arg.is_empty() => install(home, arg, extra).await,
        "remove" if !arg.is_empty() => remove(home, arg),
        "on" if !arg.is_empty() => set_enabled(home, arg, true),
        "off" if !arg.is_empty() => set_enabled(home, arg, false),
        _ => Err(anyhow!("pakai: /plugins [list] | install <repo-git|owner/repo|folder> [nama] | remove <nama> | on <nama> | off <nama>")),
    };
    out.unwrap_or_else(|e| format!("gagal: {e:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zero-plug-{tag}-{}-{}", std::process::id(), crate::session::now_ms()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn converts_claude_mcp_and_hooks() {
        let mcp = claude_mcp(
            &json!({"mcpServers": {
                "db": {"command": "node", "args": ["${CLAUDE_PLUGIN_ROOT}/srv.js", "--x"], "env": {"K": "v"}},
                "web": {"url": "https://x.test/mcp", "headers": {"A": "b"}},
                "rusak": {"foo": 1}
            }}),
            "/p",
        );
        assert_eq!(mcp["db"].command, vec!["node", "/p/srv.js", "--x"]);
        assert_eq!(mcp["db"].env["K"], "v");
        assert_eq!(mcp["web"].url.as_deref(), Some("https://x.test/mcp"));
        assert!(!mcp.contains_key("rusak"));

        let (hooks, skipped) = claude_hooks(
            &json!({"hooks": {
                "PreToolUse": [{"matcher": "Bash|Edit", "hooks": [{"type": "command", "command": "${CLAUDE_PLUGIN_ROOT}/chk.sh"}]}],
                "PostToolUse": [{"matcher": "*", "hooks": [{"type": "command", "command": "fmt"}, {"type": "prompt", "prompt": "x"}]}],
                "SessionStart": [{"hooks": [{"type": "command", "command": "hi"}]}]
            }}),
            "/p",
        );
        assert_eq!(hooks.len(), 2);
        let pre = hooks.iter().find(|h| h.event == "pre_tool").unwrap();
        let post = hooks.iter().find(|h| h.event == "post_tool").unwrap();
        assert_eq!((pre.matcher.as_deref(), pre.command.as_str()), (Some("shell|edit_file"), "/p/chk.sh"));
        assert_eq!((post.matcher.as_deref(), post.command.as_str()), (None, "fmt"));
        assert!(hooks.iter().all(|h| h.claude_exit));
        assert_eq!(skipped, vec!["SessionStart"]);
    }

    fn claude_plugin(root: &Path, with_code: bool) {
        fs::create_dir_all(root.join(".claude-plugin")).unwrap();
        fs::write(root.join(".claude-plugin/plugin.json"), r#"{"name":"Rapi","description":"merapikan kode"}"#).unwrap();
        fs::create_dir_all(root.join("skills/format")).unwrap();
        fs::write(root.join("skills/format/SKILL.md"), "---\ndescription: format kode\n---\nisi").unwrap();
        fs::create_dir_all(root.join("commands")).unwrap();
        fs::write(root.join("commands/cek.md"), "cek $ARGUMENTS").unwrap();
        fs::create_dir_all(root.join("agents")).unwrap();
        fs::write(root.join("agents/a.md"), "agent").unwrap();
        if with_code {
            fs::create_dir_all(root.join("hooks")).unwrap();
            fs::write(
                root.join("hooks/hooks.json"),
                r#"{"hooks":{"PreToolUse":[{"matcher":"Write","hooks":[{"type":"command","command":"echo hi"}]}]}}"#,
            )
            .unwrap();
            fs::write(root.join(".mcp.json"), r#"{"mcpServers":{"s":{"command":"node","args":["x.js"]}}}"#).unwrap();
        }
    }

    #[tokio::test]
    async fn install_claude_plugin_with_code_waits_for_trust() {
        let home = tmp("h1");
        let src = tmp("s1").join("rapi-src");
        claude_plugin(&src, true);
        let msg = install(&home, src.to_str().unwrap(), None).await.unwrap();
        assert!(msg.contains("plugin rapi terpasang") && msg.contains("belum aktif") && msg.contains("1 agent dilewati"), "{msg}");

        // Skill dan perintah langsung aktif, hook dan MCP belum.
        assert_eq!(dirs(&home).len(), 1);
        let mut cfg = Config::default();
        apply(&mut cfg, &home);
        assert!(cfg.hooks.is_empty() && cfg.mcp.is_empty());
        assert!(list(&home)[0].contains("menunggu"), "{:?}", list(&home));

        let on = set_enabled(&home, "rapi", true).unwrap();
        assert!(on.contains("hook 1 dan MCP 1"), "{on}");
        apply(&mut cfg, &home);
        assert_eq!((cfg.hooks.len(), cfg.mcp.len()), (1, 1));
        assert_eq!(cfg.hooks[0].matcher.as_deref(), Some("write_file"));

        // Pasang dobel ditolak; nonaktif menyembunyikan skill.
        assert!(install(&home, src.to_str().unwrap(), None).await.is_err());
        set_enabled(&home, "rapi", false).unwrap();
        assert!(dirs(&home).is_empty());
        let mut cfg2 = Config::default();
        apply(&mut cfg2, &home);
        assert!(cfg2.hooks.is_empty());

        remove(&home, "rapi").unwrap();
        assert!(list(&home).is_empty());
        assert!(remove(&home, "../x").is_err());
    }

    #[tokio::test]
    async fn text_only_plugin_is_active_immediately() {
        let home = tmp("h2");
        let src = tmp("s2").join("teks");
        claude_plugin(&src, false);
        let msg = install(&home, src.to_str().unwrap(), None).await.unwrap();
        assert!(msg.contains("aktif sekarang"), "{msg}");
        assert!(!home.join("plugins/rapi").join(PENDING).exists());
        let found = crate::skills::discover(&home, &home);
        assert!(found.iter().any(|s| s.name == "format"), "skill plugin harus terbaca");
    }

    #[tokio::test]
    async fn marketplace_repo_needs_a_pick() {
        let home = tmp("h3");
        let repo = tmp("s3").join("market");
        fs::create_dir_all(repo.join(".claude-plugin")).unwrap();
        fs::write(
            repo.join(".claude-plugin/marketplace.json"),
            r#"{"name":"m","plugins":[{"name":"satu","source":"./plugins/satu","description":"pertama"},{"name":"dua","source":"./plugins/dua"},{"name":"jauh","source":{"source":"github","repo":"x/y"}}]}"#,
        )
        .unwrap();
        claude_plugin(&repo.join("plugins/satu"), false);
        claude_plugin(&repo.join("plugins/dua"), false);

        let list_msg = install(&home, repo.to_str().unwrap(), None).await.unwrap();
        assert!(list_msg.contains("marketplace berisi 3 plugin") && list_msg.contains("satu  pertama"), "{list_msg}");
        assert!(install(&home, repo.to_str().unwrap(), Some("jauh")).await.is_err());
        assert!(install(&home, repo.to_str().unwrap(), Some("tidak-ada")).await.is_err());
        install(&home, repo.to_str().unwrap(), Some("dua")).await.unwrap();
        assert_eq!(dirs(&home).len(), 1);
    }

    #[tokio::test]
    async fn rejects_non_plugins_and_bad_manifests() {
        let home = tmp("h4");
        let empty = tmp("s4").join("kosong");
        fs::create_dir_all(&empty).unwrap();
        assert!(install(&home, empty.to_str().unwrap(), None).await.unwrap_err().to_string().contains("bukan plugin"));

        let bad = tmp("s5").join("rusak");
        fs::create_dir_all(&bad).unwrap();
        fs::write(bad.join("plugin.toml"), "hooks = 5").unwrap();
        assert!(install(&home, bad.to_str().unwrap(), None).await.is_err());
        assert!(!home.join("plugins/rusak").exists(), "plugin rusak tidak boleh tertinggal");
        assert_eq!(command(&home, "bukan-perintah").await.starts_with("gagal: pakai:"), true);
    }

    #[tokio::test]
    async fn installs_from_a_git_repo() {
        let git = |dir: &Path, args: &[&str]| {
            std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
                .args(args)
                .current_dir(dir)
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        };
        let base = tmp("s6");
        let repo = base.join("rapi.git");
        claude_plugin(&repo, false);
        if !(git(&repo, &["init", "-q"]) && git(&repo, &["add", "-A"]) && git(&repo, &["commit", "-q", "-m", "x"])) {
            return; // git tidak tersedia
        }
        let home = tmp("h6");
        let msg = install(&home, repo.to_str().unwrap(), None).await.unwrap();
        assert!(msg.contains("plugin rapi terpasang"), "{msg}");
        assert!(!home.join("plugins/rapi/.git").exists(), ".git tidak ikut tersalin");
    }

    #[test]
    fn expands_github_shorthand_only_for_non_paths() {
        assert_eq!(expand("anthropics/claude-code"), "https://github.com/anthropics/claude-code");
        assert_eq!(expand("./lokal/folder"), "./lokal/folder");
        assert_eq!(expand("https://x.test/a.git"), "https://x.test/a.git");
        assert_eq!(expand("satu"), "satu");
    }
}
