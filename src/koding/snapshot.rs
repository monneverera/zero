//! Checkpoint folder penuh lewat repo git bayangan (di luar folder project).
//! Snapshot diambil sebelum dan sesudah tiap giliran, jadi perubahan lewat shell
//! (rm, mv, build, formatter) ikut bisa dibatalkan, bukan cuma write_file/edit_file.
//! Repo asli project tidak disentuh.

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const EXCLUDE: &str = ".git/\nnode_modules/\ntarget/\n.venv/\nvenv/\n__pycache__/\n.next/\n";
const MAX_LOG: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TurnRec {
    pub turn: u64,
    pub pre: String,
    pub post: String,
}

pub struct Shadow {
    git_dir: PathBuf,
    log: PathBuf,
    root: PathBuf,
    timeout: Duration,
}

impl Shadow {
    /// `dir` = folder checkpoint sesi; `root` = folder kerja.
    pub fn new(dir: &Path, root: &Path) -> Self {
        Self { git_dir: dir.join("shadow"), log: dir.join("turns.json"), root: root.to_path_buf(), timeout: Duration::from_secs(60) }
    }

    pub fn with_timeout(mut self, t: Duration) -> Self {
        self.timeout = t;
        self
    }

    fn run(&self, args: &[&str]) -> Result<(bool, Vec<u8>)> {
        let mut cmd = Command::new("git");
        cmd.args([
            "-c", "core.autocrlf=false",
            "-c", "core.safecrlf=false",
            "-c", "core.longpaths=true",
            "-c", "core.quotepath=false",
            "-c", "gc.auto=0",
            "-c", "commit.gpgsign=false",
            "-c", "user.name=zero",
            "-c", "user.email=zero@localhost",
        ])
        .args(args)
        .env("GIT_DIR", &self.git_dir)
        .env("GIT_WORK_TREE", &self.root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .current_dir(&self.root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().context("git tidak ditemukan")?;
        let mut stdout = child.stdout.take().ok_or_else(|| anyhow!("tanpa stdout"))?;
        let mut stderr = child.stderr.take().ok_or_else(|| anyhow!("tanpa stderr"))?;
        // Baca di thread lain supaya pipa tidak penuh dan proses tidak macet.
        let out = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = stdout.read_to_end(&mut b);
            b
        });
        let err = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = stderr.read_to_end(&mut b);
            b
        });
        let start = Instant::now();
        let status = loop {
            if let Some(s) = child.try_wait()? {
                break s;
            }
            if start.elapsed() > self.timeout {
                let _ = child.kill();
                let _ = child.wait();
                bail!("git melebihi {} detik (folder terlalu besar?)", self.timeout.as_secs());
            }
            std::thread::sleep(Duration::from_millis(15));
        };
        let out = out.join().unwrap_or_default();
        let err = err.join().unwrap_or_default();
        if !status.success() && out.is_empty() && !err.is_empty() {
            return Ok((false, err));
        }
        Ok((status.success(), out))
    }

    fn git(&self, args: &[&str]) -> Result<Vec<u8>> {
        let (ok, out) = self.run(args)?;
        if !ok {
            bail!("git {} gagal: {}", args.first().unwrap_or(&""), String::from_utf8_lossy(&out).trim());
        }
        Ok(out)
    }

    fn text(&self, args: &[&str]) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.git(args)?).trim().to_string())
    }

    fn ensure_init(&self) -> Result<()> {
        if self.git_dir.join("HEAD").exists() {
            return Ok(());
        }
        fs::create_dir_all(&self.git_dir)?;
        self.git(&["init", "-q"])?;
        let info = self.git_dir.join("info");
        fs::create_dir_all(&info)?;
        fs::write(info.join("exclude"), EXCLUDE)?;
        Ok(())
    }

    /// Ambil snapshot seluruh folder kerja; kembalikan id commit.
    pub fn snapshot(&self) -> Result<String> {
        self.ensure_init()?;
        // File yang tidak terbaca dilewati, bukan menggagalkan snapshot.
        let _ = self.run(&["add", "-A", "--ignore-errors"])?;
        self.git(&["commit", "-q", "--allow-empty", "--no-verify", "-m", "zero"])?;
        self.text(&["rev-parse", "HEAD"])
    }

    fn tree(&self, commit: &str) -> Result<String> {
        self.text(&["rev-parse", &format!("{commit}^{{tree}}")])
    }

    fn read_log(&self) -> Vec<TurnRec> {
        fs::read(&self.log).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn write_log(&self, log: &[TurnRec]) -> Result<()> {
        if let Some(p) = self.log.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(&self.log, serde_json::to_vec(log)?)?;
        Ok(())
    }

    /// Dipanggil di akhir giliran. Mencatat giliran hanya kalau isi folder berubah.
    /// Kembalikan true kalau ada perubahan.
    pub fn end_turn(&self, turn: u64, pre: &str) -> Result<bool> {
        let post = self.snapshot()?;
        if self.tree(pre)? == self.tree(&post)? {
            return Ok(false);
        }
        let mut log = self.read_log();
        log.push(TurnRec { turn, pre: pre.to_string(), post });
        if log.len() > MAX_LOG {
            log.drain(..log.len() - MAX_LOG);
        }
        self.write_log(&log)?;
        Ok(true)
    }

    pub fn last_turn(&self) -> Option<u64> {
        self.read_log().last().map(|r| r.turn)
    }

    /// (status, path) dari perubahan pre -> post.
    fn changes(&self, pre: &str, post: &str) -> Result<Vec<(char, String)>> {
        let raw = self.git(&["diff-tree", "-r", "--name-status", "-z", "--no-renames", pre, post])?;
        let text = String::from_utf8_lossy(&raw).into_owned();
        let mut parts = text.split('\0').filter(|s| !s.is_empty());
        let mut out = Vec::new();
        while let (Some(st), Some(path)) = (parts.next(), parts.next()) {
            out.push((st.chars().next().unwrap_or('M'), path.to_string()));
        }
        Ok(out)
    }

    /// Batalkan giliran terakhir. File yang sudah diubah lagi sesudahnya tidak disentuh.
    pub fn undo(&self) -> Result<Vec<String>> {
        let mut log = self.read_log();
        let Some(rec) = log.pop() else { return Ok(Vec::new()) };
        let mut report = Vec::new();
        for (status, path) in self.changes(&rec.pre, &rec.post)? {
            let full = self.root.join(&path);
            let current = if full.is_file() {
                Some(self.text(&["hash-object", "--", &path])?)
            } else {
                None
            };
            let in_post = self.text(&["rev-parse", &format!("{}:{path}", rec.post)]).ok();
            match status {
                'A' => match current {
                    None => report.push(format!("sudah tidak ada: {path}")),
                    Some(c) if Some(&c) == in_post.as_ref() => {
                        fs::remove_file(&full)?;
                        report.push(format!("dihapus (file baru): {path}"));
                    }
                    Some(_) => report.push(format!("DILEWATI (sudah berubah lagi): {path}")),
                },
                'M' | 'D' | 'T' => {
                    let changed_since = match (&current, &in_post) {
                        (Some(c), Some(p)) => c != p,
                        (None, None) => false,
                        // M: file hilang sesudahnya; D: file dibuat lagi sesudahnya.
                        _ => status != 'M' || current.is_some(),
                    };
                    if changed_since {
                        report.push(format!("DILEWATI (sudah berubah lagi): {path}"));
                        continue;
                    }
                    let bytes = self.git(&["cat-file", "blob", &format!("{}:{path}", rec.pre)])?;
                    if let Some(parent) = full.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(&full, bytes)?;
                    report.push(format!("dikembalikan: {path}"));
                }
                _ => {}
            }
        }
        self.write_log(&log)?;
        Ok(report)
    }
}

/// Folder yang terlalu besar atau terlalu umum tidak dipotret.
pub fn eligible(root: &Path) -> Result<()> {
    if root.parent().is_none() {
        bail!("folder kerja adalah root disk");
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    if home.is_some_and(|h| h == root) {
        bail!("folder kerja adalah folder home; masuk ke folder project dulu");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::now_ms;

    fn setup(tag: &str) -> (PathBuf, PathBuf, Shadow) {
        let base = std::env::temp_dir().join(format!("zero-snap-{tag}-{}", now_ms()));
        let (root, ck) = (base.join("work"), base.join("ck"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&ck).unwrap();
        let sh = Shadow::new(&ck, &root);
        (base, root, sh)
    }

    fn has_git() -> bool {
        Command::new("git").arg("--version").output().is_ok()
    }

    #[test]
    fn undo_reverts_shell_style_changes() {
        if !has_git() {
            return;
        }
        let (_b, root, sh) = setup("a");
        fs::write(root.join("keep.txt"), "asli").unwrap();
        fs::write(root.join("hapus.txt"), "akan dihapus").unwrap();
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("sub/x.txt"), "x1").unwrap();
        let pre = sh.snapshot().unwrap();

        // Giliran: ubah, hapus, buat baru (seperti lewat shell).
        fs::write(root.join("keep.txt"), "diubah").unwrap();
        fs::remove_file(root.join("hapus.txt")).unwrap();
        fs::write(root.join("baru.txt"), "baru").unwrap();
        fs::write(root.join("sub/y.txt"), "y").unwrap();
        assert!(sh.end_turn(7, &pre).unwrap());
        assert_eq!(sh.last_turn(), Some(7));

        let report = sh.undo().unwrap().join("\n");
        assert_eq!(fs::read_to_string(root.join("keep.txt")).unwrap(), "asli", "{report}");
        assert_eq!(fs::read_to_string(root.join("hapus.txt")).unwrap(), "akan dihapus", "{report}");
        assert!(!root.join("baru.txt").exists(), "{report}");
        assert!(!root.join("sub/y.txt").exists(), "{report}");
        assert_eq!(fs::read_to_string(root.join("sub/x.txt")).unwrap(), "x1");
        assert_eq!(sh.last_turn(), None);
        assert!(sh.undo().unwrap().is_empty());
    }

    #[test]
    fn unchanged_turn_is_not_recorded_and_user_edits_survive() {
        if !has_git() {
            return;
        }
        let (_b, root, sh) = setup("b");
        fs::write(root.join("a.txt"), "1").unwrap();
        let pre = sh.snapshot().unwrap();
        assert!(!sh.end_turn(1, &pre).unwrap());
        assert_eq!(sh.last_turn(), None);

        let pre = sh.snapshot().unwrap();
        fs::write(root.join("a.txt"), "2").unwrap();
        fs::write(root.join("b.txt"), "baru").unwrap();
        assert!(sh.end_turn(2, &pre).unwrap());
        // User mengedit a.txt sendiri sesudah giliran.
        fs::write(root.join("a.txt"), "3 dari user").unwrap();
        let report = sh.undo().unwrap().join("\n");
        assert!(report.contains("DILEWATI") && report.contains("a.txt"), "{report}");
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "3 dari user");
        assert!(!root.join("b.txt").exists());
    }

    #[test]
    fn excluded_dirs_and_real_git_repo_are_left_alone() {
        if !has_git() {
            return;
        }
        let (_b, root, sh) = setup("c");
        fs::create_dir_all(root.join("node_modules/p")).unwrap();
        fs::write(root.join("node_modules/p/i.js"), "x").unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/main").unwrap();
        fs::write(root.join("k.txt"), "k").unwrap();
        let pre = sh.snapshot().unwrap();
        let files = sh.text(&["ls-tree", "-r", "--name-only", &pre]).unwrap();
        assert_eq!(files.trim(), "k.txt", "{files}");
        // .git project asli tidak berubah.
        assert_eq!(fs::read_to_string(root.join(".git/HEAD")).unwrap(), "ref: refs/heads/main");
    }

    #[test]
    fn eligibility_rejects_disk_root() {
        assert!(eligible(Path::new("/")).is_err());
        assert!(eligible(&std::env::temp_dir()).is_ok());
    }
}
