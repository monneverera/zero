//! Deteksi perintah berisiko. Ini jaring pengaman tambahan, BUKAN sandbox.
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Mode persetujuan. Urutan varian = dari paling ketat ke paling longgar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Semua aksi yang mengubah sesuatu ditanya; "selalu" tidak berlaku.
    Manual,
    /// Edit file di folder kerja dan perintah yang dinilai aman jalan sendiri.
    #[default]
    Smart,
    /// Semua jalan sendiri kecuali aksi berisiko.
    Yolo,
    /// Tidak pernah bertanya, termasuk aksi berisiko.
    Off,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "manual" => Some(Self::Manual),
            "smart" => Some(Self::Smart),
            "yolo" => Some(Self::Yolo),
            "off" => Some(Self::Off),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Smart => "smart",
            Self::Yolo => "yolo",
            Self::Off => "off",
        }
    }
}

/// Edit file yang boleh otomatis di mode smart: bukan isi .git atau .zero.
pub fn safe_edit(tool: &str, path: &str) -> bool {
    matches!(tool, "write_file" | "edit_file")
        && !path.split(['/', '\\']).any(|part| {
            let part = part.trim_end_matches(['.', ' ']).to_lowercase();
            part == ".git"
                || part == ".zero"
                || part.starts_with("git~")
                || part.starts_with("zero~")
        })
}

pub fn is_risky(command: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)(\b(remove-item|rm|rmdir|rd|del|erase|ri|clear-content)\b",
            r"|format-volume|(^|[;&|]\s*)format\s",
            r"|\b(shutdown|restart-computer|stop-computer|diskpart|bcdedit|vssadmin|takeown|icacls|cipher)\b",
            r"|\breg(\.exe)?\s+delete\b|set-executionpolicy",
            r"|\bgit\b.*\b(push|clean|reset\s+--hard)\b",
            r"|\b(send-mailmessage|invoke-webrequest|invoke-restmethod|iwr|irm|curl|wget|scp|ssh)\b",
            r"|\b(invoke-expression|iex|stop-process|taskkill)\b|\s-enc(odedcommand)?\s)",
        ))
        .expect("regex valid")
    })
    .is_match(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_and_safe_edits() {
        assert!(Mode::Manual < Mode::Smart && Mode::Yolo < Mode::Off);
        assert_eq!(Mode::parse("yolo"), Some(Mode::Yolo));
        assert!(safe_edit("edit_file", "src/main.rs"));
        assert!(!safe_edit("write_file", ".zero/config.toml"));
        assert!(!safe_edit("write_file", "a\\.GIT\\hooks\\pre-commit"));
        assert!(!safe_edit("shell", "src/main.rs"));
    }

    #[test]
    fn detects_risky() {
        assert!(is_risky("Remove-Item -Recurse -Force ."));
        assert!(is_risky("git push origin main"));
        assert!(is_risky("curl https://x.y"));
        assert!(!is_risky("cargo build --release"));
        assert!(!is_risky("git log --format=%s"));
    }
}
