//! Sensor rahasia di output tool dan log. Berbasis pola, jadi tidak menangkap semuanya.
use regex::Regex;
use std::sync::OnceLock;

pub const MASK: &str = "[DISENSOR]";

fn patterns() -> &'static [(Regex, &'static str)] {
    static P: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    P.get_or_init(|| {
        [
            (r"\bsk-[A-Za-z0-9_\-]{16,}", "[DISENSOR]"),
            (r"\b(ghp|gho|ghs|ghr)_[A-Za-z0-9]{20,}|\bgithub_pat_[A-Za-z0-9_]{20,}", "[DISENSOR]"),
            (r"\bAKIA[0-9A-Z]{16}\b", "[DISENSOR]"),
            (r"\bAIza[0-9A-Za-z_\-]{30,}", "[DISENSOR]"),
            (r"(?i)(bearer\s+)[A-Za-z0-9._\-]{20,}", "${1}[DISENSOR]"),
            (r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----", "[DISENSOR]"),
            (r#"(?i)((api[_-]?key|secret|token|passw(or)?d)["']?\s*[:=]\s*)(["'])[^"'\n]{8,}["']"#, "${1}${4}[DISENSOR]${4}"),
            (r#"\b([A-Z0-9_]*(KEY|TOKEN|SECRET|PASSWORD)[A-Z0-9_]*=)[^\s"'$(\[]{8,}"#, "${1}[DISENSOR]"),
        ]
        .into_iter()
        .map(|(p, r)| (Regex::new(p).expect("regex valid"), r))
        .collect()
    })
}

/// `known` berisi nilai API key milik zero sendiri.
pub fn redact(text: &str, known: &[String]) -> String {
    let mut out = text.to_string();
    for k in known.iter().filter(|k| k.len() >= 8) {
        out = out.replace(k.as_str(), MASK);
    }
    for (re, rep) in patterns() {
        out = re.replace_all(&out, *rep).into_owned();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_common_secrets() {
        let r = redact(
            "API_KEY=abcdef123456 x = \"sk-aaaaaaaaaaaaaaaaaaaa\" my-own-key-99",
            &["my-own-key-99".into()],
        );
        assert!(!r.contains("abcdef123456"));
        assert!(!r.contains("sk-aaaa"));
        assert!(!r.contains("my-own-key-99"));
        assert_eq!(
            redact("let token = next_token();", &[]),
            "let token = next_token();"
        );
    }
}
