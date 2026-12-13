//! Tool buatan sendiri (toolhub lokal): ~/.zero/tools/<nama>/tool.toml.
//! Folder dibaca ulang setiap permintaan ke model, jadi tool baru langsung aktif tanpa restart (hot reload).
//! Tool dipanggil sebagai `x_<nama>`: program dijalankan tanpa shell, argumen JSON lewat stdin, hasil dari stdout.
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncWriteExt, process::Command};

pub const PREFIX: &str = "x_";
const META: &[&str] = &["tool_create", "tool_list", "tool_remove"];
const MAX_CODE: usize = 100_000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Param {
    /// string | number | integer | boolean
    pub r#type: String,
    pub description: String,
    pub required: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Spec {
    pub description: String,
    /// Program dan argumen. `{dir}` diganti folder tool.
    pub command: Vec<String>,
    pub timeout_secs: u64,
    pub params: BTreeMap<String, Param>,
}

pub struct Custom {
    pub name: String,
    pub dir: PathBuf,
    pub spec: Spec,
}

pub fn handles(name: &str) -> bool {
    name.starts_with(PREFIX) || META.contains(&name)
}

/// Pemanggilan yang berbahaya kalau konteks sudah tercemar isi web.
pub fn risky(name: &str, web_seen: bool) -> bool {
    web_seen && (name == "tool_create" || name.starts_with(PREFIX))
}

pub fn root(home: &Path) -> PathBuf {
    home.join("tools")
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn valid_param(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn read_spec(dir: &Path) -> Result<Spec> {
    let text = fs::read_to_string(dir.join("tool.toml")).context("tool.toml tidak ada")?;
    let spec: Spec = toml::from_str(&text).context("tool.toml rusak")?;
    if spec.command.is_empty() {
        bail!("command kosong");
    }
    for (k, p) in &spec.params {
        if !valid_param(k) {
            bail!("nama parameter tidak valid: {k}");
        }
        if !matches!(
            p.r#type.as_str(),
            "" | "string" | "number" | "integer" | "boolean"
        ) {
            bail!("tipe parameter {k} tidak dikenal: {}", p.r#type);
        }
    }
    Ok(spec)
}

/// (tool yang valid, pesan untuk yang rusak).
pub fn load(home: &Path) -> (Vec<Custom>, Vec<String>) {
    let (mut ok, mut bad) = (Vec::new(), Vec::new());
    let mut dirs: Vec<PathBuf> = fs::read_dir(root(home))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for dir in dirs {
        let name = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if !valid_name(&name) {
            bad.push(format!("{name}: nama folder tidak valid"));
            continue;
        }
        match read_spec(&dir) {
            Ok(spec) => ok.push(Custom { name, dir, spec }),
            Err(e) => bad.push(format!("{name}: {e:#}")),
        }
    }
    (ok, bad)
}

fn tool(name: &str, description: &str, props: Value, required: &[&str]) -> Value {
    json!({"type": "function", "function": {"name": name, "description": description,
        "parameters": {"type": "object", "properties": props, "required": required}}})
}

pub fn schemas(home: &Path) -> Vec<Value> {
    let s = json!({"type": "string"});
    let mut all = vec![
        tool(
            "tool_create",
            "Buat tool baru milik user, langsung aktif sebagai x_<name>. Skrip membaca argumen JSON dari stdin dan \
             menulis hasil ke stdout (exit code selain 0 = error). Tawarkan atau jelaskan ke user dulu. \
             language: python, node, powershell, atau sh. params: objek nama parameter -> deskripsi (semua wajib string).",
            json!({"name": s, "description": s, "language": s, "code": s, "params": {"type": "object"},
                   "timeout_secs": {"type": "integer"}, "overwrite": {"type": "boolean"}}),
            &["name", "description", "language", "code"],
        ),
        tool("tool_list", "Daftar tool buatan user dan statusnya.", json!({}), &[]),
        tool("tool_remove", "Hapus tool buatan user.", json!({"name": s}), &["name"]),
    ];
    for c in load(home).0 {
        let mut props = serde_json::Map::new();
        let mut required = Vec::new();
        for (k, p) in &c.spec.params {
            let ty = if p.r#type.is_empty() {
                "string"
            } else {
                p.r#type.as_str()
            };
            props.insert(k.clone(), json!({"type": ty, "description": p.description}));
            if p.required {
                required.push(k.as_str());
            }
        }
        let desc = format!("{} (tool buatan user)", c.spec.description);
        all.push(tool(
            &format!("{PREFIX}{}", c.name),
            &desc,
            Value::Object(props),
            &required,
        ));
    }
    all
}

fn arg<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args[key]
        .as_str()
        .ok_or_else(|| anyhow!("argumen '{key}' wajib berupa string"))
}

fn python() -> &'static str {
    if cfg!(windows) {
        "python"
    } else {
        "python3"
    }
}

/// (nama file skrip, command dengan {dir}).
fn runner(language: &str) -> Result<(&'static str, Vec<String>)> {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    Ok(match language {
        "python" => ("run.py", v(&[python(), "{dir}/run.py"])),
        "node" => ("run.js", v(&["node", "{dir}/run.js"])),
        "powershell" => (
            "run.ps1",
            v(&[
                "powershell",
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                "{dir}/run.ps1",
            ]),
        ),
        "sh" => ("run.sh", v(&["sh", "{dir}/run.sh"])),
        other => bail!("language '{other}' tidak didukung: python, node, powershell, sh"),
    })
}

fn create(home: &Path, args: &Value) -> Result<String> {
    let name = arg(args, "name")?;
    if !valid_name(name) {
        bail!("nama tool hanya huruf, angka, - dan _ (maks 40)");
    }
    let code = arg(args, "code")?;
    if code.len() > MAX_CODE {
        bail!("kode lebih dari 100 KB");
    }
    let (file, command) = runner(arg(args, "language")?)?;
    let mut params = BTreeMap::new();
    for (k, v) in args["params"].as_object().into_iter().flatten() {
        if !valid_param(k) {
            bail!("nama parameter tidak valid: {k}");
        }
        let description = v.as_str().unwrap_or("").to_string();
        params.insert(
            k.clone(),
            Param {
                r#type: "string".into(),
                description,
                required: true,
            },
        );
    }
    let spec = Spec {
        description: arg(args, "description")?.chars().take(300).collect(),
        command,
        timeout_secs: args["timeout_secs"].as_u64().unwrap_or(60).clamp(1, 600),
        params,
    };
    let dir = root(home).join(name);
    if dir.exists() && args["overwrite"].as_bool() != Some(true) {
        bail!("tool '{name}' sudah ada; pakai overwrite=true untuk menimpa");
    }
    fs::create_dir_all(&dir)?;
    fs::write(dir.join(file), code)?;
    fs::write(dir.join("tool.toml"), toml::to_string_pretty(&spec)?)?;
    Ok(format!(
        "tool x_{name} dibuat di {} dan langsung aktif",
        dir.display()
    ))
}

fn list(home: &Path) -> String {
    let (ok, bad) = load(home);
    let mut lines: Vec<String> = ok
        .iter()
        .map(|c| {
            let params: Vec<&str> = c.spec.params.keys().map(String::as_str).collect();
            format!(
                "x_{}  {}  ({})",
                c.name,
                c.spec.description,
                params.join(", ")
            )
        })
        .collect();
    lines.extend(bad.into_iter().map(|b| format!("RUSAK {b}")));
    if lines.is_empty() {
        format!("belum ada tool buatan. Folder: {}", root(home).display())
    } else {
        lines.join("\n")
    }
}

pub fn remove(home: &Path, name: &str) -> Result<String> {
    if !valid_name(name) {
        bail!("nama tool tidak valid");
    }
    let dir = root(home).join(name);
    if !dir.is_dir() {
        bail!("tool '{name}' tidak ada");
    }
    fs::remove_dir_all(&dir)?;
    Ok(format!("tool {name} dihapus"))
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let (src, dst) = (entry.path(), to.join(&name));
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_dir(&src, &dst)?;
        } else if kind.is_file() {
            fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// Pasang tool dari folder lokal atau repo git (toolhub). Folder harus berisi tool.toml.
pub async fn install(home: &Path, source: &str) -> Result<String> {
    let is_git = source.starts_with("http://")
        || source.starts_with("https://")
        || source.starts_with("git@")
        || source.ends_with(".git");
    let (dir, tmp) = if is_git {
        let tmp = std::env::temp_dir().join(format!("zero-tool-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let out = Command::new("git")
            .args(["clone", "--depth", "1", "--", source])
            .arg(&tmp)
            .output()
            .await
            .context("git tidak bisa dijalankan")?;
        if !out.status.success() {
            bail!(
                "git clone gagal: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        (tmp.clone(), Some(tmp))
    } else {
        (PathBuf::from(source), None)
    };
    let result = (|| -> Result<String> {
        if !dir.join("tool.toml").is_file() {
            bail!("tidak ada tool.toml di {}", dir.display());
        }
        read_spec(&dir)?;
        let raw = match &tmp {
            Some(_) => source
                .trim_end_matches(".git")
                .trim_end_matches('/')
                .rsplit(['/', ':'])
                .next()
                .unwrap_or("")
                .to_string(),
            None => dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        };
        let name = raw.trim_start_matches("zero-tool-").to_string();
        if !valid_name(&name) {
            bail!("nama tool '{name}' tidak valid");
        }
        let dest = root(home).join(&name);
        if dest.exists() {
            bail!("tool '{name}' sudah ada; hapus dulu dengan /tools remove {name}");
        }
        copy_dir(&dir, &dest)?;
        let spec = read_spec(&dest)?;
        Ok(format!(
            "tool x_{name} terpasang dari {source}\nperintah: {}\nBaca isinya dulu di {} sebelum dipakai.",
            spec.command.join(" "),
            dest.display()
        ))
    })();
    if let Some(t) = tmp {
        let _ = fs::remove_dir_all(t);
    }
    result
}

fn check_args(spec: &Spec, args: &Value) -> Result<()> {
    for (k, p) in &spec.params {
        if p.required && args.get(k).map_or(true, Value::is_null) {
            bail!("parameter '{k}' wajib");
        }
    }
    Ok(())
}

pub async fn run(home: &Path, workdir: &Path, name: &str, args: &Value) -> Result<String> {
    match name {
        "tool_create" => return create(home, args),
        "tool_list" => return Ok(list(home)),
        "tool_remove" => return remove(home, arg(args, "name")?),
        _ => {}
    }
    let short = name
        .strip_prefix(PREFIX)
        .ok_or_else(|| anyhow!("bukan tool buatan: {name}"))?;
    let c = load(home)
        .0
        .into_iter()
        .find(|c| c.name == short)
        .ok_or_else(|| anyhow!("tool {name} tidak ada"))?;
    check_args(&c.spec, args)?;
    let dir = c.dir.display().to_string();
    let parts: Vec<String> = c
        .spec
        .command
        .iter()
        .map(|p| p.replace("{dir}", &dir))
        .collect();
    let mut child = Command::new(&parts[0])
        .args(&parts[1..])
        .current_dir(workdir)
        .env("ZERO_TOOL_DIR", &dir)
        .env("ZERO_WORKDIR", workdir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("gagal menjalankan {}", parts[0]))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(args.to_string().as_bytes()).await;
    }
    let secs = if c.spec.timeout_secs == 0 {
        60
    } else {
        c.spec.timeout_secs.min(600)
    };
    let out = match tokio::time::timeout(Duration::from_secs(secs), child.wait_with_output()).await
    {
        Ok(r) => r?,
        Err(_) => bail!("melewati batas {secs} detik"),
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        bail!(
            "exit {}\n{}{}",
            out.status.code().unwrap_or(-1),
            stdout,
            stderr
        );
    }
    Ok(if stderr.trim().is_empty() {
        stdout.into_owned()
    } else {
        format!("{stdout}\n[stderr]\n{stderr}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zero-custom-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[tokio::test]
    async fn create_hot_reload_run_remove() {
        let h = home("hot");
        assert!(schemas(&h)
            .iter()
            .all(|t| !t["function"]["name"].as_str().unwrap().starts_with(PREFIX)));
        let args = json!({"name": "halo", "description": "sapa", "language": "sh",
            "code": "cat >/dev/null; echo halo", "params": {"nama": "nama orang"}});
        create(&h, &args).unwrap();
        // Langsung muncul tanpa restart.
        let names: Vec<String> = schemas(&h)
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap().to_string())
            .collect();
        assert!(names.contains(&"x_halo".to_string()));
        if cfg!(unix) {
            let out = run(&h, &h, "x_halo", &json!({"nama": "a"})).await.unwrap();
            assert_eq!(out.trim(), "halo");
            assert!(
                run(&h, &h, "x_halo", &json!({})).await.is_err(),
                "parameter wajib dicek"
            );
        }
        assert!(
            create(&h, &args).is_err(),
            "tanpa overwrite tidak boleh menimpa"
        );
        remove(&h, "halo").unwrap();
        assert!(load(&h).0.is_empty());
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn rejects_bad_names() {
        let h = home("bad");
        for bad in ["../x", "a b", "", "a/b"] {
            let args = json!({"name": bad, "description": "d", "language": "sh", "code": "x"});
            assert!(create(&h, &args).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn install_from_folder() {
        let h = home("inst");
        let src = std::env::temp_dir()
            .join(format!("zero-src-{}", std::process::id()))
            .join("alat");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("tool.toml"),
            "description = \"x\"\ncommand = [\"sh\", \"{dir}/run.sh\"]\n",
        )
        .unwrap();
        fs::write(src.join("run.sh"), "echo ok").unwrap();
        install(&h, src.to_str().unwrap()).await.unwrap();
        assert_eq!(load(&h).0.len(), 1);
        assert!(install(&h, src.to_str().unwrap()).await.is_err());
        let _ = fs::remove_dir_all(&h);
        let _ = fs::remove_dir_all(src.parent().unwrap());
    }
}
