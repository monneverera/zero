//! Markdown ringan + highlight kode, sudah dibungkus sesuai lebar.
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthChar;

/// Buang karakter kontrol (termasuk escape ANSI) dan pembalik arah teks.
pub fn clean(s: &str) -> String {
    s.replace('\t', "    ")
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        })
        .collect()
}

pub fn wrap(spans: Vec<Span<'static>>, width: usize) -> Vec<Line<'static>> {
    wrap_with_prefix(spans, width, "", Style::default())
}

/// Bungkus baris dengan awalan tetap pada baris lanjutan (misalnya indentasi list atau gutter `│ `).
pub fn wrap_with_prefix(
    spans: Vec<Span<'static>>,
    width: usize,
    cont_prefix: &str,
    cont_style: Style,
) -> Vec<Line<'static>> {
    let cont_w = cont_prefix.chars().filter_map(|c| c.width()).sum::<usize>();
    let safe_prefix = if cont_w + 4 <= width { cont_prefix } else { "" };
    let safe_w = if safe_prefix.is_empty() { 0 } else { cont_w };

    let mut lines = Vec::new();
    let mut line: Vec<Span<'static>> = Vec::new();
    let mut used = 0;
    for span in spans {
        let mut chunk = String::new();
        for c in span.content.chars() {
            let w = c.width().unwrap_or(0);
            if used + w > width && used > 0 {
                if !chunk.is_empty() {
                    line.push(Span::styled(std::mem::take(&mut chunk), span.style));
                }
                lines.push(Line::from(std::mem::take(&mut line)));
                if !safe_prefix.is_empty() {
                    line.push(Span::styled(safe_prefix.to_string(), cont_style));
                }
                used = safe_w;
            }
            chunk.push(c);
            used += w;
        }
        if !chunk.is_empty() {
            line.push(Span::styled(chunk, span.style));
        }
    }
    lines.push(Line::from(line));
    lines
}

/// `*miring*` di dalam potongan teks non-kode, hanya kalau berpasangan.
fn italic_spans(text: &str, base: Style, out: &mut Vec<Span<'static>>) {
    let count = text.matches('*').count();
    if count < 2 || count % 2 != 0 {
        if !text.is_empty() {
            out.push(Span::styled(text.to_string(), base));
        }
        return;
    }
    for (k, seg) in text.split('*').enumerate() {
        if seg.is_empty() {
            continue;
        }
        let st = if k % 2 == 1 {
            base.add_modifier(Modifier::ITALIC)
        } else {
            base
        };
        out.push(Span::styled(seg.to_string(), st));
    }
}

/// **tebal**, *miring*, dan `kode` di dalam baris.
fn inline(text: &str, base: Style) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    for (i, part) in text.split('`').enumerate() {
        if i % 2 == 1 {
            spans.push(Span::styled(part.to_string(), base.fg(Color::Yellow)));
            continue;
        }
        for (j, piece) in part.split("**").enumerate() {
            let st = if j % 2 == 1 {
                base.add_modifier(Modifier::BOLD)
            } else {
                base
            };
            italic_spans(piece, st, &mut spans);
        }
    }
    spans
}

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "class", "const", "continue", "def", "elif", "else", "enum",
    "export", "false", "fn", "for", "from", "func", "function", "if", "impl", "import", "in",
    "let", "local", "loop", "match", "mod", "mut", "new", "none", "null", "pub", "return", "self",
    "static", "struct", "then", "this", "trait", "true", "type", "use", "var", "void", "while",
    "end",
];

fn highlight(line: &str, lang: &str) -> Vec<Span<'static>> {
    let hash = matches!(
        lang,
        "py" | "python" | "sh" | "bash" | "toml" | "yaml" | "powershell" | "ps1"
    );
    let dash = matches!(lang, "lua" | "luau" | "sql");
    let chars: Vec<char> = line.chars().collect();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        let comment = (hash && c == '#')
            || (dash && c == '-' && next == Some('-'))
            || (c == '/' && next == Some('/'));
        let start = i;
        let color = if comment {
            i = chars.len();
            Color::DarkGray
        } else if c == '"' || (c == '\'' && lang != "rust" && lang != "rs") {
            i += 1;
            while i < chars.len() && chars[i] != c {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            i = (i + 1).min(chars.len());
            Color::Green
        } else if c.is_alphanumeric() || c == '_' {
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if KEYWORDS.contains(&word.to_lowercase().as_str()) {
                Color::Magenta
            } else if c.is_ascii_digit() {
                Color::Cyan
            } else {
                Color::Reset
            }
        } else {
            i += 1;
            Color::Reset
        };
        spans.push(Span::styled(
            chars[start..i].iter().collect::<String>(),
            Style::default().fg(color),
        ));
    }
    spans
}

fn is_hr(trimmed: &str) -> bool {
    let chars: Vec<char> = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    chars.len() >= 3 && matches!(chars[0], '-' | '*' | '_') && chars.iter().all(|c| *c == chars[0])
}

fn ordered_prefix(trimmed: &str) -> Option<(&str, &str)> {
    let dot = trimmed.find(". ")?;
    if dot == 0 || dot > 4 || !trimmed[..dot].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((&trimmed[..dot + 2], &trimmed[dot + 2..]))
}

pub fn render(text: &str, width: usize) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut lang: Option<String> = None;
    let bar_w = width.clamp(8, 56);
    for raw in text.lines() {
        let line = clean(raw);
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if lang.is_some() {
                lang = None;
                let rule = "─".repeat(bar_w.saturating_sub(1));
                out.push(Line::styled(
                    format!("└{rule}"),
                    Style::default().fg(Color::DarkGray),
                ));
            } else {
                let l = rest.trim().to_lowercase();
                let label = if l.is_empty() { "kode" } else { l.as_str() };
                let tail = "─".repeat(bar_w.saturating_sub(label.chars().count() + 4));
                out.push(Line::from(vec![
                    Span::styled("┌─ ", Style::default().fg(Color::DarkGray)),
                    Span::styled(
                        label.to_string(),
                        Style::default()
                            .fg(Color::Cyan)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(format!(" {tail}"), Style::default().fg(Color::DarkGray)),
                ]));
                lang = Some(l);
            }
            continue;
        }
        if let Some(l) = &lang {
            let gutter_st = Style::default().fg(Color::DarkGray);
            let mut spans = vec![Span::styled("│ ", gutter_st)];
            spans.extend(highlight(&line, l));
            out.extend(wrap_with_prefix(spans, width, "│ ", gutter_st));
            continue;
        }
        if is_hr(trimmed) {
            out.push(Line::styled(
                "─".repeat(bar_w),
                Style::default().fg(Color::DarkGray),
            ));
            continue;
        }
        if line.starts_with('#') {
            let level = line.chars().take_while(|c| *c == '#').count();
            let title = line.trim_start_matches('#').trim().to_string();
            let st = match level {
                1 => Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                2 => Style::default()
                    .fg(Color::Blue)
                    .add_modifier(Modifier::BOLD),
                _ => Style::default().add_modifier(Modifier::BOLD),
            };
            out.extend(wrap(vec![Span::styled(title, st)], width));
            continue;
        }
        if let Some(quoted) = trimmed
            .strip_prefix("> ")
            .or_else(|| (trimmed == ">").then_some(""))
        {
            let q_st = Style::default().fg(Color::DarkGray);
            let mut s = vec![Span::styled("┃ ", Style::default().fg(Color::Cyan))];
            s.extend(inline(quoted, q_st.add_modifier(Modifier::ITALIC)));
            out.extend(wrap_with_prefix(
                s,
                width,
                "┃ ",
                Style::default().fg(Color::Cyan),
            ));
            continue;
        }
        let pad_len = line.len() - trimmed.len();
        let pad = " ".repeat(pad_len);
        if let Some(task) = trimmed
            .strip_prefix("- [x] ")
            .or_else(|| trimmed.strip_prefix("- [X] "))
        {
            let mut s = vec![Span::styled(
                format!("{pad}☑ "),
                Style::default().fg(Color::Green),
            )];
            s.extend(inline(task, Style::default()));
            out.extend(wrap_with_prefix(
                s,
                width,
                &format!("{pad}  "),
                Style::default(),
            ));
        } else if let Some(task) = trimmed.strip_prefix("- [ ] ") {
            let mut s = vec![Span::styled(
                format!("{pad}☐ "),
                Style::default().fg(Color::Yellow),
            )];
            s.extend(inline(task, Style::default()));
            out.extend(wrap_with_prefix(
                s,
                width,
                &format!("{pad}  "),
                Style::default(),
            ));
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let mut s = vec![Span::styled(
                format!("{pad}• "),
                Style::default().fg(Color::Cyan),
            )];
            s.extend(inline(item, Style::default()));
            out.extend(wrap_with_prefix(
                s,
                width,
                &format!("{pad}  "),
                Style::default(),
            ));
        } else if let Some((num, item)) = ordered_prefix(trimmed) {
            let mut s = vec![Span::styled(
                format!("{pad}{num}"),
                Style::default().fg(Color::Cyan),
            )];
            s.extend(inline(item, Style::default()));
            let indent = " ".repeat(pad_len + num.len());
            out.extend(wrap_with_prefix(s, width, &indent, Style::default()));
        } else {
            out.extend(wrap(inline(&line, Style::default()), width));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_code_block_and_tasks() {
        let md = "# Judul\n- [x] selesai\n- [ ] belum\n```rust\nlet x = 1;\n```";
        let lines = render(md, 60);
        let plain: Vec<String> = lines
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect();
        assert_eq!(plain[0], "Judul");
        assert!(plain[1].starts_with("☑ selesai"));
        assert!(plain[2].starts_with("☐ belum"));
        assert!(plain[3].starts_with("┌─ rust"));
        assert!(plain[4].starts_with("│ let x = 1;"));
        assert!(plain[5].starts_with("└"));
    }

    #[test]
    fn wraps_with_indent() {
        let md = "- kata panjang sekali yang harus terbungkus rapi ke baris berikutnya";
        let lines = render(md, 24);
        assert!(lines.len() > 1);
        let second: String = lines[1].spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(second.starts_with("  "));
    }
}
