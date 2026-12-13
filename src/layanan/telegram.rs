//! Bot Telegram (long polling). Hanya chat di allowed_chats yang dilayani.
use crate::{config::Config, runner, secrets, session::Session};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Mutex;

async fn call(client: &reqwest::Client, token: &str, method: &str, body: Value) -> Result<Value> {
    // without_url: URL berisi token, jangan sampai masuk log.
    let resp = client
        .post(format!("https://api.telegram.org/bot{token}/{method}"))
        .json(&body)
        .send()
        .await
        .map_err(|e| anyhow!(e.without_url()))?;
    let v: Value = resp.json().await.map_err(|e| anyhow!(e.without_url()))?;
    if !v["ok"].as_bool().unwrap_or(false) {
        bail!("Telegram: {}", v["description"].as_str().unwrap_or("gagal"));
    }
    Ok(v["result"].clone())
}

pub async fn send(chat: i64, text: &str) -> Result<()> {
    let token = secrets::get("telegram").ok_or_else(|| anyhow!("token Telegram belum ada"))?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()?;
    let chars: Vec<char> = text.chars().collect();
    for part in chars.chunks(3500).take(5) {
        let part: String = part.iter().collect();
        call(
            &client,
            &token,
            "sendMessage",
            json!({"chat_id": chat, "text": part}),
        )
        .await?;
    }
    Ok(())
}

pub async fn serve(root: PathBuf, gate: Arc<Mutex<()>>) -> Result<()> {
    let config = Config::load(&root)?;
    let Some(settings) = config.telegram else {
        bail!("belum diatur: zero setup-telegram")
    };
    let token = secrets::get("telegram").ok_or_else(|| anyhow!("token Telegram belum ada"))?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .build()?;
    let started = chrono::Utc::now().timestamp();
    let mut offset = 0i64;
    let mut sessions: HashMap<i64, Session> = HashMap::new();
    println!(
        "bot Telegram aktif ({} chat diizinkan)",
        settings.allowed_chats.len()
    );
    loop {
        let body = json!({"offset": offset, "timeout": 30, "allowed_updates": ["message"]});
        let updates = match call(&client, &token, "getUpdates", body).await {
            Ok(u) => u,
            Err(e) => {
                eprintln!("{e:#}");
                tokio::time::sleep(Duration::from_secs(10)).await;
                continue;
            }
        };
        for u in updates.as_array().into_iter().flatten() {
            offset = offset.max(u["update_id"].as_i64().unwrap_or(0) + 1);
            let message = &u["message"];
            let (Some(chat), Some(text)) =
                (message["chat"]["id"].as_i64(), message["text"].as_str())
            else {
                continue;
            };
            if !settings.allowed_chats.contains(&chat) {
                println!("pesan dari chat tidak dikenal, id {chat} (tambahkan lewat zero setup-telegram)");
                continue;
            }
            // Pesan lama yang menumpuk saat bot mati tidak dijalankan.
            if message["date"].as_i64().unwrap_or(0) < started - 300 {
                continue;
            }
            if text == "/new" || text == "/start" {
                sessions.remove(&chat);
                let _ = send(chat, "Sesi baru. Kirim tugasmu.").await;
                continue;
            }
            let session = sessions.remove(&chat).unwrap_or_default();
            let _guard = gate.lock().await;
            let reply =
                match runner::run(root.clone(), None, session, text.to_string(), vec![]).await {
                    Ok(done) => {
                        sessions.insert(chat, done.session);
                        done.output
                    }
                    Err(e) => format!("gagal: {e:#}"),
                };
            if let Err(e) = send(chat, &reply).await {
                eprintln!("{e:#}");
            }
        }
    }
}
