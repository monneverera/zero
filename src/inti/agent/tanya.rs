//! Tool clarify: satu atau beberapa pertanyaan, tiap pertanyaan punya opsi sendiri.
//! Jumlah pertanyaan dan opsi diatur model. User selalu bisa mengetik jawaban sendiri.

use serde_json::Value;

pub const MAX_QUESTIONS: usize = 12;
pub const MAX_OPTIONS: usize = 12;
const MAX_QUESTION_CHARS: usize = 500;
const MAX_OPTION_CHARS: usize = 120;
pub const MAX_TEXT_CHARS: usize = 1000;

#[derive(Debug, Clone, PartialEq)]
pub struct AskQ {
    pub question: String,
    /// Boleh kosong: pertanyaan terbuka, user cuma mengetik.
    pub options: Vec<String>,
    /// true = boleh pilih lebih dari satu opsi.
    pub multi: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AskA {
    /// Indeks opsi yang dipilih, berurutan.
    pub picked: Vec<usize>,
    /// Ketikan sendiri dari user (di luar opsi).
    pub text: String,
}

impl AskA {
    pub fn is_empty(&self) -> bool {
        self.picked.is_empty() && self.text.trim().is_empty()
    }
}

fn clip(s: &str, n: usize) -> String {
    s.trim().chars().take(n).collect()
}

/// Baca argumen tool. Format lama (`question` + `options`) tetap diterima.
pub fn parse(args: &Value) -> Result<Vec<AskQ>, String> {
    let mut raw: Vec<Value> = args["questions"].as_array().cloned().unwrap_or_default();
    if raw.is_empty() && args["question"].is_string() {
        raw.push(args.clone());
    }
    let qs: Vec<AskQ> = raw
        .iter()
        .filter_map(|q| {
            let question = clip(q["question"].as_str()?, MAX_QUESTION_CHARS);
            if question.is_empty() {
                return None;
            }
            let options = q["options"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .map(|s| clip(s, MAX_OPTION_CHARS))
                .filter(|s| !s.is_empty())
                .take(MAX_OPTIONS)
                .collect();
            Ok::<_, ()>(AskQ { question, options, multi: q["multi"].as_bool().unwrap_or(false) }).ok()
        })
        .take(MAX_QUESTIONS)
        .collect();
    if qs.is_empty() {
        return Err("butuh 'questions': daftar berisi objek {question, options?, multi?}".into());
    }
    Ok(qs)
}

/// Satu baris per pertanyaan, untuk dikirim balik ke model.
pub fn format_for_model(qs: &[AskQ], answers: &[AskA]) -> String {
    if answers.iter().all(AskA::is_empty) {
        return "user tidak menjawab; tanyakan lewat teks biasa atau pilih asumsi paling aman dan sebutkan".into();
    }
    let mut out = String::from("jawaban user:");
    for (i, q) in qs.iter().enumerate() {
        let a = answers.get(i).cloned().unwrap_or_default();
        let mut parts: Vec<String> = a
            .picked
            .iter()
            .filter_map(|&j| q.options.get(j))
            .map(|o| format!("\"{o}\""))
            .collect();
        let text = a.text.trim();
        if !text.is_empty() {
            parts.push(format!("ketikan user: \"{}\"", clip(text, MAX_TEXT_CHARS)));
        }
        let ans = if parts.is_empty() { "(tidak dijawab)".to_string() } else { parts.join("; ") };
        out.push_str(&format!("\n{}. {} -> {}", i + 1, q.question, ans));
    }
    out
}

/// Ringkasan untuk ditampilkan di chat.
pub fn format_for_chat(qs: &[AskQ], answers: &[AskA]) -> String {
    let mut lines = Vec::new();
    for (i, q) in qs.iter().enumerate() {
        let a = answers.get(i).cloned().unwrap_or_default();
        let mut parts: Vec<String> = a.picked.iter().filter_map(|&j| q.options.get(j).cloned()).collect();
        if !a.text.trim().is_empty() {
            parts.push(format!("✎ {}", a.text.trim()));
        }
        let ans = if parts.is_empty() { "—".to_string() } else { parts.join(", ") };
        if qs.len() == 1 {
            lines.push(ans);
        } else {
            lines.push(format!("{}. {} → {}", i + 1, q.question, ans));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_new_and_legacy_format() {
        let qs = parse(&json!({"questions": [
            {"question": "Bahasa?", "options": ["Rust", "Go"]},
            {"question": "Fitur apa saja?", "options": ["a", "b", "c"], "multi": true},
            {"question": "Nama proyek?"}
        ]}))
        .unwrap();
        assert_eq!(qs.len(), 3);
        assert!(qs[1].multi && !qs[0].multi);
        assert!(qs[2].options.is_empty());

        let old = parse(&json!({"question": "Lanjut?", "options": ["ya", "tidak"]})).unwrap();
        assert_eq!(old.len(), 1);
        assert_eq!(old[0].options, vec!["ya", "tidak"]);

        assert!(parse(&json!({"questions": []})).is_err());
        assert!(parse(&json!({"questions": [{"question": "  "}]})).is_err());
    }

    #[test]
    fn parse_caps_counts() {
        let many: Vec<Value> = (0..30).map(|i| json!({"question": format!("q{i}"), "options": (0..30).map(|j| j.to_string()).collect::<Vec<_>>()})).collect();
        let qs = parse(&json!({ "questions": many })).unwrap();
        assert_eq!(qs.len(), MAX_QUESTIONS);
        assert_eq!(qs[0].options.len(), MAX_OPTIONS);
    }

    #[test]
    fn format_answers() {
        let qs = vec![
            AskQ { question: "Bahasa?".into(), options: vec!["Rust".into(), "Go".into()], multi: false },
            AskQ { question: "Fitur?".into(), options: vec!["a".into(), "b".into()], multi: true },
            AskQ { question: "Nama?".into(), options: vec![], multi: false },
        ];
        let answers = vec![
            AskA { picked: vec![1], text: String::new() },
            AskA { picked: vec![0, 1], text: "plus c".into() },
            AskA::default(),
        ];
        let s = format_for_model(&qs, &answers);
        assert!(s.contains("1. Bahasa? -> \"Go\""), "{s}");
        assert!(s.contains("\"a\"; \"b\"; ketikan user: \"plus c\""), "{s}");
        assert!(s.contains("3. Nama? -> (tidak dijawab)"), "{s}");
        let chat = format_for_chat(&qs, &answers);
        assert!(chat.contains("2. Fitur? → a, b, ✎ plus c"), "{chat}");
        assert!(format_for_model(&qs, &[AskA::default()]).contains("tidak menjawab"));
    }

    /// Ketikan yang hanya beda spasi tetap harus sampai ke model apa adanya.
    #[test]
    fn keeps_typed_text_verbatim() {
        let qs = vec![AskQ { question: "Nama?".into(), options: vec![], multi: false }];
        let s = format_for_model(&qs, &[AskA { picked: vec![], text: "  Budi Santoso  ".into() }]);
        assert!(s.contains("ketikan user: \"Budi Santoso\""), "{s}");
    }
}
