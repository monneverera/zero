//! Perintah multi-agent di TUI.
use super::*;
use crate::orkestrasi::{board::Board, bots, orchestrator, set_paused};

impl Agent {
    pub(super) async fn team_command(&mut self, cmd: &str, rest: &str, ctl: &Control) -> bool {
        match cmd {
            "/pause" | "/unpause" => {
                let on = cmd == "/pause";
                match set_paused(&self.home, on) {
                    Ok(()) if on => {
                        self.notice("stop darurat AKTIF untuk semua proses zero. Cabut: /unpause")
                    }
                    Ok(()) => self.notice("stop darurat dicabut"),
                    Err(e) => self.notice(format!("gagal: {e}")),
                }
            }
            "/board" => {
                let text = Board::load(&self.home)
                    .map(|b| b.render())
                    .unwrap_or_else(|e| format!("{e:#}"));
                self.notice(text);
            }
            "/orchestrate" if !rest.is_empty() && !self.plan => {
                let opts = orchestrator::Options {
                    root: self.tools.root.clone(),
                    home: self.home.clone(),
                    profile: Some(self.profile.clone()),
                    shell: matches!(self.config.approval, Mode::Yolo | Mode::Off),
                };
                let events = self.events.clone();
                let say = move |text: String| {
                    let _ = events.send(Event::Notice(text));
                };
                let goal = redact(rest, &self.known_secrets);
                match orchestrator::run(&opts, &goal, &ctl.cancel, &say).await {
                    Ok(summary) => self.notice(summary),
                    Err(e) => self.notice(format!("orchestrator: {e:#}")),
                }
            }
            "/orchestrate" => {
                self.notice("format: /orchestrate <tujuan> (tidak bisa di mode plan)")
            }
            "/group" => match rest.split_once(' ') {
                Some((names, topic)) => {
                    let events = self.events.clone();
                    let say = move |text: String| {
                        let _ = events.send(Event::Notice(text));
                    };
                    let root = self.tools.root.clone();
                    if let Err(e) =
                        bots::group(&root, &self.home, names, topic, &ctl.cancel, &say).await
                    {
                        self.notice(format!("{e:#}"));
                    }
                }
                None => {
                    let list = bots::list(&self.home).unwrap_or_else(|e| format!("{e:#}"));
                    self.notice(format!("format: /group <bot1,bot2> <topik>. Bot: {list}"));
                }
            },
            _ => return false,
        }
        true
    }
}
