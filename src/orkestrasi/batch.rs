//! Batch: jalankan banyak prompt, simpan trajectory JSONL, dan kompres trajectory.
use super::paused;
use crate::{config, redact::redact, runner, session::Session};
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::{fs, io::Write, path::Path};
use tokio_util::sync::CancellationToken;

/// Input: satu {"id": "...", "prompt": "..."} per baris. Output: trajectory per baris.
pub async fn run(
    root: &Path,
    profile: Option<String>,
    input: &Path,
    output: &Path,
    edit: bool,
) -> Result<()> {
    let text = fs::read_to_string(input)
        .with_context(|| format!("tidak bisa membaca {}", input.display()))?;
    let home = config::home()?;
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .context("file output sudah ada atau tidak bisa dibuat")?;
    let allow: Vec<String> = if edit {
        vec!["write_file".into(), "edit_file".into()]
    } else {
        vec![]
    };
    for (n, line) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        if paused(&home) {
            bail!("stop darurat aktif");
        }
        let item: Value =
            serde_json::from_str(line).with_context(|| format!("baris {} rusak", n + 1))?;
        let prompt = item["prompt"]
            .as_str()
            .ok_or_else(|| anyhow!("baris {}: 'prompt' wajib", n + 1))?;
        let id = item["id"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| (n + 1).to_string());
        println!("{id}…");
        let done = runner::run_with(
            root.to_path_buf(),
            profile.clone(),
            Session::default(),
            prompt.to_string(),
            allow.clone(),
            CancellationToken::new(),
        )
        .await;
        let row = match done {
            Ok(d) => {
                json!({"id": id, "ok": d.ok, "cost_usd": d.session.cost_usd, "messages": d.session.messages})
            }
            Err(e) => json!({"id": id, "ok": false, "error": format!("{e:#}"), "messages": []}),
        };
        writeln!(out, "{}", redact(&row.to_string(), &[]))?;
    }
    println!("selesai: {}", output.display());
    Ok(())
}

/// Potong output tool yang panjang dan buang gambar.
fn shrink(row: &mut Value) {
    for m in row["messages"].as_array_mut().into_iter().flatten() {
        if let Some(map) = m.as_object_mut() {
            map.remove("images");
        }
        if m["role"] != "tool" {
            continue;
        }
        let Some(content) = m["content"].as_str() else {
            continue;
        };
        let count = content.chars().count();
        if count > 600 {
            let head: String = content.chars().take(300).collect();
            let tail: String = content.chars().skip(count - 200).collect();
            m["content"] = json!(format!(
                "{head}\n…[{} karakter dipotong]…\n{tail}",
                count - 500
            ));
        }
    }
}

pub fn compress(input: &Path, output: &Path) -> Result<()> {
    let text = fs::read_to_string(input)?;
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let mut row: Value = serde_json::from_str(line)?;
        shrink(&mut row);
        writeln!(out, "{row}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinks_tool_output_only() {
        let long = "é".repeat(1000);
        let mut row = json!({"messages": [{"role": "tool", "content": long}, {"role": "user", "content": long}]});
        shrink(&mut row);
        assert!(row["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("dipotong"));
        assert_eq!(
            row["messages"][1]["content"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            1000
        );
    }
}
