//! Subperintah CLI untuk T12.
use super::{
    batch,
    board::{Board, Lock, Status},
    bots, orchestrator, projects, set_paused,
};
use crate::config;
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

fn print(text: String) {
    println!("{text}");
}

/// `true` kalau `words` adalah perintah T12.
pub async fn run(words: &[String], profile: Option<String>, yes: bool) -> Result<bool> {
    let word = |i: usize| words.get(i).map(String::as_str).unwrap_or("");
    let rest = |i: usize| words.iter().skip(i).cloned().collect::<Vec<_>>().join(" ");
    let home = config::home()?;
    let root = std::env::current_dir()?;
    let cancel = CancellationToken::new();
    let stopper = cancel.clone();
    let interrupt = tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            stopper.cancel();
        }
    });
    let opts = orchestrator::Options {
        root: root.clone(),
        home: home.clone(),
        profile: profile.clone(),
        shell: yes,
    };
    let handled = match word(0) {
        "pause" | "unpause" => {
            let on = word(0) == "pause";
            set_paused(&home, on)?;
            println!(
                "{}",
                if on {
                    "stop darurat AKTIF: tool, job, dan worker berhenti"
                } else {
                    "stop darurat dicabut"
                }
            );
            true
        }
        "orchestrate" => {
            if rest(1).is_empty() {
                bail!("zero orchestrate \"tujuan\" [--yes]");
            }
            println!(
                "{}",
                orchestrator::run(&opts, &rest(1), &cancel, &print).await?
            );
            true
        }
        "board" => {
            board(&home, &opts, words, &cancel).await?;
            true
        }
        "group" => {
            if word(1).is_empty() {
                println!(
                    "bot: {}\nzero group <bot1,bot2> \"topik\"",
                    bots::list(&home)?
                );
            } else {
                bots::group(&root, &home, word(1), &rest(2), &cancel, &print).await?;
            }
            true
        }
        "batch" => {
            if word(1) == "compress" {
                batch::compress(Path::new(word(2)), Path::new(word(3)))?;
            } else if word(2).is_empty() {
                bail!("zero batch <input.jsonl> <output.jsonl> [--yes] | zero batch compress <in> <out>");
            } else {
                batch::run(&root, profile, Path::new(word(1)), Path::new(word(2)), yes).await?;
            }
            true
        }
        "projects" => {
            println!("{}", projects::list(&home)?);
            true
        }
        _ => false,
    };
    interrupt.abort();
    Ok(handled)
}

async fn board(
    home: &Path,
    opts: &orchestrator::Options,
    words: &[String],
    cancel: &CancellationToken,
) -> Result<()> {
    let word = |i: usize| words.get(i).map(String::as_str).unwrap_or("");
    let id = || word(2).trim_start_matches('#').parse::<u32>();
    if word(1) == "run" {
        let goal = "selesaikan tugas-tugas di papan";
        println!("{}", orchestrator::work(opts, goal, cancel, &print).await?);
        return Ok(());
    }
    if word(1).is_empty() {
        println!("{}", Board::load(home)?.render());
        return Ok(());
    }
    let _lock = Lock::acquire(home)?;
    let mut board = Board::load(home)?;
    match word(1) {
        // zero board add "judul" ["detail"] [1,2]
        "add" => {
            let deps = word(4)
                .split(',')
                .filter(|s| !s.is_empty())
                .map(str::parse)
                .collect::<Result<_, _>>()?;
            println!("#{}", board.add(word(2), word(3), deps, true)?);
        }
        "attach" => {
            let file: PathBuf = std::fs::canonicalize(word(3))?;
            board.get_mut(id()?)?.attachments.push(file);
        }
        "retry" => {
            let task = board.get_mut(id()?)?;
            task.status = Status::Todo;
            task.attempts = 0;
        }
        "show" => println!("{:#?}", board.get_mut(id()?)?),
        "done" => board.get_mut(id()?)?.status = Status::Done,
        "clear" => board.tasks.clear(),
        _ => bail!("zero board [run|add|attach|show|retry|done|clear]"),
    }
    board.save(home)?;
    Ok(())
}
