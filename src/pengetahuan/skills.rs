//! Skill (folder berisi SKILL.md) dan perintah slash kustom (file .md).
use std::{
    fs,
    path::{Path, PathBuf},
};

pub struct Skill {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
}

/// Folder .zero project hanya dipakai kalau benar-benar berada di dalam project.
fn dirs(home: &Path, root: &Path, sub: &str) -> Vec<PathBuf> {
    let mut out = vec![home.join(sub)];
    out.extend(crate::plugins::dirs(home).into_iter().map(|p| p.join(sub)));
    let project = root.join(".zero").join(sub);
    if let (Ok(real), Ok(base)) = (fs::canonicalize(&project), fs::canonicalize(root)) {
        if real.starts_with(base) && project != out[0] {
            out.push(project);
        }
    }
    out
}

fn description(text: &str) -> String {
    let front = text
        .strip_prefix("---")
        .and_then(|t| t.split("\n---").next())
        .unwrap_or("");
    let found = front.lines().find_map(|l| l.strip_prefix("description:"));
    let fallback = || {
        text.lines()
            .find(|l| !l.trim().is_empty() && !l.starts_with('-') && !l.starts_with('#'))
    };
    found
        .or_else(fallback)
        .unwrap_or("")
        .trim()
        .chars()
        .take(200)
        .collect()
}

/// Skill global menang kalau namanya sama dengan skill project.
pub fn discover(home: &Path, root: &Path) -> Vec<Skill> {
    let mut out: Vec<Skill> = Vec::new();
    for dir in dirs(home, root, "skills") {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path().join("SKILL.md");
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if !out.iter().any(|s| s.name == name) {
                out.push(Skill {
                    description: description(&text),
                    name,
                    path,
                });
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Perintah kustom dan skill untuk popup menu: (/nama, keterangan).
pub fn menu(home: &Path, root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for dir in dirs(home, root, "commands") {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            let Some(name) = file.strip_suffix(".md") else {
                continue;
            };
            let text = fs::read_to_string(entry.path()).unwrap_or_default();
            out.push((format!("/{name}"), description(&text)));
        }
    }
    out.extend(
        discover(home, root)
            .into_iter()
            .map(|s| (format!("/{}", s.name), s.description)),
    );
    out
}

/// `/nama argumen` menjadi prompt. Perintah kustom dulu, lalu skill.
pub fn expand(home: &Path, root: &Path, line: &str) -> Option<String> {
    let body = line.strip_prefix('/')?;
    let (name, args) = body.split_once(' ').unwrap_or((body, ""));
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    for dir in dirs(home, root, "commands") {
        if let Ok(text) = fs::read_to_string(dir.join(format!("{name}.md"))) {
            return Some(if text.contains("$ARGUMENTS") {
                text.replace("$ARGUMENTS", args.trim())
            } else {
                format!("{text}\n{}", args.trim())
            });
        }
    }
    if let Some(names) = crate::hub::bundle(home, name) {
        let found = discover(home, root);
        let texts: Vec<String> = names
            .iter()
            .filter_map(|n| found.iter().find(|s| &s.name == n))
            .filter_map(|s| fs::read_to_string(&s.path).ok())
            .collect();
        return Some(format!(
            "Pakai bundel skill '{name}' berikut.\n\n{}\n\nTugas: {}",
            texts.join("\n\n"),
            args.trim()
        ));
    }
    let skill = discover(home, root).into_iter().find(|s| s.name == name)?;
    crate::hub::touch(home, name);
    let text = fs::read_to_string(skill.path).ok()?;
    Some(format!(
        "Pakai skill '{name}' berikut.\n\n{text}\n\nTugas: {}",
        args.trim()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::now_ms;

    #[test]
    fn finds_skill_and_expands_command() {
        let home = std::env::temp_dir().join(format!("zero-skill-{}", now_ms()));
        fs::create_dir_all(home.join("skills/rapi")).unwrap();
        fs::create_dir_all(home.join("commands")).unwrap();
        fs::write(
            home.join("skills/rapi/SKILL.md"),
            "---\ndescription: rapikan kode\n---\nisi",
        )
        .unwrap();
        fs::write(home.join("commands/halo.md"), "sapa $ARGUMENTS").unwrap();
        let root = home.join("p");
        assert_eq!(discover(&home, &root)[0].description, "rapikan kode");
        assert_eq!(
            expand(&home, &root, "/halo Remon").as_deref(),
            Some("sapa Remon")
        );
        assert!(expand(&home, &root, "/tidakada").is_none());
        let names: Vec<String> = menu(&home, &root).into_iter().map(|m| m.0).collect();
        assert!(names.contains(&"/halo".to_string()) && names.contains(&"/rapi".to_string()));
    }
}
