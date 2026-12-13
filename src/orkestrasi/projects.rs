//! Project dengan banyak folder, dan profil instance terpisah.
use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Deserialize)]
struct Project {
    folders: Vec<PathBuf>,
}

fn load(home: &Path) -> Result<BTreeMap<String, Project>> {
    match fs::read_to_string(home.join("projects.toml")) {
        Ok(text) => toml::from_str(&text).context("projects.toml rusak"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(e.into()),
    }
}

pub fn list(home: &Path) -> Result<String> {
    let all = load(home)?;
    if all.is_empty() {
        return Ok(format!(
            "belum ada. Isi {}:\n[web]\nfolders = ['C:\\app', 'C:\\api']",
            home.join("projects.toml").display()
        ));
    }
    Ok(all
        .iter()
        .map(|(n, p)| format!("{n}: {:?}", p.folders))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// Folder pertama jadi folder kerja, sisanya ikut bisa diakses tool file.
pub fn folders(home: &Path, name: &str) -> Result<(PathBuf, Vec<PathBuf>)> {
    let mut all = load(home)?;
    let project = all
        .remove(name)
        .ok_or_else(|| anyhow!("project '{name}' tidak ada"))?;
    let mut list = project.folders.into_iter();
    let first = list.next().ok_or_else(|| anyhow!("project tanpa folder"))?;
    let rest: Vec<PathBuf> = list.collect();
    if let Some(bad) = std::iter::once(&first)
        .chain(&rest)
        .find(|p| !p.is_absolute() || !p.is_dir())
    {
        bail!("folder harus path lengkap yang ada: {}", bad.display());
    }
    Ok((first, rest))
}

/// Folder data instance terpisah: config, memori, sesi, papan sendiri.
pub fn instance_home(base: &Path, name: &str) -> Result<PathBuf> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("nama instance hanya huruf, angka, - dan _");
    }
    Ok(base.join("instances").join(name))
}

pub fn instances(base: &Path) -> Vec<String> {
    fs::read_dir(base.join("instances"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}
