use anyhow::{bail, Result};
use std::{
    io::{self, Write},
    path::Path,
    sync::Arc,
};
use zero::{
    agent::Agent,
    computer,
    config::{self, Config, Profile, SearchConfig, TelegramConfig},
    daemon, eval,
    llm::HttpLlm,
    mcp, plugins, secrets,
    session::Session,
    telegram, tui,
};

const HELP: &str = "zero - agent 0

  zero                      buka TUI di folder ini
  zero run \"tugas\" [--yes]  jalankan satu tugas tanpa TUI
  zero eval <folder> --yes  jalankan kumpulan tugas uji
  zero setup [profil]       atur provider, model, dan API key
  zero setup-search         atur pencarian web
  zero setup-telegram       atur bot Telegram
  zero daemon               jadwal, pengingat, API lokal, bot
  zero telegram             bot Telegram saja
  zero iot [init|password]  daftar perangkat / contoh / password MQTT
  zero skills [list|install <folder|url> [--force]|audit <folder>|search <kata>|remove <nama>]
  zero orchestrate \"tujuan\"  pecah jadi tugas dan kerjakan (--yes: boleh shell)
  zero board [run|add|attach|show|retry|done|clear]
  zero group <a,b> \"topik\"   diskusi antar bot
  zero batch <in> <out>      banyak prompt, simpan trajectory (batch compress <in> <out>)
  zero pause | unpause       stop darurat semua proses
  zero projects              daftar project (pakai: --project <nama>)
  --instance <nama>          config, memori, dan sesi terpisah
  zero jobs [init|pause <n>|resume <n>]          daftar/buat contoh jadwal
  zero mcp [token <nama>]   daftar tool MCP / simpan token server HTTP
  zero plugins              daftar plugin
  zero doctor               periksa instalasi
  zero sessions             daftar sesi

  --mode <m>                manual | smart | yolo (off hanya lewat /security)
  --profile <nama>          pakai profil tertentu
  --resume <id>             lanjutkan sesi (TUI)
  --no-memory               jangan baca/tulis memori
  --yes                     setujui aksi biasa otomatis (berisiko tetap ditolak)";

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let (mut profile, mut resume, mut yes, mut no_memory) = (None, None, false, false);
    let mut mode: Option<String> = None;
    let mut force = false;
    let (mut instance, mut project) = (None, None);
    let mut words: Vec<String> = Vec::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--profile" => profile = args.next(),
            "--mode" => mode = args.next(),
            "--resume" => resume = args.next(),
            "--yes" => yes = true,
            "--force" => force = true,
            "--instance" => instance = args.next(),
            "--project" => project = args.next(),
            "--no-memory" => no_memory = true,
            "--version" | "-V" => {
                println!("zero {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            _ if a.starts_with("--") => bail!("opsi tidak dikenal: {a}\n\n{HELP}"),
            _ => words.push(a),
        }
    }
    // Harus sebelum apa pun membaca config::home().
    if let Some(name) = &instance {
        let dir = zero::orkestrasi::projects::instance_home(&config::home()?, name)?;
        std::env::set_var("ZERO_HOME", dir);
    }
    let mut folders = Vec::new();
    if let Some(name) = &project {
        let (first, rest) = zero::orkestrasi::projects::folders(&config::home()?, name)?;
        std::env::set_current_dir(first)?;
        folders = rest;
    }
    if zero::orkestrasi::cli::run(&words, profile.clone(), yes).await? {
        return Ok(());
    }
    let arg = words.get(1).map(String::as_str);
    match words.first().map(String::as_str) {
        None => {}
        Some("setup") => return setup(arg.unwrap_or("default")),
        Some("doctor") => return doctor().await,
        Some("setup-search") => return setup_search().await,
        Some("setup-telegram") => return setup_telegram(),
        Some("daemon") => return daemon::run(std::env::current_dir()?).await,
        Some("telegram") => {
            return telegram::serve(std::env::current_dir()?, Default::default()).await
        }
        Some("plugins") => {
            println!("{}", plugins::list(&config::home()?).join("\n"));
            return Ok(());
        }
        Some("iot") => {
            let home = config::home()?;
            match arg {
                Some("init") => {
                    let path = home.join("devices.toml");
                    if path.exists() {
                        bail!("{} sudah ada", path.display());
                    }
                    std::fs::create_dir_all(&home)?;
                    std::fs::write(&path, zero::iot::EXAMPLE)?;
                    println!("contoh dibuat: {}", path.display());
                }
                Some("password") => {
                    let pass = rpassword::prompt_password("Password MQTT (tidak tampil): ")?;
                    secrets::set("mqtt", &pass)?;
                    println!("tersimpan");
                }
                _ => println!("{}", zero::iot::load(&home)?.summary()),
            }
            return Ok(());
        }
        Some("skills") => {
            let home = config::home()?;
            let root = std::env::current_dir()?;
            let value = words.get(2).map(String::as_str).unwrap_or("");
            match arg {
                Some("install") => println!("{}", zero::hub::install(&home, value, force)?),
                Some("audit") => {
                    let found = zero::hub::audit(Path::new(value))?;
                    println!(
                        "{}",
                        if found.is_empty() {
                            "tidak ada temuan".into()
                        } else {
                            found.join("\n")
                        }
                    );
                }
                Some("remove") => println!("{}", zero::hub::archive(&home, value)?),
                _ => {
                    let needle = value.to_lowercase();
                    for s in zero::skills::discover(&home, &root) {
                        let line = format!("{}  {}", s.name, s.description);
                        if line.to_lowercase().contains(&needle) {
                            println!("{line}");
                        }
                    }
                }
            }
            return Ok(());
        }
        Some("jobs") => {
            let home = config::home()?;
            if matches!(arg, Some("pause" | "resume")) {
                let name = words.get(2).map(String::as_str).unwrap_or("");
                daemon::pause_job(&home, name, arg == Some("pause"))?;
                println!("tersimpan");
                return Ok(());
            }
            if arg == Some("init") && !home.join("jobs.toml").exists() {
                std::fs::create_dir_all(&home)?;
                std::fs::write(home.join("jobs.toml"), daemon::EXAMPLE)?;
            }
            println!("{}", home.join("jobs.toml").display());
            for j in daemon::jobs(&home)? {
                println!("- {}", j.name);
            }
            return Ok(());
        }
        Some("mcp") => {
            if arg == Some("token") {
                let name = words.get(2).map(String::as_str).unwrap_or("");
                if name.is_empty() {
                    bail!("zero mcp token <nama>");
                }
                let token = rpassword::prompt_password("Token (tidak tampil): ")?;
                return secrets::set(&format!("mcp-{name}"), token.trim());
            }
            let root = std::env::current_dir()?;
            let config = Config::load(&root)?;
            let mut client = mcp::Mcp::default();
            for note in client.connect(&config.mcp, &root).await {
                println!("{note}");
            }
            println!("{}", client.names().join("\n"));
            return Ok(());
        }
        Some("sessions") => {
            for (id, title) in Session::list(&config::home()?) {
                println!("{id}  {title}");
            }
            return Ok(());
        }
        Some("run") => {
            let task = words[1..].join(" ");
            if task.is_empty() {
                bail!("tugas kosong: zero run \"tugas\"");
            }
            let root = std::env::current_dir()?;
            let mut config = Config::load(&root)?;
            config.memory &= !no_memory;
            config.folders = folders.clone();
            if let Some(m) = &mode {
                config.approval = match zero::permission::Mode::parse(m) {
                    Some(m) if m != zero::permission::Mode::Off => m,
                    _ => {
                        bail!("--mode: manual, smart, atau yolo (off hanya lewat /security di TUI)")
                    }
                };
            }
            let profile = profile.unwrap_or_else(|| config.default_profile.clone());
            if !eval::headless(config, root, profile, task, yes).await? {
                std::process::exit(1);
            }
            return Ok(());
        }
        Some("eval") => {
            if !yes {
                bail!("eval menyetujui aksi otomatis (termasuk shell); tambahkan --yes");
            }
            return eval::run(Path::new(arg.unwrap_or("evals")), profile).await;
        }
        Some(other) => bail!("perintah tidak dikenal: {other}\n\n{HELP}"),
    }

    if Config::load_global()?.profiles.is_empty() {
        println!("Belum ada config, mulai setup.\n");
        setup("default")?;
    }
    let root = std::env::current_dir()?;
    let mut config = Config::load(&root)?;
    config.memory &= !no_memory;
    config.folders = folders.clone();
    if let Some(m) = &mode {
        config.approval = match zero::permission::Mode::parse(m) {
            Some(m) if m != zero::permission::Mode::Off => m,
            _ => bail!("--mode: manual, smart, atau yolo (off hanya lewat /security di TUI)"),
        };
    }
    let home = config::home()?;
    // Urutan: --profile > profil terakhir dari /model (kalau masih ada) > default_profile.
    let profile = profile
        .or_else(|| config::last_profile(&home).filter(|n| config.profiles.contains_key(n)))
        .unwrap_or_else(|| config.default_profile.clone());
    config.profile(&profile)?;
    if let Some((saved_profile, saved_model)) = config::last_model(&home) {
        if saved_profile == profile {
            if let Some(p) = config.profiles.get_mut(&profile) {
                p.model = saved_model;
            }
        }
    }
    let session = match resume {
        Some(id) => Session::load(&home, &id)?,
        None => Session::default(),
    };
    let llm = Arc::new(HttpLlm::new(config.request_timeout_secs)?);
    let theme = config.theme.clone();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let agent = Agent::new(
        config,
        llm,
        root.clone(),
        home.clone(),
        session,
        profile,
        tx,
    );
    tui::run(agent, rx, home, root, theme).await
}

fn ask(label: &str, default: &str) -> Result<String> {
    print!(
        "{label}{}: ",
        if default.is_empty() {
            String::new()
        } else {
            format!(" [{default}]")
        }
    );
    io::stdout().flush()?;
    let mut s = String::new();
    io::stdin().read_line(&mut s)?;
    let s = s.trim();
    Ok(if s.is_empty() {
        default.to_string()
    } else {
        s.to_string()
    })
}

fn setup_telegram() -> Result<()> {
    let mut cfg = Config::load_global()?;
    println!("Buat bot lewat @BotFather, lalu isi di bawah.");
    let token = rpassword::prompt_password("Token bot (tidak tampil, kosong = tetap): ")?;
    if !token.trim().is_empty() {
        secrets::set("telegram", token.trim())?;
    }
    println!("Belum tahu chat id? Kosongkan, jalankan `zero telegram`, kirim pesan ke bot, lihat id di layar.");
    let ids = ask("Chat id yang diizinkan (pisahkan koma)", "")?;
    let mut allowed_chats = Vec::new();
    for id in ids.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        allowed_chats.push(
            id.parse()
                .map_err(|_| anyhow::anyhow!("chat id salah: {id}"))?,
        );
    }
    cfg.telegram = Some(TelegramConfig { allowed_chats });
    cfg.save()?;
    println!("Tersimpan.");
    Ok(())
}

async fn setup_search() -> Result<()> {
    let mut cfg = Config::load_global()?;
    let provider = ask(
        "Provider pencarian (9router / model / tavily / brave / searxng)",
        "9router",
    )?
    .to_lowercase();
    if !["9router", "model", "tavily", "brave", "searxng"].contains(&provider.as_str()) {
        bail!("provider tidak dikenal: {provider}");
    }
    let router = provider == "9router" || provider == "model";
    let url = if router {
        Some(ask("Base URL 9Router", "http://localhost:20128/v1")?)
    } else if provider == "searxng" {
        Some(ask("URL SearXNG", "http://localhost:8080")?)
    } else {
        None
    };
    let secret = if router {
        "websearch-router"
    } else {
        "websearch"
    };
    if provider != "searxng" {
        let key = rpassword::prompt_password("API key (tidak tampil, kosong = tetap/tanpa): ")?;
        if !key.trim().is_empty() {
            secrets::set(secret, key.trim())?;
        }
    }
    let mut model = None;
    if let (true, Some(base)) = (router, &url) {
        let path = if provider == "9router" {
            "models/web"
        } else {
            "models"
        };
        let mut req = reqwest::Client::new()
            .get(format!("{}/{path}", base.trim_end_matches('/')))
            .timeout(std::time::Duration::from_secs(15));
        if let Some(key) = secrets::get(secret) {
            req = req.bearer_auth(key);
        }
        let listed = match req.send().await {
            Ok(r) => r.json::<serde_json::Value>().await.ok(),
            Err(e) => {
                println!("tidak bisa mengambil daftar model: {e}");
                None
            }
        };
        let ids: Vec<&str> = listed
            .as_ref()
            .and_then(|v| v["data"].as_array())
            .into_iter()
            .flatten()
            .filter(|m| provider == "model" || m["kind"] == "webSearch")
            .filter_map(|m| m["id"].as_str())
            .collect();
        println!(
            "Tersedia: {}",
            if ids.is_empty() {
                "(tidak ada)".into()
            } else {
                ids.join(", ")
            }
        );
        let chosen = ask("Model/provider pencarian", "")?;
        if chosen.is_empty() {
            bail!("wajib diisi");
        }
        model = Some(chosen);
    }
    cfg.search = Some(SearchConfig {
        provider,
        url,
        model,
    });
    cfg.save()?;
    println!("Pencarian web tersimpan. Coba: zero run \"cari berita terbaru Rust\" --yes");
    Ok(())
}

fn setup(name: &str) -> Result<()> {
    let mut cfg = Config::load_global()?;
    let old = cfg.profiles.get(name).cloned();
    let base_url = ask(
        "Base URL",
        old.as_ref()
            .map_or("https://api.openai.com/v1", |p| p.base_url.as_str()),
    )?;
    let model = ask("Model", old.as_ref().map_or("", |p| p.model.as_str()))?;
    if model.is_empty() {
        bail!("model wajib diisi");
    }
    if base_url.starts_with("http://")
        && !base_url.contains("localhost")
        && !base_url.contains("127.0.0.1")
    {
        println!("PERINGATAN: http:// mengirim API key tanpa enkripsi.");
    }
    let price_input = ask("Harga input USD per 1 juta token (boleh kosong)", "")?
        .parse()
        .ok();
    let price_output = ask("Harga output USD per 1 juta token (boleh kosong)", "")?
        .parse()
        .ok();
    let context_window = ask(
        "Ukuran konteks model dalam token (boleh kosong = 128000)",
        "",
    )?
    .parse()
    .ok()
    .or_else(|| old.as_ref().and_then(|p| p.context_window));
    let key = rpassword::prompt_password("API key (tidak tampil, kosong = tetap): ")?;
    if !key.trim().is_empty() {
        secrets::set(name, key.trim())?;
    }
    let profile = Profile {
        base_url,
        model,
        price_input,
        price_output,
        context_window,
        fallback: old.as_ref().and_then(|p| p.fallback.clone()),
        temperature: old.as_ref().and_then(|p| p.temperature),
        max_tokens: old.as_ref().and_then(|p| p.max_tokens),
        stream_usage: old.as_ref().map_or(true, |p| p.stream_usage),
    };
    if cfg.profiles.is_empty() {
        cfg.default_profile = name.to_string();
    }
    cfg.profiles.insert(name.to_string(), profile);
    cfg.save()?;
    println!("Tersimpan di {}", config::path()?.display());
    Ok(())
}

async fn doctor() -> Result<()> {
    let cfg = Config::load(&std::env::current_dir()?)?;
    println!("config : {}", config::path()?.display());
    println!("data   : {}", config::home()?.display());
    let shell = if cfg!(windows) {
        "powershell.exe"
    } else {
        "sh"
    };
    let ok = std::process::Command::new(shell)
        .args(if cfg!(windows) {
            ["-Command", "exit 0"]
        } else {
            ["-c", "exit 0"]
        })
        .status()
        .is_ok_and(|s| s.success());
    println!("shell  : {shell} {}", if ok { "OK" } else { "GAGAL" });
    let cua = if computer::default_server().is_some() {
        "ada"
    } else {
        "belum terpasang"
    };
    println!("cua    : {cua}");
    for program in ["pio", "arduino-cli"] {
        let found = zero::lsp::find_program(program).is_some();
        println!(
            "{program} : {}",
            if found { "ada" } else { "belum terpasang" }
        );
    }
    if cfg.profiles.is_empty() {
        println!("profil : belum ada (zero setup)");
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()?;
    for (name, p) in &cfg.profiles {
        let key = secrets::keys(name).into_iter().next();
        let mut req = client.get(format!("{}/models", p.base_url.trim_end_matches('/')));
        if let Some(k) = &key {
            req = req.bearer_auth(k);
        }
        let api = match req.send().await {
            Ok(r) => format!("HTTP {}", r.status()),
            Err(e) => format!("GAGAL: {e}"),
        };
        let has = if key.is_some() { "ada" } else { "TIDAK ADA" };
        println!("profil : {name} · {} · key {has} · /models {api}", p.model);
    }
    Ok(())
}
