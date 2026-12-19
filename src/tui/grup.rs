//! Tool yang berurutan dikelompokkan jadi satu grup yang bisa dilipat.

use super::Item;
use std::ops::Range;

/// Tiga tingkat tampilan tool, diputar dengan Ctrl+O.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    /// Tiap grup tool jadi satu baris.
    Grup,
    /// Semua tool tampil, hasilnya satu baris.
    Ringkas,
    /// Semua tool dan hasil penuh.
    Penuh,
}

impl View {
    pub fn next(self) -> Self {
        match self {
            View::Grup => View::Ringkas,
            View::Ringkas => View::Penuh,
            View::Penuh => View::Grup,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            View::Grup => "grup",
            View::Ringkas => "ringkas",
            View::Penuh => "penuh",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "grup" => Some(View::Grup),
            "ringkas" => Some(View::Ringkas),
            "penuh" => Some(View::Penuh),
            _ => None,
        }
    }
}

/// Rentang item berurutan yang semuanya Tool atau Output.
pub fn groups(items: &[Item]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, item) in items.iter().enumerate() {
        let is_tool = matches!(item, Item::Tool(_) | Item::Output(..));
        match (is_tool, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push(s..i);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push(s..items.len());
    }
    out
}

pub struct Info {
    pub calls: usize,
    pub ok: usize,
    pub err: usize,
    /// Nama tool menurut urutan muncul, dengan jumlah pemanggilan.
    pub names: Vec<(String, usize)>,
    /// Ada pemanggilan yang belum ada hasilnya.
    pub pending: bool,
}

pub fn info(items: &[Item], r: &Range<usize>) -> Info {
    let mut i = Info { calls: 0, ok: 0, err: 0, names: Vec::new(), pending: false };
    for item in &items[r.clone()] {
        match item {
            Item::Tool(t) => {
                i.calls += 1;
                let name = t.split_whitespace().next().unwrap_or("?").to_string();
                match i.names.iter_mut().find(|(n, _)| *n == name) {
                    Some((_, c)) => *c += 1,
                    None => i.names.push((name, 1)),
                }
            }
            Item::Output(true, _) => i.ok += 1,
            Item::Output(false, _) => i.err += 1,
            _ => {}
        }
    }
    i.pending = i.ok + i.err < i.calls;
    i
}

/// "read_file ×3 · edit_file ×2 · run_tests"
pub fn names_text(names: &[(String, usize)]) -> String {
    names
        .iter()
        .map(|(n, c)| if *c > 1 { format!("{n} ×{c}") } else { n.clone() })
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<Item> {
        vec![
            Item::User("u".into()),
            Item::Tool("read_file a.rs".into()),
            Item::Output(true, "x".into()),
            Item::Tool("read_file b.rs".into()),
            Item::Output(false, "gagal".into()),
            Item::Tool("edit_file a.rs".into()),
            Item::Assistant("ok".into()),
            Item::Tool("run_tests".into()),
        ]
    }

    #[test]
    fn groups_split_on_non_tool_items() {
        let it = items();
        assert_eq!(groups(&it), vec![1..6, 7..8]);
        assert!(groups(&[]).is_empty());
    }

    #[test]
    fn info_counts_and_pending() {
        let it = items();
        let g = groups(&it);
        let a = info(&it, &g[0]);
        assert_eq!((a.calls, a.ok, a.err), (3, 1, 1));
        assert!(a.pending);
        assert_eq!(names_text(&a.names), "read_file ×2 · edit_file");
        let b = info(&it, &g[1]);
        assert_eq!(b.calls, 1);
        assert!(b.pending);
    }

    #[test]
    fn view_cycles_and_parses() {
        assert_eq!(View::Grup.next().next().next(), View::Grup);
        assert_eq!(View::parse("ringkas"), Some(View::Ringkas));
        assert_eq!(View::parse("?"), None);
    }
}
