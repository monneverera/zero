//! Memori jangka panjang sebagai file markdown, bisa dibaca dan diedit sendiri.
use crate::redact::redact;
use anyhow::{bail, Result};
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_FILE: usize = 8_000;
pub const SCOPES: [&str; 3] = ["profile", "preferences", "project"];

pub fn path(home: &Path, root: &Path, scope: &str) -> Result<PathBuf> {
    let dir = home.join("memory");
    Ok(match scope {
        "profile" => dir.join("profile.md"),
        "preferences" => dir.join("preferences.md"),
        "project" => {
            let full: Vec<char> = root
                .to_string_lossy()
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect();
            let tail: String = full[full.len().saturating_sub(100)..].iter().collect();
            dir.join("projects").join(format!("{tail}.md"))
        }
        _ => bail!("scope harus profile, preferences, atau project"),
    })
}

pub fn save(home: &Path, root: &Path, scope: &str, fact: &str) -> Result<String> {
    let fact = fact.split_whitespace().collect::<Vec<_>>().join(" ");
    if fact.is_empty() || fact.chars().count() > 500 {
        bail!("fakta harus 1-500 karakter");
    }
    if redact(&fact, &[]) != fact {
        bail!("terlihat seperti rahasia, tidak disimpan");
    }
    let p = path(home, root, scope)?;
    let mut text = fs::read_to_string(&p).unwrap_or_default();
    let line = format!("- {fact}");
    if text.lines().any(|l| l == line) {
        return Ok("sudah ada".into());
    }
    if text.len() + line.len() > MAX_FILE {
        bail!("memori {scope} penuh, hapus yang lama dulu");
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&line);
    text.push('\n');
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(p, text)?;
    Ok(format!("disimpan di {scope}: {fact}"))
}

/// Hapus baris yang mengandung `needle`.
pub fn forget(home: &Path, root: &Path, needle: &str) -> Result<String> {
    let needle = needle.trim().to_lowercase();
    if needle.chars().count() < 3 {
        bail!("kata kunci minimal 3 karakter");
    }
    let mut removed = Vec::new();
    for scope in SCOPES {
        let p = path(home, root, scope)?;
        let Ok(text) = fs::read_to_string(&p) else {
            continue;
        };
        let (gone, kept): (Vec<&str>, Vec<&str>) = text
            .lines()
            .partition(|l| l.to_lowercase().contains(&needle));
        if !gone.is_empty() {
            fs::write(
                &p,
                kept.iter().map(|l| format!("{l}\n")).collect::<String>(),
            )?;
            removed.extend(gone.iter().map(|l| format!("[{scope}] {l}")));
        }
    }
    Ok(if removed.is_empty() {
        "tidak ada yang cocok".into()
    } else {
        format!("dihapus:\n{}", removed.join("\n"))
    })
}

pub fn render(home: &Path, root: &Path) -> String {
    SCOPES
        .iter()
        .filter_map(|scope| {
            let text = fs::read_to_string(path(home, root, scope).ok()?).ok()?;
            let text: String = text.chars().take(MAX_FILE).collect();
            (!text.trim().is_empty()).then(|| format!("### {scope}\n{}", text.trim_end()))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Cari di semua sesi tersimpan.
pub fn search_history(home: &Path, query: &str) -> String {
    crate::insights::search(home, query)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::now_ms;

    #[test]
    fn saves_and_forgets() {
        let home = std::env::temp_dir().join(format!("zero-mem-{}", now_ms()));
        let root = Path::new("/x/proj");
        save(&home, root, "profile", "suka kopi hitam").unwrap();
        assert!(render(&home, root).contains("kopi"));
        assert!(save(&home, root, "profile", "API_KEY=abcdefgh12345").is_err());
        forget(&home, root, "kopi").unwrap();
        assert!(!render(&home, root).contains("kopi"));
    }
}
