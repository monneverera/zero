//! Jalankan satu giliran tanpa orang di depan layar (daemon, API, Telegram).
use crate::{
    agent::{Agent, Answer, Control, Event},
    config::{self, Config},
    llm::HttpLlm,
    orkestrasi::paused,
    permission::safe_edit,
    session::Session,
};
use anyhow::Result;
use std::{path::PathBuf, sync::Arc, time::{Duration, Instant}};
use tokio_util::sync::CancellationToken;

pub struct Done {
    pub ok: bool,
    pub output: String,
    pub session: Session,
}

/// Aksi yang butuh izin hanya lolos kalau nama tool ada di `allow` dan tidak berisiko.
pub async fn run(root: PathBuf, profile: Option<String>, session: Session, prompt: String, allow: Vec<String>) -> Result<Done> {
    run_with(root, profile, session, prompt, allow, CancellationToken::new(), None).await
}

/// `max_steps`: batas langkah untuk giliran ini (dari orchestrator); None = config.
pub async fn run_with(
    root: PathBuf,
    profile: Option<String>,
    session: Session,
    prompt: String,
    allow: Vec<String>,
    cancel: CancellationToken,
    max_steps: Option<usize>,
) -> Result<Done> {
    let mut config = Config::load(&root)?;
    if let Some(n) = max_steps {
        // Project sudah boleh memperketat; orchestrator hanya boleh lebih ketat lagi.
        config.max_steps = config.max_steps.min(n.max(1));
    }
    let profile = profile.unwrap_or_else(|| config.default_profile.clone());
    config.profile(&profile)?;
    let llm = Arc::new(HttpLlm::new(config.request_timeout_secs)?);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut agent = Agent::new(config, llm, root, config::home()?, session, profile, tx);
    agent.set_unattended();
    let home = config::home()?;
    let worker = tokio::spawn(async move {
        let ctl = Control { cancel: cancel.clone(), ..Control::default() };
        // Batas 15 menit, dan stop darurat.
        let limit = tokio::spawn(async move {
            let end = Instant::now() + Duration::from_secs(900);
            while Instant::now() < end && !paused(&home) && !cancel.is_cancelled() {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            cancel.cancel();
        });
        let ok = agent.run_turn(prompt, &ctl).await;
        limit.abort();
        agent.shutdown().await;
        (ok, agent.into_session())
    });
    let mut output = String::new();
    let mut notes = String::new();
    while let Some(event) = rx.recv().await {
        match event {
            Event::Delta(t) => output.push_str(&t),
            // Chain of thought bukan bagian jawaban; simpan sebagai catatan.
            Event::Thought(t) => notes.push_str(&format!("· berpikir: {t}\n")),
            Event::Tool(_) if !output.is_empty() && !output.ends_with('\n') => output.push('\n'),
            Event::Notice(t) => notes.push_str(&format!("· {t}\n")),
            Event::Mcp(v) => v.iter().for_each(|t| notes.push_str(&format!("· {t}\n"))),
            Event::Approval { title, risky, reply, .. } => {
                let name = title.split_whitespace().next().unwrap_or("");
                // Edit otomatis tidak boleh menyentuh .git atau .zero.
                let path = title.split_once(' ').map_or("", |(_, p)| p);
                let edit = matches!(name, "write_file" | "edit_file");
                let safe = !edit || (path.chars().count() < 100 && safe_edit(name, path));
                let ok = !risky && safe && allow.iter().any(|a| a == name);
                if !ok {
                    notes.push_str(&format!("· ditolak (tidak ada di allow): {title}\n"));
                }
                let _ = reply.send(if ok { Answer::Once } else { Answer::Reject });
            }
            _ => {}
        }
    }
    let (ok, session) = worker.await?;
    if !ok || output.is_empty() {
        output.push_str(&format!("\n{notes}"));
    }
    Ok(Done { ok, output: output.trim().to_string(), session })
}
