//! Pohon UI lewat Windows UI Automation: jalur teks, model "melihat" tanpa vision dan klik lewat id.
//! `rank_elements` murni (dites di semua OS). Pengambilan elemen dilakukan PowerShell + UIAutomationClient.
use anyhow::{Context, Result};
use serde::Deserialize;

const INTERACTIVE: &[&str] = &[
    "Button", "Edit", "MenuItem", "ListItem", "CheckBox", "ComboBox", "Hyperlink", "TabItem", "RadioButton", "TreeItem",
    "SplitButton", "Document",
];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Raw {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: Option<String>,
    pub auto_id: Option<String>,
    pub left: i64,
    pub top: i64,
    pub right: i64,
    pub bottom: i64,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: u32,
    pub kind: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
}

pub fn rank_elements(raw: &[Raw], screen: (i32, i32), max_n: usize) -> Vec<Item> {
    let (sw, sh) = (screen.0 as i64, screen.1 as i64);
    let mut items: Vec<Item> = Vec::new();
    for r in raw {
        if !INTERACTIVE.contains(&r.kind.as_str()) || r.enabled == Some(false) {
            continue;
        }
        if r.right - r.left <= 2 || r.bottom - r.top <= 2 {
            continue;
        }
        let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        if !(0..sw).contains(&cx) || !(0..sh).contains(&cy) {
            continue;
        }
        let name = r.name.clone().filter(|n| !n.trim().is_empty()).or_else(|| r.auto_id.clone()).unwrap_or_default();
        let name = name.trim().to_string();
        if name.is_empty() && !matches!(r.kind.as_str(), "Edit" | "Document") {
            continue;
        }
        items.push(Item { id: 0, kind: r.kind.clone(), name: name.chars().take(60).collect(), x: cx as i32, y: cy as i32 });
    }
    // Urutan baca kasar: baris dulu, lalu kiri ke kanan.
    items.sort_by_key(|i| (i.y / 20, i.x));
    items.truncate(max_n);
    for (n, it) in items.iter_mut().enumerate() {
        it.id = n as u32 + 1;
    }
    items
}

pub fn parse(json: &str) -> Result<Vec<Raw>> {
    let text = json.trim().trim_start_matches('\u{feff}');
    if text.is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(text).context("keluaran UI Automation tidak bisa dibaca")
}

/// Dijalankan lewat `powershell -Command`; handle jendela dari env ZERO_HWND.
pub const SCRIPT: &str = r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$h = [IntPtr][long]$env:ZERO_HWND
$root = [System.Windows.Automation.AutomationElement]::FromHandle($h)
$els = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
$out = foreach ($e in $els) {
  try {
    $c = $e.Current
    $r = $c.BoundingRectangle
    if ($r.IsEmpty -or [double]::IsInfinity($r.Left) -or [double]::IsInfinity($r.Top)) { continue }
    [pscustomobject]@{
      type = $c.ControlType.ProgrammaticName.Replace('ControlType.', '')
      name = $c.Name; auto_id = $c.AutomationId
      left = [int]$r.Left; top = [int]$r.Top; right = [int]$r.Right; bottom = [int]$r.Bottom
      enabled = $c.IsEnabled
    }
  } catch {}
}
ConvertTo-Json -InputObject @($out) -Compress
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(kind: &str, name: &str, l: i64, t: i64, r: i64, b: i64) -> Raw {
        Raw { kind: kind.into(), name: Some(name.into()), left: l, top: t, right: r, bottom: b, enabled: Some(true), ..Default::default() }
    }

    #[test]
    fn filters_and_orders_like_reading() {
        let all = vec![
            raw("Button", "Simpan", 300, 100, 360, 130),
            raw("Button", "Buka", 100, 100, 160, 130),
            raw("Pane", "bukan interaktif", 0, 0, 500, 500),
            raw("Button", "tanpa ukuran", 10, 10, 11, 11),
            raw("Button", "di luar layar", 5000, 5000, 5100, 5100),
            raw("Button", "", 10, 200, 90, 230),
            raw("Edit", "", 10, 300, 400, 330),
        ];
        let out = rank_elements(&all, (1920, 1080), 80);
        let names: Vec<&str> = out.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["Buka", "Simpan", ""], "tombol tanpa nama dibuang, Edit tanpa nama dipertahankan");
        assert_eq!(out[0].id, 1);
        assert_eq!((out[0].x, out[0].y), (130, 115));
    }

    #[test]
    fn disabled_and_limit() {
        let mut off = raw("Button", "mati", 0, 0, 50, 50);
        off.enabled = Some(false);
        let many: Vec<Raw> = (0..10).map(|i| raw("Button", &format!("b{i}"), i * 60, 0, i * 60 + 50, 50)).collect();
        let mut all = vec![off];
        all.extend(many);
        assert_eq!(rank_elements(&all, (1920, 1080), 3).len(), 3);
    }

    #[test]
    fn parses_powershell_output() {
        let json = "\u{feff}[{\"type\":\"Button\",\"name\":null,\"auto_id\":\"ok\",\"left\":1,\"top\":2,\"right\":30,\"bottom\":40,\"enabled\":true}]";
        let v = parse(json).unwrap();
        assert_eq!(v[0].auto_id.as_deref(), Some("ok"));
        assert!(parse("").unwrap().is_empty());
        assert!(parse("bukan json").is_err());
    }
}
