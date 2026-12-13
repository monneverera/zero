//! Peta repo: daftar file beserta simbol utamanya.
use regex::Regex;
use std::{fs, path::Path, sync::OnceLock};

fn symbol() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(concat!(
            r"^\s{0,4}(?:(?:pub(?:\([a-z]+\))?|export|default|public|private|protected|static|async|local|abstract|unsafe)\s+)*",
            r"(?:fn|struct|enum|trait|impl|mod|class|interface|type|def|func|function)\b[^{=:;]*",
        ))
        .expect("regex valid")
    })
}

pub fn build(files: &[(String, std::path::PathBuf)], max_chars: usize) -> String {
    let code = [
        "rs", "py", "js", "ts", "tsx", "jsx", "go", "lua", "luau", "java", "kt", "cs", "cpp", "c",
        "h", "php",
    ];
    let mut out = String::new();
    for (i, (rel, path)) in files.iter().enumerate() {
        if out.len() >= max_chars {
            out.push_str(&format!(
                "…{} file lagi, persempit dengan 'path'\n",
                files.len() - i
            ));
            break;
        }
        out.push_str(rel);
        out.push('\n');
        let ext = Path::new(rel)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        if !code.contains(&ext) || fs::metadata(path).map_or(true, |m| m.len() > 500_000) {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        for (n, line) in text
            .lines()
            .enumerate()
            .filter(|(_, l)| symbol().is_match(l))
            .take(40)
        {
            let sig: String = line
                .trim()
                .trim_end_matches('{')
                .chars()
                .take(100)
                .collect();
            out.push_str(&format!("  {}: {sig}\n", n + 1));
        }
    }
    out
}
