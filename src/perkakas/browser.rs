//! Alias browser Zero untuk browser tools native cua-driver.
use anyhow::{bail, Result};
use serde_json::{json, Value};

pub const PREFIX: &str = "browser__";
pub const SESSION: &str = "zero-browser";

pub fn handles(name: &str) -> bool {
    name.starts_with(PREFIX)
}
pub fn risky(name: &str) -> bool {
    matches!(
        name,
        "browser_click"
            | "browser_type"
            | "browser_navigate"
            | "browser_eval"
            | "browser_dialog"
            | "browser_download"
    )
}
pub fn is_read_only(name: &str) -> bool {
    matches!(
        name,
        "browser_state"
            | "browser_snapshot"
            | "browser_get_text"
            | "browser_wait"
            | "browser_screenshot"
    )
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({"type":"function","function":{"name":name,"description":description,"parameters":{"type":"object","properties":properties,"required":required}}})
}

pub fn schemas() -> Vec<Value> {
    vec![
        tool("browser_state", "Bind/read browser page via CUA Driver. Bind pass pid+window_id; reads pass target_id+tab_id.", json!({"pid":{"type":"integer"},"window_id":{"type":"integer"},"target_id":{"type":"string"},"tab_id":{"type":"string"},"session":{"type":"string"},"snapshot_format":{"type":"string","enum":["dom_refs_v1","semantic_v2"]},"include_screenshot":{"type":"boolean"},"include_snapshot":{"type":"boolean"},"query":{"type":"string"},"scope_ref":{"type":"string"},"continuation":{"type":"string"},"max_image_dimension":{"type":"integer"}}), &[]),
        tool("browser_prepare", "Attach/launch a browser using the exact CUA Driver browser preparation contract.", json!({"pid":{"type":"integer"},"window_id":{"type":"integer"},"session":{"type":"string"},"strategy":{"type":"object"},"allow_launch":{"type":"boolean"},"profile":{"type":"object"},"delivery_mode":{"type":"string"}}), &[]),
        tool("browser_navigate", "Navigate a bound browser tab. Requires exact target_id/tab_id.", json!({"target_id":{"type":"string"},"tab_id":{"type":"string"},"url":{"type":"string"}}), &["target_id","tab_id","url"]),
        tool("browser_click", "Click a current browser semantic ref or viewport coordinates.", json!({"target_id":{"type":"string"},"tab_id":{"type":"string"},"ref":{"type":"string"},"x":{"type":"number"},"y":{"type":"number"},"delivery_mode":{"type":"string"}}), &["target_id","tab_id"]),
        tool("browser_type", "Type into a current editable browser ref.", json!({"target_id":{"type":"string"},"tab_id":{"type":"string"},"session":{"type":"string"},"ref":{"type":"string"},"text":{"type":"string"},"replace":{"type":"boolean"}}), &["target_id","tab_id","ref","text"]),
        tool("browser_pointer", "Browser scroll/hover/right-click/double-click/drag via CUA Driver.", json!({"target_id":{"type":"string"},"tab_id":{"type":"string"},"session":{"type":"string"},"action":{"type":"string","enum":["hover","right_click","double_click","scroll","drag"]},"ref":{"type":"string"},"x":{"type":"number"},"y":{"type":"number"},"to_x":{"type":"number"},"to_y":{"type":"number"},"delta_x":{"type":"number"},"delta_y":{"type":"number"}}), &["target_id","tab_id","action"]),
        tool("browser_select", "Select a native HTML select option using exact label or value.", json!({"target_id":{"type":"string"},"tab_id":{"type":"string"},"session":{"type":"string"},"ref":{"type":"string"},"label":{"type":"string"},"value":{"type":"string"}}), &["target_id","tab_id","ref"]),
        tool("browser_dialog", "Inspect/resolve a page-owned JavaScript dialog.", json!({"target_id":{"type":"string"},"tab_id":{"type":"string"},"session":{"type":"string"},"action":{"type":"string","enum":["inspect","accept","dismiss"]},"dialog_id":{"type":"string"},"prompt_text":{"type":"string"},"delivery_mode":{"type":"string"}}), &["target_id","tab_id","action"]),
        tool("browser_tool", "Invoke an explicitly supported browser_* CUA tool by exact name and arguments.", json!({"tool":{"type":"string"},"arguments":{"type":"object"}}), &["tool","arguments"]),
    ]
}

fn ensure_browser_tool(name: &str, args: &Value) -> Result<()> {
    if !args.is_object() {
        bail!("argumen tool harus object");
    }
    if matches!(
        name,
        "get_browser_state" | "browser_state" | "browser_prepare"
    ) {
        return Ok(());
    }
    let required: &[&str] = match name {
        "browser_navigate" => &["target_id", "tab_id", "url"],
        "browser_click" => &["target_id", "tab_id"],
        "browser_type" => &["target_id", "tab_id", "ref", "text"],
        "browser_pointer" => &["target_id", "tab_id", "action"],
        "browser_select" => &["target_id", "tab_id", "ref"],
        "browser_dialog" => &["target_id", "tab_id", "action"],
        "browser_motion_policy" => &["target_id", "tab_id", "mode"],
        "browser_download" => &["target_id", "tab_id", "ref", "destination_root"],
        _ => bail!("tool browser cua-driver tidak diizinkan atau belum didukung: {name}"),
    };
    if required.iter().any(|key| !args.get(*key).is_some()) {
        bail!("argumen wajib hilang untuk {name}");
    }
    Ok(())
}

pub fn mcp_args(name: &str, args: &Value) -> Result<(String, Value)> {
    let (actual, mut routed) = if name == "browser_tool" {
        let actual = args["tool"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("tool harus string"))?
            .to_owned();
        if !actual.starts_with("browser_") {
            bail!("hanya tool browser CUA yang diizinkan");
        }
        (
            actual,
            args.get("arguments").cloned().unwrap_or_else(|| json!({})),
        )
    } else if name.starts_with(PREFIX) || name.starts_with("browser_") {
        let local_action = name
            .strip_prefix(PREFIX)
            .unwrap_or_else(|| name.strip_prefix("browser_").unwrap());
        let actual = match local_action {
            "state" => "get_browser_state",
            "prepare" => "browser_prepare",
            "navigate" => "browser_navigate",
            "click" => "browser_click",
            "type" => "browser_type",
            "scroll" | "pointer" => "browser_pointer",
            "select" => "browser_select",
            "dialog" => "browser_dialog",
            other => bail!("aksi browser `{other}` belum dipetakan ke CUA Driver"),
        }
        .to_owned();
        let mut routed = args.clone();
        if name == "browser_scroll" {
            routed
                .as_object_mut()
                .ok_or_else(|| anyhow::anyhow!("argumen harus object"))?
                .insert("action".into(), "scroll".into());
        }
        (actual, routed)
    } else {
        bail!("tool browser tidak dikenal: {name}");
    };
    if actual.starts_with("browser_") || actual == "get_browser_state" {
        ensure_browser_tool(&actual, &routed)?;
    }
    if let Some(obj) = routed.as_object_mut() {
        obj.insert("session".into(), SESSION.into());
    }
    Ok((actual, routed))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_with_distinct_browser_cursor_session() {
        let (tool, args) = mcp_args(
            "browser_click",
            &json!({"target_id":"t","tab_id":"b","ref":"p1:2","session":"computer"}),
        )
        .unwrap();
        assert_eq!(tool, "browser_click");
        assert_eq!(args["session"], SESSION);
    }
    #[test]
    fn maps_scroll_to_browser_pointer_tool() {
        let (tool, args) = mcp_args(
            "browser_scroll",
            &json!({"target_id":"t","tab_id":"b","delta_y":500}),
        )
        .unwrap();
        assert_eq!(tool, "browser_pointer");
        assert_eq!(args["action"], "scroll");
        assert_eq!(args["session"], SESSION);
    }
    #[test]
    fn generic_browser_tool_is_allowlisted() {
        let (tool, _) = mcp_args("browser_tool", &json!({"tool":"browser_select","arguments":{"target_id":"t","tab_id":"b","ref":"p1:3","label":"yes"}})).unwrap();
        assert_eq!(tool, "browser_select");
        assert!(mcp_args("browser_tool", &json!({"tool":"type_text","arguments":{}})).is_err());
    }
}
