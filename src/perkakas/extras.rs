//! Tool T3: memori, skill, asisten, web, dan gambar.
use crate::{assistant, config::SearchConfig, github, memory, skills, tools::Tools, web};
use anyhow::{anyhow, bail, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use serde_json::{json, Value};
use std::{fs, path::{Path, PathBuf}};

pub struct Extras {
    pub home: PathBuf,
    pub search: Option<SearchConfig>,
}

const NAMES: &[&str] = &[
    "memory_save", "memory_forget", "history_search", "skill_load", "view_image", "note_add", "note_search",
    "task_add", "task_list", "task_done", "expense_add", "expense_summary", "web_search", "web_fetch",
    "http_request", "skill_save", "skill_update", "clarify", "github_read", "github_write", "execute_code",
];

pub fn handles(name: &str) -> bool {
    NAMES.contains(&name)
}

pub fn uses_memory(name: &str) -> bool {
    matches!(name, "memory_save" | "memory_forget" | "history_search")
}

/// Tool yang tidak mengubah apa pun, boleh dipakai di mode plan.
pub fn allowed_in_plan(name: &str) -> bool {
    matches!(
        name,
        "clarify" | "tool_list" | "history_search" | "skill_load" | "view_image" | "note_search" | "task_list" | "expense_summary"
            | "iot_list" | "iot_read" | "web_search" | "web_fetch" | "todo_write" | "lsp" | "github_read" | "subagent"
    ) || crate::tools::is_read_only(name)
}

pub fn is_web(name: &str) -> bool {
    matches!(name, "web_search" | "web_fetch" | "http_request")
}

fn tool(name: &str, description: &str, props: Value, required: &[&str]) -> Value {
    json!({"type": "function", "function": {"name": name, "description": description,
        "parameters": {"type": "object", "properties": props, "required": required}}})
}

pub fn schemas(memory: bool) -> Vec<Value> {
    let s = json!({"type": "string"});
    let n = json!({"type": "integer"});
    let mut all = vec![
        tool("memory_save", "Simpan satu fakta jangka panjang yang user nyatakan sendiri. scope: profile, preferences, project.",
            json!({"scope": s, "fact": s}), &["scope", "fact"]),
        tool("memory_forget", "Hapus baris memori yang mengandung teks ini.", json!({"text": s}), &["text"]),
        tool("history_search", "Cari di percakapan sebelumnya.", json!({"query": s}), &["query"]),
        tool("skill_load", "Muat instruksi lengkap sebuah skill.", json!({"name": s}), &["name"]),
        tool("view_image", "Lihat file gambar di folder kerja.", json!({"path": s}), &["path"]),
        tool("note_add", "Simpan catatan pribadi user.", json!({"text": s}), &["text"]),
        tool("note_search", "Cari catatan.", json!({"query": s}), &[]),
        tool("task_add", "Tambah to-do pribadi. due: YYYY-MM-DD atau YYYY-MM-DD HH:MM untuk pengingat.",
            json!({"text": s, "due": s}), &["text"]),
        tool("task_list", "Daftar to-do pribadi.", json!({"all": {"type": "boolean"}}), &[]),
        tool("task_done", "Tandai to-do selesai.", json!({"id": n}), &["id"]),
        tool("expense_add", "Catat pengeluaran.",
            json!({"amount": {"type": "number"}, "category": s, "note": s, "date": s}), &["amount", "category"]),
        tool("expense_summary", "Rekap pengeluaran bulan tertentu (YYYY-MM).", json!({"month": s}), &[]),
        tool("web_search", "Cari di web.", json!({"query": s}), &["query"]),
        tool("web_fetch", "Ambil halaman web publik sebagai teks.", json!({"url": s}), &["url"]),
        tool("http_request", "Panggil HTTP API.",
            json!({"method": s, "url": s, "headers": {"type": "object"}, "body": s}), &["url"]),
        tool("skill_save", "Simpan prosedur yang berulang sebagai skill. Tawarkan dulu ke user.",
            json!({"name": s, "description": s, "body": s}), &["name", "description", "body"]),
        tool("skill_update", "Perbaiki skill milik user (isi lama dicadangkan). body = isi lengkap yang baru.",
            json!({"name": s, "description": s, "body": s}), &["name", "description", "body"]),
        tool("clarify",
            "Tanya user satu atau beberapa pertanyaan sekaligus. Kamu yang menentukan jumlah pertanyaan (maks 12) \
             dan jumlah opsi tiap pertanyaan (maks 12, boleh kosong untuk pertanyaan terbuka). Tiap pertanyaan \
             selalu punya kolom ketik sendiri, jadi jangan menambah opsi 'lainnya'. multi=true kalau boleh pilih \
             lebih dari satu. Taruh opsi yang kamu rekomendasikan di urutan pertama.",
            json!({"questions": {"type": "array", "items": {"type": "object", "properties": {
                "question": s,
                "options": {"type": "array", "items": s},
                "multi": {"type": "boolean"}
            }, "required": ["question"]}}}), &["questions"]),
        tool("execute_code",
            "Jalankan skrip Python yang bisa memanggil tool agent sebagai fungsi: tools.<nama_tool>(**argumen) \
             mengembalikan teks hasilnya (melempar ToolError kalau gagal), misalnya tools.search_text(pattern='TODO'), \
             tools.read_file(path='a.py'), tools.shell(command='...'). Hanya yang kamu print() yang kembali ke kamu; \
             hasil panggilan tool di dalam skrip tidak masuk konteks. Pakai untuk pekerjaan mekanis banyak langkah \
             (loop atas banyak file, filter, rekap) supaya konteks tetap kecil. Jangan membaca stdin. Tiap panggilan \
             tool di dalamnya tetap melewati izin dan persetujuan seperti biasa.",
            json!({"code": s, "timeout_secs": n}), &["code"]),
        tool("github_read", "GitHub baca. action: issue_list, issue_view, pr_list, pr_view, pr_diff.",
            json!({"action": s, "number": n}), &["action"]),
        tool("github_write", "GitHub tulis. action: issue_create, pr_create (title, body), issue_comment (number, body).",
            json!({"action": s, "number": n, "title": s, "body": s}), &["action"]),
        tool("subagent",
            "Delegasikan tugas ke subagent paralel (maks 4 per panggilan). Tiap tugas: string, atau objek \
             {task, role, steps, parallel}. role: riset (baca saja, default), rangkum (tanpa tool), edit (ubah file \
             di folder kerja). steps = batas langkah (default dari config), parallel = jumlah subagent paralel. \
             Tiap tugas harus lengkap sendiri karena subagent tidak melihat percakapan ini.",
            json!({"tasks": {"type": "array", "items": {"oneOf": [
                s,
                {"type": "object", "properties": {
                    "task": s, "role": s, "steps": n, "parallel": n
                }, "required": ["task"]}
            ]}}}), &["tasks"]),
    ];
    if !memory {
        all.retain(|t| !uses_memory(t["function"]["name"].as_str().unwrap_or("")));
    }
    all
}

fn arg<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args[key].as_str().ok_or_else(|| anyhow!("argumen '{key}' wajib berupa string"))
}

impl Extras {
    /// (hasil teks, data URL gambar kalau ada).
    pub async fn run(&self, tools: &Tools, name: &str, args: &Value) -> Result<(String, Option<String>)> {
        let root: &Path = &tools.root;
        let text = match name {
            "memory_save" => memory::save(&self.home, root, arg(args, "scope")?, arg(args, "fact")?)?,
            "memory_forget" => memory::forget(&self.home, root, arg(args, "text")?)?,
            "history_search" => memory::search_history(&self.home, arg(args, "query")?),
            "skill_load" => {
                let want = arg(args, "name")?;
                let skill = skills::discover(&self.home, root).into_iter().find(|s| s.name == want);
                let skill = skill.ok_or_else(|| anyhow!("skill '{want}' tidak ada"))?;
                let dir = skill.path.parent().map(|p| p.display().to_string()).unwrap_or_default();
                crate::hub::touch(&self.home, want);
                format!("Folder skill: {dir}\n\n{}", fs::read_to_string(&skill.path)?)
            }
            "view_image" => {
                let rel = arg(args, "path")?;
                let path = tools.resolve(rel)?;
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                let mime = match ext.as_str() {
                    "png" => "image/png",
                    "jpg" | "jpeg" => "image/jpeg",
                    "gif" => "image/gif",
                    "webp" => "image/webp",
                    _ => bail!("bukan gambar yang didukung"),
                };
                if fs::metadata(&path)?.len() > 5_000_000 {
                    bail!("gambar lebih dari 5 MB");
                }
                let url = format!("data:{mime};base64,{}", BASE64.encode(fs::read(&path)?));
                return Ok((format!("gambar {rel} dilampirkan di pesan berikutnya"), Some(url)));
            }
            "skill_save" => {
                let name = arg(args, "name")?;
                if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                    bail!("nama skill hanya huruf, angka, - dan _");
                }
                let dir = self.home.join("skills").join(name);
                if dir.join("SKILL.md").exists() {
                    bail!("skill '{name}' sudah ada");
                }
                let about = arg(args, "description")?.replace('\n', " ");
                fs::create_dir_all(&dir)?;
                let text = format!("---\ndescription: {about}\n---\n\n{}\n", arg(args, "body")?);
                fs::write(dir.join("SKILL.md"), text)?;
                format!("skill /{name} disimpan")
            }
            "skill_update" => {
                crate::hub::update(&self.home, arg(args, "name")?, arg(args, "description")?, arg(args, "body")?)?
            }
            "github_read" => github::run(root, args, false).await?,
            "github_write" => github::run(root, args, true).await?,
            "web_search" => web::search(self.search.as_ref(), arg(args, "query")?).await?,
            "web_fetch" => web::fetch(arg(args, "url")?).await?,
            "http_request" => web::request(args).await?,
            _ => assistant::run(&self.home, name, args)?,
        };
        Ok((text, None))
    }
}
