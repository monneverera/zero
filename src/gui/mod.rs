//! UI desktop (egui). Memakai Event dan Job yang sama dengan TUI, jadi inti agent tidak berubah.
#![allow(deprecated)]
//! Build: cargo build --release --features gui. Jalankan: zero --gui
use crate::agent::{format_answers_for_chat, Agent, Answer, AskA, AskQ, Control, Event, Status};
use eframe::egui::{self, text::LayoutJob, Color32, FontId, RichText, TextFormat};
use std::{
    path::PathBuf,
    sync::{mpsc as std_mpsc, Arc},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};

enum Job {
    Turn(String, Arc<Control>),
    Command(String, Arc<Control>),
}

enum Item {
    User(String),
    Assistant(String),
    Tool(String),
    Output(bool, String),
    Notice(String),
}

struct Pending {
    title: String,
    detail: String,
    risky: bool,
    reply: Option<oneshot::Sender<Answer>>,
}

struct Question {
    qs: Vec<AskQ>,
    answers: Vec<AskA>,
    cur: usize,
    reply: Option<oneshot::Sender<Vec<AskA>>>,
}

struct SecretInput {
    prompt: String,
    value: String,
    reply: Option<oneshot::Sender<Option<String>>>,
}

enum QAct {
    Prev,
    Next,
    Submit,
    Skip,
}

struct App {
    items: Vec<Item>,
    input: String,
    jobs: mpsc::UnboundedSender<Job>,
    events: std_mpsc::Receiver<Event>,
    running: Option<Arc<Control>>,
    approval: Option<Pending>,
    question: Option<Question>,
    secret_input: Option<SecretInput>,
    status: Status,
    todos: Vec<String>,
    active_tool: Option<String>,
    home: PathBuf,
    theme: String,
    themed: bool,
    /// (nama profil, id model)
    models: Vec<(String, String)>,
    /// (nama profil, base URL)
    profiles: Vec<(String, String)>,
    commands: Vec<(String, String)>,
    history: Vec<String>,
    last_reminder: Instant,
    turn_started: Option<Instant>,
    focus_input: bool,
}

pub async fn run(
    mut agent: Agent,
    mut events: mpsc::UnboundedReceiver<Event>,
    home: PathBuf,
    root: PathBuf,
    theme: String,
) -> anyhow::Result<()> {
    let (jobs, mut job_rx) = mpsc::unbounded_channel::<Job>();
    let done_tx = agent.sender();
    agent.show_history();
    agent.emit_status();
    let worker = tokio::spawn(async move {
        while let Some(job) = job_rx.recv().await {
            match job {
                Job::Turn(text, ctl) => {
                    agent.run_user_turn(text, &ctl).await;
                }
                Job::Command(line, ctl) => agent.command(&line, &ctl).await,
            }
            let _ = done_tx.send(Event::Done);
        }
        agent.shutdown().await;
    });

    let (fwd, inbox) = std_mpsc::channel::<Event>();
    let profiles: Vec<(String, String)> = crate::config::Config::load_global()
        .map(|c| c.profiles.into_iter().map(|(n, p)| (n, p.base_url)).collect())
        .unwrap_or_default();
    let models: Vec<(String, String)> = crate::config::Config::load_global()
        .map(|c| c.profiles.into_iter().map(|(n, p)| (n, p.model)).collect())
        .unwrap_or_default();
    let mut commands: Vec<(String, String)> =
        crate::tui::COMMANDS.iter().map(|(n, d)| (n.to_string(), d.to_string())).collect();
    for (name, about) in crate::skills::menu(&home, &root) {
        if !commands.iter().any(|c| c.0 == name) {
            commands.push((name, about));
        }
    }
    let app_jobs = jobs.clone();
    let app_home = home.clone();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 740.0])
            .with_min_inner_size([640.0, 420.0])
            .with_title("0 (zero)"),
        ..Default::default()
    };
    let result = eframe::run_native(
        "zero",
        options,
        Box::new(move |cc| {
            // Jembatan: event dari agent masuk ke UI dan membangunkannya.
            let ctx = cc.egui_ctx.clone();
            tokio::spawn(async move {
                while let Some(e) = events.recv().await {
                    if fwd.send(e).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
            Ok(Box::new(App {
                items: Vec::new(),
                input: String::new(),
                jobs: app_jobs,
                events: inbox,
                running: None,
                approval: None,
                question: None,
                secret_input: None,
                status: Status::default(),
                todos: Vec::new(),
                active_tool: None,
                home: app_home,
                theme,
                themed: false,
                models,
                profiles,
                commands,
                history: Vec::new(),
                last_reminder: Instant::now(),
                turn_started: None,
                focus_input: true,
            }))
        }),
    );
    drop(jobs);
    let _ = tokio::time::timeout(Duration::from_secs(10), worker).await;
    result.map_err(|e| anyhow::anyhow!("GUI gagal: {e}"))
}

// ---------- warna dan gaya ----------

fn accent(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(110, 200, 255)
    } else {
        Color32::from_rgb(10, 100, 180)
    }
}

fn apply_theme(ctx: &egui::Context, theme: &str) {
    let dark = theme != "light";
    ctx.set_visuals(if dark { egui::Visuals::dark() } else { egui::Visuals::light() });
    ctx.global_style_mut(|style| {
        use egui::TextStyle::*;
        for (s, size) in [(Body, 15.0), (Button, 15.0), (Monospace, 14.0), (Heading, 20.0), (Small, 12.5)] {
            if let Some(f) = style.text_styles.get_mut(&s) {
                f.size = size;
            }
        }
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    });
}

// ---------- markdown mini ----------

fn inline(ui: &egui::Ui, text: &str, size: f32, color: Color32) -> LayoutJob {
    let v = ui.visuals();
    let (strong, code_fg, code_bg) = (v.strong_text_color(), accent(v.dark_mode), v.extreme_bg_color);
    let mut job = LayoutJob::default();
    let (mut bold, mut code) = (false, false);
    let mut buf = String::new();
    let flush = |job: &mut LayoutJob, buf: &mut String, bold: bool, code: bool| {
        if buf.is_empty() {
            return;
        }
        let fmt = TextFormat {
            font_id: if code { FontId::monospace(size - 1.0) } else { FontId::proportional(size) },
            color: if code { code_fg } else if bold { strong } else { color },
            background: if code { code_bg } else { Color32::TRANSPARENT },
            ..Default::default()
        };
        job.append(buf, 0.0, fmt);
        buf.clear();
    };
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if !code && chars[i] == '*' && chars.get(i + 1) == Some(&'*') {
            flush(&mut job, &mut buf, bold, code);
            bold = !bold;
            i += 2;
        } else if chars[i] == '`' {
            flush(&mut job, &mut buf, bold, code);
            code = !code;
            i += 1;
        } else {
            buf.push(chars[i]);
            i += 1;
        }
    }
    flush(&mut job, &mut buf, bold, code);
    job
}

fn code_block(ui: &mut egui::Ui, code: &str) {
    let bg = ui.visuals().extreme_bg_color;
    egui::Frame::new().fill(bg).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(code.trim_end()).monospace()).selectable(true));
    });
}

fn markdown(ui: &mut egui::Ui, text: &str) {
    let color = ui.visuals().text_color();
    let (mut in_code, mut code) = (false, String::new());
    for line in text.split('\n') {
        if line.trim_start().starts_with("```") {
            if in_code {
                code_block(ui, &code);
                code.clear();
            }
            in_code = !in_code;
            continue;
        }
        if in_code {
            code.push_str(line);
            code.push('\n');
            continue;
        }
        let t = line.trim_end();
        if t.is_empty() {
            ui.add_space(4.0);
            continue;
        }
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if (1..=4).contains(&hashes) && t[hashes..].starts_with(' ') {
            let size = [21.0, 18.0, 16.5, 15.5][hashes - 1];
            let job = inline(ui, t[hashes..].trim(), size, ui.visuals().strong_text_color());
            ui.add(egui::Label::new(job).selectable(true));
        } else if let Some(rest) = t.trim_start().strip_prefix("- ").or_else(|| t.trim_start().strip_prefix("* ")) {
            let indent = (t.len() - t.trim_start().len()) as f32 * 4.0;
            ui.horizontal_wrapped(|ui| {
                ui.add_space(indent + 6.0);
                ui.label("•");
                ui.add(egui::Label::new(inline(ui, rest, 15.0, color)).selectable(true));
            });
        } else {
            ui.add(egui::Label::new(inline(ui, t, 15.0, color)).selectable(true));
        }
    }
    if in_code {
        code_block(ui, &code);
    }
}

fn diff_line(ui: &mut egui::Ui, line: &str) {
    let dark = ui.visuals().dark_mode;
    let (add, del, hunk) = if dark {
        (Color32::from_rgb(120, 220, 130), Color32::from_rgb(240, 120, 120), Color32::from_rgb(110, 200, 255))
    } else {
        (Color32::from_rgb(20, 120, 40), Color32::from_rgb(180, 30, 30), Color32::from_rgb(10, 100, 180))
    };
    let color = if line.starts_with("+++") || line.starts_with("---") {
        ui.visuals().weak_text_color()
    } else if line.starts_with('+') {
        add
    } else if line.starts_with('-') {
        del
    } else if line.starts_with("@@") {
        hunk
    } else {
        ui.visuals().text_color()
    };
    ui.label(RichText::new(line).monospace().color(color));
}

// ---------- aplikasi ----------

impl App {
    fn drain(&mut self) {
        while let Ok(e) = self.events.try_recv() {
            self.on_event(e);
        }
    }

    fn on_event(&mut self, e: Event) {
        match e {
            Event::Delta(t) => {
                self.active_tool = None;
                match self.items.last_mut() {
                    Some(Item::Assistant(s)) => s.push_str(&t),
                    _ => self.items.push(Item::Assistant(t)),
                }
            }
            Event::Notice(s) => self.items.push(Item::Notice(s)),
            Event::Tool(s) => {
                self.active_tool = Some(s.clone());
                self.items.push(Item::Tool(s));
            }
            Event::ToolResult { ok, preview } => {
                self.active_tool = None;
                self.items.push(Item::Output(ok, preview));
            }
            Event::Approval { title, detail, risky, reply } => {
                self.approval = Some(Pending { title, detail, risky, reply: Some(reply) });
            }
            Event::Todos(t) => self.todos = t,
            Event::Ask { questions, reply } => {
                let answers = vec![AskA::default(); questions.len()];
                self.question = Some(Question { qs: questions, answers, cur: 0, reply: Some(reply) });
            }
            Event::SecretInput { prompt, reply } => {
                self.secret_input = Some(SecretInput { prompt, value: String::new(), reply: Some(reply) });
            }
            Event::Status(s) => self.status = s,
            Event::Mcp(_) => {}
            Event::History(h) => {
                self.items = h
                    .into_iter()
                    .map(|(role, t)| match role.as_str() {
                        "user" => Item::User(t),
                        "tool" => Item::Tool(t),
                        "ok" => Item::Output(true, t),
                        "err" => Item::Output(false, t),
                        _ => Item::Assistant(t),
                    })
                    .collect();
            }
            Event::Done => {
                if let Some(ctl) = self.running.take() {
                    let left = ctl.steer.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default();
                    if !left.is_empty() && self.input.is_empty() {
                        self.input = left.join("\n");
                    }
                }
                self.turn_started = None;
                self.active_tool = None;
                self.approval = None;
                self.question = None;
                self.focus_input = true;
                if let Ok(config) = crate::config::Config::load_global() {
                    self.profiles = config.profiles.into_iter().map(|(n, p)| (n, p.base_url)).collect();
                    self.models = crate::config::Config::load_global()
                        .map(|c| c.profiles.into_iter().map(|(n, p)| (n, p.model)).collect())
                        .unwrap_or_default();
                }
            }
        }
    }

    fn submit(&mut self, ctx: &egui::Context, text: String) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        if text.starts_with('/') && self.running.is_some() {
            self.items.push(Item::Notice("perintah / hanya bisa saat agent diam".into()));
            return;
        }
        self.input.clear();
        self.history.push(text.clone());
        if text == "/quit" || text == "/exit" {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if let Some(name) = text.strip_prefix("/theme") {
            let name = name.trim();
            if ["dark", "light", "mono"].contains(&name) {
                self.theme = name.to_string();
                self.themed = false;
                let _ = crate::config::Config::load_global().and_then(|mut c| {
                    c.theme = name.to_string();
                    c.save()
                });
            } else {
                self.items.push(Item::Notice("tema: dark, light, mono".into()));
            }
        } else if let Some(ctl) = &self.running {
            if let Ok(mut s) = ctl.steer.lock() {
                s.push(text.clone());
            }
            self.items.push(Item::User(format!("(sela) {text}")));
        } else {
            let ctl = Arc::new(Control::default());
            self.running = Some(ctl.clone());
            self.turn_started = Some(Instant::now());
            self.active_tool = None;
            if text.starts_with('/') {
                let _ = self.jobs.send(Job::Command(text, ctl));
            } else {
                self.items.push(Item::User(text.clone()));
                let _ = self.jobs.send(Job::Turn(text, ctl));
            }
        }
        self.focus_input = true;
    }

    /// Saran popup: /perintah, atau daftar model setelah "/model ".
    fn suggestions(&self) -> Vec<(String, String)> {
        if self.running.is_some() || self.approval.is_some() || self.question.is_some() || self.secret_input.is_some() {
            return Vec::new();
        }
        if let Some(q) = self.input.strip_prefix("/model ") {
            if q.chars().any(char::is_whitespace) {
                return Vec::new();
            }
            if self.input == "/endpoint" || self.input.starts_with("/endpoint ") {
                let q = self.input.strip_prefix("/endpoint ").unwrap_or("");
                let ql = q.to_lowercase();
                if ql == "add" {
                    return vec![("/endpoint add ".into(), "tambah provider baru".into())];
                }
                if ql.starts_with("add ") {
                    return Vec::new();
                }
                let mut profiles: Vec<_> = self.profiles
                    .iter()
                    .filter(|(name, _)| name.to_lowercase().starts_with(&ql))
                    .map(|(name, url)| {
                        let mark = if *name == self.status.profile { "(aktif) " } else { "" };
                        (format!("/endpoint {name}"), format!("{mark}{name}: {url}"))
                    })
                    .collect();
                if q.is_empty() {
                    profiles.push(("/endpoint add ".into(), "tambah provider baru".into()));
                }
                return profiles;
            }
            return self
                .models
                .iter()
                .filter(|(n, m)| n.starts_with(q) || m.contains(q))
                .map(|(n, m)| {
                    let mark = if *n == self.status.profile { "(aktif) " } else { "" };
                    (format!("/model {n}"), format!("{mark}{m}"))
                })
                .collect();
        }
        if self.input.starts_with('/') && !self.input.chars().any(char::is_whitespace) {
            return self.commands.iter().filter(|c| c.0.starts_with(&self.input)).cloned().collect();
        }
        Vec::new()
    }

    fn pick(&mut self, ctx: &egui::Context, name: &str) {
        if name.starts_with("/model ") {
            self.submit(ctx, name.to_string());
        } else if name == "/model" {
            self.input = "/model ".into();
            self.focus_input = true;
        } else if name == "/endpoint" {
            self.input = "/endpoint ".into();
            self.focus_input = true;
        } else if name == "/endpoint add " {
            self.input = "/endpoint add ".into();
            self.focus_input = true;
        } else if name.starts_with("/endpoint ") {
            self.submit(ctx, name.to_string());
        } else {
            self.input = format!("{name} ");
            self.focus_input = true;
        }
    }

    // ----- tampilan -----

    fn chat(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if self.items.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("0 (zero)").heading().color(accent(ui.visuals().dark_mode)));
                    ui.label(RichText::new("Ketik pesan di bawah, atau / untuk perintah.").weak());
                });
            }
            for item in &self.items {
                match item {
                    Item::User(t) => {
                        ui.add_space(6.0);
                        let bg = ui.visuals().faint_bg_color;
                        egui::Frame::new().fill(bg).corner_radius(8.0).inner_margin(10.0).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new("Kamu").small().color(accent(ui.visuals().dark_mode)));
                            ui.add(egui::Label::new(t.as_str()).selectable(true));
                        });
                    }
                    Item::Assistant(t) => {
                        ui.add_space(6.0);
                        markdown(ui, t);
                    }
                    Item::Tool(t) => {
                        ui.label(RichText::new(format!("> {t}")).monospace().small().weak());
                    }
                    Item::Output(ok, t) => {
                        let c = if *ok { ui.visuals().weak_text_color() } else { Color32::from_rgb(230, 100, 100) };
                        ui.label(RichText::new(t.as_str()).monospace().small().color(c));
                    }
                    Item::Notice(t) => {
                        ui.add_space(2.0);
                        ui.add(egui::Label::new(RichText::new(t.as_str()).italics().color(accent(ui.visuals().dark_mode))).selectable(true));
                    }
                }
            }
            if self.running.is_some() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    let secs = self.turn_started.map_or(0, |t| t.elapsed().as_secs());
                    let what = self.active_tool.clone().unwrap_or_else(|| "berpikir".into());
                    ui.label(RichText::new(format!("{what} · {secs}s")).weak());
                });
            }
        });
    }

    fn input_box(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let found = self.suggestions();
        if !found.is_empty() {
            let mut chosen = None;
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
                    for (name, about) in found.iter() {
                        let r = ui.horizontal(|ui| {
                            let b = ui.add(egui::Button::new(RichText::new(name).monospace().color(accent(ui.visuals().dark_mode))).frame(false));
                            ui.label(RichText::new(about).weak());
                            b
                        });
                        if r.inner.clicked() {
                            chosen = Some(name.clone());
                        }
                    }
                });
            });
            if let Some(name) = chosen {
                self.pick(&ctx, &name);
            }
        }

        let id = egui::Id::new("zero-input");
        let focused = ui.memory(|m| m.has_focus(id));
        let mut send = false;
        if focused {
            // Tab melengkapi saran pertama.
            if !found.is_empty() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
                let first = found[0].0.clone();
                self.input = if first.starts_with("/model ") || first == "/endpoint add " || first.starts_with("/endpoint ")
                {
                    first
                } else {
                    format!("{first} ")
                };
            }
            send = ui.input_mut(|i| {
                if i.key_pressed(egui::Key::Enter) && !i.modifiers.shift {
                    let m = i.modifiers;
                    i.consume_key(m, egui::Key::Enter)
                } else {
                    false
                }
            });
        }
        ui.horizontal(|ui| {
            let button_w = 84.0;
            let edit = egui::TextEdit::multiline(&mut self.input)
                .id(id)
                .desired_rows(2)
                .desired_width(ui.available_width() - button_w - 12.0)
                .hint_text("Ketik pesan atau /perintah   ·   Enter kirim, Shift+Enter baris baru")
                .lock_focus(true);
            let r = ui.add(edit);
            if self.focus_input {
                r.request_focus();
                self.focus_input = false;
            }
            ui.vertical(|ui| {
                if let Some(ctl) = self.running.clone() {
                    if ui.add_sized([button_w, 28.0], egui::Button::new("Berhenti")).clicked() {
                        ctl.cancel.cancel();
                    }
                    if !self.input.trim().is_empty() && ui.add_sized([button_w, 28.0], egui::Button::new("Sela")).clicked() {
                        send = true;
                    }
                } else if ui.add_sized([button_w, 28.0], egui::Button::new("Kirim")).clicked() {
                    send = true;
                }
            });
        });
        if send {
            let text = self.input.clone();
            // Ketik "/model" persis lalu Enter: buka pilihan, bukan menjalankan.
            if text.trim() == "/model" && self.running.is_none() {
                self.input = "/model ".into();
                self.focus_input = true;
            } else {
                self.submit(&ctx, text);
            }
        }
    }

    fn side(&mut self, ui: &mut egui::Ui) {
        let s = self.status.clone();
        let dark = ui.visuals().dark_mode;
        ui.add_space(4.0);
        ui.label(RichText::new(if s.model.is_empty() { "-" } else { s.model.as_str() }).strong().size(16.0));
        ui.label(RichText::new(format!("profil {}", s.profile)).weak());
        ui.add_space(4.0);
        let busy = self.running.is_some();
        ui.add_enabled_ui(!busy, |ui| {
            let mut picked = None;
            egui::ComboBox::from_id_salt("model-pick").width(ui.available_width() - 8.0).selected_text("Ganti model").show_ui(ui, |ui| {
                for (name, model) in &self.models {
                    let label = format!("{}{name}  ({model})", if *name == s.profile { "(aktif) " } else { "" });
                    if ui.selectable_label(*name == s.profile, label).clicked() {
                        picked = Some(name.clone());
                    }
                }
            });
            if let Some(name) = picked {
                let ctx = ui.ctx().clone();
                self.submit(&ctx, format!("/model {name}"));
            }
        });
        ui.separator();

        if let Some(window) = s.context_window.filter(|w| *w > 0) {
            let frac = (s.context_tokens as f32 / window as f32).clamp(0.0, 1.0);
            ui.label("Konteks");
            ui.add(egui::ProgressBar::new(frac).text(format!("{} / {}", s.context_tokens, window)));
        } else {
            ui.label(format!("Konteks: {} token", s.context_tokens));
        }
        ui.add_space(4.0);
        ui.label(format!("Token masuk  {}", s.input_tokens));
        ui.label(format!("Token keluar {}", s.output_tokens));
        if s.cached_tokens > 0 {
            ui.label(format!("Dari cache   {}", s.cached_tokens));
        }
        match s.budget_usd {
            Some(b) => ui.label(format!("Biaya ${:.4} / ${:.2}", s.cost_usd, b)),
            None => ui.label(format!("Biaya ${:.4}", s.cost_usd)),
        };
        ui.separator();

        ui.label(format!("Keamanan: {}", s.mode.label()));
        ui.label(format!("Folder bebas: {}", if s.unrestricted_fs { "ya" } else { "tidak" }));
        if s.plan {
            ui.colored_label(accent(dark), "Mode plan aktif");
        }
        if s.unverified {
            ui.colored_label(Color32::from_rgb(230, 170, 60), "Ada file belum diperiksa");
        }
        ui.add_space(2.0);
        ui.label(RichText::new("Folder kerja").weak());
        ui.add(egui::Label::new(RichText::new(&s.root).monospace().small()).wrap());

        if !self.todos.is_empty() {
            ui.separator();
            ui.label(RichText::new("Tugas").strong());
            for t in &self.todos {
                ui.add(egui::Label::new(format!("- {t}")).wrap());
            }
        }
        ui.separator();
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                let ctx = ui.ctx().clone();
                for (label, cmd) in [("Sesi baru", "/new"), ("Ringkas", "/compact"), ("Undo", "/undo"), ("Status", "/status")] {
                    if ui.button(label).clicked() {
                        self.submit(&ctx, cmd.to_string());
                    }
                }
            });
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let mut answer: Option<Answer> = None;
        if let Some(p) = &self.approval {
            egui::Modal::new(egui::Id::new("approval")).show(ctx, |ui| {
                ui.set_width(680.0_f32.min(ctx.content_rect().width() - 80.0));
                let (icon, color) = if p.risky {
                    ("! Aksi berisiko", Color32::from_rgb(235, 150, 60))
                } else {
                    ("Persetujuan", accent(ui.visuals().dark_mode))
                };
                ui.label(RichText::new(icon).color(color).strong());
                ui.label(RichText::new(&p.title).heading());
                ui.add_space(4.0);
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for line in p.detail.lines() {
                        diff_line(ui, line);
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Izinkan").clicked() {
                        answer = Some(Answer::Once);
                    }
                    if !p.risky && ui.button("Selalu").clicked() {
                        answer = Some(Answer::Always);
                    }
                    if ui.button("Tolak").clicked() {
                        answer = Some(Answer::Reject);
                    }
                });
            });
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(Answer::Reject);
            }
        }
        if let Some(a) = answer {
            if let Some(reply) = self.approval.as_mut().and_then(|p| p.reply.take()) {
                let _ = reply.send(a);
            }
            self.approval = None;
        }

        let mut act: Option<QAct> = None;
        if let Some(q) = self.question.as_mut() {
            egui::Modal::new(egui::Id::new("question")).show(ctx, |ui| {
                ui.set_width(520.0_f32.min(ctx.content_rect().width() - 80.0));
                let total = q.qs.len();
                let title = if total > 1 { format!("Agent bertanya ({}/{})", q.cur + 1, total) } else { "Agent bertanya".into() };
                ui.label(RichText::new(title).color(accent(ui.visuals().dark_mode)).strong());
                let cur = q.cur;
                ui.add(egui::Label::new(RichText::new(&q.qs[cur].question).heading()).wrap());
                ui.add_space(6.0);
                let multi = q.qs[cur].multi;
                for (i, opt) in q.qs[cur].options.iter().enumerate() {
                    let a = &mut q.answers[cur];
                    let picked = a.picked.contains(&i);
                    let clicked = if multi {
                        let mut on = picked;
                        ui.checkbox(&mut on, opt.as_str()).changed()
                    } else {
                        ui.add_sized([ui.available_width(), 30.0], egui::Button::new(opt.as_str()).selected(picked)).clicked()
                    };
                    if clicked {
                        if picked {
                            a.picked.retain(|&p| p != i);
                        } else {
                            if !multi {
                                a.picked.clear();
                            }
                            a.picked.push(i);
                            a.picked.sort_unstable();
                        }
                    }
                }
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::singleline(&mut q.answers[cur].text)
                        .hint_text("✎ ketik sendiri (opsional)")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if cur > 0 && ui.button("Sebelumnya").clicked() {
                        act = Some(QAct::Prev);
                    }
                    let last = cur + 1 == total;
                    if ui.button(if last { "Kirim" } else { "Lanjut" }).clicked() {
                        act = Some(if last { QAct::Submit } else { QAct::Next });
                    }
                    if ui.button("Lewati").clicked() {
                        act = Some(QAct::Skip);
                    }
                });
            });
        }
        match act {
            Some(QAct::Prev) => {
                if let Some(q) = self.question.as_mut() {
                    q.cur = q.cur.saturating_sub(1);
                }
            }
            Some(QAct::Next) => {
                if let Some(q) = self.question.as_mut() {
                    q.cur = (q.cur + 1).min(q.qs.len() - 1);
                }
            }
            Some(QAct::Submit) => {
                if let Some(mut q) = self.question.take() {
                    self.items.push(Item::User(format_answers_for_chat(&q.qs, &q.answers)));
                    if let Some(reply) = q.reply.take() {
                        let _ = reply.send(q.answers);
                    }
                }
            }
            Some(QAct::Skip) => {
                if let Some(mut q) = self.question.take() {
                    self.items.push(Item::Notice("klarifikasi dilewati".into()));
                    if let Some(reply) = q.reply.take() {
                        let _ = reply.send(Vec::new());
                    }
                }
            }
            None => {}
        }

        let mut secret_action: Option<bool> = None;
        if let Some(secret) = self.secret_input.as_mut() {
            egui::Modal::new(egui::Id::new("secret_input")).show(ctx, |ui| {
                ui.set_width(460.0_f32.min(ctx.content_rect().width() - 80.0));
                ui.label(RichText::new("API key").color(accent(ui.visuals().dark_mode)).strong());
                ui.label(&secret.prompt);
                let response = ui.add(
                    egui::TextEdit::singleline(&mut secret.value)
                        .password(true)
                        .hint_text("Kosongkan untuk mempertahankan key")
                        .desired_width(f32::INFINITY),
                );
                response.request_focus();
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    secret_action = Some(true);
                }
                ui.horizontal(|ui| {
                    if ui.button("Simpan / lanjut").clicked() {
                        secret_action = Some(true);
                    }
                    if ui.button("Batal").clicked() {
                        secret_action = Some(false);
                    }
                });
            });
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                secret_action = Some(false);
            }
        }
        if let Some(save) = secret_action {
            if let Some(mut secret) = self.secret_input.take() {
                if let Some(reply) = secret.reply.take() {
                    let _ = reply.send(save.then_some(secret.value));
                }
            }
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain();
        if self.last_reminder.elapsed() > Duration::from_secs(30) {
            self.last_reminder = Instant::now();
            for due in crate::assistant::due_reminders(&self.home) {
                self.items.push(Item::Notice(due));
            }
        }
        if self.running.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else {
            ctx.request_repaint_after(Duration::from_secs(5));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.themed {
            apply_theme(ui.ctx(), &self.theme);
            self.themed = true;
        }
        egui::Panel::right("side").default_size(270.0).min_size(200.0).resizable(true).show(ui, |ui| self.side(ui));
        egui::Panel::bottom("input").show(ui, |ui| self.input_box(ui));
        egui::CentralPanel::default().show(ui, |ui| self.chat(ui));
        let ctx = ui.ctx().clone();
        self.dialogs(&ctx);
    }
}
