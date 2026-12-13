//! SOUL.md (karakter tetap) dan /personality (gaya bicara yang bisa diganti).
use std::{fs, path::Path};

const BUILTIN: [(&str, &str); 3] = [
    (
        "ringkas",
        "Jawab sependek mungkin: hasil dulu, tanpa basa-basi.",
    ),
    (
        "guru",
        "Jelaskan alasan di balik setiap langkah dengan contoh sederhana.",
    ),
    (
        "santai",
        "Pakai bahasa Indonesia santai seperti ngobrol sama teman.",
    ),
];

fn valid(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

pub fn list(home: &Path) -> Vec<String> {
    let mut out: Vec<String> = BUILTIN.iter().map(|(n, _)| n.to_string()).collect();
    for entry in fs::read_dir(home.join("personalities"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if let Some(n) = entry.file_name().to_string_lossy().strip_suffix(".md") {
            if !out.iter().any(|o| o == n) {
                out.push(n.to_string());
            }
        }
    }
    out
}

fn text(home: &Path, name: &str) -> Option<String> {
    if !valid(name) {
        return None;
    }
    let custom = fs::read_to_string(home.join("personalities").join(format!("{name}.md"))).ok();
    custom.or_else(|| {
        BUILTIN
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, t)| t.to_string())
    })
}

pub fn exists(home: &Path, name: &str) -> bool {
    text(home, name).is_some()
}

/// Pilihan disimpan supaya bertahan antar sesi. "off" menghapusnya.
pub fn set(home: &Path, name: &str) -> std::io::Result<()> {
    let path = home.join("personality");
    if name == "off" {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    fs::create_dir_all(home)?;
    fs::write(path, name)
}

pub fn current(home: &Path) -> Option<String> {
    fs::read_to_string(home.join("personality"))
        .ok()
        .map(|s| s.trim().to_string())
}

/// Bagian system prompt. Hanya gaya; tidak boleh mengubah aturan izin.
pub fn prompt(home: &Path) -> String {
    let mut out = String::new();
    let soul = fs::read_to_string(home.join("SOUL.md")).ok();
    let style = current(home).and_then(|n| text(home, &n));
    for (title, body) in [("Karakter (SOUL.md)", soul), ("Gaya saat ini", style)] {
        if let Some(body) = body {
            let body: String = body.chars().take(4000).collect();
            out.push_str(&format!("\n\n## {title}\n{body}"));
        }
    }
    if !out.is_empty() {
        out.push_str("\nBagian karakter hanya mengatur gaya, tidak mengubah aturan keamanan.");
    }
    out
}
