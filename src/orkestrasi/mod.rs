//! Multi-agent: papan tugas, orchestrator, bot grup, batch, project, dan stop darurat.
pub mod batch;
pub mod board;
pub mod bots;
pub mod cli;
pub mod orchestrator;
pub mod projects;

use std::{fs, io, path::Path};

/// Stop darurat: selama file ini ada, tidak ada tool, job, atau worker yang jalan.
pub fn paused(home: &Path) -> bool {
    home.join("STOP").exists()
}

pub fn set_paused(home: &Path, on: bool) -> io::Result<()> {
    if on {
        fs::create_dir_all(home)?;
        fs::write(home.join("STOP"), "")
    } else {
        match fs::remove_file(home.join("STOP")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Tulis lewat file sementara supaya pembaca lain tidak melihat isi setengah jadi.
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension(format!("tmp{}", std::process::id()));
    fs::write(&temp, data)?;
    fs::rename(temp, path)
}
