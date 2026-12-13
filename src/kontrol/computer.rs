//! Kontrol komputer dipegang cua-driver (server MCP). Di sini hanya pengaman, notifikasi, dan hotkey.
use crate::{config::McpServer, lsp::find_program, permission::is_risky, tools::scrub_env};
use serde_json::Value;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

pub const PREFIX: &str = "mcp__cua__";

/// Nama sesi cua-driver. Teks ini yang tampil sebagai label di kursor agent.
pub const SESSION: &str = "0";

/// Tempelkan nama sesi ke semua tool cua yang menerimanya, supaya kursornya selalu berlabel.
pub fn with_session(server: &str, parameters: &Value, args: &Value) -> Value {
    let mut args = args.clone();
    if server == "cua" && parameters["properties"].get("session").is_some() {
        if let Some(map) = args.as_object_mut() {
            map.insert("session".into(), SESSION.into());
        }
    }
    args
}

/// Konfigurasi bawaan kalau cua-driver terpasang. Telemetrinya dimatikan.
pub fn default_server() -> Option<McpServer> {
    find_program("cua-driver")?;
    let mut server = McpServer { command: vec!["cua-driver".into(), "mcp".into()], ..McpServer::default() };
    server.env.insert("CUA_DRIVER_RS_TELEMETRY_ENABLED".into(), "0".into());
    Some(server)
}

/// Aksi cua-driver yang selalu minta konfirmasi, walaupun sudah "selalu".
pub fn risky(name: &str, args: &Value) -> bool {
    let Some(action) = name.strip_prefix(PREFIX) else { return false };
    if action.contains("kill") || action.contains("close") {
        return true;
    }
    if !["type", "key", "value", "press"].iter().any(|w| action.contains(w)) {
        return false;
    }
    let all = args.to_string().to_lowercase();
    let typed = args.as_object().into_iter().flatten().filter_map(|(_, v)| v.as_str()).any(is_risky);
    typed || all.contains("delete") || (all.contains("alt") && all.contains("f4"))
}

pub async fn notify(_home: &Path, title: &str, message: &str) {
    println!("[{title}] {message}");
    if !cfg!(windows) {
        return;
    }
    const SCRIPT: &str = "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
        $n = New-Object Windows.Forms.NotifyIcon; $n.Icon = [Drawing.SystemIcons]::Information; $n.Visible = $true; \
        $n.ShowBalloonTip(8000, $env:ZERO_TITLE, $env:ZERO_MESSAGE, 'Info'); Start-Sleep -Seconds 6; $n.Dispose()";
    let short: String = message.chars().take(200).collect();
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("ZERO_TITLE", title)
        .env("ZERO_MESSAGE", short)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    scrub_env(&mut cmd);
    let _ = tokio::time::timeout(Duration::from_secs(20), cmd.status()).await;
}

#[cfg(windows)]
fn hotkey_down() -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
    }
    // Ctrl + Alt + Q
    [0x11, 0x12, 0x51].iter().all(|k| unsafe { GetAsyncKeyState(*k) } < 0)
}

#[cfg(not(windows))]
fn hotkey_down() -> bool {
    false
}

/// Hotkey darurat global: batalkan giliran yang sedang berjalan.
pub fn watch_hotkey(cancel: CancellationToken) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while !cancel.is_cancelled() {
            if hotkey_down() {
                cancel.cancel();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn labels_cua_calls_only() {
        let schema = json!({"properties": {"session": {"type": "string"}}});
        assert_eq!(with_session("cua", &schema, &json!({"session": "lain"}))["session"], SESSION);
        assert!(with_session("lain", &schema, &json!({})).get("session").is_none());
        assert!(with_session("cua", &json!({}), &json!({})).get("session").is_none());
    }

    #[test]
    fn flags_risky_actions() {
        assert!(risky("mcp__cua__kill_app", &json!({})));
        assert!(risky("mcp__cua__type_text", &json!({"text": "Remove-Item -Recurse ."})));
        assert!(!risky("mcp__cua__type_text", &json!({"text": "halo"})));
        assert!(!risky("mcp__lain__type_text", &json!({"text": "del x"})));
    }
}
