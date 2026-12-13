//! Hook sebelum/sesudah tool. Hanya dari config global dan plugin, tidak pernah dari project.
use crate::{
    config::Hook,
    tools::{build_shell, scrub_env},
};
use regex::Regex;
use serde_json::json;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::io::AsyncWriteExt;

async fn run(hook: &Hook, root: &Path, payload: &str) -> (bool, String) {
    let mut cmd = build_shell(&hook.command, Some("cmd"));
    cmd.current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    scrub_env(&mut cmd);
    let work = async {
        let mut child = cmd.spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(payload.as_bytes()).await;
        }
        child.wait_with_output().await
    };
    match tokio::time::timeout(Duration::from_secs(60), work).await {
        Ok(Ok(o)) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            (o.status.success(), text.chars().take(2000).collect())
        }
        Ok(Err(e)) => (false, e.to_string()),
        Err(_) => (false, "hook timeout".into()),
    }
}

/// `pre_tool` yang gagal (exit bukan 0) membatalkan tool.
pub async fn fire(
    hooks: &[Hook],
    event: &str,
    tool: &str,
    args: &str,
    result: &str,
    root: &Path,
) -> Result<(), String> {
    for hook in hooks.iter().filter(|h| h.event == event) {
        let matches = match Regex::new(&format!(
            "^(?:{})$",
            hook.matcher.as_deref().unwrap_or(".*")
        )) {
            Ok(re) => re.is_match(tool),
            Err(e) => return Err(format!("matcher hook salah: {e}")),
        };
        if !matches {
            continue;
        }
        let short: String = result.chars().take(4000).collect();
        let payload =
            json!({"event": event, "tool": tool, "args": args, "result": short}).to_string();
        let (ok, out) = run(hook, root, &payload).await;
        if !ok {
            return Err(format!("hook '{}' menolak: {out}", hook.command));
        }
    }
    Ok(())
}
