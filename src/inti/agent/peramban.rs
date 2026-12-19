//! /browser: pilih mode headed (tampil) atau headless (tersembunyi), dan ingat pilihannya.

use super::*;

impl Agent {
    pub(super) async fn browser_command(&mut self, rest: &str) {
        if self.browser.is_none() {
            let why = if self.config.browser.enabled {
                "agent-browser belum terpasang. Pasang: npm i -g agent-browser"
            } else {
                "browser dimatikan di config.toml ([browser] enabled = false)"
            };
            self.notice(format!("browser tidak tersedia: {why}"));
            return;
        }
        let want = match rest {
            "" | "status" => {
                let b = self.browser.as_ref().expect("dicek di atas");
                let state = if self.browser_used { "sedang terbuka" } else { "belum dibuka" };
                self.notice(format!(
                    "browser ({state}) {}\nganti: /browser headed (tampil) atau /browser headless (tersembunyi)",
                    b.describe()
                ));
                return;
            }
            "headed" | "tampil" | "show" => true,
            "headless" | "sembunyi" | "hide" => false,
            other => {
                self.notice(format!("'{other}' tidak dikenal. Pakai: /browser headed | headless | status"));
                return;
            }
        };
        let current = self.browser.as_ref().is_some_and(|b| b.headed());
        let label = if want { "headed (tampil)" } else { "headless (tersembunyi)" };
        if current == want {
            self.notice(format!("browser sudah {label}"));
            return;
        }
        // Mode hanya dibaca saat browser diluncurkan, jadi sesi yang terbuka ditutup dulu.
        let mut closed = false;
        if self.browser_used {
            if let Some(b) = self.browser.as_ref() {
                let _ = b.run("browser_close", &Value::Null).await;
            }
            self.browser_used = false;
            closed = true;
        }
        if let Some(b) = self.browser.as_mut() {
            b.set_headed(want);
        }
        let saved = match crate::config::set_browser_mode(&self.home, want) {
            Ok(()) => "diingat untuk sesi berikutnya".to_string(),
            Err(e) => format!("tapi gagal disimpan: {e}"),
        };
        let reopen = if closed { "; browser yang terbuka ditutup, dibuka lagi di langkah browser berikutnya" } else { "" };
        self.notice(format!("browser {label}, {saved}{reopen}"));
    }
}
