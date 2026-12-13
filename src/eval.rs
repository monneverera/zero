//! Kumpulan tugas uji: salin ke folder sementara, jalankan agent, periksa hasilnya.
use crate::{
    agent::{Agent, Answer, Control, Event},
    config::{self, Config},
    llm::HttpLlm,
    session::{now_ms, Session},
    tools::{build_shell, kill_tree},
};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

/// Jalankan satu tugas tanpa TUI. `yes` menyetujui aksi biasa; aksi berisiko selalu ditolak.
pub async fn headless(
    config: Config,
    root: PathBuf,
    profile: String,
    task: String,
    yes: bool,
) -> Result<bool> {
    config.profile(&profile)?;
    let llm = Arc::new(HttpLlm::new(config.request_timeout_secs)?);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut agent = Agent::new(
        config,
        llm,
        root,
        config::home()?,
        Session::default(),
        profile,
        tx,
    );
    // Headless: persetujuan hanya lewat --yes, mode longgar tidak dipakai.
    agent.set_mode(crate::permission::Mode::Manual);
    let ctl = Arc::new(Control::default());
    let stop = ctl.clone();
    let interrupt = tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            stop.cancel.cancel();
        }
    });
    let worker = tokio::spawn(async move {
        let ok = agent.run_user_turn(task, &ctl).await;
        agent.shutdown().await;
        ok
    });
    while let Some(event) = rx.recv().await {
        match event {
            Event::Delta(t) => {
                print!("{t}");
                std::io::stdout().flush()?;
            }
            Event::Tool(t) => println!("\n● {t}"),
            Event::Notice(t) => println!("\n· {t}"),
            Event::Approval {
                title,
                risky,
                reply,
                ..
            } => {
                let allow = yes && !risky;
                if !allow {
                    println!(
                        "\n· ditolak otomatis: {title}{}",
                        if yes { " (berisiko)" } else { " (pakai --yes)" }
                    );
                }
                let _ = reply.send(if allow { Answer::Once } else { Answer::Reject });
            }
            _ => {}
        }
    }
    interrupt.abort();
    println!();
    Ok(worker.await?)
}

#[derive(Deserialize)]
struct Task {
    prompt: String,
    /// Perintah yang harus keluar dengan kode 0.
    check: Option<String>,
    expect_file: Option<String>,
    expect_contains: Option<String>,
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if entry.file_type()?.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

async fn passes(task: &Task, dir: &Path) -> bool {
    if let Some(file) = &task.expect_file {
        let Ok(text) = fs::read_to_string(dir.join(file)) else {
            return false;
        };
        if task
            .expect_contains
            .as_ref()
            .is_some_and(|want| !text.contains(want))
        {
            return false;
        }
    }
    let Some(command) = &task.check else {
        return true;
    };
    let mut cmd = build_shell(command, Some("cmd"));
    cmd.current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let Ok(mut child) = cmd.spawn() else {
        return false;
    };
    match tokio::time::timeout(Duration::from_secs(600), child.wait()).await {
        Ok(status) => status.is_ok_and(|s| s.success()),
        Err(_) => {
            if let Some(pid) = child.id() {
                kill_tree(pid).await;
            }
            false
        }
    }
}

pub async fn run(dir: &Path, profile: Option<String>) -> Result<()> {
    let mut config = Config::load_global()?;
    // Tanpa memori supaya hasil uji bisa diulang.
    config.memory = false;
    config.computer = false;
    let profile = profile.unwrap_or_else(|| config.default_profile.clone());
    let mut cases: Vec<PathBuf> = fs::read_dir(dir)
        .with_context(|| format!("folder eval tidak ada: {}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("task.toml").is_file())
        .collect();
    cases.sort();
    if cases.is_empty() {
        bail!("tidak ada tugas (subfolder berisi task.toml)");
    }
    let mut results = Vec::new();
    for case in &cases {
        let name = case
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let task: Task = toml::from_str(&fs::read_to_string(case.join("task.toml"))?)?;
        let work = std::env::temp_dir().join(format!("zero-eval-{}", now_ms()));
        fs::create_dir_all(&work)?;
        if case.join("files").is_dir() {
            copy_dir(&case.join("files"), &work)?;
        }
        println!("=== {name} ({})", work.display());
        let started = std::time::Instant::now();
        let finished = headless(
            config.clone(),
            work.clone(),
            profile.clone(),
            task.prompt.clone(),
            true,
        )
        .await?;
        let ok = finished && passes(&task, &work).await;
        results.push((name, ok, started.elapsed().as_secs()));
    }
    println!();
    for (name, ok, secs) in &results {
        println!("{}  {name}  ({secs}s)", if *ok { "LOLOS" } else { "GAGAL" });
    }
    println!(
        "{}/{} lolos",
        results.iter().filter(|r| r.1).count(),
        results.len()
    );
    Ok(())
}
