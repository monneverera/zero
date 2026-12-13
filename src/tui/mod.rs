//! Antarmuka terminal (ratatui).
mod markdown;

use crate::{
    agent::{Agent, Answer, Control, Event, Status},
    permission::Mode,
};
use crossterm::event::{self, Event as Term, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use markdown::{clean, wrap, wrap_with_prefix};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{
        Block, BorderType, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
    },
    DefaultTerminal, Frame,
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};
use unicode_width::UnicodeWidthStr;

const SPINNER: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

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
    reply: oneshot::Sender<Answer>,
    scroll: usize,
}

struct Question {
    prompt: String,
    options: Vec<String>,
    selected: usize,
    reply: oneshot::Sender<String>,
}

struct ModelPicker {
    current: String,
    models: Vec<String>,
    filter: String,
    selected: usize,
    reply: oneshot::Sender<Option<String>>,
}

impl ModelPicker {
    fn filtered(&self) -> Vec<&String> {
        let q = self.filter.trim().to_lowercase();
        if q.is_empty() {
            self.models.iter().collect()
        } else {
            self.models
                .iter()
                .filter(|m| m.to_lowercase().contains(&q))
                .collect()
        }
    }
}

struct Palette {
    accent: Color,
    border: Color,
    border_active: Color,
    border_busy: Color,
    border_plan: Color,
    border_paused: Color,
    user: Color,
    tool: Color,
    ok: Color,
    err: Color,
    warn: Color,
    notice: Color,
    muted: Color,
    text: Color,
}

impl Palette {
    fn from_theme(theme: &str) -> Self {
        match theme {
            "mono" => Self {
                accent: Color::Reset,
                border: Color::Reset,
                border_active: Color::Reset,
                border_busy: Color::Reset,
                border_plan: Color::Reset,
                border_paused: Color::Reset,
                user: Color::Reset,
                tool: Color::Reset,
                ok: Color::Reset,
                err: Color::Reset,
                warn: Color::Reset,
                notice: Color::Reset,
                muted: Color::Reset,
                text: Color::Reset,
            },
            "light" => Self {
                accent: Color::Blue,
                border: Color::DarkGray,
                border_active: Color::Blue,
                border_busy: Color::Magenta,
                border_plan: Color::Magenta,
                border_paused: Color::Red,
                user: Color::Blue,
                tool: Color::Magenta,
                ok: Color::Green,
                err: Color::Red,
                warn: Color::Magenta,
                notice: Color::Magenta,
                muted: Color::DarkGray,
                text: Color::Reset,
            },
            _ => Self {
                accent: Color::Cyan,
                border: Color::DarkGray,
                border_active: Color::Cyan,
                border_busy: Color::Yellow,
                border_plan: Color::Magenta,
                border_paused: Color::Red,
                user: Color::Cyan,
                tool: Color::Yellow,
                ok: Color::Green,
                err: Color::Red,
                warn: Color::Yellow,
                notice: Color::Magenta,
                muted: Color::DarkGray,
                text: Color::Reset,
            },
        }
    }
}

struct App {
    items: Vec<Item>,
    input: Vec<char>,
    cursor: usize,
    history: Vec<String>,
    history_at: Option<usize>,
    scroll: usize,
    running: Option<Arc<Control>>,
    paused: bool,
    turn_started: Option<Instant>,
    last_turn_duration: Option<Duration>,
    active_tool: Option<String>,
    tick: usize,
    approval: Option<Pending>,
    question: Option<Question>,
    model_picker: Option<ModelPicker>,
    todos: Vec<String>,
    status: Status,
    quit: bool,
    plan: bool,
    theme: String,
    /// Saran autocomplete.
    hint: String,
    home: PathBuf,
    root: PathBuf,
    git_branch: Option<String>,
    show_sidebar: bool,
    compact_tools: bool,
    /// Isi popup perintah, pilihan, dan apakah ditutup dengan Esc.
    menu: Vec<(String, String)>,
    menu_sel: usize,
    menu_closed: bool,
}

impl Default for App {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            input: Vec::new(),
            cursor: 0,
            history: Vec::new(),
            history_at: None,
            scroll: 0,
            running: None,
            paused: false,
            turn_started: None,
            last_turn_duration: None,
            active_tool: None,
            tick: 0,
            approval: None,
            question: None,
            model_picker: None,
            todos: Vec::new(),
            status: Status::default(),
            quit: false,
            plan: false,
            theme: String::new(),
            hint: String::new(),
            home: PathBuf::new(),
            root: PathBuf::new(),
            git_branch: None,
            show_sidebar: true,
            compact_tools: false,
            menu: Vec::new(),
            menu_sel: 0,
            menu_closed: false,
        }
    }
}

/// Perintah bawaan untuk popup menu.
const COMMANDS: &[(&str, &str)] = &[
    ("/help", "daftar bantuan"),
    ("/new", "sesi baru"),
    ("/plan", "mode rencana dulu"),
    ("/go", "jalankan rencana"),
    ("/model", "lihat / ganti profil model"),
    ("/security", "mode keamanan: manual, smart, yolo, off"),
    ("/cd", "<folder> pindah workdir"),
    ("/workdir", "<folder> pindah workdir"),
    ("/sandbox", "on | off kunci akses folder"),
    ("/tools", "list | install <git|folder> | remove <nama>"),
    ("/status", "status sesi"),
    ("/usage", "token dan biaya sesi ini"),
    ("/context", "perkiraan isi konteks"),
    ("/compact", "ringkas konteks"),
    ("/retry", "ulang giliran terakhir"),
    ("/undo", "batalkan edit file terakhir"),
    ("/review", "review perubahan"),
    ("/tasks", "daftar tugas"),
    ("/orchestrate", "<tujuan> dikerjakan tim agent"),
    ("/board", "papan tugas"),
    ("/group", "<bot1,bot2> <topik> diskusi"),
    ("/pause", "stop darurat"),
    ("/unpause", "cabut stop darurat"),
    ("/moa", "<tanya> ke beberapa model"),
    ("/personality", "gaya bicara"),
    ("/memory", "lihat / atur memori"),
    ("/search", "cari di sesi lama"),
    ("/recall", "ringkas obrolan lama"),
    ("/reflect", "simpan preferensi dari obrolan"),
    ("/learn", "jadikan tugas tadi skill"),
    ("/skills", "daftar skill"),
    ("/curator", "rapikan skill"),
    ("/journey", "timeline yang dipelajari"),
    ("/insights", "statistik pemakaian"),
    ("/daily", "ringkasan harian"),
    ("/devices", "perangkat IoT"),
    ("/mcp", "server MCP"),
    ("/ps", "proses background"),
    ("/sessions", "daftar sesi"),
    ("/resume", "<id> lanjutkan sesi"),
    ("/fork", "cabangkan sesi"),
    ("/rename", "<judul> sesi"),
    ("/export", "simpan sesi ke markdown"),
    ("/delete", "<id> hapus sesi"),
    ("/theme", "dark, light, mono"),
    ("/quit", "keluar"),
];

fn load_history(home: &Path) -> Vec<String> {
    let text = fs::read_to_string(home.join("history.jsonl")).unwrap_or_default();
    let mut all: Vec<String> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    all.split_off(all.len().saturating_sub(200))
}

fn read_git_branch(root: &Path) -> Option<String> {
    let mut dir = Some(root);
    while let Some(cur) = dir {
        let dot_git = cur.join(".git");
        let head_path = if dot_git.is_dir() {
            Some(dot_git.join("HEAD"))
        } else if dot_git.is_file() {
            fs::read_to_string(&dot_git).ok().and_then(|s| {
                let rel = s.trim().strip_prefix("gitdir:")?.trim();
                let p = Path::new(rel);
                Some(if p.is_absolute() {
                    p.join("HEAD")
                } else {
                    cur.join(p).join("HEAD")
                })
            })
        } else {
            None
        };
        if let Some(head_file) = head_path {
            let head = fs::read_to_string(head_file).ok()?;
            let head = head.trim();
            if let Some(branch) = head.strip_prefix("ref: refs/heads/") {
                return Some(branch.to_string());
            }
            if !head.is_empty() {
                return Some(head.chars().take(7).collect());
            }
            return None;
        }
        dir = cur.parent();
    }
    None
}

fn format_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 100_000 {
        format!("{}k", n / 1000)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn format_duration(d: Duration) -> String {
    let secs = d.as_secs_f64();
    if secs >= 60.0 {
        let mins = (secs / 60.0).floor() as u64;
        let rem = secs % 60.0;
        format!("{mins}m{rem:.0}s")
    } else {
        format!("{secs:.1}s")
    }
}

fn truncate_chars(s: &str, max: usize) -> String {
    let clean_s = clean(s);
    if clean_s.chars().count() <= max {
        return clean_s;
    }
    if max <= 1 {
        return "…".into();
    }
    let head: String = clean_s.chars().take(max - 1).collect();
    format!("{head}…")
}

/// Sesuaikan warna dengan tema (dark = bawaan).
fn tint(lines: &mut [Line<'static>], theme: &str) {
    let map = |c: Option<Color>| match theme {
        "mono" => None,
        "light" => c.map(|c| match c {
            Color::Cyan => Color::Blue,
            Color::Yellow => Color::Magenta,
            other => other,
        }),
        _ => c,
    };
    for line in lines {
        line.style.fg = map(line.style.fg);
        for span in &mut line.spans {
            span.style.fg = map(span.style.fg);
        }
    }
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

    // Thread pembaca: event yang datang beruntun (paste) dikirim sebagai satu paket.
    let (key_tx, mut keys) = mpsc::unbounded_channel::<Vec<Term>>();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_reader = stop.clone();
    let reader = std::thread::spawn(move || {
        while !stop_reader.load(Ordering::Relaxed) {
            if !event::poll(Duration::from_millis(50)).unwrap_or(false) {
                continue;
            }
            let mut batch = Vec::new();
            while let Ok(e) = event::read() {
                batch.push(e);
                if !event::poll(Duration::from_millis(1)).unwrap_or(false) {
                    break;
                }
            }
            if key_tx.send(batch).is_err() {
                break;
            }
        }
    });

    let mut reminders = tokio::time::interval(Duration::from_secs(30));
    let mut spinner = tokio::time::interval(Duration::from_millis(120));
    let mut terminal: DefaultTerminal = ratatui::init();
    let git_branch = read_git_branch(&root);
    let mut app = App {
        history: load_history(&home),
        home,
        root,
        theme,
        git_branch,
        ..App::default()
    };
    app.load_menu();
    let result = loop {
        if let Err(e) = terminal.draw(|f| draw(f, &mut app)) {
            break Err(e.into());
        }
        tokio::select! {
            _ = spinner.tick(), if app.running.is_some() => {
                app.tick = app.tick.wrapping_add(1);
            }
            _ = reminders.tick() => {
                let due = crate::assistant::due_reminders(&app.home);
                if !due.is_empty() {
                    // Bunyi bel terminal.
                    print!("\x07");
                    let _ = std::io::stdout().flush();
                    app.items.extend(due.into_iter().map(Item::Notice));
                }
            }
            Some(batch) = keys.recv() => {
                // Hanya tombol ditekan (Windows juga mengirim event lepas).
                let pressed: Vec<KeyEvent> = batch
                    .into_iter()
                    .filter_map(|e| match e {
                        Term::Key(k) if k.kind != KeyEventKind::Release => Some(k),
                        _ => None,
                    })
                    .collect();
                let n = pressed.len();
                for (i, k) in pressed.into_iter().enumerate() {
                    app.key(k, i + 1 < n, &jobs);
                }
            }
            Some(e) = events.recv() => {
                app.event(e);
                while let Ok(e) = events.try_recv() {
                    app.event(e);
                }
            }
        }
        if app.quit {
            break Ok(());
        }
    };
    ratatui::restore();
    stop.store(true, Ordering::Relaxed);
    let _ = reader.join();
    if let Some(ctl) = &app.running {
        ctl.cancel.cancel();
    }
    drop(app);
    drop(jobs);
    let _ = tokio::time::timeout(Duration::from_secs(10), worker).await;
    result
}

impl App {
    fn event(&mut self, e: Event) {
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
            Event::Approval {
                title,
                detail,
                risky,
                reply,
            } => {
                self.approval = Some(Pending {
                    title,
                    detail,
                    risky,
                    reply,
                    scroll: 0,
                });
            }
            Event::Todos(t) => self.todos = t,
            Event::Ask {
                question,
                options,
                reply,
            } => {
                self.items.push(Item::Notice(question.clone()));
                self.scroll = 0;
                self.question = Some(Question {
                    prompt: question,
                    options,
                    selected: 0,
                    reply,
                });
            }
            Event::Models {
                current,
                models,
                reply,
            } => {
                let selected = models.iter().position(|m| m == &current).unwrap_or(0);
                self.model_picker = Some(ModelPicker {
                    current,
                    models,
                    filter: String::new(),
                    selected,
                    reply,
                });
            }
            Event::Status(s) => {
                self.plan = s.plan;
                if !s.root.is_empty() {
                    let next = PathBuf::from(&s.root);
                    if next != self.root {
                        self.root = next;
                        self.git_branch = read_git_branch(&self.root);
                    }
                }
                self.status = s;
            }
            Event::History(h) => {
                self.items = h
                    .into_iter()
                    .map(|(role, t)| {
                        if role == "user" {
                            Item::User(t)
                        } else {
                            Item::Assistant(t)
                        }
                    })
                    .collect();
                self.scroll = 0;
            }
            Event::Done => {
                // Pesan sela yang belum sempat dipakai dikembalikan ke input.
                if let Some(ctl) = self.running.take() {
                    let left = ctl
                        .steer
                        .lock()
                        .map(|mut s| std::mem::take(&mut *s))
                        .unwrap_or_default();
                    if !left.is_empty() && self.input.is_empty() {
                        self.set_input(&left.join("\n"));
                    }
                }
                if let Some(started) = self.turn_started.take() {
                    self.last_turn_duration = Some(started.elapsed());
                }
                self.paused = false;
                self.active_tool = None;
                self.approval = None;
                self.question = None;
                self.model_picker = None;
                self.git_branch = read_git_branch(&self.root);
            }
        }
    }

    fn set_input(&mut self, s: &str) {
        self.input = s.chars().collect();
        self.cursor = self.input.len();
    }

    /// Isi ulang popup: perintah bawaan, lalu perintah kustom dan skill.
    fn load_menu(&mut self) {
        self.menu = COMMANDS
            .iter()
            .map(|(n, d)| (n.to_string(), d.to_string()))
            .collect();
        for (name, about) in crate::skills::menu(&self.home, &self.root) {
            if !self.menu.iter().any(|m| m.0 == name) {
                self.menu.push((name, about));
            }
        }
    }

    /// Cocok dengan yang sedang diketik; kosong = popup tidak tampil.
    fn matches(&self) -> Vec<(String, String)> {
        let busy = self.running.is_some()
            || self.approval.is_some()
            || self.question.is_some()
            || self.model_picker.is_some();
        let typing =
            self.input.first() == Some(&'/') && !self.input.iter().any(|c| c.is_whitespace());
        if busy || !typing || self.menu_closed || self.history_at.is_some() {
            return Vec::new();
        }
        let typed: String = self.input.iter().collect();
        self.menu
            .iter()
            .filter(|m| m.0.starts_with(&typed))
            .cloned()
            .collect()
    }

    /// `true` kalau tombolnya dipakai popup.
    fn menu_key(&mut self, code: KeyCode) -> bool {
        let found = self.matches();
        if found.is_empty() {
            return false;
        }
        let sel = self.menu_sel.min(found.len() - 1);
        match code {
            KeyCode::Up => self.menu_sel = sel.checked_sub(1).unwrap_or(found.len() - 1),
            KeyCode::Down => self.menu_sel = (sel + 1) % found.len(),
            KeyCode::Esc => self.menu_closed = true,
            KeyCode::Tab | KeyCode::Enter => {
                let typed: String = self.input.iter().collect();
                // Sudah diketik lengkap: Enter langsung menjalankan.
                if code == KeyCode::Enter && found.iter().any(|m| m.0 == typed) {
                    return false;
                }
                // Pilihan model: Enter langsung ganti, Tab hanya mengisi.
                if found[sel].0.starts_with("/model ") {
                    self.set_input(&found[sel].0);
                    return code == KeyCode::Tab;
                }
                self.set_input(&format!("{} ", found[sel].0));
            }
            _ => return false,
        }
        true
    }

    fn insert(&mut self, c: char) {
        if c == '/' && self.input.is_empty() {
            self.load_menu();
        }
        self.menu_sel = 0;
        self.menu_closed = false;
        self.history_at = None;
        self.input.insert(self.cursor, c);
        self.cursor += 1;
    }

    fn submit(&mut self, jobs: &mpsc::UnboundedSender<Job>) {
        let text: String = self.input.iter().collect::<String>().trim().to_string();
        if text.is_empty() {
            return;
        }
        if text.starts_with('/') && self.running.is_some() {
            self.items
                .push(Item::Notice("perintah / hanya bisa saat agent diam".into()));
            return;
        }
        self.set_input("");
        self.history.push(text.clone());
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.home.join("history.jsonl"))
        {
            let _ = writeln!(
                f,
                "{}",
                serde_json::json!(crate::redact::redact(&text, &[]))
            );
        }
        self.history_at = None;
        self.scroll = 0;
        if text == "/quit" || text == "/exit" {
            self.quit = true;
        } else if let Some(name) = text.strip_prefix("/theme") {
            self.set_theme(name.trim());
        } else if let Some(ctl) = &self.running {
            if let Ok(mut s) = ctl.steer.lock() {
                s.push(text.clone());
            }
            self.items.push(Item::User(format!("(sela) {text}")));
        } else {
            let ctl = Arc::new(Control::default());
            self.running = Some(ctl.clone());
            self.paused = false;
            self.turn_started = Some(Instant::now());
            self.last_turn_duration = None;
            self.active_tool = None;
            if text.starts_with('/') {
                let _ = jobs.send(Job::Command(text, ctl));
            } else {
                self.items.push(Item::User(text.clone()));
                let _ = jobs.send(Job::Turn(text, ctl));
            }
        }
    }

    fn set_theme(&mut self, name: &str) {
        if !["dark", "light", "mono"].contains(&name) {
            self.items
                .push(Item::Notice("tema: dark, light, mono".into()));
            return;
        }
        self.theme = name.to_string();
        let saved = crate::config::Config::load_global().and_then(|mut c| {
            c.theme = name.to_string();
            c.save()
        });
        if let Err(e) = saved {
            self.items
                .push(Item::Notice(format!("tema tidak tersimpan: {e}")));
        }
    }

    /// Tab: lengkapi /perintah atau @file.
    fn complete(&mut self) {
        let start = self.input[..self.cursor]
            .iter()
            .rposition(|c| c.is_whitespace())
            .map_or(0, |i| i + 1);
        let token: String = self.input[start..self.cursor].iter().collect();
        let found: Vec<String> = if start == 0 && token.starts_with('/') {
            self.menu
                .iter()
                .filter(|m| m.0.starts_with(&token))
                .map(|m| m.0.clone())
                .collect()
        } else if let Some(partial) = token.strip_prefix('@') {
            let split = partial.rfind(['/', '\\']).map_or(0, |i| i + 1);
            let (dir, prefix) = partial.split_at(split);
            let mut names: Vec<String> = fs::read_dir(self.root.join(dir))
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().into_string().ok()?;
                    let hidden = name.starts_with('.') && !prefix.starts_with('.');
                    let slash = if e.path().is_dir() { "/" } else { "" };
                    (name.starts_with(prefix) && !hidden).then(|| format!("@{dir}{name}{slash}"))
                })
                .collect();
            names.sort();
            names
        } else {
            for _ in 0..4 {
                self.insert(' ');
            }
            return;
        };
        let Some(first) = found.first() else {
            self.hint = "tidak ada yang cocok".into();
            return;
        };
        let common = found.iter().fold(first.clone(), |acc, s| {
            acc.chars()
                .zip(s.chars())
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a)
                .collect()
        });
        self.input.drain(start..self.cursor);
        self.cursor = start;
        for c in common.chars() {
            self.insert(c);
        }
        if found.len() == 1 && !common.ends_with('/') {
            self.insert(' ');
        } else if found.len() > 1 {
            self.hint = found.iter().take(8).cloned().collect::<Vec<_>>().join("  ");
        }
    }

    fn key(&mut self, k: KeyEvent, more_coming: bool, jobs: &mpsc::UnboundedSender<Job>) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        if ctrl && k.code == KeyCode::Char('c') {
            match &self.running {
                Some(ctl) if !ctl.cancel.is_cancelled() => ctl.cancel.cancel(),
                _ => self.quit = true,
            }
            self.approval = None;
            self.question = None;
            self.model_picker = None;
            return;
        }
        if let Some(mp) = &mut self.model_picker {
            if more_coming {
                return;
            }
            let list_len = mp.filtered().len();
            match k.code {
                KeyCode::Up => {
                    if list_len > 0 {
                        let sel = mp.selected.min(list_len - 1);
                        mp.selected = sel.checked_sub(1).unwrap_or(list_len - 1);
                    }
                }
                KeyCode::Down => {
                    if list_len > 0 {
                        let sel = mp.selected.min(list_len - 1);
                        mp.selected = (sel + 1) % list_len;
                    }
                }
                KeyCode::PageUp => {
                    mp.selected = mp.selected.saturating_sub(8);
                }
                KeyCode::PageDown => {
                    if list_len > 0 {
                        mp.selected = (mp.selected + 8).min(list_len - 1);
                    }
                }
                KeyCode::Backspace => {
                    mp.filter.pop();
                    mp.selected = 0;
                }
                KeyCode::Char(c) if !ctrl || alt => {
                    mp.filter.push(c);
                    mp.selected = 0;
                }
                KeyCode::Enter => {
                    let chosen = mp
                        .filtered()
                        .get(mp.selected.min(list_len.saturating_sub(1)))
                        .map(|s| (*s).clone());
                    if let Some(mp) = self.model_picker.take() {
                        let _ = mp.reply.send(chosen);
                    }
                }
                KeyCode::Esc => {
                    if let Some(mp) = self.model_picker.take() {
                        let _ = mp.reply.send(None);
                    }
                }
                _ => {}
            }
            return;
        }
        if let Some(q) = &mut self.question {
            // Ketikan dari paste tidak boleh memilih.
            if more_coming {
                return;
            }
            let picked = match k.code {
                KeyCode::Up => {
                    if !q.options.is_empty() {
                        q.selected = q.selected.checked_sub(1).unwrap_or(q.options.len() - 1);
                    }
                    return;
                }
                KeyCode::Down => {
                    if !q.options.is_empty() {
                        q.selected = (q.selected + 1) % q.options.len();
                    }
                    return;
                }
                KeyCode::Enter => q.options.get(q.selected).cloned(),
                KeyCode::Char(c) => c
                    .to_digit(10)
                    .and_then(|n| q.options.get((n as usize).checked_sub(1)?))
                    .cloned(),
                KeyCode::Esc => None,
                _ => return,
            };
            if picked.is_none() && k.code != KeyCode::Esc {
                return;
            }
            if let (Some(answer), Some(q)) = (picked, self.question.take()) {
                self.items.push(Item::User(answer.clone()));
                let _ = q.reply.send(answer);
            }
            self.question = None;
            return;
        }
        if self.approval.is_some() {
            // Tombol dari paste tidak boleh menyetujui apa pun.
            if more_coming {
                return;
            }
            let answer = match k.code {
                KeyCode::Char('y') => Answer::Once,
                KeyCode::Char('a') => Answer::Always,
                KeyCode::Char('n') | KeyCode::Esc => Answer::Reject,
                code => {
                    if let Some(p) = &mut self.approval {
                        match code {
                            KeyCode::Up => p.scroll = p.scroll.saturating_sub(1),
                            KeyCode::Down => p.scroll += 1,
                            KeyCode::PageUp => p.scroll = p.scroll.saturating_sub(10),
                            KeyCode::PageDown => p.scroll += 10,
                            _ => {}
                        }
                    }
                    return;
                }
            };
            if let Some(p) = self.approval.take() {
                let _ = p.reply.send(answer);
            }
            return;
        }
        self.hint.clear();
        if !more_coming && !ctrl && !alt && self.menu_key(k.code) {
            return;
        }
        match k.code {
            // Tab yang ikut ter-paste tetap jadi spasi.
            KeyCode::Tab if more_coming => self.insert('\t'),
            KeyCode::Tab => self.complete(),
            KeyCode::Esc => {
                if let Some(ctl) = &self.running {
                    ctl.cancel.cancel();
                } else if self.scroll > 0 {
                    self.scroll = 0;
                }
            }
            KeyCode::Char('b') if ctrl => {
                self.show_sidebar = !self.show_sidebar;
            }
            KeyCode::Char('o') if ctrl => {
                self.compact_tools = !self.compact_tools;
            }
            KeyCode::Char('p') if ctrl => {
                if let Some(ctl) = &self.running {
                    let paused = !ctl.paused.load(Ordering::Relaxed);
                    ctl.paused.store(paused, Ordering::Relaxed);
                    self.paused = paused;
                    let msg = if paused {
                        "dijeda (Ctrl+P lanjut)"
                    } else {
                        "lanjut"
                    };
                    self.items.push(Item::Notice(msg.into()));
                }
            }
            KeyCode::Char('j') if ctrl => self.insert('\n'),
            KeyCode::Enter if alt || more_coming => self.insert('\n'),
            KeyCode::Enter => self.submit(jobs),
            // AltGr terbaca sebagai Ctrl+Alt, jadi tetap diketik.
            KeyCode::Char(c) if !ctrl || alt => self.insert(c),
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.input.remove(self.cursor);
                self.menu_sel = 0;
                self.menu_closed = false;
                self.history_at = None;
            }
            KeyCode::Delete if self.cursor < self.input.len() => {
                self.input.remove(self.cursor);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.input.len()),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End if ctrl => self.scroll = 0,
            KeyCode::End => self.cursor = self.input.len(),
            KeyCode::PageUp => self.scroll += 10,
            KeyCode::PageDown => self.scroll = self.scroll.saturating_sub(10),
            KeyCode::Up if ctrl => self.scroll += 1,
            KeyCode::Down if ctrl => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Up if !self.history.is_empty() => {
                let i = self
                    .history_at
                    .map_or(self.history.len() - 1, |i| i.saturating_sub(1));
                self.history_at = Some(i);
                let s = self.history[i].clone();
                self.set_input(&s);
            }
            KeyCode::Down => {
                if let Some(i) = self.history_at {
                    self.history_at = (i + 1 < self.history.len()).then_some(i + 1);
                    let s = self
                        .history_at
                        .map(|i| self.history[i].clone())
                        .unwrap_or_default();
                    self.set_input(&s);
                }
            }
            _ => {}
        }
    }
}

fn style(c: Color) -> Style {
    Style::default().fg(c)
}

fn mode_color(mode: Mode, pal: &Palette) -> Color {
    match mode {
        Mode::Manual => pal.accent,
        Mode::Smart => pal.ok,
        Mode::Yolo => pal.warn,
        Mode::Off => pal.err,
    }
}

fn context_color(pct: u64, pal: &Palette) -> Color {
    if pct >= 85 {
        pal.err
    } else if pct >= 60 {
        pal.warn
    } else {
        pal.ok
    }
}

fn progress_bar(ratio: f64, width: usize) -> String {
    let clamped = ratio.clamp(0.0, 1.0);
    let filled = (clamped * width as f64).round() as usize;
    let empty = width.saturating_sub(filled);
    format!("{}{}", "█".repeat(filled), "░".repeat(empty))
}

fn plain_prefixed(
    out: &mut Vec<Line<'static>>,
    text: &str,
    first_prefix: &str,
    next_prefix: &str,
    prefix_style: Style,
    text_style: Style,
    width: usize,
) {
    let cont = Style::default();
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        out.push(Line::from(Span::styled(
            first_prefix.to_string(),
            prefix_style,
        )));
        return;
    }
    for (i, line) in lines.into_iter().enumerate() {
        let lead = if i == 0 { first_prefix } else { next_prefix };
        let spans = vec![
            Span::styled(lead.to_string(), prefix_style),
            Span::styled(clean(line), text_style),
        ];
        out.extend(wrap_with_prefix(
            spans,
            width,
            next_prefix,
            if i == 0 { cont } else { prefix_style },
        ));
    }
}

fn diff_lines(text: &str, width: usize, pal: &Palette) -> Vec<Line<'static>> {
    text.lines()
        .flat_map(|l| {
            let st = match l.chars().next() {
                Some('+') => style(pal.ok),
                Some('-') => style(pal.err),
                Some('@') => style(pal.accent).add_modifier(Modifier::BOLD),
                _ => style(pal.text),
            };
            wrap(vec![Span::styled(clean(l), st)], width)
        })
        .collect()
}

fn draw_header(f: &mut Frame, area: Rect, app: &App, pal: &Palette) {
    let s = &app.status;
    let folder = app
        .root
        .file_name()
        .and_then(|n| n.to_str())
        .map(clean)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| clean(&app.root.display().to_string()));

    let mut right_spans: Vec<Span<'static>> = Vec::new();
    if app.paused {
        right_spans.push(Span::styled(
            " ⏸ DIJEDA ",
            style(pal.err).add_modifier(Modifier::REVERSED | Modifier::BOLD),
        ));
    } else if let Some(started) = app.turn_started {
        let spin = SPINNER[app.tick % SPINNER.len()];
        let elapsed = format_duration(started.elapsed());
        let label = match &app.active_tool {
            Some(t) => format!(" {spin} {} ({elapsed}) ", truncate_chars(t, 24)),
            None => format!(" {spin} BEKERJA ({elapsed}) "),
        };
        right_spans.push(Span::styled(
            label,
            style(pal.border_busy).add_modifier(Modifier::BOLD),
        ));
    } else if app.plan {
        right_spans.push(Span::styled(
            " ◎ PLAN ",
            style(pal.border_plan).add_modifier(Modifier::REVERSED | Modifier::BOLD),
        ));
    } else {
        right_spans.push(Span::styled(
            " ● SIAP ",
            style(pal.ok).add_modifier(Modifier::BOLD),
        ));
    }
    right_spans.push(Span::raw(" "));
    right_spans.push(Span::styled(
        format!(" {} ", s.mode.label().to_uppercase()),
        style(mode_color(s.mode, pal)).add_modifier(Modifier::REVERSED | Modifier::BOLD),
    ));

    let right_w: usize = right_spans.iter().map(|sp| sp.content.width()).sum();
    let max_left = (area.width as usize).saturating_sub(right_w + 1);

    let mut left_spans: Vec<Span<'static>> = vec![
        Span::styled(
            " 0 ",
            style(pal.accent).add_modifier(Modifier::REVERSED | Modifier::BOLD),
        ),
        Span::styled(
            format!(" v{} ", env!("CARGO_PKG_VERSION")),
            style(pal.muted),
        ),
    ];
    let mut used_left: usize = left_spans.iter().map(|sp| sp.content.width()).sum();

    if used_left + 4 < max_left {
        let dir_label = format!(
            "📁 {}",
            truncate_chars(&folder, (max_left - used_left).min(24))
        );
        used_left += dir_label.width();
        left_spans.push(Span::styled(
            dir_label,
            style(pal.text).add_modifier(Modifier::BOLD),
        ));
    }

    if let Some(branch) = &app.git_branch {
        if used_left + 6 < max_left {
            let b = format!(
                "  ⎇ {}",
                truncate_chars(branch, (max_left - used_left).min(22))
            );
            used_left += b.width();
            left_spans.push(Span::styled(b, style(pal.accent)));
        }
    }

    if !s.session.is_empty() && used_left + 10 < max_left {
        let sess_text = match &s.session_title {
            Some(t) => truncate_chars(t, (max_left - used_left).saturating_sub(4).min(24)),
            None => s
                .session
                .chars()
                .rev()
                .take(8)
                .collect::<String>()
                .chars()
                .rev()
                .collect(),
        };
        let label = format!("  · {sess_text}");
        used_left += label.width();
        left_spans.push(Span::styled(label, style(pal.muted)));
    }

    let gap = (area.width as usize).saturating_sub(used_left + right_w);
    left_spans.push(Span::raw(" ".repeat(gap)));
    left_spans.extend(right_spans);
    f.render_widget(Paragraph::new(Line::from(left_spans)), area);
}

fn welcome_lines(app: &App, width: usize, height: usize, pal: &Palette) -> Vec<Line<'static>> {
    let s = &app.status;
    let folder = clean(&app.root.display().to_string());
    let model = if s.model.is_empty() {
        "-"
    } else {
        s.model.as_str()
    };
    let mem = if s.memory_on { "on" } else { "off" };

    let ascii = [
        r#" ________     "#,
        r#"|\   __  \    "#,
        r#"\ \  \|\  \   "#,
        r#" \ \  \\\  \  "#,
        r#"  \ \  \\\  \ "#,
        r#"   \ \_______\"#,
        r#"    \|_______|"#,
    ];

    let info: Vec<Vec<Span<'static>>> = vec![
        vec![
            Span::styled("zero", style(pal.accent).add_modifier(Modifier::BOLD)),
            Span::styled(format!(" v{}", env!("CARGO_PKG_VERSION")), style(pal.muted)),
            if let Some(b) = &app.git_branch {
                Span::styled(
                    format!("  ·  ⎇ {}", truncate_chars(b, 20)),
                    style(pal.accent),
                )
            } else {
                Span::raw("")
            },
        ],
        vec![
            Span::styled("Folder : ", style(pal.muted)),
            Span::styled(
                truncate_chars(&folder, width.saturating_sub(24)),
                style(pal.text),
            ),
        ],
        vec![
            Span::styled("Model  : ", style(pal.muted)),
            Span::styled(
                clean(&s.profile),
                style(pal.text).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" ({})", truncate_chars(model, width.saturating_sub(32))),
                style(pal.muted),
            ),
        ],
        vec![
            Span::styled("Mode   : ", style(pal.muted)),
            Span::styled(
                s.mode.label(),
                style(mode_color(s.mode, pal)).add_modifier(Modifier::BOLD),
            ),
            Span::styled("  ·  memori ", style(pal.muted)),
            Span::styled(mem, style(if s.memory_on { pal.ok } else { pal.muted })),
            if app.plan {
                Span::styled(
                    "  ·  PLAN",
                    style(pal.border_plan).add_modifier(Modifier::BOLD),
                )
            } else {
                Span::raw("")
            },
        ],
        vec![
            Span::styled("/help", style(pal.accent)),
            Span::styled(" bantuan  ·  ", style(pal.muted)),
            Span::styled("/plan", style(pal.accent)),
            Span::styled(" rencana  ·  ", style(pal.muted)),
            Span::styled("@file", style(pal.tool)),
            Span::styled(" referensi", style(pal.muted)),
        ],
    ];

    let mut box_lines: Vec<Line<'static>> = Vec::new();
    if width >= 60 {
        for (idx, art) in ascii.iter().enumerate() {
            let mut row = vec![Span::styled(
                format!(" {art}  "),
                style(pal.accent).add_modifier(Modifier::BOLD),
            )];
            if let Some(spans) = idx.checked_sub(1).and_then(|i| info.get(i)) {
                row.extend(spans.iter().cloned());
            }
            box_lines.push(Line::from(row));
        }
    } else {
        for art in ascii {
            box_lines.push(Line::styled(
                format!(" {art}"),
                style(pal.accent).add_modifier(Modifier::BOLD),
            ));
        }
        box_lines.push(Line::default());
        for spans in info {
            let mut row = vec![Span::raw(" ")];
            row.extend(spans);
            box_lines.push(Line::from(row));
        }
    }

    let mut out = Vec::new();
    let pad_top = height.saturating_sub(box_lines.len()) / 3;
    for _ in 0..pad_top {
        out.push(Line::default());
    }
    for line in box_lines.drain(..) {
        out.extend(wrap(line.spans, width));
    }
    out
}

fn draw_chat(f: &mut Frame, area: Rect, app: &mut App, pal: &Palette) {
    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(style(pal.border));

    let msg_title = if app.status.message_count > 0 {
        format!(" percakapan ({}) ", app.status.message_count)
    } else {
        " percakapan ".into()
    };
    block = block.title(Span::styled(
        msg_title,
        style(pal.text).add_modifier(Modifier::BOLD),
    ));

    if app.scroll > 0 {
        block = block.title_top(
            Line::from(Span::styled(
                format!(" ↑ {} baris (PgDn/Ctrl+End) ", app.scroll),
                style(pal.warn).add_modifier(Modifier::BOLD),
            ))
            .right_aligned(),
        );
    } else if app.running.is_none() {
        if let Some(d) = app.last_turn_duration {
            block = block.title_top(
                Line::from(Span::styled(
                    format!(" ✓ {} ", format_duration(d)),
                    style(pal.muted),
                ))
                .right_aligned(),
            );
        }
    }

    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.width < 2 || inner.height < 1 {
        return;
    }

    let width = inner.width as usize;
    let height = inner.height as usize;

    let mut lines: Vec<Line<'static>> = if app.items.is_empty() {
        welcome_lines(app, width, height, pal)
    } else {
        let mut built = Vec::new();
        let mut prev_was_assistant = false;
        for item in &app.items {
            match item {
                Item::User(t) => {
                    if !built.is_empty() {
                        built.push(Line::default());
                    }
                    let bar = style(pal.user).add_modifier(Modifier::BOLD);
                    let txt = style(pal.text).add_modifier(Modifier::BOLD);
                    plain_prefixed(&mut built, t, "▎ ", "▎ ", bar, txt, width);
                    prev_was_assistant = false;
                }
                Item::Assistant(t) => {
                    if !built.is_empty() && !prev_was_assistant {
                        built.push(Line::default());
                    }
                    let mut md = markdown::render(t, width);
                    tint(&mut md, &app.theme);
                    built.extend(md);
                    prev_was_assistant = true;
                }
                Item::Tool(t) => {
                    plain_prefixed(
                        &mut built,
                        t,
                        "⚙ ",
                        "  ",
                        style(pal.tool).add_modifier(Modifier::BOLD),
                        style(pal.tool),
                        width,
                    );
                    prev_was_assistant = false;
                }
                Item::Output(ok, t) => {
                    let (icon, icon_st, txt_st) = if *ok {
                        ("  ✓ ", style(pal.ok), style(pal.muted))
                    } else {
                        (
                            "  ✗ ",
                            style(pal.err).add_modifier(Modifier::BOLD),
                            style(pal.err),
                        )
                    };
                    if app.compact_tools && *ok {
                        let all: Vec<&str> = t.lines().collect();
                        let first = all.first().copied().unwrap_or("(kosong)");
                        let extra = if all.len() > 1 {
                            format!(" (+{} baris)", all.len() - 1)
                        } else {
                            String::new()
                        };
                        let summary = format!(
                            "{}{}",
                            truncate_chars(first, width.saturating_sub(18)),
                            extra
                        );
                        plain_prefixed(&mut built, &summary, icon, "    ", icon_st, txt_st, width);
                    } else {
                        plain_prefixed(&mut built, t, icon, "  │ ", icon_st, txt_st, width);
                    }
                    prev_was_assistant = false;
                }
                Item::Notice(t) => {
                    let low = t.to_lowercase();
                    let is_alert = low.contains("error")
                        || low.contains("gagal")
                        || low.contains("stop darurat")
                        || low.contains("dihentikan")
                        || low.contains("batas ");
                    let (lead, st) = if is_alert {
                        ("⚠ ", style(pal.warn).add_modifier(Modifier::BOLD))
                    } else {
                        ("ℹ ", style(pal.notice))
                    };
                    plain_prefixed(&mut built, t, lead, "  ", st, st, width);
                    prev_was_assistant = false;
                }
            }
        }
        if let Some(started) = app.turn_started {
            built.push(Line::default());
            let elapsed = format_duration(started.elapsed());
            let activity = if app.paused {
                Line::from(vec![
                    Span::styled("⏸ ", style(pal.err).add_modifier(Modifier::BOLD)),
                    Span::styled(
                        "Dijeda — tekan Ctrl+P untuk lanjut atau Esc untuk berhenti",
                        style(pal.warn),
                    ),
                ])
            } else {
                let spin = SPINNER[app.tick % SPINNER.len()];
                let label = match &app.active_tool {
                    Some(t) => format!(
                        "Menjalankan {}… ({elapsed})",
                        truncate_chars(t, width.saturating_sub(24))
                    ),
                    None => format!("Menunggu / menulis respons… ({elapsed})"),
                };
                Line::from(vec![
                    Span::styled(
                        format!("{spin} "),
                        style(pal.border_busy).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(label, style(pal.muted)),
                ])
            };
            built.extend(wrap(activity.spans, width));
        }
        built
    };

    let total = lines.len();
    let max_scroll = total.saturating_sub(height);
    app.scroll = app.scroll.min(max_scroll);
    let top = max_scroll - app.scroll;
    let visible: Vec<Line> = lines.drain(top..(top + height).min(total)).collect();
    f.render_widget(Paragraph::new(visible), inner);

    if total > height {
        let mut sb_state = ScrollbarState::new(max_scroll).position(top);
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .thumb_symbol("┃")
                .track_symbol(Some("│"))
                .style(style(pal.border)),
            area,
            &mut sb_state,
        );
    }
}

fn draw_sidebar(f: &mut Frame, area: Rect, app: &App, pal: &Palette) {
    let show_keys = area.height >= 24;
    let keys_h = if show_keys { 5 } else { 0 };
    let [info_area, todo_area, keys_area] = Layout::vertical([
        Constraint::Length(11),
        Constraint::Min(5),
        Constraint::Length(keys_h),
    ])
    .areas(area);

    let s = &app.status;
    let iw = info_area.width.saturating_sub(3) as usize;
    let ctx_bar = if let Some(win) = s.context_window.filter(|w| *w > 0) {
        let pct = ((s.context_tokens as f64 / win as f64) * 100.0)
            .min(100.0)
            .round() as u64;
        let bar = progress_bar(s.context_tokens as f64 / win as f64, 10);
        let col = context_color(pct, pal);
        Line::from(vec![
            Span::styled("Konteks ", style(pal.muted)),
            Span::styled(bar, style(col)),
            Span::styled(format!(" {pct}%"), style(col).add_modifier(Modifier::BOLD)),
        ])
    } else {
        Line::from(vec![
            Span::styled("Konteks ", style(pal.muted)),
            Span::styled(
                format!("~{} tok", format_tokens(s.context_tokens)),
                style(pal.text),
            ),
        ])
    };
    let ctx_detail = if let Some(win) = s.context_window.filter(|w| *w > 0) {
        format!(
            "{} / {} tok",
            format_tokens(s.context_tokens),
            format_tokens(win)
        )
    } else {
        format!("{} pesan di sesi", s.message_count)
    };

    let cost_line = if let Some(b) = s.budget_usd {
        format!("${:.4} / ${:.2}", s.cost_usd, b)
    } else {
        format!("${:.4}", s.cost_usd)
    };

    let info_lines = vec![
        Line::from(vec![
            Span::styled("Profil  ", style(pal.muted)),
            Span::styled(
                truncate_chars(&s.profile, iw.saturating_sub(8)),
                style(pal.text).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("Model   ", style(pal.muted)),
            Span::styled(
                truncate_chars(
                    if s.model.is_empty() { "-" } else { &s.model },
                    iw.saturating_sub(8),
                ),
                style(pal.accent),
            ),
        ]),
        Line::from(vec![
            Span::styled("Izin    ", style(pal.muted)),
            Span::styled(
                s.mode.label(),
                style(mode_color(s.mode, pal)).add_modifier(Modifier::BOLD),
            ),
            Span::styled("  Plan ", style(pal.muted)),
            Span::styled(
                if app.plan { "ON" } else { "off" },
                style(if app.plan { pal.border_plan } else { pal.muted }),
            ),
        ]),
        Line::from(vec![
            Span::styled("Memori  ", style(pal.muted)),
            Span::styled(
                if s.memory_on { "on" } else { "off" },
                style(if s.memory_on { pal.ok } else { pal.muted }),
            ),
            Span::styled("  Cek ", style(pal.muted)),
            Span::styled(
                if s.unverified { "perlu!" } else { "aman" },
                style(if s.unverified { pal.warn } else { pal.ok }),
            ),
        ]),
        ctx_bar,
        Line::from(vec![
            Span::styled("        ", style(pal.muted)),
            Span::styled(ctx_detail, style(pal.muted)),
        ]),
        Line::from(vec![
            Span::styled("Token   ", style(pal.muted)),
            Span::styled(
                format!(
                    "{}↑ {}↓ ({}c)",
                    format_tokens(s.input_tokens),
                    format_tokens(s.output_tokens),
                    format_tokens(s.cached_tokens)
                ),
                style(pal.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("Biaya   ", style(pal.muted)),
            Span::styled(cost_line, style(pal.text).add_modifier(Modifier::BOLD)),
        ]),
    ];

    let info_block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(style(pal.border))
        .title(Span::styled(
            " sesi & konteks ",
            style(pal.accent).add_modifier(Modifier::BOLD),
        ));
    f.render_widget(Paragraph::new(info_lines).block(info_block), info_area);

    // Panel Tugas
    let done_count = app
        .todos
        .iter()
        .filter(|t| {
            let tr = t.trim_start();
            tr.starts_with("[x]") || tr.starts_with("[X]")
        })
        .count();
    let todo_title = if app.todos.is_empty() {
        " tugas ".to_string()
    } else {
        format!(" tugas ({done_count}/{}) ", app.todos.len())
    };
    let todo_w = todo_area.width.saturating_sub(2) as usize;
    let mut todo_lines: Vec<Line<'static>> = Vec::new();
    if app.todos.is_empty() {
        todo_lines.push(Line::styled("(belum ada tugas aktif)", style(pal.muted)));
    } else {
        for item in &app.todos {
            let trimmed = clean(item);
            let t = trimmed.trim_start();
            if let Some(rest) = t.strip_prefix("[x]").or_else(|| t.strip_prefix("[X]")) {
                plain_prefixed(
                    &mut todo_lines,
                    rest.trim_start(),
                    "✓ ",
                    "  ",
                    style(pal.ok),
                    style(pal.muted),
                    todo_w,
                );
            } else if let Some(rest) = t.strip_prefix("[ ]") {
                plain_prefixed(
                    &mut todo_lines,
                    rest.trim_start(),
                    "○ ",
                    "  ",
                    style(pal.warn),
                    style(pal.text),
                    todo_w,
                );
            } else {
                plain_prefixed(
                    &mut todo_lines,
                    t,
                    "• ",
                    "  ",
                    style(pal.accent),
                    style(pal.text),
                    todo_w,
                );
            }
        }
    }
    let todo_block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(style(pal.border))
        .title(Span::styled(
            todo_title,
            style(pal.accent).add_modifier(Modifier::BOLD),
        ));
    f.render_widget(Paragraph::new(todo_lines).block(todo_block), todo_area);

    if show_keys {
        let keys_lines = vec![
            Line::from(vec![
                Span::styled("Ctrl+B ", style(pal.accent)),
                Span::styled("panel  ", style(pal.muted)),
                Span::styled("Ctrl+O ", style(pal.accent)),
                Span::styled("tool", style(pal.muted)),
            ]),
            Line::from(vec![
                Span::styled("Ctrl+P ", style(pal.accent)),
                Span::styled("jeda   ", style(pal.muted)),
                Span::styled("Esc    ", style(pal.accent)),
                Span::styled("stop", style(pal.muted)),
            ]),
            Line::from(vec![
                Span::styled("PgUp/Dn", style(pal.accent)),
                Span::styled(" gulir  ", style(pal.muted)),
                Span::styled("Tab    ", style(pal.accent)),
                Span::styled("lengkapi", style(pal.muted)),
            ]),
        ];
        let keys_block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(style(pal.border))
            .title(Span::styled(" pintasan ", style(pal.muted)));
        f.render_widget(Paragraph::new(keys_lines).block(keys_block), keys_area);
    }
}

fn draw_input(f: &mut Frame, area: Rect, app: &App, pal: &Palette) {
    let before: String = app.input[..app.cursor].iter().collect();
    let row = before.matches('\n').count();
    let col = clean(before.rsplit('\n').next().unwrap_or(""));
    let col = col.as_str().width() as u16;
    let inner_w = area.width.saturating_sub(2);
    let inner_h = area.height.saturating_sub(2).max(1) as usize;
    let top = row.saturating_sub(inner_h - 1);
    let left = col.saturating_sub(inner_w.saturating_sub(1));
    let raw: String = app.input.iter().collect();
    let total_rows = raw.split('\n').count();

    let (title, border_col) = if app.paused {
        (
            " ⏸ dijeda · Ctrl+P lanjut · Esc stop ".to_string(),
            pal.border_paused,
        )
    } else if let Some(started) = app.turn_started {
        let spin = SPINNER[app.tick % SPINNER.len()];
        let elapsed = format_duration(started.elapsed());
        (
            format!(" {spin} bekerja ({elapsed}) · Enter sela · Ctrl+P jeda · Esc stop "),
            pal.border_busy,
        )
    } else if app.plan {
        (
            " pesan · MODE PLAN (/go jalankan) ".to_string(),
            pal.border_plan,
        )
    } else {
        (" pesan ".to_string(), pal.border_active)
    };

    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(style(border_col))
        .title(Span::styled(
            title,
            style(border_col).add_modifier(Modifier::BOLD),
        ));

    if !app.hint.is_empty() {
        block = block.title_bottom(Span::styled(
            format!(" {} ", clean(&app.hint)),
            style(pal.accent),
        ));
    }
    if total_rows > 1 {
        block = block.title_bottom(
            Line::from(Span::styled(
                format!(" baris {}/{} ", row + 1, total_rows),
                style(pal.muted),
            ))
            .right_aligned(),
        );
    }

    let text: Vec<Line> = if app.input.is_empty()
        && app.running.is_none()
        && app.approval.is_none()
        && app.question.is_none()
        && app.model_picker.is_none()
    {
        vec![Line::styled(
            "Ketik tugas, /perintah, atau @file… (Alt+Enter baris baru)",
            style(pal.muted),
        )]
    } else {
        raw.split('\n')
            .map(|l| Line::from(Span::styled(clean(l), style(pal.text))))
            .collect()
    };

    f.render_widget(
        Paragraph::new(text).scroll((top as u16, left)).block(block),
        area,
    );
    if app.approval.is_none() && app.question.is_none() && app.model_picker.is_none() {
        f.set_cursor_position((area.x + 1 + col - left, area.y + 1 + (row - top) as u16));
    }
}

fn draw_status_bar(f: &mut Frame, area: Rect, app: &App, pal: &Palette) {
    let s = &app.status;
    let ctx_span = if let Some(win) = s.context_window.filter(|w| *w > 0) {
        let pct = ((s.context_tokens as f64 / win as f64) * 100.0)
            .min(100.0)
            .round() as u64;
        Span::styled(format!("ctx {pct}%"), style(context_color(pct, pal)))
    } else {
        Span::styled(
            format!("ctx ~{}", format_tokens(s.context_tokens)),
            style(pal.muted),
        )
    };

    let mut left: Vec<Span<'static>> = vec![
        Span::styled(
            format!(" [{}]", s.mode.label()),
            style(mode_color(s.mode, pal)),
        ),
        Span::styled(
            format!(" {}·{}", clean(&s.profile), truncate_chars(&s.model, 24)),
            style(pal.text),
        ),
        Span::styled(" · ", style(pal.muted)),
        ctx_span,
        Span::styled(
            format!(
                " · in {} (c {}) out {} · ${:.4}",
                format_tokens(s.input_tokens),
                format_tokens(s.cached_tokens),
                format_tokens(s.output_tokens),
                s.cost_usd
            ),
            style(pal.muted),
        ),
    ];
    if s.unverified {
        left.push(Span::styled(" · ⚠ belum dicek", style(pal.warn)));
    }
    if app.compact_tools {
        left.push(Span::styled(" · tool:ringkas", style(pal.accent)));
    }

    let right_hint = "Ctrl+B panel · Ctrl+O tool · /help ";
    let left_w: usize = left.iter().map(|sp| sp.content.width()).sum();
    if left_w + right_hint.width() + 2 <= area.width as usize {
        let gap = (area.width as usize).saturating_sub(left_w + right_hint.width());
        left.push(Span::raw(" ".repeat(gap)));
        left.push(Span::styled(right_hint, style(pal.muted)));
    }
    f.render_widget(Paragraph::new(Line::from(left)), area);
}

fn draw_menu(f: &mut Frame, input: Rect, app: &App, pal: &Palette) {
    let found = app.matches();
    if found.is_empty() {
        return;
    }
    // Popup menempel di atas kotak input.
    let rows = found.len().min(8).min(input.y.saturating_sub(2) as usize);
    if rows == 0 {
        return;
    }
    let height = rows as u16 + 2;
    let pop = Rect {
        x: input.x,
        y: input.y - height,
        width: input.width,
        height,
    };
    let sel = app.menu_sel.min(found.len() - 1);
    let top = sel.saturating_sub(rows - 1);
    let wide = found.iter().map(|m| m.0.chars().count()).max().unwrap_or(0);
    let room = (pop.width as usize).saturating_sub(wide + 6);
    let lines: Vec<Line> = found
        .iter()
        .enumerate()
        .skip(top)
        .take(rows)
        .map(|(i, (name, about))| {
            let about: String = clean(about).chars().take(room).collect();
            let mut name_style = style(pal.accent);
            let mut desc_style = style(pal.muted);
            if i == sel {
                name_style = name_style.add_modifier(Modifier::REVERSED | Modifier::BOLD);
                desc_style = style(pal.text).add_modifier(Modifier::BOLD);
            }
            Line::from(vec![
                Span::styled(format!(" {name:<wide$} "), name_style),
                Span::styled(format!(" {about}"), desc_style),
            ])
        })
        .collect();
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(style(pal.border_active))
        .title(Span::styled(
            format!(" perintah ({}/{}) ", sel + 1, found.len()),
            style(pal.accent).add_modifier(Modifier::BOLD),
        ))
        .title_bottom(Span::styled(
            " ↑↓ pilih  Tab/Enter isi  Esc tutup ",
            style(pal.muted),
        ));
    f.render_widget(Clear, pop);
    f.render_widget(Paragraph::new(lines).block(block), pop);
}

fn draw_question(f: &mut Frame, area: Rect, input: Rect, q: &Question, pal: &Palette) {
    let width = input.width.clamp(24, area.width);
    let inner_w = width.saturating_sub(4).max(10) as usize;
    let mut body: Vec<Line<'static>> = wrap(
        vec![Span::styled(
            clean(&q.prompt),
            style(pal.text).add_modifier(Modifier::BOLD),
        )],
        inner_w,
    );
    body.push(Line::default());
    for (i, opt) in q.options.iter().enumerate() {
        let active = i == q.selected;
        let prefix = if active {
            format!(" ▸ {}. ", i + 1)
        } else {
            format!("   {}. ", i + 1)
        };
        let st = if active {
            style(pal.accent).add_modifier(Modifier::REVERSED | Modifier::BOLD)
        } else {
            style(pal.text)
        };
        body.extend(wrap_with_prefix(
            vec![Span::styled(format!("{prefix}{}", clean(opt)), st)],
            inner_w,
            "      ",
            st,
        ));
    }
    let max_h = input.y.saturating_sub(1);
    let height = (body.len() as u16 + 2).min(max_h).max(4);
    let pop = Rect {
        x: input.x,
        y: input.y.saturating_sub(height),
        width,
        height,
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(style(pal.border_active))
        .title(Span::styled(
            " klarifikasi ",
            style(pal.accent).add_modifier(Modifier::BOLD),
        ))
        .title_bottom(Span::styled(
            " ↑↓/1-4 pilih  Enter kirim  Esc lewati ",
            style(pal.muted),
        ));
    f.render_widget(Clear, pop);
    f.render_widget(Paragraph::new(body).block(block), pop);
}

fn draw_model_picker(f: &mut Frame, area: Rect, input: Rect, mp: &ModelPicker, pal: &Palette) {
    let width = input.width.clamp(28, area.width);
    let inner_w = width.saturating_sub(4).max(10) as usize;
    let filtered = mp.filtered();
    let max_list_rows = (input.y.saturating_sub(5) as usize).clamp(1, 12);
    let sel = if filtered.is_empty() {
        0
    } else {
        mp.selected.min(filtered.len() - 1)
    };
    let top = sel.saturating_sub(max_list_rows - 1);

    let mut body: Vec<Line<'static>> = Vec::new();
    let filter_line = if mp.filter.is_empty() {
        Line::from(vec![
            Span::styled("Filter: ", style(pal.muted)),
            Span::styled("(ketik untuk mencari model)", style(pal.muted)),
        ])
    } else {
        Line::from(vec![
            Span::styled("Filter: ", style(pal.accent)),
            Span::styled(
                clean(&mp.filter),
                style(pal.text).add_modifier(Modifier::BOLD),
            ),
        ])
    };
    body.push(filter_line);
    body.push(Line::styled("─".repeat(inner_w.min(48)), style(pal.border)));

    if filtered.is_empty() {
        body.push(Line::styled(
            "  (tidak ada model yang cocok)",
            style(pal.muted),
        ));
    } else {
        for (i, id) in filtered.iter().enumerate().skip(top).take(max_list_rows) {
            let active = *id == &mp.current;
            let chosen = i == sel;
            let mark = if active { "● " } else { "  " };
            let name = truncate_chars(id, inner_w.saturating_sub(4));
            let st = if chosen {
                style(pal.accent).add_modifier(Modifier::REVERSED | Modifier::BOLD)
            } else if active {
                style(pal.ok).add_modifier(Modifier::BOLD)
            } else {
                style(pal.text)
            };
            body.push(Line::from(Span::styled(format!(" {mark}{name}"), st)));
        }
    }

    let height = (body.len() as u16 + 2)
        .min(input.y.saturating_sub(1))
        .max(5);
    let pop = Rect {
        x: input.x,
        y: input.y.saturating_sub(height),
        width,
        height,
    };
    let count = if filtered.is_empty() {
        format!("0/{}", mp.models.len())
    } else {
        format!("{}/{}", sel + 1, filtered.len())
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(style(pal.border_active))
        .title(Span::styled(
            format!(" pilih model ({count}) "),
            style(pal.accent).add_modifier(Modifier::BOLD),
        ))
        .title_bottom(Span::styled(
            " ↑↓ pilih  ketik filter  Enter pakai  Esc batal ",
            style(pal.muted),
        ));
    f.render_widget(Clear, pop);
    f.render_widget(Paragraph::new(body).block(block), pop);
}

fn draw_approval(f: &mut Frame, area: Rect, p: &mut Pending, pal: &Palette) {
    let pop = Rect {
        x: area.width / 20,
        y: area.height / 10,
        width: area.width - area.width / 10,
        height: area.height - area.height / 5,
    };
    let body = diff_lines(&p.detail, pop.width.saturating_sub(2).max(2) as usize, pal);
    let total = body.len();
    let h = pop.height.saturating_sub(2).max(1) as usize;
    p.scroll = p.scroll.min(total.saturating_sub(h));
    let visible: Vec<Line> = body.into_iter().skip(p.scroll).take(h).collect();
    let (label, color) = if p.risky {
        (" ⚠ BERISIKO ", pal.err)
    } else {
        (" KONFIRMASI ", pal.warn)
    };
    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(style(color))
        .title(Line::from(vec![
            Span::styled(
                label,
                style(color).add_modifier(Modifier::REVERSED | Modifier::BOLD),
            ),
            Span::styled(
                format!(" {} ", clean(&p.title)),
                style(pal.text).add_modifier(Modifier::BOLD),
            ),
        ]))
        .title_bottom(Span::styled(
            " [y] sekali  [a] selalu sesi ini  [n/Esc] tolak  ↑↓/PgUp/PgDn gulir ",
            style(pal.muted),
        ));
    if total > h {
        let end = (p.scroll + h).min(total);
        block = block.title_top(
            Line::from(Span::styled(
                format!(" {}-{}/{} ", p.scroll + 1, end, total),
                style(pal.muted),
            ))
            .right_aligned(),
        );
    }
    f.render_widget(Clear, pop);
    f.render_widget(Paragraph::new(visible).block(block), pop);
}

fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    if area.width < 12 || area.height < 7 {
        return;
    }
    let pal = Palette::from_theme(&app.theme);
    let input_rows = (app.input.iter().filter(|c| **c == '\n').count() + 1).min(8) as u16;
    let [header, main, input, status] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(input_rows + 2),
        Constraint::Length(1),
    ])
    .areas(area);

    draw_header(f, header, app, &pal);

    let side = if app.show_sidebar && area.width >= 100 {
        if area.width >= 125 {
            36
        } else {
            32
        }
    } else {
        0
    };
    let [chat, side_area] =
        Layout::horizontal([Constraint::Min(20), Constraint::Length(side)]).areas(main);

    draw_chat(f, chat, app, &pal);
    if side > 0 {
        draw_sidebar(f, side_area, app, &pal);
    }
    draw_input(f, input, app, &pal);
    draw_status_bar(f, status, app, &pal);
    draw_menu(f, input, app, &pal);

    if let Some(mp) = &app.model_picker {
        draw_model_picker(f, area, input, mp, &pal);
    }
    if let Some(q) = &app.question {
        draw_question(f, area, input, q, &pal);
    }
    if let Some(p) = &mut app.approval {
        draw_approval(f, area, p, &pal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_tokens_and_durations() {
        assert_eq!(format_tokens(512), "512");
        assert_eq!(format_tokens(12_450), "12.4k");
        assert_eq!(format_tokens(128_000), "128k");
        assert_eq!(format_tokens(1_500_000), "1.50M");
        assert_eq!(format_duration(Duration::from_millis(2450)), "2.5s");
        assert_eq!(format_duration(Duration::from_secs(75)), "1m15s");
    }

    #[test]
    fn builds_progress_bar_within_bounds() {
        assert_eq!(progress_bar(0.0, 5), "░░░░░");
        assert_eq!(progress_bar(0.5, 4), "██░░");
        assert_eq!(progress_bar(1.5, 4), "████");
    }

    #[test]
    fn reads_git_branch_from_head_file() {
        let base = std::env::temp_dir().join(format!("zero-git-test-{}", crate::session::now_ms()));
        let sub = base.join("nested").join("dir");
        fs::create_dir_all(base.join(".git")).unwrap();
        fs::create_dir_all(&sub).unwrap();

        fs::write(base.join(".git").join("HEAD"), "ref: refs/heads/feat/tui\n").unwrap();
        assert_eq!(read_git_branch(&sub).as_deref(), Some("feat/tui"));

        fs::write(
            base.join(".git").join("HEAD"),
            "0123456789abcdef0123456789abcdef01234567\n",
        )
        .unwrap();
        assert_eq!(read_git_branch(&sub).as_deref(), Some("0123456"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn renders_layouts_without_panic() {
        use ratatui::{backend::TestBackend, Terminal};

        let mut app = App {
            root: PathBuf::from(env!("CARGO_MANIFEST_DIR")),
            theme: "dark".into(),
            git_branch: Some("main".into()),
            todos: vec!["[x] Cek struktur".into(), "[ ] Perbaiki UI".into()],
            status: Status {
                session: "1234567890".into(),
                profile: "default".into(),
                model: "gpt-4o".into(),
                input_tokens: 1500,
                output_tokens: 420,
                cached_tokens: 800,
                context_tokens: 12_000,
                context_window: Some(128_000),
                message_count: 4,
                memory_on: true,
                unverified: true,
                plan: false,
                mode: Mode::Smart,
                cost_usd: 0.0123,
                budget_usd: Some(5.0),
                session_title: Some("UI Polish".into()),
                ..Status::default()
            },
            ..App::default()
        };

        // Welcome screen on wide terminal (with sidebar)
        let mut term = Terminal::new(TestBackend::new(130, 36)).unwrap();
        term.draw(|f| draw(f, &mut app)).unwrap();

        // Chat items + question + approval on narrow terminal
        app.items.push(Item::User("rapikan tampilan TUI".into()));
        app.items
            .push(Item::Tool("read_file src/tui/mod.rs".into()));
        app.items
            .push(Item::Output(true, "baris 1\nbaris 2".into()));
        app.items.push(Item::Assistant(
            "## Selesai\n- [x] Header\n```rust\nfn ok() {}\n```".into(),
        ));
        let (tx_q, _rx_q) = oneshot::channel();
        app.question = Some(Question {
            prompt: "Pilih gaya?".into(),
            options: vec!["Minimal".into(), "Informatif".into()],
            selected: 1,
            reply: tx_q,
        });
        let (tx_a, _rx_a) = oneshot::channel();
        app.approval = Some(Pending {
            title: "edit_file src/tui/mod.rs".into(),
            detail: "@@ -1 +1 @@\n-lama\n+baru".into(),
            risky: false,
            reply: tx_a,
            scroll: 0,
        });

        let mut narrow = Terminal::new(TestBackend::new(72, 20)).unwrap();
        narrow.draw(|f| draw(f, &mut app)).unwrap();

        // Tiny terminal guard
        let mut tiny = Terminal::new(TestBackend::new(10, 5)).unwrap();
        tiny.draw(|f| draw(f, &mut app)).unwrap();
    }
}
