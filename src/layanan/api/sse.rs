//! Server-Sent Events: satu klien per kanal, dengan antrean supaya pengirim
//! (loop event agent) tidak pernah tertahan kalau klien lambat atau putus.
use serde_json::Value;
use std::collections::VecDeque;
use tokio::{io::AsyncWriteExt, net::TcpStream, sync::mpsc};

/// Antrean terbatas per klien; kelebihan dibuang supaya memori tidak membengkak.
const BACKLOG: usize = 1024;

/// Nama event + data. Tanpa nama = pesan biasa (`data: ...`).
pub type Msg = (Option<String>, Value);

/// Pegangan untuk mengirim ke satu klien SSE.
#[derive(Clone)]
pub struct Sender {
    tx: mpsc::Sender<Option<Msg>>,
}

impl Sender {
    pub fn send(&self, msg: Msg) {
        // try_send: kalau penuh atau klien sudah pergi, pesan ini dibuang saja.
        let _ = self.tx.try_send(Some(msg));
    }

    pub fn event(&self, name: &str, data: Value) {
        self.send((Some(name.to_string()), data));
    }

    /// Tutup kanal setelah pesan terakhir terkirim.
    pub fn close(&self) {
        let _ = self.tx.try_send(None);
    }
}

/// (pengirim, penerima) untuk satu klien.
pub fn channel() -> (Sender, mpsc::Receiver<Option<Msg>>) {
    let (tx, rx) = mpsc::channel(BACKLOG);
    (Sender { tx }, rx)
}

/// Tulis header SSE lalu alirkan pesan sampai kanal ditutup.
pub async fn serve(mut stream: TcpStream, mut rx: mpsc::Receiver<Option<Msg>>) -> std::io::Result<()> {
    let head = "HTTP/1.1 200 OK\r\n\
                Content-Type: text/event-stream; charset=utf-8\r\n\
                Cache-Control: no-cache, no-transform\r\n\
                Connection: keep-alive\r\n\
                X-Accel-Buffering: no\r\n\
                Access-Control-Allow-Origin: *\r\n\
                Access-Control-Allow-Headers: authorization, content-type\r\n\
                Access-Control-Allow-Methods: GET, POST, DELETE, OPTIONS\r\n\r\n";
    stream.write_all(head.as_bytes()).await?;
    stream.flush().await?;
    while let Some(item) = rx.recv().await {
        let Some((name, data)) = item else { break };
        let mut out = String::new();
        if let Some(n) = name {
            out.push_str(&format!("event: {n}\n"));
        }
        // Nilai string dikirim apa adanya (boleh berisi baris baru -> satu `data:` per baris);
        // nilai lain dikirim sebagai JSON satu baris.
        let text = data.as_str().map(str::to_string).unwrap_or_else(|| data.to_string());
        for line in text.lines() {
            out.push_str(&format!("data: {line}\n"));
        }
        out.push('\n'); // baris kosong menutup satu event
        if stream.write_all(out.as_bytes()).await.is_err() {
            break;
        }
        let _ = stream.flush().await;
    }
    Ok(())
}

/// Kumpulan klien untuk satu kanal; kirim = siaran ke semua yang masih tersambung.
pub struct Channel {
    subs: Vec<Sender>,
}

impl Channel {
    pub fn new() -> Self {
        Self { subs: Vec::new() }
    }

    pub fn add(&mut self, s: Sender) {
        self.subs.retain(|x| !x.tx.is_closed());
        self.subs.push(s);
    }

    pub fn remove_closed(&mut self) {
        self.subs.retain(|x| !x.tx.is_closed());
    }

    pub fn empty(&self) -> bool {
        self.subs.iter().all(|x| x.tx.is_closed())
    }

    pub fn broadcast(&mut self, msg: Msg) {
        self.subs.retain(|s| {
            if s.tx.is_closed() {
                return false;
            }
            s.send(msg.clone());
            true
        });
    }

    pub fn event(&mut self, name: &str, data: Value) {
        self.broadcast((Some(name.to_string()), data));
    }

    pub fn close(&mut self) {
        for s in self.subs.drain(..) {
            s.close();
        }
    }
}

impl Default for Channel {
    fn default() -> Self {
        Self::new()
    }
}

/// Riwayat pendek untuk klien yang datang belakangan (mis. reconnect saat stream jalan).
#[derive(Default)]
pub struct Replay {
    items: VecDeque<Msg>,
    cap: usize,
}

impl Replay {
    pub fn new(cap: usize) -> Self {
        Self { items: VecDeque::new(), cap }
    }

    pub fn push(&mut self, msg: Msg) {
        if self.cap == 0 {
            return;
        }
        if self.items.len() >= self.cap {
            self.items.pop_front();
        }
        self.items.push_back(msg);
    }

    pub fn iter(&self) -> impl Iterator<Item = &Msg> {
        self.items.iter()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}
