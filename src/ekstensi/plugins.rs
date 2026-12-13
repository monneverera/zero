//! Plugin: ~/.zero/plugins/<nama>/ berisi plugin.toml (hooks, mcp), skills/, commands/.
use crate::config::{Config, Hook, McpServer};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Default, Deserialize)]
#[serde(default)]
struct Manifest {
    description: String,
    hooks: Vec<Hook>,
    mcp: BTreeMap<String, McpServer>,
}

pub fn dirs(home: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(home.join("plugins"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    v.sort();
    v
}

fn manifest(dir: &Path) -> Option<Result<Manifest, toml::de::Error>> {
    fs::read_to_string(dir.join("plugin.toml"))
        .ok()
        .map(|t| toml::from_str(&t))
}

/// `{dir}` di perintah diganti folder plugin.
pub fn apply(config: &mut Config, home: &Path) {
    for dir in dirs(home) {
        let Some(Ok(m)) = manifest(&dir) else {
            continue;
        };
        let here = dir.display().to_string();
        for mut hook in m.hooks {
            hook.command = hook.command.replace("{dir}", &here);
            config.hooks.push(hook);
        }
        for (name, mut server) in m.mcp {
            for part in &mut server.command {
                *part = part.replace("{dir}", &here);
            }
            config.mcp.entry(name).or_insert(server);
        }
    }
}

pub fn list(home: &Path) -> Vec<String> {
    dirs(home)
        .iter()
        .map(|d| {
            let name = d
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            match manifest(d) {
                Some(Ok(m)) => format!(
                    "{name}  {} (hook {}, mcp {})",
                    m.description,
                    m.hooks.len(),
                    m.mcp.len()
                ),
                Some(Err(e)) => format!("{name}  plugin.toml rusak: {e}"),
                None => format!("{name}  (skill/perintah saja)"),
            }
        })
        .collect()
}
