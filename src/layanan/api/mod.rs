//! API lokal untuk frontend Next: satu server HTTP di `127.0.0.1:api_port`
//! yang membungkus sesi agent, streaming SSE, persetujuan tool, model selector,
//! pembatalan, dan lampiran.
//!
//! Jalankan dengan `zero api` (folder kerja = folder aktif), token di
//! `~/.zero/api_token`.
pub mod chat;
pub mod http;
pub mod router;
pub mod sse;
pub mod state;

use crate::config;
use anyhow::{Context, Result};
use router::Api;
use std::{path::PathBuf, sync::Arc};
use tokio::net::TcpListener;

/// Nyalakan server API dan tunggu sampai proses dimatikan.
pub async fn run(root: PathBuf) -> Result<()> {
    let home = config::home()?;
    let cfg = config::Config::load(&root)?;
    let port = router::port(&cfg);
    let token = crate::daemon::api_token(&home)?;
    let listener = bind(port).await?;
    let chats = Arc::new(state::Chats::default());
    let api = Arc::new(Api { root: root.clone(), home: home.clone(), token: token.clone(), chats: chats.clone() });
    println!(
        "api aktif. http://127.0.0.1:{port} (token di {}, folder kerja {})",
        home.join("api_token").display(),
        root.display()
    );
    // Ctrl+C: hentikan worker lalu keluar.
    let chats_for_signal = chats.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            chats_for_signal.stop_all().await;
            std::process::exit(0);
        }
    });
    loop {
        let (stream, _) = listener.accept().await.context("gagal menerima koneksi")?;
        let api = api.clone();
        tokio::spawn(async move { api.handle(stream).await });
    }
}

/// Bind port; kalau dipakai proses lain, naik ke port berikutnya (maks 20).
async fn bind(port: u16) -> Result<TcpListener> {
    let mut p = port;
    for _ in 0..20 {
        match TcpListener::bind(("127.0.0.1", p)).await {
            Ok(l) => return Ok(l),
            Err(_) => p += 1,
        }
    }
    anyhow::bail!("tidak ada port kosong di {port}..{}", port + 20)
}
