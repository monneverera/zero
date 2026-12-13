//! Perkiraan ukuran konteks dan titik potong untuk diringkas.
use crate::llm::Message;

fn size(m: &Message) -> usize {
    m.content.as_ref().map_or(0, String::len)
        + m.tool_calls
            .iter()
            .map(|c| c.function.arguments.len() + 40)
            .sum::<usize>()
        + m.images.len() * 4000
        + 16
}

/// Kira-kira 4 karakter per token, plus jatah prompt sistem dan skema tool.
pub fn tokens(messages: &[Message]) -> u64 {
    messages.iter().map(size).sum::<usize>() as u64 / 4 + 3000
}

/// Indeks awal bagian yang dipertahankan. Hasil tool tidak boleh terpisah dari pemanggilnya.
pub fn cut_point(messages: &[Message], keep_chars: usize) -> Option<usize> {
    let mut i = messages.len();
    let mut kept = 0;
    while i > 0 && (kept < keep_chars || messages.len() - i < 4) {
        i -= 1;
        kept += size(&messages[i]);
    }
    while i > 0 && messages[i].role == "tool" {
        i -= 1;
    }
    (i >= 2).then_some(i)
}

fn head(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Teks polos untuk diringkas; kalau kepanjangan, bagian akhir yang diutamakan.
pub fn transcript(messages: &[Message], max_chars: usize) -> String {
    let mut out = String::new();
    for m in messages {
        let limit = if m.role == "tool" { 1000 } else { 4000 };
        out.push_str(&format!(
            "{}: {}\n",
            m.role,
            head(m.content.as_deref().unwrap_or(""), limit)
        ));
        for c in &m.tool_calls {
            out.push_str(&format!(
                "  -> {} {}\n",
                c.function.name,
                head(&c.function.arguments, 300)
            ));
        }
    }
    let skip = out.chars().count().saturating_sub(max_chars);
    out.chars().skip(skip).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_cuts_before_tool_result() {
        let m: Vec<Message> = [
            "user",
            "assistant",
            "user",
            "assistant",
            "tool",
            "tool",
            "assistant",
            "user",
        ]
        .iter()
        .map(|r| Message::new(r, "x"))
        .collect();
        assert_eq!(cut_point(&m, 0), Some(3));
    }
}
