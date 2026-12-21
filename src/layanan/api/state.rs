//! Sesi percakapan yang hidup di memori API dan tetap ada antar request.
//!
//! Setiap `Chat` menyimpan sesi zero lengkap (riwayat pesan, token, biaya) plus
//! status UI-nya: antrean pesan, persetujuan tool yang menunggu, dan pertanyaan.
//! Sesi disimpan ke `~/.zero/sessions/<id>.json` oleh agent sendiri.
use crate::session::Session;
use serde_json::Value;
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
use tokio::{
    sync::{mpsc, oneshot, Mutex},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

/// Persetujuan yang menunggu jawaban dari frontend.
pub struct Pending {
    pub id: String,
    /// Judul singkat tool + argumen utama (mis. `shell cargo test`).
    pub title: String,
    pub detail: String,
    pub risky: bool,
    pub reply: Option<oneshot::Sender<crate::agent::Answer>>,
}

/// Pertanyaan `clarify` dari model.
pub struct Ask {
    pub id: String,
    pub questions: Value,
    pub reply: Option<oneshot::Sender<Vec<crate::agent::AskA>>>,
}

/// Satu percakapan.
pub struct Chat {
    pub id: String,
    pub title: Mutex<Option<String>>,
    pub session: Mutex<Session>,
    /// Pesan user yang menunggu giliran (FIFO).
    pub queue: Mutex<VecDeque<String>>,
    pub pending: Mutex<Vec<Pending>>,
    pub ask: Mutex<Option<Ask>>,
    /// Antrean giliran: satu worker memproses satu pesan sekaligus.
    pub work: mpsc::UnboundedSender<()>,
    pub status: Mutex<Value>,
    pub cancel: Mutex<Option<CancellationToken>>,
    pub busy: Mutex<bool>,
    /// Nomor urut untuk id persetujuan.
    pub counter: AtomicU64,
    pub sse: Mutex<crate::layanan::api::sse::Channel>,
    pub replay: Mutex<crate::layanan::api::sse::Replay>,
    /// Setelan giliran berikutnya (profil LLM, mode, folder kerja).
    pub opts: Mutex<super::chat::TurnOpts>,
}

impl Chat {
    pub fn new(id: String, session: Session) -> (Arc<Self>, mpsc::UnboundedReceiver<()>) {
        let title = Mutex::new(session.title.clone());
        let (work, rx) = mpsc::unbounded_channel();
        let chat = Arc::new(Self {
            id,
            title,
            session: Mutex::new(session),
            queue: Mutex::new(VecDeque::new()),
            pending: Mutex::new(Vec::new()),
            ask: Mutex::new(None),
            work,
            status: Mutex::new(Value::Null),
            cancel: Mutex::new(None),
            busy: Mutex::new(false),
            counter: AtomicU64::new(0),
            sse: Mutex::new(Default::default()),
            replay: Mutex::new(crate::layanan::api::sse::Replay::new(2000)),
            opts: Mutex::new(super::chat::TurnOpts::default()),
        });
        (chat, rx)
    }

    /// Setelan untuk giliran berikutnya; pesan yang sudah diantre tidak terpengaruh.
    pub async fn set_opts(&self, opts: super::chat::TurnOpts) {
        *self.opts.lock().await = opts;
    }

    pub async fn opts(&self) -> super::chat::TurnOpts {
        self.opts.lock().await.clone()
    }

    /// Buang prompt tambahan setelah dipakai satu giliran.
    pub async fn clear_extra(&self) {
        self.opts.lock().await.extra = None;
    }

    pub fn next_id(&self, prefix: &str) -> String {
        format!("{prefix}-{}", self.counter.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// Kirim satu event ke semua klien yang terhubung ke sesi ini.
    pub async fn emit(&self, name: &str, data: Value) {
        let msg = (Some(name.to_string()), data);
        self.replay.lock().await.push(msg.clone());
        self.sse.lock().await.broadcast(msg);
    }

    /// Potongan teks tanpa nama event (klien menambahkan ke pesan berjalan).
    pub async fn emit_text(&self, text: &str) {
        let msg = (None, Value::String(text.to_string()));
        self.replay.lock().await.push(msg.clone());
        self.sse.lock().await.broadcast(msg);
    }

    /// Tutup sesi: hentikan giliran berjalan dan putuskan stream klien.
    pub async fn finish(&self) {
        if let Some(c) = self.cancel.lock().await.take() {
            c.cancel();
        }
        self.sse.lock().await.close();
    }

    pub async fn snapshot_status(&self) -> Value {
        self.status.lock().await.clone()
    }
}

/// Semua percakapan yang dikenal proses ini.
#[derive(Default)]
pub struct Chats {
    map: Mutex<HashMap<String, Arc<Chat>>>,
    /// Tugas worker per sesi, supaya bisa dihentikan saat server mati.
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl Chats {
    pub async fn get(&self, id: &str) -> Option<Arc<Chat>> {
        self.map.lock().await.get(id).cloned()
    }

    pub async fn insert(&self, chat: Arc<Chat>) {
        self.map.lock().await.insert(chat.id.clone(), chat);
    }

    pub async fn remove(&self, id: &str) -> Option<Arc<Chat>> {
        self.map.lock().await.remove(id)
    }

    pub async fn ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.map.lock().await.keys().cloned().collect();
        ids.sort();
        ids
    }

    pub async fn add_worker(&self, h: JoinHandle<()>) {
        let mut workers = self.workers.lock().await;
        workers.retain(|w| !w.is_finished());
        workers.push(h);
    }

    pub async fn stop_all(&self) {
        for w in self.workers.lock().await.drain(..) {
            w.abort();
        }
    }
}
