//! Pencarian sesi berperingkat, statistik pemakaian, export, dan timeline belajar.
use crate::{
    session::{now_ms, Session},
    skills,
};
use anyhow::Result;
use std::{collections::BTreeMap, fs, path::Path};

fn terms(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() > 1)
        .map(String::from)
        .collect()
}

/// Peringkat BM25 sederhana per sesi, dengan satu cuplikan terbaik.
pub fn search(home: &Path, query: &str) -> String {
    let wanted = terms(query);
    if wanted.is_empty() {
        return "kata kunci kosong".into();
    }
    let docs: Vec<(String, Vec<String>, String)> = Session::list(home)
        .into_iter()
        .filter(|(id, _)| !id.contains("-full-"))
        .filter_map(|(id, _)| {
            let s = Session::load(home, &id).ok()?;
            let text: Vec<String> = s
                .messages
                .iter()
                .filter(|m| m.role == "user" || m.role == "assistant")
                .filter_map(|m| m.content.clone())
                .collect();
            let joined = text.join("\n");
            Some((id, terms(&joined), joined))
        })
        .collect();
    let count = docs.len() as f64;
    let average = docs.iter().map(|d| d.1.len()).sum::<usize>() as f64 / count.max(1.0);
    let mut scored: Vec<(f64, &str, String)> = Vec::new();
    for (id, words, text) in &docs {
        let mut score = 0.0;
        for t in &wanted {
            let tf = words.iter().filter(|w| *w == t).count() as f64;
            if tf == 0.0 {
                continue;
            }
            let df = docs.iter().filter(|d| d.1.contains(t)).count() as f64;
            let idf = (1.0 + (count - df + 0.5) / (df + 0.5)).ln();
            score +=
                idf * tf * 2.2 / (tf + 1.2 * (0.25 + 0.75 * words.len() as f64 / average.max(1.0)));
        }
        if score > 0.0 {
            let best = text
                .lines()
                .max_by_key(|l| {
                    let low = l.to_lowercase();
                    wanted.iter().filter(|t| low.contains(t.as_str())).count()
                })
                .unwrap_or("");
            scored.push((score, id, best.chars().take(160).collect()));
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let out: Vec<String> = scored
        .iter()
        .take(10)
        .map(|(_, id, line)| format!("{id}  {line}"))
        .collect();
    if out.is_empty() {
        "tidak ditemukan".into()
    } else {
        out.join("\n")
    }
}

pub fn report(home: &Path) -> String {
    let (mut sessions, mut input, mut output, mut cost) = (0u64, 0u64, 0u64, 0.0);
    for (id, _) in Session::list(home) {
        if id.contains("-full-") || id.contains("-fork") {
            continue;
        }
        if let Ok(s) = Session::load(home, &id) {
            sessions += 1;
            input += s.input_tokens;
            output += s.output_tokens;
            cost += s.cost_usd;
        }
    }
    let mut tools: BTreeMap<String, u64> = BTreeMap::new();
    for line in fs::read_to_string(home.join("audit.jsonl"))
        .unwrap_or_default()
        .lines()
    {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
            if let Some(t) = v["tool"].as_str() {
                *tools.entry(t.to_string()).or_default() += 1;
            }
        }
    }
    let mut top: Vec<(String, u64)> = tools.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1));
    let top: Vec<String> = top
        .iter()
        .take(8)
        .map(|(t, n)| format!("{t} {n}x"))
        .collect();
    format!(
        "{sessions} sesi · in {input} out {output} · ${cost:.4}\ntool tersering: {}",
        top.join(", ")
    )
}

pub fn export(home: &Path, session: &Session) -> Result<String> {
    let mut out = format!(
        "# Sesi {}\n",
        session.title.clone().unwrap_or_else(|| session.id.clone())
    );
    for m in &session.messages {
        if let Some(text) = m
            .content
            .as_deref()
            .filter(|t| !t.is_empty() && m.role != "tool")
        {
            out.push_str(&format!("\n## {}\n\n{text}\n", m.role));
        }
    }
    let dir = home.join("exports");
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}-{}.md", session.id, now_ms()));
    fs::write(&path, crate::redact::redact(&out, &[]))?;
    Ok(format!("diekspor ke {}", path.display()))
}

/// Timeline: skill yang dipelajari dan file memori, urut waktu ubah.
pub fn journey(home: &Path, root: &Path) -> String {
    let mut items: Vec<(std::time::SystemTime, String)> = Vec::new();
    let mut add = |path: &Path, label: String| {
        if let Ok(t) = fs::metadata(path).and_then(|m| m.modified()) {
            items.push((t, label));
        }
    };
    for s in skills::discover(home, root) {
        add(&s.path, format!("skill {}: {}", s.name, s.description));
    }
    for scope in crate::memory::SCOPES {
        if let Ok(path) = crate::memory::path(home, root, scope) {
            let lines = fs::read_to_string(&path).map_or(0, |t| t.lines().count());
            add(&path, format!("memori {scope}: {lines} fakta"));
        }
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    let out: Vec<String> = items
        .into_iter()
        .map(|(t, label)| {
            format!(
                "{}  {label}",
                chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d")
            )
        })
        .collect();
    if out.is_empty() {
        "belum ada yang dipelajari".into()
    } else {
        out.join("\n")
    }
}
