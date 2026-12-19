//! Tool execute_code: skrip Python yang memanggil tool agent sebagai fungsi.
//! Skrip bicara dengan zero lewat stdin/stdout (satu JSON per baris). Tiap panggilan tool
//! di dalam skrip melewati izin dan persetujuan yang sama seperti panggilan dari model,
//! tapi hasilnya hanya kembali ke skrip. Yang masuk ke konteks model cuma output print().

use super::*;
use std::process::Stdio;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    time::Instant,
};

/// Dijalankan di sisi Python. Mengalihkan stdout/stderr jadi pesan "out" dan menyediakan `tools`.
const RUNTIME_PY: &str = r#"
import sys, json, io, traceback

_out = sys.stdout
_in = sys.stdin

def _send(obj):
    _out.write(json.dumps(obj, ensure_ascii=False) + "\n")
    _out.flush()

class _Writer(io.TextIOBase):
    def writable(self):
        return True
    def write(self, s):
        if s:
            _send({"t": "out", "s": s})
        return len(s)
    def flush(self):
        pass

class ToolError(Exception):
    pass

_n = 0

def call(name, **args):
    global _n
    _n += 1
    _send({"t": "call", "id": _n, "name": name, "args": args})
    line = _in.readline()
    if not line:
        raise ToolError("zero menutup koneksi")
    r = json.loads(line)
    if not r.get("ok"):
        raise ToolError(r.get("result", ""))
    return r.get("result", "")

class _Tools:
    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        return lambda **args: call(name, **args)

tools = _Tools()

def run(path):
    sys.stdout = _Writer()
    sys.stderr = _Writer()
    with open(path, encoding="utf-8") as f:
        src = f.read()
    ns = {"__name__": "__main__", "tools": tools, "call": call, "ToolError": ToolError, "json": json}
    code = 0
    try:
        exec(compile(src, "kode_agent", "exec"), ns)
    except SystemExit as e:
        code = e.code if isinstance(e.code, int) else (0 if e.code is None else 1)
    except BaseException:
        traceback.print_exc()
        code = 1
    _send({"t": "done", "code": code})
"#;

const MAIN_PY: &str = r#"
import os, sys
here = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, here)
import zero_rt
zero_rt.run(os.path.join(here, "user.py"))
"#;

/// Tool yang tidak boleh dipanggil dari dalam skrip.
const BLOCKED: &[&str] = &["execute_code", "subagent", "clarify"];
const MAX_CODE: usize = 50_000;
const MAX_COLLECT: usize = 2_000_000;

#[derive(Debug, PartialEq)]
pub enum Msg {
    Out(String),
    Call { id: u64, name: String, args: Value },
    Done(i64),
    /// Baris yang bukan JSON dari runtime (misalnya tulisan langsung dari library C).
    Raw(String),
}

pub fn parse_msg(line: &str) -> Msg {
    let text = line.trim_end_matches(['\n', '\r']);
    let Ok(v) = serde_json::from_str::<Value>(text) else { return Msg::Raw(format!("{text}\n")) };
    match v["t"].as_str() {
        Some("out") => Msg::Out(v["s"].as_str().unwrap_or("").to_string()),
        Some("call") => Msg::Call {
            id: v["id"].as_u64().unwrap_or(0),
            name: v["name"].as_str().unwrap_or("").to_string(),
            args: if v["args"].is_object() { v["args"].clone() } else { Value::Object(Default::default()) },
        },
        Some("done") => Msg::Done(v["code"].as_i64().unwrap_or(0)),
        _ => Msg::Raw(format!("{text}\n")),
    }
}

/// (program, argumen awal) untuk Python 3.
pub fn find_python() -> Option<(PathBuf, Vec<&'static str>)> {
    let candidates: &[(&str, &[&str])] = if cfg!(windows) {
        &[("py", &["-3"]), ("python", &[]), ("python3", &[])]
    } else {
        &[("python3", &[]), ("python", &[])]
    };
    candidates.iter().find_map(|(name, args)| crate::lsp::find_program(name).map(|p| (p, args.to_vec())))
}

fn cap(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

impl Agent {
    pub(super) async fn execute_code(&mut self, args: &Value, ctl: &Control) -> String {
        let code = args["code"].as_str().unwrap_or("");
        if code.trim().is_empty() {
            return "ERROR: argumen 'code' wajib berisi kode Python".into();
        }
        if code.len() > MAX_CODE {
            return format!("ERROR: kode terlalu panjang (maks {MAX_CODE} karakter)");
        }
        let Some((python, lead)) = find_python() else {
            return "ERROR: Python 3 tidak ditemukan di PATH".into();
        };
        let limit = Duration::from_secs(
            args["timeout_secs"].as_u64().unwrap_or(self.config.shell_timeout_secs).clamp(1, 1800),
        );

        let dir = std::env::temp_dir().join(format!("zero-exec-{}-{}", now_ms(), std::process::id()));
        let written = fs::create_dir_all(&dir)
            .and_then(|_| fs::write(dir.join("zero_rt.py"), RUNTIME_PY))
            .and_then(|_| fs::write(dir.join("main.py"), MAIN_PY))
            .and_then(|_| fs::write(dir.join("user.py"), code));
        if let Err(e) = written {
            return format!("ERROR: gagal menyiapkan skrip: {e}");
        }
        let result = self.drive_python(&python, &lead, &dir, limit, ctl).await;
        let _ = fs::remove_dir_all(&dir);
        result
    }

    async fn drive_python(
        &mut self,
        python: &Path,
        lead: &[&str],
        dir: &Path,
        limit: Duration,
        ctl: &Control,
    ) -> String {
        let mut cmd = Command::new(python);
        cmd.args(lead)
            .args(["-u", "-X", "utf8"])
            .arg(dir.join("main.py"))
            .current_dir(&self.tools.root)
            .env("PYTHONIOENCODING", "utf-8")
            .env("ZERO_WORKDIR", &self.tools.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        crate::tools::scrub_env(&mut cmd);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return format!("ERROR: gagal menjalankan Python: {e}"),
        };
        let (Some(mut stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return "ERROR: pipa proses Python tidak tersedia".into();
        };
        // stderr level proses (crash, library C) dikumpulkan terpisah supaya pipa tidak macet.
        let err_task = tokio::spawn(async move {
            let mut text = String::new();
            let mut lines = BufReader::new(stderr);
            let mut buf = Vec::new();
            while let Ok(n) = lines.read_until(b'\n', &mut buf).await {
                if n == 0 {
                    break;
                }
                if text.len() < 20_000 {
                    text.push_str(&String::from_utf8_lossy(&buf));
                }
                buf.clear();
            }
            text
        });

        let mut rd = BufReader::new(stdout);
        let mut buf = Vec::new();
        let mut out = String::new();
        let mut dropped = 0usize;
        let mut exit_code: Option<i64> = None;
        let mut deadline = Instant::now() + limit;
        let stop: Option<&str> = loop {
            buf.clear();
            let read = tokio::select! {
                r = rd.read_until(b'\n', &mut buf) => r,
                _ = tokio::time::sleep_until(deadline) => break Some("melewati batas waktu"),
                _ = ctl.cancel.cancelled() => break Some("dibatalkan"),
            };
            if !matches!(read, Ok(n) if n > 0) {
                break None;
            }
            match parse_msg(&String::from_utf8_lossy(&buf)) {
                Msg::Out(s) | Msg::Raw(s) => {
                    if out.len() < MAX_COLLECT {
                        out.push_str(&s);
                    } else {
                        dropped += s.len();
                    }
                }
                Msg::Done(c) => exit_code = Some(c),
                Msg::Call { id, name, args } => {
                    let started = Instant::now();
                    let (ok, result) = self.inner_call(id, &name, args, ctl).await;
                    // Waktu menunggu persetujuan user tidak dihitung ke batas waktu skrip.
                    deadline += started.elapsed();
                    let reply = serde_json::json!({"id": id, "ok": ok, "result": cap(&result, MAX_COLLECT)});
                    let line = format!("{reply}\n");
                    if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                        break None;
                    }
                }
            }
        };
        drop(stdin);
        if let Some(why) = stop {
            let _ = child.start_kill();
            let _ = child.wait().await;
            err_task.abort();
            return format!("ERROR: kode {why} ({}s)\n{out}", limit.as_secs());
        }
        let status = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
        let code = exit_code.or_else(|| match status {
            Ok(Ok(s)) => s.code().map(i64::from),
            _ => None,
        });
        let err = err_task.await.unwrap_or_default();
        let mut text = format!("exit: {}\n{out}", code.map_or("?".to_string(), |c| c.to_string()));
        if dropped > 0 {
            text.push_str(&format!("\n[output dipotong, {dropped} karakter dibuang]"));
        }
        if !err.trim().is_empty() {
            text.push_str(&format!("\n[stderr]\n{}", err.trim_end()));
        }
        if code == Some(0) && out.trim().is_empty() {
            text.push_str("(tidak ada output; pakai print() untuk mengembalikan hasil)");
        }
        text
    }

    /// Satu panggilan tool dari dalam skrip. Izin, persetujuan, hook, dan audit berlaku seperti biasa.
    async fn inner_call(&mut self, id: u64, name: &str, args: Value, ctl: &Control) -> (bool, String) {
        if BLOCKED.contains(&name) {
            return (false, format!("{name} tidak boleh dipanggil dari execute_code"));
        }
        let call = ToolCall {
            id: format!("exec-{id}"),
            kind: "function".into(),
            function: crate::llm::FunctionCall { name: name.to_string(), arguments: args.to_string() },
            extra_content: None,
        };
        let result = Box::pin(self.run_one(&call, ctl)).await;
        let (result, ok) = self.record_call(&call, result);
        (ok, result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_runtime_messages() {
        assert_eq!(parse_msg("{\"t\":\"out\",\"s\":\"hai\\n\"}\n"), Msg::Out("hai\n".into()));
        assert_eq!(parse_msg("{\"t\":\"done\",\"code\":3}"), Msg::Done(3));
        match parse_msg("{\"t\":\"call\",\"id\":2,\"name\":\"read_file\",\"args\":{\"path\":\"a\"}}") {
            Msg::Call { id, name, args } => {
                assert_eq!((id, name.as_str(), args["path"].as_str()), (2, "read_file", Some("a")));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(parse_msg("bukan json"), Msg::Raw("bukan json\n".into()));
    }
}
