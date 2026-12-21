//! Antarmuka terminal (ratatui).
mod grup;
mod markdown;
mod tanya;

use crate::{
    agent::{Agent, Answer, Control, Event, Status},
    permission::Mode,
};
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event as Term,
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use grup::View;
use markdown::{clean, wrap, wrap_with_prefix};
use tanya::Question;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
    DefaultTerminal, Frame,
};
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering}, Arc},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};
use unicode_width::UnicodeWidthStr;

const SPINNER: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Hasil ambil daftar model: (profil, daftar atau galat).
type ModelList = (String, Result<Vec<String>, String>);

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
    /// Chain of thought model; ditampilkan redup, bisa dilipat.
    Thought(String),
}

#[derive(Clone)]
pub(super) enum ClickAction {
    TogglePlan,
    TogglePause,
    StopRun,
    CycleSecurity,
    ToggleMemory,
    CycleView,
    ToggleSidebar,
    ToggleBrowser,
    OpenModelMenu,
    RunCommand(String),
    ToggleGroup(usize),
    SelectMenu(usize),
    Approval(Answer),
    ClarifyOption(usize),
    ClarifyCustom,
    ClarifyNext,
    ClarifySkip,
}

pub(super) struct HitBox {
    pub(super) rect: Rect,
    pub(super) action: ClickAction,
}

struct Pending {
    title: String,
    detail: String,
    risky: bool,
    reply: oneshot::Sender<Answer>,
    scroll: usize,
}

struct SecretInput {
    prompt: String,
    value: String,
    reply: Option<oneshot::Sender<Option<String>>>,
}

struct Palette {
    bg: Option<Color>,
    surface: Option<Color>,
    accent: Color,
    cyan: Color,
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
                bg: None,
                surface: None,
                accent: Color::Reset,
                cyan: Color::Reset,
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
                bg: None,
                surface: None,
                accent: Color::Blue,
                cyan: Color::Blue,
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
            // Cyberpunk 2077 Netrunner HUD (default "dark" dan "cyberpunk").
            _ => Self {
                bg: Some(Color::Rgb(13, 14, 21)),
                surface: Some(Color::Rgb(18, 21, 32)),
                accent: Color::Rgb(252, 238, 10),
                cyan: Color::Rgb(0, 240, 255),
                border: Color::Rgb(48, 58, 82),
                border_active: Color::Rgb(0, 240, 255),
                border_busy: Color::Rgb(252, 238, 10),
                border_plan: Color::Rgb(189, 0, 255),
                border_paused: Color::Rgb(255, 0, 60),
                user: Color::Rgb(0, 240, 255),
                tool: Color::Rgb(252, 238, 10),
                ok: Color::Rgb(0, 255, 102),
                err: Color::Rgb(255, 0, 60),
                warn: Color::Rgb(255, 110, 0),
                notice: Color::Rgb(189, 0, 255),
                muted: Color::Rgb(118, 128, 156),
                text: Color::Rgb(226, 232, 244),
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
    /// Worker sudah berhenti (channel event tertutup): cabang event dimatikan supaya tidak berputar.
    worker_done: bool,
    turn_started: Option<Instant>,
    last_turn_duration: Option<Duration>,
    active_tool: Option<String>,
    tick: usize,
    approval: Option<Pending>,
    question: Option<Question>,
    secret_input: Option<SecretInput>,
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
    /// Tingkat tampilan tool (Ctrl+O), grup yang dibuka manual, dan grup yang disorot.
    view: View,
    open: HashSet<usize>,
    focus: Option<usize>,
    /// Info koneksi MCP untuk panel samping.
    mcp_info: Vec<String>,
    /// Isi popup perintah, pilihan, dan apakah ditutup dengan Esc.
    menu: Vec<(String, String)>,
    menu_sel: usize,
    menu_closed: bool,
    /// Daftar (nama profil, id model) untuk popup /model.
    models: Vec<(String, String)>,
    /// Mode browser saat ini (true = headed), untuk tanda aktif di popup /browser.
    browser_headed: bool,
    /// Profil dari config global (untuk mengambil daftar model dari endpoint).
    profile_cfgs: Vec<(String, crate::config::Profile)>,
    /// Daftar model dari endpoint per profil (hanya model chat), galat per profil, dan status ambil.
    endpoint: Vec<(String, Vec<String>)>,
    endpoint_err: Vec<(String, String)>,
    fetching: usize,
    fetched_at: Option<std::time::Instant>,
    model_tx: Option<mpsc::UnboundedSender<ModelList>>,
    hits: Vec<HitBox>,
    chat_rect: Rect,
    approval_rect: Option<Rect>,
    /// Tangkap event mouse (klik tombol + scroll). Default mati agar select-copy & paste native terminal jalan; F2 menyalakan.
    mouse: bool,
    /// API lokal (frontend) menyala di proses ini; port saat menyala.
    server: Option<u16>,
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
            worker_done: false,
            turn_started: None,
            last_turn_duration: None,
            active_tool: None,
            tick: 0,
            approval: None,
            question: None,
            secret_input: None,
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
            view: View::Grup,
            open: HashSet::new(),
            focus: None,
            mcp_info: Vec::new(),
            menu: Vec::new(),
            menu_sel: 0,
            menu_closed: false,
            models: Vec::new(),
            browser_headed: true,
            profile_cfgs: Vec::new(),
            endpoint: Vec::new(),
            endpoint_err: Vec::new(),
            fetching: 0,
            fetched_at: None,
            model_tx: None,
            hits: Vec::new(),
            chat_rect: Rect::default(),
            approval_rect: None,
            mouse: false,
            server: None,
        }
    }
}

/// Perintah bawaan untuk popup menu.
pub(crate) const COMMANDS: &[(&str, &str)] = &[
    ("/help", "daftar bantuan"),
    ("/new", "sesi baru"),
    ("/plan", "mode rencana dulu"),
    ("/go", "jalankan rencana"),
    ("/model", "lihat / ganti profil model"),
    ("/endpoint", "pilih profil endpoint atau tambah provider baru"),
    ("/browser", "mode browser: headed (tampil) atau headless"),
    ("/plugins", "plugin: list, install, remove, on, off"),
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
    ("/theme", "dark, cyberpunk, light, mono"),
    ("/server", "API lokal frontend: on, off, status"),
    ("/quit", "keluar"),
];

fn load_history(home: &Path) -> Vec<String> {
    let text = fs::read_to_string(home.join("history.jsonl")).unwrap_or_default();
    let mut all: Vec<String> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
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
                Some(if p.is_absolute() { p.join("HEAD") } else { cur.join(p).join("HEAD") })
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

/// Sesuaikan warna markdown dengan tema (dark/cyberpunk = palet Netrunner).
fn tint(lines: &mut [Line<'static>], theme: &str) {
    let map = |c: Option<Color>| match theme {
        "mono" => None,
        "light" => c.map(|c| match c {
            Color::Cyan => Color::Blue,
            Color::Yellow => Color::Magenta,
            other => other,
        }),
        _ => c.map(|c| match c {
            Color::Cyan => Color::Rgb(0, 240, 255),
            Color::Yellow => Color::Rgb(252, 238, 10),
            Color::Green => Color::Rgb(0, 255, 102),
            Color::Blue => Color::Rgb(56, 152, 255),
            Color::Magenta => Color::Rgb(189, 0, 255),
            Color::Red => Color::Rgb(255, 0, 60),
            Color::DarkGray => Color::Rgb(118, 128, 156),
            Color::Reset => Color::Rgb(226, 232, 244),
            other => other,
        }),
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
    server: bool,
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
    // Mouse capture default mati: terminal tetap bisa drag-select (copy) dan paste native. F2 menyalakan klik mouse.
    let _ = crossterm::execute!(std::io::stdout(), EnableBracketedPaste);
    let git_branch = read_git_branch(&root);
    // Default grup; pilihan terakhir (Ctrl+O) diingat. File lama ui_compact: "0" = penuh.
    let view = fs::read_to_string(home.join("ui_tools"))
        .ok()
        .and_then(|s| View::parse(&s))
        .unwrap_or_else(|| match fs::read_to_string(home.join("ui_compact")) {
            Ok(s) if s.trim() == "0" => View::Penuh,
            _ => View::Grup,
        });
    let mut app = App {
        view,
        history: load_history(&home),
        home,
        root,
        theme,
        git_branch,
        ..App::default()
    };
    // zero --server: API lokal ikut menyala bersama TUI.
    if server {
        app.server_command("on");
    }
    let (model_tx, mut model_rx) = mpsc::unbounded_channel::<ModelList>();
    app.model_tx = Some(model_tx);
    app.load_menu();
    let result = loop {
        if let Err(e) = terminal.draw(|f| draw(f, &mut app)) {
            break Err(e.into());
        }
        // Setelah worker berhenti, cabang event dimatikan supaya recv() yang selalu None tidak berputar.
        let worker_alive = app.running.is_some() || !app.worker_done;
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
                // Hanya tombol ditekan (Windows juga mengirim event lepas); proses mouse event juga.
                let pressed: Vec<KeyEvent> = batch
                    .iter()
                    .filter_map(|e| match e {
                        Term::Key(k) if k.kind != KeyEventKind::Release => Some(*k),
                        _ => None,
                    })
                    .collect();
                let n = pressed.len();
                let mut ki = 0;
                for e in batch {
                    match e {
                        Term::Key(k) if k.kind != KeyEventKind::Release => {
                            app.key(k, ki + 1 < n, &jobs);
                            ki += 1;
                        }
                        Term::Mouse(m) => {
                            if app.mouse {
                                app.mouse(m, &jobs);
                            }
                        }
                        // Bracketed paste (Ctrl+V / klik kanan di Windows Terminal): teks masuk utuh.
                        Term::Paste(s) => app.paste(&s),
                        _ => {}
                    }
                }
            }
            Some(m) = model_rx.recv() => app.on_models(m),
            maybe = events.recv(), if worker_alive => match maybe {
                Some(e) => {
                    app.event(e);
                    while let Ok(e) = events.try_recv() {
                        app.event(e);
                    }
                }
                // Semua pengirim event hilang (worker mati/panic): jangan biarkan UI "sibuk" selamanya.
                None => {
                    app.worker_done = true;
                    app.event(Event::Done);
                }
            },
        }
        if app.quit {
            break Ok(());
        }
    };
    let _ = crossterm::execute!(std::io::stdout(), DisableMouseCapture, DisableBracketedPaste);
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
            Event::Thought(t) => self.items.push(Item::Thought(t)),
            Event::Notice(s) => self.items.push(Item::Notice(s)),
            Event::Mcp(v) => self.mcp_info = v,
            Event::Tool(s) => {
                self.active_tool = Some(s.clone());
                self.items.push(Item::Tool(s));
            }
            Event::ToolResult { ok, preview } => {
                self.active_tool = None;
                self.items.push(Item::Output(ok, preview));
            }
            Event::Approval { title, detail, risky, reply } => {
                self.approval = Some(Pending { title, detail, risky, reply, scroll: 0 });
            }
            Event::Todos(t) => self.todos = t,
            Event::Ask { questions, reply } => {
                self.scroll = 0;
                self.question = Some(Question::new(questions, reply));
            }
            Event::SecretInput { prompt, reply } => {
                self.secret_input = Some(SecretInput { prompt, value: String::new(), reply: Some(reply) });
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
                    .map(|(role, t)| match role.as_str() {
                        "user" => Item::User(t),
                        "tool" => Item::Tool(t),
                        "ok" => Item::Output(true, t),
                        "err" => Item::Output(false, t),
                        _ => Item::Assistant(t),
                    })
                    .collect();
                self.open.clear();
                self.focus = None;
                self.scroll = 0;
            }
            Event::Done => {
                // Pesan sela yang belum sempat dipakai dikembalikan ke input.
                if let Some(ctl) = self.running.take() {
                    let left = ctl.steer.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default();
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
        self.menu = COMMANDS.iter().map(|(n, d)| (n.to_string(), d.to_string())).collect();
        self.profile_cfgs = crate::config::Config::load_global()
            .map(|c| c.profiles.into_iter().collect())
            .unwrap_or_default();
        self.models = self.profile_cfgs.iter().map(|(n, p)| (n.clone(), p.model.clone())).collect();
        self.browser_headed = crate::config::browser_mode(&self.home)
            .or_else(|| crate::config::Config::load_global().ok().map(|c| c.browser.headed))
            .unwrap_or(true);
        for (name, about) in crate::skills::menu(&self.home, &self.root) {
            if !self.menu.iter().any(|m| m.0 == name) {
                self.menu.push((name, about));
            }
        }
    }

    #[cfg(test)]
    fn matches_for(&mut self, text: &str) -> Vec<(String, String)> {
        self.set_input(text);
        self.matches()
    }

    fn model_entries(&self, q: &str) -> Vec<(String, String)> {
        let ql = q.to_lowercase();
        let active = |profile: &str, model: &str| profile == self.status.profile && model == self.status.model;
        let mut out: Vec<(String, String)> = Vec::new();
        for (n, m) in &self.models {
            if n.to_lowercase().starts_with(&ql) || m.to_lowercase().contains(&ql) {
                let mark = if active(n, m) { "● aktif · " } else { "" };
                out.push((format!("/model {n}"), format!("{mark}{m}")));
            }
        }
        // Jika profil aktif memakai model tersimpan/endpoint yang belum ada di daftar endpoint, tetap tampilkan.
        if !self.status.profile.is_empty() && !self.status.model.is_empty() {
            let def = self.models.iter().find(|(n, _)| n == &self.status.profile).map(|(_, m)| m.as_str());
            let in_ep = self
                .endpoint
                .iter()
                .find(|(p, _)| p == &self.status.profile)
                .is_some_and(|(_, ids)| ids.iter().any(|id| id == &self.status.model));
            if Some(self.status.model.as_str()) != def
                && !in_ep
                && (self.status.model.to_lowercase().contains(&ql) || self.status.profile.to_lowercase().starts_with(&ql))
            {
                out.push((
                    format!("/model {} {}", self.status.profile, self.status.model),
                    "● aktif · tersimpan".into(),
                ));
            }
        }
        for (p, ids) in &self.endpoint {
            let default = self.models.iter().find(|(n, _)| n == p).map(|(_, m)| m.as_str());
            for id in ids {
                if Some(id.as_str()) == default {
                    continue;
                }
                if id.to_lowercase().contains(&ql) || p.to_lowercase().starts_with(&ql) {
                    let mark = if active(p, id) { "● aktif · " } else { "" };
                    out.push((format!("/model {p} {id}"), format!("{mark}endpoint {p}")));
                }
            }
        }
        if ql.is_empty() {
            for (p, e) in &self.endpoint_err {
                out.push((format!("/model !{p}"), format!("{p}: gagal mengambil daftar ({e})")));
            }
        }
        if self.fetching > 0 {
            out.push(("/model …".into(), "mengambil daftar model dari endpoint…".into()));
        }
        out
    }

    /// Ambil daftar model tiap profil dari endpoint-nya (di latar, hasil di-cache 2 menit).
    fn fetch_models(&mut self) {
        let fresh = self.fetched_at.is_some_and(|t| t.elapsed() < Duration::from_secs(120));
        let Some(tx) = self.model_tx.clone() else { return };
        if self.fetching > 0 || fresh {
            return;
        }
        for (name, profile) in self.profile_cfgs.clone() {
            self.fetching += 1;
            let tx = tx.clone();
            tokio::spawn(async move {
                let r = crate::llm::list_models(&name, &profile).await.map(|ids| crate::llm::chat_only(&ids));
                let _ = tx.send((name, r));
            });
        }
    }

    fn on_models(&mut self, (profile, result): ModelList) {
        self.fetching = self.fetching.saturating_sub(1);
        self.endpoint.retain(|(p, _)| *p != profile);
        self.endpoint_err.retain(|(p, _)| *p != profile);
        match result {
            Ok(ids) => self.endpoint.push((profile, ids)),
            Err(e) => self.endpoint_err.push((profile, e)),
        }
        self.endpoint.sort_by(|a, b| a.0.cmp(&b.0));
        self.endpoint_err.sort_by(|a, b| a.0.cmp(&b.0));
        if self.fetching == 0 {
            self.fetched_at = Some(std::time::Instant::now());
        }
    }

    /// Cocok dengan yang sedang diketik; kosong = popup tidak tampil.
    fn matches(&self) -> Vec<(String, String)> {
        let busy = self.running.is_some() || self.approval.is_some() || self.question.is_some() || self.secret_input.is_some();
        if busy || self.menu_closed || self.history_at.is_some() {
            return Vec::new();
        }
        let typed: String = self.input.iter().collect();
        if typed == "/endpoint" || typed.starts_with("/endpoint ") {
            let q = typed.strip_prefix("/endpoint ").unwrap_or("");
            let ql = q.to_lowercase();
            if ql == "add" {
                return vec![("/endpoint add ".into(), "tambah provider: /endpoint add <url> [nama]".into())];
            }
            if ql.starts_with("add ") {
                return Vec::new();
            }
            let mut out = Vec::new();
            for (profile, cfg) in &self.profile_cfgs {
                if profile.to_lowercase().starts_with(&ql) || cfg.base_url.to_lowercase().contains(&ql) {
                    let mark = if profile == &self.status.profile { "● aktif · " } else { "" };
                    out.push((format!("/endpoint {profile}"), format!("{mark}{profile}: {}", cfg.base_url)));
                }
            }
            if q.is_empty() {
                out.push(("/endpoint add ".into(), "tambah provider baru".into()));
            }
            return out;
        }
        // "/model " + ketikan: popup berisi profil dan model dari endpoint.
        if let Some(q) = typed.strip_prefix("/model ") {
            if q.chars().any(|c| c.is_whitespace()) {
                return Vec::new();
            }
            return self.model_entries(q);
        }
        if let Some(q) = typed.strip_prefix("/browser ") {
            if q.chars().any(|c| c.is_whitespace()) {
                return Vec::new();
            }
            let opts = [("headed", "tampil: jendela browser kelihatan"), ("headless", "tersembunyi: tanpa jendela"), ("status", "lihat mode dan lokasi browser")];
            return opts
                .iter()
                .filter(|(n, ..)| n.starts_with(q))
                .map(|(n, about)| {
                    let active = (*n == "headed" && self.browser_headed) || (*n == "headless" && !self.browser_headed);
                    let mark = if active { "● aktif · " } else { "" };
                    (format!("/browser {n}"), format!("{mark}{about}"))
                })
                .collect();
        }
        let typing = self.input.first() == Some(&'/') && !self.input.iter().any(|c| c.is_whitespace());
        if !typing {
            return Vec::new();
        }
        self.menu.iter().filter(|m| m.0.starts_with(&typed)).cloned().collect()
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
                // "/model" saja: buka pilihan model, bukan menjalankan.
                if typed == "/model" {
                    self.set_input("/model ");
                    self.fetch_models();
                    self.select_active_model();
                    return true;
                }
                if typed == "/browser" {
                    self.set_input("/browser ");
                    return true;
                }
                // Baris keterangan (sedang mengambil / gagal) tidak bisa dipilih.
                if found[sel].0.starts_with("/model …") || found[sel].0.starts_with("/model !") {
                    return true;
                }
                if found[sel].0 == "/endpoint add " {
                    self.set_input("/endpoint add ");
                    return true;
                }
                // Sudah diketik lengkap: Enter langsung menjalankan.
                if code == KeyCode::Enter && found.iter().any(|m| m.0 == typed) {
                    return false;
                }
                // Pilihan model: Enter langsung ganti, Tab hanya mengisi.
                if found[sel].0.starts_with("/model ")
                    || found[sel].0.starts_with("/browser ")
                    || found[sel].0.starts_with("/endpoint ")
                {
                    self.set_input(&found[sel].0);
                    return code == KeyCode::Tab;
                }
                self.set_input(&format!("{} ", found[sel].0));
            }
            _ => return false,
        }
        true
    }

    /// Baca clipboard sistem dan masukkan ke input (Ctrl+V).
    fn paste_clipboard(&mut self) {
        match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
            Ok(s) => self.paste(&s),
            Err(_) => self.items.push(Item::Notice("clipboard kosong / tidak terbaca".into())),
        }
    }

    /// Teks hasil paste: masuk ke input, tidak pernah memilih/menyetujui apa pun.
    fn paste(&mut self, s: &str) {
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        for c in s.chars() {
            if c == '\n' || c == '\t' {
                self.insert(c);
            } else if !c.is_control() {
                self.insert(c);
            }
        }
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
        if self.input.starts_with(&['/', 'm', 'o', 'd', 'e', 'l']) {
            self.fetch_models();
        }
    }

    fn select_active_model(&mut self) {
        let found = self.matches();
        if let Some(pos) = found.iter().position(|(_, d)| d.starts_with("● aktif")) {
            self.menu_sel = pos;
        }
    }

    fn cycle_view(&mut self) {
        self.view = self.view.next();
        let _ = fs::write(self.home.join("ui_tools"), self.view.as_str());
    }

    fn toggle_pause(&mut self) {
        if let Some(ctl) = &self.running {
            let paused = !ctl.paused.load(Ordering::Relaxed);
            ctl.paused.store(paused, Ordering::Relaxed);
            self.paused = paused;
            let msg = if paused { "dijeda (Ctrl+P lanjut)" } else { "lanjut" };
            self.items.push(Item::Notice(msg.into()));
        }
    }

    fn dispatch_command(&mut self, cmd: &str, jobs: &mpsc::UnboundedSender<Job>) {
        if self.running.is_some() {
            self.items.push(Item::Notice("perintah / hanya bisa saat agent diam".into()));
            return;
        }
        let ctl = Arc::new(Control::default());
        self.running = Some(ctl.clone());
        self.paused = false;
        self.turn_started = Some(Instant::now());
        self.last_turn_duration = None;
        self.active_tool = None;
        let _ = jobs.send(Job::Command(cmd.to_string(), ctl));
    }

    fn run_click(&mut self, action: ClickAction, jobs: &mpsc::UnboundedSender<Job>) {
        match action {
            ClickAction::TogglePlan => self.dispatch_command("/plan", jobs),
            ClickAction::TogglePause => self.toggle_pause(),
            ClickAction::StopRun => {
                if let Some(ctl) = &self.running {
                    ctl.cancel.cancel();
                }
            }
            ClickAction::CycleSecurity => {
                let next = match self.status.mode {
                    Mode::Manual => "/security smart",
                    Mode::Smart => "/security yolo",
                    Mode::Yolo | Mode::Off => "/security manual",
                };
                self.dispatch_command(next, jobs);
            }
            ClickAction::ToggleMemory => {
                let cmd = if self.status.memory_on { "/memory off" } else { "/memory on" };
                self.dispatch_command(cmd, jobs);
            }
            ClickAction::CycleView => self.cycle_view(),
            ClickAction::ToggleSidebar => self.show_sidebar = !self.show_sidebar,
            ClickAction::ToggleBrowser => {
                let cmd = if self.browser_headed { "/browser headless" } else { "/browser headed" };
                self.dispatch_command(cmd, jobs);
            }
            ClickAction::OpenModelMenu => {
                if self.running.is_none() {
                    self.load_menu();
                    self.set_input("/model ");
                    self.menu_closed = false;
                    self.history_at = None;
                    self.fetch_models();
                    self.select_active_model();
                }
            }
            ClickAction::RunCommand(cmd) => self.dispatch_command(&cmd, jobs),
            ClickAction::ToggleGroup(at) => {
                self.focus = Some(at);
                if !self.open.remove(&at) {
                    self.open.insert(at);
                }
            }
            ClickAction::SelectMenu(idx) => {
                let found = self.matches();
                if idx < found.len() {
                    self.menu_sel = idx;
                    if !self.menu_key(KeyCode::Enter) {
                        self.submit(jobs);
                    }
                }
            }
            ClickAction::Approval(ans) => {
                if let Some(p) = self.approval.take() {
                    let _ = p.reply.send(ans);
                }
            }
            ClickAction::ClarifyOption(i) => {
                if let Some(q) = &mut self.question {
                    q.pick_option(i);
                }
            }
            ClickAction::ClarifyCustom => {
                if let Some(q) = &mut self.question {
                    q.focus_custom();
                }
            }
            ClickAction::ClarifyNext => {
                let out = self.question.as_mut().map(|q| q.click_advance());
                if matches!(out, Some(tanya::Out::Submit)) {
                    if let Some(q) = self.question.take() {
                        let (qs, ans, reply) = q.into_answers();
                        let shown = crate::agent::format_answers_for_chat(&qs, &ans);
                        self.items.push(Item::User(shown));
                        let _ = reply.send(ans);
                    }
                }
            }
            ClickAction::ClarifySkip => {
                if let Some(q) = self.question.take() {
                    let (_, _, reply) = q.into_answers();
                    self.items.push(Item::Notice("klarifikasi dilewati".into()));
                    let _ = reply.send(Vec::new());
                }
            }
        }
    }

    fn mouse(&mut self, m: MouseEvent, jobs: &mpsc::UnboundedSender<Job>) {
        let in_rect = |r: Rect| m.column >= r.x && m.column < r.x + r.width && m.row >= r.y && m.row < r.y + r.height;
        match m.kind {
            MouseEventKind::ScrollUp => {
                if let Some(p) = &mut self.approval {
                    p.scroll = p.scroll.saturating_sub(3);
                } else if in_rect(self.chat_rect) {
                    self.scroll += 3;
                }
            }
            MouseEventKind::ScrollDown => {
                if let Some(p) = &mut self.approval {
                    p.scroll += 3;
                } else if in_rect(self.chat_rect) {
                    self.scroll = self.scroll.saturating_sub(3);
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                // Modal & popup paling atas diprioritaskan agar tidak tembus ke belakang.
                let hit = self.hits.iter().rev().find(|h| in_rect(h.rect)).map(|h| h.action.clone());
                if let Some(action) = hit {
                    if self.approval.is_some() && !matches!(action, ClickAction::Approval(_)) {
                        return;
                    }
                    if self.question.is_some()
                        && !matches!(
                            action,
                            ClickAction::ClarifyOption(_)
                                | ClickAction::ClarifyCustom
                                | ClickAction::ClarifyNext
                                | ClickAction::ClarifySkip
                        )
                    {
                        return;
                    }
                    self.run_click(action, jobs);
                }
            }
            _ => {}
        }
    }

    /// `/server [on|off|status]`: nyalakan/matikan API lokal untuk frontend.
    /// Dikerjakan langsung di TUI (bukan worker agent) supaya listener hidup
    /// di runtime yang sama dan statusnya bisa langsung ditampilkan.
    fn server_command(&mut self, rest: &str) {
        let cmd = rest.split_whitespace().next().unwrap_or("status");
        match cmd {
            "on" | "start" => {
                let root = self.root.clone();
                match crate::api::start_blocking(root) {
                    Ok(info) => {
                        self.server = Some(info.port);
                        self.items.push(Item::Notice(format!(
                            "API aktif di http://127.0.0.1:{} (folder kerja {})",
                            info.port,
                            info.root.display()
                        )));
                    }
                    Err(e) => self.items.push(Item::Notice(format!("gagal menyalakan API: {e:#}"))),
                }
            }
            "off" | "stop" => {
                let nyala = crate::api::stop();
                self.server = None;
                self.items.push(Item::Notice(if nyala { "API dimatikan".into() } else { "API memang belum menyala".into() }));
            }
            _ => match crate::api::current() {
                Some(info) => self.items.push(Item::Notice(format!(
                    "API menyala di http://127.0.0.1:{} (folder kerja {})",
                    info.port,
                    info.root.display()
                ))),
                None => self.items.push(Item::Notice("API mati. Nyalakan: /server on  ·  atau mulai dengan zero --server".into())),
            },
        }
    }

    fn submit(&mut self, jobs: &mpsc::UnboundedSender<Job>) {
        let text: String = self.input.iter().collect::<String>().trim().to_string();
        if text.is_empty() {
            return;
        }
        if text.starts_with('/') && self.running.is_some() {
            self.items.push(Item::Notice("perintah / hanya bisa saat agent diam".into()));
            return;
        }
        self.set_input("");
        self.history.push(text.clone());
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(self.home.join("history.jsonl")) {
            let _ = writeln!(f, "{}", serde_json::json!(crate::redact::redact(&text, &[])));
        }
        self.history_at = None;
        self.scroll = 0;
        if text == "/quit" || text == "/exit" {
            self.quit = true;
        } else if text == "/server" || text.starts_with("/server ") {
            self.server_command(text.strip_prefix("/server").unwrap_or(""));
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
        if !["dark", "cyberpunk", "light", "mono"].contains(&name) {
            self.items.push(Item::Notice("tema: dark, cyberpunk, light, mono".into()));
            return;
        }
        self.theme = name.to_string();
        let saved = crate::config::Config::load_global().and_then(|mut c| {
            c.theme = name.to_string();
            c.save()
        });
        if let Err(e) = saved {
            self.items.push(Item::Notice(format!("tema tidak tersimpan: {e}")));
        }
    }

    /// Tab: lengkapi /perintah atau @file.
    fn complete(&mut self) {
        let start = self.input[..self.cursor].iter().rposition(|c| c.is_whitespace()).map_or(0, |i| i + 1);
        let token: String = self.input[start..self.cursor].iter().collect();
        let found: Vec<String> = if start == 0 && token.starts_with('/') {
            self.menu.iter().filter(|m| m.0.starts_with(&token)).map(|m| m.0.clone()).collect()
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
            acc.chars().zip(s.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a).collect()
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

    fn toggle_group(&mut self) {
        let groups = grup::groups(&self.items);
        let Some(start) = self
            .focus
            .filter(|f| groups.iter().any(|g| g.start == *f))
            .or_else(|| groups.last().map(|g| g.start))
        else {
            return;
        };
        self.focus = Some(start);
        if !self.open.remove(&start) {
            self.open.insert(start);
        }
    }

    fn move_focus(&mut self, up: bool) {
        let groups = grup::groups(&self.items);
        if groups.is_empty() {
            return;
        }
        let at = self.focus.and_then(|f| groups.iter().position(|g| g.start == f));
        let next = match (at, up) {
            (None, _) => groups.len() - 1,
            (Some(i), true) => i.saturating_sub(1),
            (Some(i), false) => (i + 1).min(groups.len() - 1),
        };
        self.focus = Some(groups[next].start);
    }

    fn key(&mut self, k: KeyEvent, more_coming: bool, jobs: &mpsc::UnboundedSender<Job>) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        if self.secret_input.is_some() {
            if ctrl && k.code == KeyCode::Char('c') || k.code == KeyCode::Esc {
                if let Some(secret) = self.secret_input.take() {
                    if let Some(reply) = secret.reply {
                        let _ = reply.send(None);
                    }
                }
            } else if k.code == KeyCode::Enter {
                if let Some(secret) = self.secret_input.take() {
                    if let Some(reply) = secret.reply {
                        let _ = reply.send(Some(secret.value));
                    }
                }
            } else if let Some(secret) = &mut self.secret_input {
                match k.code {
                    KeyCode::Backspace => {
                        secret.value.pop();
                    }
                    KeyCode::Char(c) if !ctrl && !alt && !c.is_control() => secret.value.push(c),
                    _ => {}
                }
            }
            return;
        }
        if ctrl && k.code == KeyCode::Char('c') {
            match &self.running {
                Some(ctl) if !ctl.cancel.is_cancelled() => ctl.cancel.cancel(),
                _ => self.quit = true,
            }
            self.approval = None;
            self.question = None;
            return;
        }
        if let Some(q) = &mut self.question {
            // Ctrl/Alt+huruf bukan ketikan (AltGr terbaca Ctrl+Alt, tetap diketik).
            if matches!(k.code, KeyCode::Char(_)) && (ctrl || alt) && !(ctrl && alt) {
                return;
            }
            match q.key(k.code, more_coming) {
                tanya::Out::Stay => {}
                out => {
                    if let Some(q) = self.question.take() {
                        let (qs, answers, reply) = q.into_answers();
                        if out == tanya::Out::Submit {
                            let shown = crate::agent::format_answers_for_chat(&qs, &answers);
                            self.items.push(Item::User(shown));
                            let _ = reply.send(answers);
                        } else {
                            self.items.push(Item::Notice("klarifikasi dilewati".into()));
                            let _ = reply.send(Vec::new());
                        }
                    }
                }
            }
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
        // F2: nyalakan/matikan mouse capture. Mati = terminal bisa drag-select (copy) & paste native.
        if k.code == KeyCode::F(2) {
            self.mouse = !self.mouse;
            let _ = if self.mouse {
                crossterm::execute!(std::io::stdout(), EnableMouseCapture)
            } else {
                crossterm::execute!(std::io::stdout(), DisableMouseCapture)
            };
            let msg = if self.mouse { "mouse: aktif (klik tombol)" } else { "mouse: lepas (bisa select-copy)" };
            self.items.push(Item::Notice(msg.into()));
            return;
        }
        // Ctrl+V: tempel dari clipboard sistem.
        if ctrl && !alt && k.code == KeyCode::Char('v') {
            self.paste_clipboard();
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
            KeyCode::Char('o') if ctrl => self.cycle_view(),
            // Buka/tutup grup tool yang disorot (default: grup terakhir); Alt+↑/↓ pindah sorotan.
            KeyCode::Char('e') if ctrl && !alt => self.toggle_group(),
            KeyCode::Up if alt && !ctrl => self.move_focus(true),
            KeyCode::Down if alt && !ctrl => self.move_focus(false),
            KeyCode::Char('p') if ctrl => self.toggle_pause(),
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
                let i = self.history_at.map_or(self.history.len() - 1, |i| i.saturating_sub(1));
                self.history_at = Some(i);
                let s = self.history[i].clone();
                self.set_input(&s);
            }
            KeyCode::Down => {
                if let Some(i) = self.history_at {
                    self.history_at = (i + 1 < self.history.len()).then_some(i + 1);
                    let s = self.history_at.map(|i| self.history[i].clone()).unwrap_or_default();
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

fn badge_style(fg: Color, pal: &Palette) -> Style {
    match pal.bg {
        Some(bg) => Style::default().fg(bg).bg(fg).add_modifier(Modifier::BOLD),
        None => Style::default().fg(fg).add_modifier(Modifier::REVERSED | Modifier::BOLD),
    }
}

fn surface_style(pal: &Palette) -> Style {
    match pal.surface {
        Some(bg) => Style::default().bg(bg),
        None => Style::default(),
    }
}

fn hud_border(pal: &Palette, active: bool) -> BorderType {
    if pal.bg.is_some() {
        if active { BorderType::Thick } else { BorderType::Plain }
    } else {
        BorderType::Rounded
    }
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
        out.push(Line::from(Span::styled(first_prefix.to_string(), prefix_style)));
        return;
    }
    for (i, line) in lines.into_iter().enumerate() {
        let lead = if i == 0 { first_prefix } else { next_prefix };
        let spans = vec![
            Span::styled(lead.to_string(), prefix_style),
            Span::styled(clean(line), text_style),
        ];
        out.extend(wrap_with_prefix(spans, width, next_prefix, if i == 0 { cont } else { prefix_style }));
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

fn draw_header(f: &mut Frame, area: Rect, app: &mut App, pal: &Palette) {
    let s = &app.status;
    let folder = app
        .root
        .file_name()
        .and_then(|n| n.to_str())
        .map(clean)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| clean(&app.root.display().to_string()));

    let mut right_spans: Vec<Span<'static>> = Vec::new();
    let status_action = if app.running.is_some() {
        ClickAction::TogglePause
    } else {
        ClickAction::TogglePlan
    };
    if app.paused {
        right_spans.push(Span::styled(" ⏸ SYS::PAUSED ", badge_style(pal.err, pal)));
    } else if let Some(started) = app.turn_started {
        let spin = SPINNER[app.tick % SPINNER.len()];
        let elapsed = format_duration(started.elapsed());
        let label = match &app.active_tool {
            Some(t) => format!(" {spin} EXEC//{} [{elapsed}] ", truncate_chars(t, 22)),
            None => format!(" {spin} EXEC//RUNNING [{elapsed}] "),
        };
        right_spans.push(Span::styled(label, style(pal.border_busy).add_modifier(Modifier::BOLD)));
    } else if app.plan {
        right_spans.push(Span::styled(" ◎ MODE::PLAN ", badge_style(pal.border_plan, pal)));
    } else {
        right_spans.push(Span::styled(" ● LINK::ONLINE ", style(pal.ok).add_modifier(Modifier::BOLD)));
    }
    right_spans.push(Span::raw(" "));
    right_spans.push(Span::styled(
        format!(" [{}] ", s.mode.label().to_uppercase()),
        badge_style(mode_color(s.mode, pal), pal),
    ));

    let status_w = right_spans[0].content.width() as u16;
    let mode_w = right_spans[2].content.width() as u16;
    let right_w: usize = right_spans.iter().map(|sp| sp.content.width()).sum();
    let max_left = (area.width as usize).saturating_sub(right_w + 1);

    let mut left_spans: Vec<Span<'static>> = vec![
        Span::styled(" ZERO//0 ", badge_style(pal.accent, pal)),
        Span::styled(format!(" v{} ", env!("CARGO_PKG_VERSION")), style(pal.muted)),
    ];
    let mut used_left: usize = left_spans.iter().map(|sp| sp.content.width()).sum();

    if used_left + 5 < max_left {
        let dir_label = format!("// DIR:{}", truncate_chars(&folder, (max_left - used_left).min(22)));
        used_left += dir_label.width();
        left_spans.push(Span::styled(dir_label, style(pal.text).add_modifier(Modifier::BOLD)));
    }

    if let Some(branch) = &app.git_branch {
        if used_left + 7 < max_left {
            let b = format!("  ⎇ {}", truncate_chars(branch, (max_left - used_left).min(20)));
            used_left += b.width();
            left_spans.push(Span::styled(b, style(pal.cyan).add_modifier(Modifier::BOLD)));
        }
    }

    if !s.session.is_empty() && used_left + 10 < max_left {
        let sess_text = match &s.session_title {
            Some(t) => truncate_chars(t, (max_left - used_left).saturating_sub(5).min(22)),
            None => s.session.chars().rev().take(8).collect::<String>().chars().rev().collect(),
        };
        let label = format!("  // {sess_text}");
        used_left += label.width();
        left_spans.push(Span::styled(label, style(pal.muted)));
    }

    let gap = (area.width as usize).saturating_sub(used_left + right_w);
    let right_x = area.x + (used_left + gap) as u16;
    app.hits.push(HitBox { rect: Rect { x: right_x, y: area.y, width: status_w, height: 1 }, action: status_action });
    app.hits.push(HitBox {
        rect: Rect { x: right_x + status_w + 1, y: area.y, width: mode_w, height: 1 },
        action: ClickAction::CycleSecurity,
    });
    left_spans.push(Span::raw(" ".repeat(gap)));
    left_spans.extend(right_spans);
    f.render_widget(Paragraph::new(Line::from(left_spans)), area);
}

fn welcome_lines(app: &App, width: usize, height: usize, pal: &Palette) -> Vec<Line<'static>> {
    let s = &app.status;
    let folder = clean(&app.root.display().to_string());
    let model = if s.model.is_empty() { "-" } else { s.model.as_str() };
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
            Span::styled("//_NETRUNNER_OS ", style(pal.cyan).add_modifier(Modifier::BOLD)),
            Span::styled(format!("ZERO v{}", env!("CARGO_PKG_VERSION")), style(pal.accent).add_modifier(Modifier::BOLD)),
            if let Some(b) = &app.git_branch {
                Span::styled(format!("  // ⎇ {}", truncate_chars(b, 20)), style(pal.cyan))
            } else {
                Span::raw("")
            },
        ],
        vec![
            Span::styled("[NODE  ] ", style(pal.cyan)),
            Span::styled(truncate_chars(&folder, width.saturating_sub(26)), style(pal.text)),
        ],
        vec![
            Span::styled("[CORE  ] ", style(pal.cyan)),
            Span::styled(clean(&s.profile), style(pal.accent).add_modifier(Modifier::BOLD)),
            Span::styled(format!(" · {}", truncate_chars(model, width.saturating_sub(34))), style(pal.text)),
        ],
        vec![
            Span::styled("[SEC   ] ", style(pal.cyan)),
            Span::styled(s.mode.label().to_uppercase(), style(mode_color(s.mode, pal)).add_modifier(Modifier::BOLD)),
            Span::styled("  ·  MEM:", style(pal.muted)),
            Span::styled(mem.to_uppercase(), style(if s.memory_on { pal.ok } else { pal.muted }).add_modifier(Modifier::BOLD)),
            if app.plan {
                Span::styled("  ·  MODE::PLAN", style(pal.border_plan).add_modifier(Modifier::BOLD))
            } else {
                Span::raw("")
            },
        ],
        vec![
            Span::styled("/help", style(pal.accent).add_modifier(Modifier::BOLD)),
            Span::styled(" · ", style(pal.muted)),
            Span::styled("/model", style(pal.accent).add_modifier(Modifier::BOLD)),
            Span::styled(" · ", style(pal.muted)),
            Span::styled("/plan", style(pal.cyan)),
            Span::styled(" · ", style(pal.muted)),
            Span::styled("/browser", style(pal.cyan)),
            Span::styled(" · ", style(pal.muted)),
            Span::styled("@file", style(pal.warn)),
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
            } else if idx == 6 {
                row.push(Span::styled(
                    "// MATRIX: 55 BD 1C E9 7A · BUFFER_READY",
                    style(pal.muted),
                ));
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
        .border_type(hud_border(pal, false))
        .border_style(style(pal.border));

    let msg_title = if app.status.message_count > 0 {
        format!(" // DATA_STREAM [{}] ", app.status.message_count)
    } else {
        " // DATA_STREAM ".into()
    };
    let view_label = format!(" [VIEW:{}] ", app.view.as_str().to_uppercase());
    let view_w = view_label.width() as u16;
    block = block
        .title(Span::styled(msg_title, style(pal.cyan).add_modifier(Modifier::BOLD)))
        .title_bottom(Line::from(Span::styled(view_label, style(pal.cyan))).right_aligned());
    app.chat_rect = area;
    if area.width > view_w + 2 {
        app.hits.push(HitBox {
            rect: Rect {
                x: area.x + area.width.saturating_sub(view_w + 1),
                y: area.y + area.height.saturating_sub(1),
                width: view_w,
                height: 1,
            },
            action: ClickAction::CycleView,
        });
    }

    if app.scroll > 0 {
        block = block.title_top(
            Line::from(Span::styled(
                format!(" ▲ +{}L [PgDn/Ctrl+End] ", app.scroll),
                style(pal.warn).add_modifier(Modifier::BOLD),
            ))
            .right_aligned(),
        );
    } else if app.running.is_none() {
        if let Some(d) = app.last_turn_duration {
            block = block.title_top(
                Line::from(Span::styled(format!(" ✓ {} ", format_duration(d)), style(pal.ok))).right_aligned(),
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

    let mut line_groups: Vec<Option<usize>> = Vec::new();
    let mut lines: Vec<Line<'static>> = if app.items.is_empty() {
        let w = welcome_lines(app, width, height, pal);
        line_groups.resize(w.len(), None);
        w
    } else {
        let mut built = Vec::new();
        let mut prev_was_assistant = false;
        let grps = grup::groups(&app.items);
        let mut idx = 0;
        while idx < app.items.len() {
            let at = idx;
            let item = &app.items[idx];
            idx += 1;
            // Mode grup: tiap kumpulan tool jadi satu baris, kecuali yang dibuka manual.
            if app.view == View::Grup {
                if let Some(g) = grps.iter().find(|g| g.start == at) {
                    let open = app.open.contains(&at);
                    let tail = g.end == app.items.len();
                    let info = grup::info(&app.items, g);
                    let focused = app.focus == Some(at);
                    let mut head = style(pal.tool).add_modifier(Modifier::BOLD);
                    if focused {
                        head = head.add_modifier(Modifier::REVERSED);
                    }
                    let mut status = String::new();
                    if info.ok > 0 {
                        status.push_str(&format!(" ✓{}", info.ok));
                    }
                    if info.err > 0 {
                        status.push_str(&format!(" ✗{}", info.err));
                    }
                    if info.pending && tail && app.running.is_some() {
                        status.push_str(" …");
                    }
                    let lead = format!("{} ⚙ {} tool", if open { "▾" } else { "▸" }, info.calls);
                    let room = width.saturating_sub(lead.width() + status.width() + 4);
                    let names = truncate_chars(&grup::names_text(&info.names), room);
                    let mut spans = vec![Span::styled(lead, head), Span::styled(format!("  {names}"), style(pal.muted))];
                    if info.err > 0 {
                        spans.push(Span::styled(status, style(pal.warn)));
                    } else {
                        spans.push(Span::styled(status, style(pal.ok)));
                    }
                    built.push(Line::from(spans));
                    line_groups.push(Some(at));
                    prev_was_assistant = false;
                    if !open {
                        idx = g.end;
                        continue;
                    }
                }
            }
            match item {
                Item::User(t) => {
                    if !built.is_empty() {
                        built.push(Line::default());
                    }
                    let bar = style(pal.user).add_modifier(Modifier::BOLD);
                    let txt = style(pal.text).add_modifier(Modifier::BOLD);
                    plain_prefixed(&mut built, t, "▌ ", "▌ ", bar, txt, width);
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
                        ("  ✗ ", style(pal.err).add_modifier(Modifier::BOLD), style(pal.err))
                    };
                    if app.view != View::Penuh && *ok {
                        let all: Vec<&str> = t.lines().collect();
                        let first = all.first().copied().unwrap_or("(kosong)");
                        let extra = if all.len() > 1 { format!(" (+{} baris)", all.len() - 1) } else { String::new() };
                        let summary = format!("{}{}", truncate_chars(first, width.saturating_sub(18)), extra);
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
                        ("⚠ ", style(pal.err).add_modifier(Modifier::BOLD))
                    } else {
                        ("◈ ", style(pal.notice))
                    };
                    plain_prefixed(&mut built, t, lead, "  ", st, st, width);
                    prev_was_assistant = false;
                }
                Item::Thought(t) => {
                    // Redup dan menjorok: beda jelas dari jawaban asli.
                    let st = style(pal.muted).add_modifier(Modifier::ITALIC);
                    plain_prefixed(&mut built, t, "∴ ", "  │ ", st, st, width);
                    prev_was_assistant = false;
                }
            }
            line_groups.resize(built.len(), None);
        }
        if let Some(started) = app.turn_started {
            built.push(Line::default());
            let elapsed = format_duration(started.elapsed());
            let activity = if app.paused {
                Line::from(vec![
                    Span::styled("⏸ ", style(pal.err).add_modifier(Modifier::BOLD)),
                    Span::styled("Dijeda — tekan Ctrl+P untuk lanjut atau Esc untuk berhenti", style(pal.warn)),
                ])
            } else {
                let spin = SPINNER[app.tick % SPINNER.len()];
                let label = match &app.active_tool {
                    Some(t) => format!("EXEC // {}… ({elapsed})", truncate_chars(t, width.saturating_sub(24))),
                    None => format!("NETRUNNER // menulis respons… ({elapsed})"),
                };
                Line::from(vec![
                    Span::styled(format!("{spin} "), style(pal.border_busy).add_modifier(Modifier::BOLD)),
                    Span::styled(label, style(pal.cyan)),
                ])
            };
            built.extend(wrap(activity.spans, width));
            line_groups.resize(built.len(), None);
        }
        built
    };

    let total = lines.len();
    let max_scroll = total.saturating_sub(height);
    app.scroll = app.scroll.min(max_scroll);
    let top = max_scroll - app.scroll;
    let end = (top + height).min(total);
    for (row_i, grp) in line_groups[top..end].iter().enumerate() {
        if let Some(at) = grp {
            app.hits.push(HitBox {
                rect: Rect { x: inner.x, y: inner.y + row_i as u16, width: inner.width, height: 1 },
                action: ClickAction::ToggleGroup(*at),
            });
        }
    }
    let visible: Vec<Line> = lines.drain(top..end).collect();
    f.render_widget(Paragraph::new(visible), inner);

    if total > height {
        let mut sb_state = ScrollbarState::new(max_scroll).position(top);
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .thumb_symbol("█")
                .track_symbol(Some("│"))
                .style(style(pal.cyan)),
            area,
            &mut sb_state,
        );
    }
}

fn draw_sidebar(f: &mut Frame, area: Rect, app: &mut App, pal: &Palette) {
    let show_keys = area.height >= 24;
    let keys_h = if show_keys { 5 } else { 0 };
    let mcp_h = if app.mcp_info.is_empty() { 0 } else { app.mcp_info.len().min(4) as u16 + 2 };
    let [info_area, mcp_area, todo_area, keys_area] = Layout::vertical([
        Constraint::Length(12),
        Constraint::Length(mcp_h),
        Constraint::Min(5),
        Constraint::Length(keys_h),
    ])
    .areas(area);

    let s = &app.status;
    let iw = info_area.width.saturating_sub(3) as usize;
    let ctx_bar = if let Some(win) = s.context_window.filter(|w| *w > 0) {
        let pct = ((s.context_tokens as f64 / win as f64) * 100.0).min(100.0).round() as u64;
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
            Span::styled(format!("~{} tok", format_tokens(s.context_tokens)), style(pal.text)),
        ])
    };
    let ctx_detail = if let Some(win) = s.context_window.filter(|w| *w > 0) {
        format!("{} / {} tok", format_tokens(s.context_tokens), format_tokens(win))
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
            Span::styled(truncate_chars(&s.profile, iw.saturating_sub(8)), style(pal.text).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled("Model   ", style(pal.muted)),
            Span::styled(
                truncate_chars(if s.model.is_empty() { "-" } else { &s.model }, iw.saturating_sub(8)),
                style(pal.cyan).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("Izin    ", style(pal.muted)),
            Span::styled(s.mode.label(), style(mode_color(s.mode, pal)).add_modifier(Modifier::BOLD)),
            Span::styled("  Plan ", style(pal.muted)),
            Span::styled(
                if app.plan { "ON" } else { "off" },
                style(if app.plan { pal.border_plan } else { pal.muted }).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("Memori  ", style(pal.muted)),
            Span::styled(
                if s.memory_on { "on" } else { "off" },
                style(if s.memory_on { pal.ok } else { pal.muted }).add_modifier(Modifier::BOLD),
            ),
            Span::styled("  Cek ", style(pal.muted)),
            Span::styled(
                if s.unverified { "perlu!" } else { "aman" },
                style(if s.unverified { pal.warn } else { pal.ok }),
            ),
        ]),
        ctx_bar,
        Line::from(vec![Span::styled("        ", style(pal.muted)), Span::styled(ctx_detail, style(pal.muted))]),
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
            Span::styled(cost_line, style(pal.accent).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled("Browser ", style(pal.muted)),
            Span::styled(
                if app.browser_headed { "headed" } else { "headless" },
                style(if app.browser_headed { pal.ok } else { pal.warn }).add_modifier(Modifier::BOLD),
            ),
            Span::styled("  Tool ", style(pal.muted)),
            Span::styled(app.view.as_str(), style(pal.cyan).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled("API     ", style(pal.muted)),
            match app.server {
                Some(port) => Span::styled(format!("on :{port}"), style(pal.ok).add_modifier(Modifier::BOLD)),
                None => Span::styled("off", style(pal.muted)),
            },
            Span::styled("  /server", style(pal.muted)),
        ]),
    ];

    let info_block = Block::bordered()
        .border_type(hud_border(pal, false))
        .border_style(style(pal.border))
        .title(Span::styled(" // SYS_TELEMETRY ", style(pal.accent).add_modifier(Modifier::BOLD)));
    f.render_widget(Paragraph::new(info_lines).block(info_block), info_area);
    let ix = info_area.x + 1;
    let iy = info_area.y + 1;
    let i_w = info_area.width.saturating_sub(2);
    let half = i_w / 2;
    if info_area.height >= 11 && i_w >= 4 {
        app.hits.push(HitBox { rect: Rect { x: ix, y: iy, width: i_w, height: 1 }, action: ClickAction::OpenModelMenu });
        app.hits.push(HitBox { rect: Rect { x: ix, y: iy + 1, width: i_w, height: 1 }, action: ClickAction::OpenModelMenu });
        app.hits.push(HitBox { rect: Rect { x: ix, y: iy + 2, width: half, height: 1 }, action: ClickAction::CycleSecurity });
        app.hits.push(HitBox { rect: Rect { x: ix + half, y: iy + 2, width: i_w - half, height: 1 }, action: ClickAction::TogglePlan });
        app.hits.push(HitBox { rect: Rect { x: ix, y: iy + 3, width: half, height: 1 }, action: ClickAction::ToggleMemory });
        app.hits.push(HitBox { rect: Rect { x: ix, y: iy + 8, width: half, height: 1 }, action: ClickAction::ToggleBrowser });
        app.hits.push(HitBox { rect: Rect { x: ix + half, y: iy + 8, width: i_w - half, height: 1 }, action: ClickAction::CycleView });
    }

    // Panel MCP
    if mcp_h > 0 {
        let w = mcp_area.width.saturating_sub(5) as usize;
        let lines: Vec<Line> = app
            .mcp_info
            .iter()
            .take(4)
            .map(|n| {
                let n = clean(n);
                let bad = n.contains("gagal");
                let text = n.strip_prefix("MCP ").unwrap_or(&n).to_string();
                let (icon, st) = if bad { ("✗ ", style(pal.err)) } else { ("✓ ", style(pal.ok)) };
                Line::from(vec![Span::styled(icon, st), Span::styled(truncate_chars(&text, w), style(pal.text))])
            })
            .collect();
        let block = Block::bordered()
            .border_type(hud_border(pal, false))
            .border_style(style(pal.border))
            .title(Span::styled(" // MCP_UPLINK ", style(pal.cyan).add_modifier(Modifier::BOLD)));
        f.render_widget(Paragraph::new(lines).block(block), mcp_area);
    }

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
        " // TASK_QUEUE ".to_string()
    } else {
        format!(" // TASK_QUEUE [{done_count}/{}] ", app.todos.len())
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
                plain_prefixed(&mut todo_lines, t, "• ", "  ", style(pal.accent), style(pal.text), todo_w);
            }
        }
    }
    let todo_block = Block::bordered()
        .border_type(hud_border(pal, false))
        .border_style(style(pal.border))
        .title(Span::styled(todo_title, style(pal.accent).add_modifier(Modifier::BOLD)));
    f.render_widget(Paragraph::new(todo_lines).block(todo_block), todo_area);

    if show_keys {
        let keys_lines = vec![
            Line::from(vec![
                Span::styled("Ctrl+B ", style(pal.accent).add_modifier(Modifier::BOLD)),
                Span::styled("panel  ", style(pal.muted)),
                Span::styled("Ctrl+O ", style(pal.accent).add_modifier(Modifier::BOLD)),
                Span::styled("tool", style(pal.muted)),
            ]),
            Line::from(vec![
                Span::styled("Ctrl+P ", style(pal.accent).add_modifier(Modifier::BOLD)),
                Span::styled("jeda   ", style(pal.muted)),
                Span::styled("Esc    ", style(pal.accent).add_modifier(Modifier::BOLD)),
                Span::styled("stop", style(pal.muted)),
            ]),
            Line::from(vec![
                Span::styled("PgUp/Dn", style(pal.accent).add_modifier(Modifier::BOLD)),
                Span::styled(" gulir  ", style(pal.muted)),
                Span::styled("Tab    ", style(pal.accent).add_modifier(Modifier::BOLD)),
                Span::styled("lengkapi", style(pal.muted)),
            ]),
        ];
        let keys_block = Block::bordered()
            .border_type(hud_border(pal, false))
            .border_style(style(pal.border))
            .title(Span::styled(" // KEYBIND_MATRIX ", style(pal.muted)));
        f.render_widget(Paragraph::new(keys_lines).block(keys_block), keys_area);
        let kx = keys_area.x + 1;
        let ky = keys_area.y + 1;
        let kw = keys_area.width.saturating_sub(2);
        let kh = kw / 2;
        if keys_area.height >= 4 && kw >= 4 {
            app.hits.push(HitBox { rect: Rect { x: kx, y: ky, width: kh, height: 1 }, action: ClickAction::ToggleSidebar });
            app.hits.push(HitBox { rect: Rect { x: kx + kh, y: ky, width: kw - kh, height: 1 }, action: ClickAction::CycleView });
            app.hits.push(HitBox { rect: Rect { x: kx, y: ky + 1, width: kh, height: 1 }, action: ClickAction::TogglePause });
            app.hits.push(HitBox { rect: Rect { x: kx + kh, y: ky + 1, width: kw - kh, height: 1 }, action: ClickAction::StopRun });
        }
    }
}

fn draw_input(f: &mut Frame, area: Rect, app: &App, pal: &Palette) {
    let secret_active = app.secret_input.is_some();
    let before: String = if let Some(secret) = &app.secret_input {
        "•".repeat(secret.value.chars().count())
    } else {
        app.input[..app.cursor].iter().collect()
    };
    let row = before.matches('\n').count();
    let col = clean(before.rsplit('\n').next().unwrap_or(""));
    let col = col.as_str().width() as u16;
    let inner_w = area.width.saturating_sub(2);
    let inner_h = area.height.saturating_sub(2).max(1) as usize;
    let top = row.saturating_sub(inner_h - 1);
    let left = col.saturating_sub(inner_w.saturating_sub(1));
    let raw: String = app.secret_input.as_ref().map_or_else(
        || app.input.iter().collect(),
        |secret| "•".repeat(secret.value.chars().count()),
    );
    let total_rows = raw.split('\n').count();

    let (title, border_col) = if let Some(secret) = &app.secret_input {
        (format!(" {} · Enter simpan · Esc batal ", secret.prompt), pal.border_active)
    } else if app.paused {
        (" ⏸ SYS_PAUSED · Ctrl+P lanjut · Esc stop ".to_string(), pal.border_paused)
    } else if let Some(started) = app.turn_started {
        let spin = SPINNER[app.tick % SPINNER.len()];
        let elapsed = format_duration(started.elapsed());
        (format!(" {spin} EXECUTING [{elapsed}] · Enter sela · Ctrl+P jeda · Esc stop "), pal.border_busy)
    } else if app.plan {
        (" // PLAN_MODE · /go jalankan ".to_string(), pal.border_plan)
    } else {
        (" // CMD_INPUT ".to_string(), pal.border_active)
    };

    let mut block = Block::bordered()
        .border_type(hud_border(pal, true))
        .border_style(style(border_col))
        .title(Span::styled(title, style(border_col).add_modifier(Modifier::BOLD)));

    if !app.hint.is_empty() {
        block = block.title_bottom(Span::styled(format!(" {} ", clean(&app.hint)), style(pal.accent)));
    }
    if total_rows > 1 {
        block = block.title_bottom(
            Line::from(Span::styled(format!(" LN {}/{} ", row + 1, total_rows), style(pal.muted))).right_aligned(),
        );
    }

    let text: Vec<Line> = if secret_active && raw.is_empty() {
        vec![Line::styled(">> API key disembunyikan saat diketik", style(pal.muted))]
    } else if app.input.is_empty()
        && !secret_active
        && app.running.is_none()
        && app.approval.is_none()
        && app.question.is_none()
    {
        vec![Line::styled(
            ">> Ketik tugas, /perintah, atau @file… (Alt+Enter baris baru)",
            style(pal.muted),
        )]
    } else {
        raw.split('\n').map(|l| Line::from(Span::styled(clean(l), style(pal.text)))).collect()
    };

    f.render_widget(Paragraph::new(text).scroll((top as u16, left)).block(block), area);
    if app.approval.is_none() && app.question.is_none() {
        f.set_cursor_position((area.x + 1 + col - left, area.y + 1 + (row - top) as u16));
    }
}

fn draw_status_bar(f: &mut Frame, area: Rect, app: &mut App, pal: &Palette) {
    let s = &app.status;
    let ctx_span = if let Some(win) = s.context_window.filter(|w| *w > 0) {
        let pct = ((s.context_tokens as f64 / win as f64) * 100.0).min(100.0).round() as u64;
        Span::styled(format!("ctx {pct}%"), style(context_color(pct, pal)))
    } else {
        Span::styled(format!("ctx ~{}", format_tokens(s.context_tokens)), style(pal.muted))
    };

    let mode_txt = format!(" [{}] ", s.mode.label().to_uppercase());
    let model_txt = format!(" {}·{}", clean(&s.profile), truncate_chars(&s.model, 24));
    let tool_txt = format!(" [tool:{}]", app.view.as_str());
    let plan_txt = format!(" [plan:{}]", if app.plan { "ON" } else { "off" });

    app.hits.push(HitBox {
        rect: Rect { x: area.x, y: area.y, width: mode_txt.width() as u16, height: 1 },
        action: ClickAction::CycleSecurity,
    });
    app.hits.push(HitBox {
        rect: Rect { x: area.x + mode_txt.width() as u16, y: area.y, width: model_txt.width() as u16, height: 1 },
        action: ClickAction::OpenModelMenu,
    });

    let mut left: Vec<Span<'static>> = vec![
        Span::styled(mode_txt, badge_style(mode_color(s.mode, pal), pal)),
        Span::styled(model_txt, style(pal.accent).add_modifier(Modifier::BOLD)),
        Span::styled(" // ", style(pal.muted)),
        ctx_span,
        Span::styled(
            format!(
                " // in {} (c {}) out {} // ${:.4}",
                format_tokens(s.input_tokens),
                format_tokens(s.cached_tokens),
                format_tokens(s.output_tokens),
                s.cost_usd
            ),
            style(pal.muted),
        ),
    ];
    if s.unverified {
        left.push(Span::styled(" // ⚠ UNVERIFIED", style(pal.warn).add_modifier(Modifier::BOLD)));
    }
    let tool_x = area.x + left.iter().map(|sp| sp.content.width()).sum::<usize>() as u16;
    app.hits.push(HitBox {
        rect: Rect { x: tool_x, y: area.y, width: tool_txt.width() as u16, height: 1 },
        action: ClickAction::CycleView,
    });
    left.push(Span::styled(tool_txt, style(pal.cyan)));
    let plan_x = area.x + left.iter().map(|sp| sp.content.width()).sum::<usize>() as u16;
    app.hits.push(HitBox {
        rect: Rect { x: plan_x, y: area.y, width: plan_txt.width() as u16, height: 1 },
        action: ClickAction::TogglePlan,
    });
    left.push(Span::styled(
        plan_txt,
        style(if app.plan { pal.border_plan } else { pal.muted }),
    ));

    let right_hint = "Ctrl+B panel · Ctrl+O tool · /help ";
    let left_w: usize = left.iter().map(|sp| sp.content.width()).sum();
    if left_w + right_hint.width() + 2 <= area.width as usize {
        let gap = (area.width as usize).saturating_sub(left_w + right_hint.width());
        let rx = area.x + (left_w + gap) as u16;
        if let Some(p) = right_hint.find("Ctrl+B panel") {
            app.hits.push(HitBox {
                rect: Rect { x: rx + p as u16, y: area.y, width: "Ctrl+B panel".len() as u16, height: 1 },
                action: ClickAction::ToggleSidebar,
            });
        }
        if let Some(p) = right_hint.find("Ctrl+O tool") {
            app.hits.push(HitBox {
                rect: Rect { x: rx + p as u16, y: area.y, width: "Ctrl+O tool".len() as u16, height: 1 },
                action: ClickAction::CycleView,
            });
        }
        if let Some(p) = right_hint.find("/help") {
            app.hits.push(HitBox {
                rect: Rect { x: rx + p as u16, y: area.y, width: "/help".len() as u16, height: 1 },
                action: ClickAction::RunCommand("/help".into()),
            });
        }
        left.push(Span::raw(" ".repeat(gap)));
        left.push(Span::styled(right_hint, style(pal.muted)));
    }
    f.render_widget(Paragraph::new(Line::from(left)), area);
}

fn draw_menu(f: &mut Frame, input: Rect, app: &mut App, pal: &Palette) {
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
    let pop = Rect { x: input.x, y: input.y - height, width: input.width, height };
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
            app.hits.push(HitBox {
                rect: Rect { x: pop.x + 1, y: pop.y + 1 + (i - top) as u16, width: pop.width.saturating_sub(2), height: 1 },
                action: ClickAction::SelectMenu(i),
            });
            let about: String = clean(about).chars().take(room).collect();
            let (name_style, desc_style) = if i == sel {
                (badge_style(pal.accent, pal), style(pal.text).add_modifier(Modifier::BOLD))
            } else {
                (style(pal.cyan), style(pal.muted))
            };
            Line::from(vec![
                Span::styled(format!(" {name:<wide$} "), name_style),
                Span::styled(format!(" {about}"), desc_style),
            ])
        })
        .collect();
    let block = Block::bordered()
        .border_type(hud_border(pal, true))
        .border_style(style(pal.border_active))
        .style(surface_style(pal))
        .title(Span::styled(
            format!(" // COMMANDS [{}/{}] ", sel + 1, found.len()),
            style(pal.accent).add_modifier(Modifier::BOLD),
        ))
        .title_bottom(Span::styled(" ↑↓ pilih  Tab/Enter isi  Esc tutup ", style(pal.muted)));
    f.render_widget(Clear, pop);
    f.render_widget(Paragraph::new(lines).block(block), pop);
}

fn draw_approval(f: &mut Frame, area: Rect, p: &mut Pending, hits: &mut Vec<HitBox>, pal: &Palette) {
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
        (" ⚠ HIGH_RISK ", pal.err)
    } else {
        (" CONFIRM_EXEC ", pal.warn)
    };
    let bottom = " [y] sekali  [a] selalu sesi ini  [n/Esc] tolak  ↑↓/PgUp/PgDn gulir ";
    let mut block = Block::bordered()
        .border_type(hud_border(pal, true))
        .border_style(style(color))
        .style(surface_style(pal))
        .title(Line::from(vec![
            Span::styled(label, badge_style(color, pal)),
            Span::styled(format!(" {} ", clean(&p.title)), style(pal.text).add_modifier(Modifier::BOLD)),
        ]))
        .title_bottom(Span::styled(bottom, style(pal.muted)));
    let by = pop.y + pop.height - 1;
    for (pat, ans) in [
        ("[y] sekali", Answer::Once),
        ("[a] selalu sesi ini", Answer::Always),
        ("[n/Esc] tolak", Answer::Reject),
    ] {
        if let Some(pos) = bottom.find(pat) {
            hits.push(HitBox {
                rect: Rect { x: pop.x + 1 + pos as u16, y: by, width: pat.len() as u16, height: 1 },
                action: ClickAction::Approval(ans),
            });
        }
    }
    if total > h {
        let end = (p.scroll + h).min(total);
        block = block.title_top(
            Line::from(Span::styled(format!(" {}-{}/{} ", p.scroll + 1, end, total), style(pal.muted)))
                .right_aligned(),
        );
    }
    f.render_widget(Clear, pop);
    f.render_widget(Paragraph::new(visible).block(block), pop);
}

fn draw(f: &mut Frame, app: &mut App) {
    app.hits.clear();
    app.chat_rect = Rect::default();
    app.approval_rect = None;
    let area = f.area();
    if area.width < 12 || area.height < 7 {
        return;
    }
    let pal = Palette::from_theme(&app.theme);
    if let Some(bg) = pal.bg {
        f.render_widget(Block::default().style(Style::default().bg(bg)), area);
    }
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
    let [chat, side_area] = Layout::horizontal([Constraint::Min(20), Constraint::Length(side)]).areas(main);

    draw_chat(f, chat, app, &pal);
    if side > 0 {
        draw_sidebar(f, side_area, app, &pal);
    }
    draw_input(f, input, app, &pal);
    draw_status_bar(f, status, app, &pal);
    draw_menu(f, input, app, &pal);

    if let Some(q) = &app.question {
        tanya::draw_hits(f, area, input, q, &pal, &mut app.hits);
    }
    if let Some(p) = &mut app.approval {
        draw_approval(f, area, p, &mut app.hits, &pal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

    fn screen_text(term: &Terminal<TestBackend>) -> String {
        let buf = term.backend().buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    fn model_app() -> App {
        let mut app = App::default();
        app.models = vec![("default".into(), "gpt-4o".into()), ("lokal".into(), "llama3:8b".into())];
        app.status.profile = "default".into();
        app.status.model = "gpt-4o".into();
        app
    }

    #[test]
    fn model_popup_lists_endpoint_models_and_filters() {
        let mut app = model_app();
        app.fetching = 2;
        app.on_models(("default".into(), Ok(vec!["gpt-4o".into(), "gpt-4o-mini".into(), "o3-mini".into()])));
        app.on_models(("lokal".into(), Err("HTTP 401".into())));
        assert_eq!(app.fetching, 0);
        assert!(app.fetched_at.is_some());

        let all = app.model_entries("");
        let cmds: Vec<&str> = all.iter().map(|e| e.0.as_str()).collect();
        assert!(cmds.contains(&"/model default") && cmds.contains(&"/model lokal"), "{cmds:?}");
        assert!(cmds.contains(&"/model default gpt-4o-mini") && cmds.contains(&"/model default o3-mini"), "{cmds:?}");
        assert!(!cmds.contains(&"/model default gpt-4o"), "model bawaan tidak ditampilkan dobel: {cmds:?}");
        assert!(all.iter().any(|e| e.0 == "/model !lokal" && e.1.contains("HTTP 401")), "{all:?}");
        assert!(all.iter().any(|e| e.0 == "/model default" && e.1.starts_with("● aktif")), "{all:?}");

        let filtered = app.model_entries("mini");
        assert_eq!(
            filtered.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(),
            vec!["/model default gpt-4o-mini", "/model default o3-mini"]
        );

        // Model dari endpoint yang sedang dipakai ditandai aktif.
        app.status.model = "o3-mini".into();
        let e = app.model_entries("o3");
        assert!(e[0].1.starts_with("● aktif"), "{e:?}");

        app.fetching = 1;
        assert!(app.model_entries("").iter().any(|e| e.0 == "/model …"));
    }

    #[test]
    fn browser_popup_marks_active_mode_and_fills_command() {
        let mut app = App::default();
        app.browser_headed = false;
        let all = app.matches_for("/browser ");
        let cmds: Vec<&str> = all.iter().map(|e| e.0.as_str()).collect();
        assert_eq!(cmds, vec!["/browser headed", "/browser headless", "/browser status"]);
        assert!(all[1].1.starts_with("● aktif"), "{all:?}");
        assert!(!all[0].1.starts_with("● aktif"));
        app.set_input("/browser head");
        let rows = app.matches();
        assert_eq!(rows.len(), 2);
        app.menu = COMMANDS.iter().map(|(n, d)| (n.to_string(), d.to_string())).collect();
        app.set_input("/browser");
        assert!(app.menu_key(KeyCode::Enter), "Enter di /browser saja membuka pilihan");
        let typed: String = app.input.iter().collect();
        assert_eq!(typed, "/browser ");
    }

    #[test]
    fn endpoint_popup_lists_profiles_for_switching_and_addition() {
        let mut app = App::default();
        app.profile_cfgs = vec![
            ("default".into(), toml::from_str("base_url = \"https://one.example/v1\"\nmodel = \"m1\"").unwrap()),
            ("second".into(), toml::from_str("base_url = \"https://two.example/v1\"\nmodel = \"m2\"").unwrap()),
        ];
        app.status.profile = "default".into();

        let rows = app.matches_for("/endpoint ");
        assert!(rows.iter().any(|(cmd, label)| cmd == "/endpoint default" && label.starts_with("● aktif")), "{rows:?}");
        assert!(rows.iter().any(|(cmd, _)| cmd == "/endpoint second"), "{rows:?}");
        assert!(rows.iter().any(|(cmd, _)| cmd == "/endpoint add "), "{rows:?}");

        let exact = app.matches_for("/endpoint");
        assert!(exact.iter().any(|(cmd, _)| cmd == "/endpoint second"), "{exact:?}");
        app.set_input("/endpoint");
        assert!(app.menu_key(KeyCode::Tab));
        assert_eq!(app.input.iter().collect::<String>(), "/endpoint default");

        assert!(app.matches_for("/endpoint add https://host.example").is_empty());
    }

    #[test]
    fn model_popup_enter_fills_command_and_skips_info_rows() {
        let mut app = model_app();
        app.on_models(("lokal".into(), Err("HTTP 500".into())));
        app.on_models(("default".into(), Ok(vec!["gpt-4o-mini".into()])));
        app.fetching = 0;
        app.set_input("/model mini");
        assert!(!app.menu_key(KeyCode::Enter), "Enter di entri model mengisi lalu langsung menjalankan");
        let typed: String = app.input.iter().collect();
        assert_eq!(typed, "/model default gpt-4o-mini");

        // Baris galat tidak bisa dipilih.
        app.set_input("/model ");
        let rows = app.matches();
        app.menu_sel = rows.iter().position(|r| r.0 == "/model !lokal").unwrap();
        assert!(app.menu_key(KeyCode::Enter));
        let typed: String = app.input.iter().collect();
        assert_eq!(typed, "/model ", "tidak berubah");
    }

    #[test]
    fn tool_groups_collapse_and_expand() {
        let mut app = App { show_sidebar: false, ..App::default() };
        app.items.push(Item::User("benerin bug".into()));
        for f in ["a.rs", "b.rs", "c.rs"] {
            app.items.push(Item::Tool(format!("read_file {f}")));
            app.items.push(Item::Output(true, "isi".into()));
        }
        app.items.push(Item::Tool("edit_file a.rs".into()));
        app.items.push(Item::Output(false, "gagal".into()));
        app.items.push(Item::Assistant("selesai".into()));

        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| draw(f, &mut app)).unwrap();
        let t = screen_text(&term);
        assert!(t.contains("▸ ⚙ 4 tool"), "{t}");
        assert!(t.contains("read_file ×3"), "{t}");
        assert!(t.contains("✓3 ✗1"), "{t}");
        assert!(!t.contains("a.rs"), "detail tool harus tersembunyi:\n{t}");

        app.toggle_group();
        term.draw(|f| draw(f, &mut app)).unwrap();
        let t = screen_text(&term);
        assert!(t.contains("▾ ⚙ 4 tool"), "{t}");
        assert!(t.contains("read_file a.rs"), "{t}");

        app.toggle_group();
        app.view = View::Penuh;
        term.draw(|f| draw(f, &mut app)).unwrap();
        let t = screen_text(&term);
        assert!(!t.contains("▸ ⚙"), "mode penuh tanpa header grup:\n{t}");
        assert!(t.contains("read_file c.rs"), "{t}");
    }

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

        fs::write(base.join(".git").join("HEAD"), "0123456789abcdef0123456789abcdef01234567\n").unwrap();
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
        app.items.push(Item::Tool("read_file src/tui/mod.rs".into()));
        app.items.push(Item::Output(true, "baris 1\nbaris 2".into()));
        app.items.push(Item::Assistant("## Selesai\n- [x] Header\n```rust\nfn ok() {}\n```".into()));
        let (tx_q, _rx_q) = oneshot::channel();
        app.question = Some(Question::new(
            vec![
                crate::agent::AskQ { question: "Pilih gaya?".into(), options: vec!["Minimal".into(), "Informatif".into()], multi: false },
                crate::agent::AskQ { question: "Nama?".into(), options: vec![], multi: false },
            ],
            tx_q,
        ));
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

    #[tokio::test]
    async fn slash_server_menyalakan_dan_mematikan_api() {
        let mut app = App { root: std::env::temp_dir(), ..App::default() };
        let (tx, _rx) = mpsc::unbounded_channel();
        // /server on: API menyala dan portnya tercatat di status.
        app.set_input("/server on");
        app.submit(&tx);
        let port = app.server.expect("API menyala");
        assert!(port > 0);
        assert_eq!(crate::api::current().map(|i| i.port), Some(port));
        // Perintah tidak diteruskan ke worker agent.
        assert!(app.running.is_none());
        // /server off: port dilepas.
        app.set_input("/server off");
        app.submit(&tx);
        assert!(app.server.is_none());
        assert!(crate::api::current().is_none());
    }

    #[test]
    fn mouse_clicks_toggle_states_and_groups() {
        let mut app = App { show_sidebar: true, ..App::default() };
        app.items.push(Item::User("cek".into()));
        app.items.push(Item::Tool("read_file a.rs".into()));
        app.items.push(Item::Output(true, "isi".into()));
        let (tx, mut rx) = mpsc::unbounded_channel();

        let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();
        term.draw(|f| draw(f, &mut app)).unwrap();

        let click_at = |a: &mut App, r: Rect| {
            a.mouse(
                MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: r.x,
                    row: r.y,
                    modifiers: KeyModifiers::NONE,
                },
                &tx,
            );
        };

        // Klik header grup tool langsung membuka/menutup tanpa Ctrl+O atau Ctrl+E.
        let grp_rect = app
            .hits
            .iter()
            .find(|h| matches!(h.action, ClickAction::ToggleGroup(_)))
            .unwrap()
            .rect;
        click_at(&mut app, grp_rect);
        assert!(app.open.contains(&1));
        click_at(&mut app, grp_rect);
        assert!(!app.open.contains(&1));

        // Klik [VIEW:...] mengganti mode tampilan tool tanpa Ctrl+O.
        let view_rect = app
            .hits
            .iter()
            .find(|h| matches!(h.action, ClickAction::CycleView))
            .unwrap()
            .rect;
        assert_eq!(app.view, View::Grup);
        click_at(&mut app, view_rect);
        assert_eq!(app.view, View::Ringkas);

        // Klik Plan dan Memori di sidebar mengirim perintah toggle yang sesuai.
        let plan_rect = app
            .hits
            .iter()
            .find(|h| matches!(h.action, ClickAction::TogglePlan))
            .unwrap()
            .rect;
        click_at(&mut app, plan_rect);
        assert!(matches!(rx.try_recv().unwrap(), Job::Command(c, _) if c == "/plan"));
        app.running = None;

        let mem_rect = app
            .hits
            .iter()
            .find(|h| matches!(h.action, ClickAction::ToggleMemory))
            .unwrap()
            .rect;
        click_at(&mut app, mem_rect);
        assert!(matches!(rx.try_recv().unwrap(), Job::Command(c, _) if c == "/memory on"));
        app.running = None;

        // Klik Browser di sidebar mengganti mode headed/headless.
        let br_rect = app
            .hits
            .iter()
            .find(|h| matches!(h.action, ClickAction::ToggleBrowser))
            .unwrap()
            .rect;
        click_at(&mut app, br_rect);
        assert!(matches!(rx.try_recv().unwrap(), Job::Command(c, _) if c == "/browser headless"));
    }
}
