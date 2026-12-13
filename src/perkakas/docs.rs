//! Teks dari PDF dan DOCX.
use anyhow::{anyhow, bail, Result};
use std::{fs, io::Read, path::Path};

const MAX_DOC: u64 = 20_000_000;

/// `None` kalau bukan PDF/DOCX.
pub fn extract(path: &Path) -> Result<Option<String>> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext != "pdf" && ext != "docx" {
        return Ok(None);
    }
    if fs::metadata(path)?.len() > MAX_DOC {
        bail!("dokumen lebih dari {MAX_DOC} byte");
    }
    if ext == "pdf" {
        let text =
            pdf_extract::extract_text(path).map_err(|e| anyhow!("gagal membaca PDF: {e}"))?;
        return Ok(Some(text));
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")?
        .take(MAX_DOC)
        .read_to_string(&mut xml)?;
    let xml = xml.replace("</w:p>", "\n").replace("<w:tab/>", "\t");
    let tags = regex::Regex::new(r"<[^>]*>").expect("regex valid");
    let text = tags
        .replace_all(&xml, "")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    Ok(Some(text))
}
