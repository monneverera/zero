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
use anyhow::Result;
use router::Api;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
};
use std::net::TcpListener as StdListener;
use tokio::{net::TcpListener, task::AbortHandle};

/// Server API yang sedang hidup di proses ini (dipakai CLI, TUI, dan /server).
/// Disimpan sekali agar `zero --server` dan `/server on` tidak membuka listener ganda.
static SERVER: OnceLock<Mutex<Option<Live>>> = OnceLock::new();

/// Info server yang sudah menyala.
#[derive(Clone, Debug)]
pub struct ServerInfo {
    pub port: u16,
    pub root: PathBuf,
}

/// Server hidup: info yang ditampilkan + pegangan untuk menghentikan listener.
struct Live {
    info: ServerInfo,
    task: AbortHandle,
}

fn slot() -> &'static Mutex<Option<Live>> {
    SERVER.get_or_init(|| Mutex::new(None))
}

/// Server yang sedang jalan (None kalau belum menyala).
pub fn current() -> Option<ServerInfo> {
    slot().lock().ok().and_then(|g| g.as_ref().map(|l| l.info.clone()))
}

/// Nyalakan server API di latar belakang lalu kembalikan infonya.
/// Kalau sudah menyala, kembalikan yang lama (port dan folder kerja tetap).
pub async fn start(root: PathBuf) -> Result<ServerInfo> {
    if let Some(info) = current() {
        return Ok(info);
    }
    let home = config::home()?;
    let cfg = config::Config::load(&root)?;
    let port = router::port(&cfg);
    let token = crate::daemon::api_token(&home)?;
    let listener = bind(port).await?;
    let port = listener.local_addr()?.port();
    let chats = Arc::new(state::Chats::default());
    let api = Arc::new(Api { root: root.clone(), home, token, chats });
    let task = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let api = api.clone();
            tokio::spawn(async move { api.handle(stream).await });
        }
    });
    let info = ServerInfo { port, root };
    if let Ok(mut g) = slot().lock() {
        *g = Some(Live { info: info.clone(), task: task.abort_handle() });
    }
    Ok(info)
}

/// Versi sinkron untuk pemanggil yang sudah di dalam runtime async (mis. TUI):
/// port dibuka tanpa menunggu, lalu listener diserahkan ke runtime yang aktif.
pub fn start_blocking(root: PathBuf) -> Result<ServerInfo> {
    if let Some(info) = current() {
        return Ok(info);
    }
    let home = config::home()?;
    let cfg = config::Config::load(&root)?;
    let port = router::port(&cfg);
    let token = crate::daemon::api_token(&home)?;
    let std_listener = bind_std(port)?;
    let port = std_listener.local_addr()?.port();
    let chats = Arc::new(state::Chats::default());
    let api = Arc::new(Api { root: root.clone(), home, token, chats });
    let handle = tokio::runtime::Handle::try_current().map_err(|_| anyhow::anyhow!("butuh runtime async aktif"))?;
    let serve = handle.spawn(serve(api, std_listener));
    let info = ServerInfo { port, root };
    if let Ok(mut g) = slot().lock() {
        *g = Some(Live { info: info.clone(), task: serve.abort_handle() });
    }
    Ok(info)
}

/// Buka port secara sinkron (mencoba port berikutnya kalau dipakai), non-blocking
/// supaya bisa dipakai runtime tokio.
fn bind_std(port: u16) -> Result<StdListener> {
    let mut p = port;
    for _ in 0..20 {
        match StdListener::bind(("127.0.0.1", p)) {
            Ok(l) => {
                l.set_nonblocking(true)?;
                return Ok(l);
            }
            Err(_) => p += 1,
        }
    }
    anyhow::bail!("tidak ada port kosong di {port}..{}", port + 20)
}

/// Terima koneksi selamanya dan serahkan tiap koneksi ke task sendiri.
async fn serve(api: Arc<Api>, listener: StdListener) {
    let listener = match TcpListener::from_std(listener) {
        Ok(l) => l,
        Err(_) => return,
    };
    while let Ok((stream, _)) = listener.accept().await {
        let api = api.clone();
        tokio::spawn(async move { api.handle(stream).await });
    }
}

/// Matikan server API: listener ditutup dan port dilepas. false = memang belum menyala.
pub fn stop() -> bool {
    let live = slot().lock().ok().and_then(|mut g| g.take());
    match live {
        Some(l) => {
            l.task.abort();
            true
        }
        None => false,
    }
}

/// Nyalakan server API dan tunggu sampai proses dimatikan (perintah `zero api`).
pub async fn run(root: PathBuf) -> Result<()> {
    let info = start(root).await?;
    let home = config::home()?;
    println!(
        "api aktif. http://127.0.0.1:{} (token di {}, folder kerja {})",
        info.port,
        home.join("api_token").display(),
        info.root.display()
    );
    // Ctrl+C: hentikan worker sesi lalu keluar.
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            stop();
            std::process::exit(0);
        }
    });
    // Tunggu selamanya; listener hidup di task latar belakang.
    std::future::pending::<()>().await;
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn start_once_lalu_stop_melepas_port() {
        // Folder kerja sementara supaya tidak menyentuh config pengguna.
        let dir = std::env::temp_dir().join(format!("zero-api-uji-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let info = start(dir.clone()).await.expect("server menyala");
        assert!(info.port > 0);
        // Panggilan kedua tidak membuka listener baru: port sama.
        let lagi = start(dir.clone()).await.expect("server sudah ada");
        assert_eq!(info.port, lagi.port);
        assert_eq!(current().map(|i| i.port), Some(info.port));
        // Port benar-benar bisa dihubungi.
        assert!(tokio::net::TcpStream::connect(("127.0.0.1", info.port)).await.is_ok());
        assert!(stop());
        assert!(current().is_none());
        assert!(!stop(), "kedua kali sudah tidak ada");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
