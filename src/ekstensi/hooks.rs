//! Hook sebelum/sesudah tool. Hanya dari config global dan plugin, tidak pernah dari project.
use crate::config::Hook;
use crate::perkakas::tools::{build_shell, scrub_env};
use anyhow::Result;
use regex::Regex;
use serde_json::json;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::io::AsyncWriteExt;

async fn run(hook: &Hook, root: &Path, payload: &str) -> (Option<i32>, String) {
    let mut cmd = build_shell(&hook.command, Some("cmd"));
    cmd.current_dir(root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    scrub_env(&mut cmd);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return (Some(1), e.to_string()),
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.as_bytes()).await;
    }
    let work = async { child.wait_with_output().await };
    match tokio::time::timeout(Duration::from_secs(60), work).await {
        Ok(Ok(o)) => {
            let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            (Some(o.status.code().unwrap_or(1)), text.chars().take(2000).collect())
        }
        Ok(Err(e)) => (Some(1), e.to_string()),
        Err(_) => (Some(1), "hook timeout".into()),
    }
}

/// `pre_tool` yang gagal (exit bukan 0) membatalkan tool. Hook plugin Claude Code hanya dibatalkan oleh exit 2.
pub async fn fire(hooks: &[Hook], event: &str, tool: &str, args: &str, result: &str, root: &Path) -> Result<(), String> {
    for hook in hooks.iter().filter(|h| h.event == event) {
        let matches = match Regex::new(&format!("^(?:{})$", hook.matcher.as_deref().unwrap_or(".*"))) {
            Ok(re) => re.is_match(tool),
            Err(_) => true,
        };
        if !matches {
            continue;
        }
        let short: String = result.chars().take(4000).collect();
        // Kunci zero (event, tool, args, result) ditambah kunci gaya Claude Code supaya hook plugin bisa membacanya.
        let input: serde_json::Value = serde_json::from_str(args).unwrap_or_else(|_| json!(args));
        let payload = json!({
            "event": event, "tool": tool, "args": args, "result": short,
            "hook_event_name": if event == "pre_tool" { "PreToolUse" } else { "PostToolUse" },
            "tool_name": tool, "tool_input": input, "tool_response": short,
            "cwd": root.display().to_string(),
        })
        .to_string();
        let (code, out) = run(hook, root, &payload).await;
        let blocks = match code {
            Some(0) | None => false,
            Some(c) => !hook.claude_exit || c == 2,
        };
        if blocks {
            return Err(format!("hook '{}' menolak: {out}", hook.command));
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn hook(command: &str, claude_exit: bool) -> Hook {
        Hook { event: "pre_tool".into(), matcher: Some("shell".into()), command: command.into(), claude_exit }
    }

    #[tokio::test]
    async fn exit_codes_follow_the_hook_origin() {
        let fire = |h: Hook| async move { fire(&[h], "pre_tool", "shell", "{\"command\":\"ls\"}", "", &std::env::temp_dir()).await };
        // Hook zero: exit bukan 0 membatalkan.
        assert!(fire(hook("exit 1", false)).await.is_err());
        assert!(fire(hook("exit 0", false)).await.is_ok());
        // Hook plugin Claude Code: hanya exit 2 yang membatalkan.
        assert!(fire(hook("exit 1", true)).await.is_ok());
        let blocked = fire(hook("echo dilarang >&2; exit 2", true)).await.unwrap_err();
        assert!(blocked.contains("dilarang"), "{blocked}");
    }

    #[tokio::test]
    async fn payload_has_claude_style_keys() {
        let script = r#"p=$(cat); echo "$p" | grep -q '"tool_name":"shell"' && echo "$p" | grep -q '"hook_event_name":"PreToolUse"' && echo "$p" | grep -q '"tool_input":{"command":"ls"}'"#;
        let r = fire(&[hook(script, false)], "pre_tool", "shell", "{\"command\":\"ls\"}", "", &std::env::temp_dir()).await;
        assert!(r.is_ok(), "{r:?}");
    }
}
