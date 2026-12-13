//! Tool git. Baca (git_read) terpisah dari tulis (git_write) supaya izinnya beda.
use anyhow::{anyhow, bail, Result};
use serde_json::Value;
use std::{
    path::Path,
    process::{Command, Stdio},
};

fn run(root: &Path, args: &[&str]) -> Result<String> {
    // fsmonitor dan diff eksternal dari config repo bisa menjalankan program, jadi dimatikan.
    let out = Command::new("git")
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.pager=cat",
            "-c",
            "core.quotepath=false",
        ])
        .args(args)
        .current_dir(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| anyhow!("git tidak bisa dijalankan: {e}"))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if !out.status.success() {
        bail!("git {}: {}", args.first().unwrap_or(&""), text.trim());
    }
    Ok(text)
}

fn safe_name(s: &str) -> Result<&str> {
    let ok = !s.is_empty()
        && !s.starts_with('-')
        && !s.contains("..")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./~^".contains(c));
    if !ok {
        bail!("nama tidak valid: {s}");
    }
    Ok(s)
}

fn paths(args: &Value) -> Vec<&str> {
    args["paths"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn with_paths<'a>(mut base: Vec<&'a str>, paths: &[&'a str]) -> Vec<&'a str> {
    base.push("--");
    base.extend_from_slice(paths);
    base
}

const DIFF: [&str; 3] = ["diff", "--no-ext-diff", "--no-textconv"];

pub fn read(root: &Path, args: &Value) -> Result<String> {
    let p = paths(args);
    let out = match args["action"].as_str().unwrap_or("status") {
        "status" => run(root, &["status", "--short", "--branch"])?,
        "diff" => {
            let mut base = DIFF.to_vec();
            if args["staged"].as_bool().unwrap_or(false) {
                base.push("--cached");
            }
            if let Some(rev) = args["rev"].as_str() {
                base.push(safe_name(rev)?);
            }
            run(root, &with_paths(base, &p))?
        }
        "log" => run(
            root,
            &with_paths(vec!["log", "--oneline", "--decorate", "-n", "30"], &p),
        )?,
        "show" => {
            let rev = safe_name(args["rev"].as_str().unwrap_or("HEAD"))?;
            run(root, &["show", "--no-ext-diff", "--no-textconv", rev, "--"])?
        }
        "branches" => run(root, &["branch", "--all", "--verbose"])?,
        "worktrees" => run(root, &["worktree", "list"])?,
        other => bail!("action tidak dikenal: {other}"),
    };
    Ok(if out.trim().is_empty() {
        "(kosong)".into()
    } else {
        out
    })
}

pub fn preview(root: &Path, args: &Value) -> Result<String> {
    let action = args["action"].as_str().unwrap_or("");
    let mut text = format!("git {action}\n{}\n", serde_json::to_string_pretty(args)?);
    if action == "commit" {
        let p = paths(args);
        let mut base = DIFF.to_vec();
        if p.is_empty() {
            base.push("--cached");
        } else {
            text.push_str(&run(root, &with_paths(vec!["status", "--short"], &p))?);
            base.push("HEAD");
        }
        text.push_str(&run(root, &with_paths(base, &p)).unwrap_or_else(|e| e.to_string()));
    }
    Ok(text)
}

pub fn write(root: &Path, args: &Value) -> Result<String> {
    let name = || {
        args["name"]
            .as_str()
            .ok_or_else(|| anyhow!("'name' wajib"))
            .and_then(safe_name)
    };
    match args["action"].as_str().unwrap_or("") {
        "commit" => {
            let message = args["message"].as_str().filter(|m| !m.trim().is_empty());
            let message = message.ok_or_else(|| anyhow!("'message' wajib"))?;
            let p = paths(args);
            if p.is_empty() {
                run(root, &["commit", "-m", message])
            } else {
                run(root, &with_paths(vec!["add"], &p))?;
                run(root, &with_paths(vec!["commit", "-m", message], &p))
            }
        }
        "branch_create" => run(root, &["switch", "-c", name()?]),
        "switch" => run(root, &["switch", name()?]),
        "worktree_add" => {
            let n = name()?;
            let dir = format!(".zero/worktrees/{}", n.replace('/', "-"));
            run(root, &["worktree", "add", &dir, "-b", n])?;
            Ok(format!("worktree di {dir}"))
        }
        other => bail!("action tidak dikenal: {other}"),
    }
}
