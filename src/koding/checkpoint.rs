//! Cadangan isi file sebelum diubah, supaya bisa /undo per giliran.
//! Hanya mencakup write_file dan edit_file. Cadangan sementara kalau checkpoint penuh (snapshot.rs) tidak tersedia.
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{fs, path::{Path, PathBuf}};

#[derive(Debug, Serialize, Deserialize)]
struct Entry {
    turn: u64,
    path: PathBuf,
    existed: bool,
}

fn seqs(dir: &Path) -> Vec<u64> {
    let mut v: Vec<u64> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json")?.parse().ok())
        .collect();
    v.sort_unstable();
    v
}

pub fn record(dir: &Path, turn: u64, path: &Path, before: Option<&[u8]>, after: &[u8]) -> Result<()> {
    fs::create_dir_all(dir)?;
    let seq = seqs(dir).last().map_or(1, |n| n + 1);
    fs::write(dir.join(format!("{seq}.before")), before.unwrap_or_default())?;
    fs::write(dir.join(format!("{seq}.after")), after)?;
    let entry = Entry { turn, path: path.to_path_buf(), existed: before.is_some() };
    fs::write(dir.join(format!("{seq}.json")), serde_json::to_vec(&entry)?)?;
    Ok(())
}

fn forget(dir: &Path, seq: u64) {
    for ext in ["json", "before", "after"] {
        let _ = fs::remove_file(dir.join(format!("{seq}.{ext}")));
    }
}

/// Nomor giliran terakhir yang punya cadangan per-file.
pub fn last_turn(dir: &Path) -> Option<u64> {
    let seq = seqs(dir).into_iter().next_back()?;
    let entry: Entry = serde_json::from_slice(&fs::read(dir.join(format!("{seq}.json"))).ok()?).ok()?;
    Some(entry.turn)
}

/// Kembalikan semua perubahan dari giliran terakhir yang mengubah file.
/// File yang sudah diubah lagi di luar zero tidak disentuh.
pub fn undo(dir: &Path) -> Result<Vec<String>> {
    let mut report = Vec::new();
    let mut turn = None;
    for seq in seqs(dir).into_iter().rev() {
        let entry: Entry = serde_json::from_slice(&fs::read(dir.join(format!("{seq}.json")))?)?;
        if *turn.get_or_insert(entry.turn) != entry.turn {
            break;
        }
        let after = fs::read(dir.join(format!("{seq}.after")))?;
        let current = fs::read(&entry.path).ok();
        if current.as_deref() != Some(after.as_slice()) {
            report.push(format!("DILEWATI (sudah berubah lagi): {}", entry.path.display()));
        } else if entry.existed {
            fs::write(&entry.path, fs::read(dir.join(format!("{seq}.before")))?)?;
            report.push(format!("dikembalikan: {}", entry.path.display()));
        } else {
            fs::remove_file(&entry.path)?;
            report.push(format!("dihapus (file baru): {}", entry.path.display()));
        }
        forget(dir, seq);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::now_ms;

    #[test]
    fn undoes_last_turn_only() {
        let root = std::env::temp_dir().join(format!("zero-ckpt-{}", now_ms()));
        fs::create_dir_all(&root).unwrap();
        let (dir, file) = (root.join("ck"), root.join("f"));
        record(&dir, 1, &file, None, b"satu").unwrap();
        record(&dir, 2, &file, Some(b"satu"), b"dua").unwrap();
        fs::write(&file, "dua").unwrap();
        undo(&dir).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "satu");
        undo(&dir).unwrap();
        assert!(!file.exists());
    }
}
