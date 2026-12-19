//! Kursor virtual (opsional): overlay kursor agent lewat cua-driver, supaya user melihat ke mana agent menunjuk.
//! Hanya visual. Aksi tetap lewat backend native; kalau cua-driver tidak ada, fitur ini diam-diam mati.
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        mpsc::{channel, Receiver},
        Mutex,
    },
    time::Duration,
};

const SESSION: &str = "zero";

pub struct Cursor {
    child: Child,
    stdin: ChildStdin,
    /// Mutex supaya Agent tetap Sync.
    rx: Mutex<Receiver<Value>>,
    next_id: u64,
}

pub fn resolve_driver(configured: &str) -> Option<PathBuf> {
    if !configured.is_empty() {
        let p = PathBuf::from(configured);
        return p.is_file().then_some(p);
    }
    crate::lsp::find_program("cua-driver")
}

impl Cursor {
    /// None kalau driver tidak ada atau tidak mau menyala.
    pub fn start(configured: &str) -> Option<Self> {
        let driver = resolve_driver(configured)?;
        let mut cmd = Command::new(driver);
        cmd.arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().to_uppercase().starts_with("ZERO_API_KEY") {
                cmd.env_remove(key);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().ok()?;
        let stdin = child.stdin.take()?;
        let stdout = child.stdout.take()?;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if tx.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        let mut me = Self { child, stdin, rx: Mutex::new(rx), next_id: 1 };
        let init = json!({"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "zero", "version": env!("CARGO_PKG_VERSION")}});
        me.request("initialize", init)?;
        me.notify("notifications/initialized");
        me.call("start_session", json!({"session": SESSION}))?;
        me.call("set_agent_cursor_enabled", json!({"session": SESSION, "enabled": true}))?;
        Some(me)
    }

    fn send(&mut self, msg: &Value) -> Option<()> {
        writeln!(self.stdin, "{msg}").ok()?;
        self.stdin.flush().ok()
    }

    fn notify(&mut self, method: &str) {
        let _ = self.send(&json!({"jsonrpc": "2.0", "method": method}));
    }

    fn request(&mut self, method: &str, params: Value) -> Option<Value> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        loop {
            let v = self.rx.lock().ok()?.recv_timeout(Duration::from_secs(3)).ok()?;
            if v["id"] == json!(id) {
                return v.get("result").cloned();
            }
        }
    }

    fn call(&mut self, tool: &str, args: Value) -> Option<Value> {
        self.request("tools/call", json!({"name": tool, "arguments": args}))
    }

    pub fn move_to(&mut self, x: i32, y: i32) -> bool {
        let args = json!({"session": SESSION, "x": x as f64, "y": y as f64, "scope": "window"});
        self.call("move_cursor", args).is_some()
    }
}

impl Drop for Cursor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
