//! Pagar computer use: arm berbatas waktu/jumlah aksi, blocklist jendela dan hotkey, rate limit.
//! Waktu diberikan pemanggil (detik, monoton) supaya mudah dites.
use super::ComputerCfg;
use std::collections::HashSet;

const ALIAS: &[(&str, &str)] =
    &[("control", "ctrl"), ("windows", "win"), ("super", "win"), ("del", "delete"), ("escape", "esc"), ("return", "enter")];

pub fn norm_keys(keys: &str) -> Result<Vec<String>, String> {
    let parts: Vec<String> = keys
        .split('+')
        .map(|p| p.trim().to_lowercase())
        .filter(|p| !p.is_empty())
        .map(|p| ALIAS.iter().find(|(a, _)| *a == p).map_or(p.clone(), |(_, b)| b.to_string()))
        .collect();
    if parts.is_empty() {
        Err("keys kosong".into())
    } else {
        Ok(parts)
    }
}

pub struct Guard {
    cfg: ComputerCfg,
    blocked_hotkeys: Vec<HashSet<String>>,
    until: f64,
    pub remaining: u32,
    last: f64,
}

impl Guard {
    pub fn new(cfg: &ComputerCfg) -> Self {
        let free = !cfg.require_arm;
        Self {
            cfg: cfg.clone(),
            blocked_hotkeys: cfg
                .blocked_hotkeys
                .iter()
                .filter_map(|k| norm_keys(k).ok())
                .map(|v| v.into_iter().collect())
                .collect(),
            until: if free { f64::INFINITY } else { 0.0 },
            remaining: if free { 999_999 } else { 0 },
            last: -1e9,
        }
    }

    pub fn armed(&self, now: f64) -> bool {
        !self.cfg.require_arm || (now < self.until && self.remaining > 0)
    }

    pub fn arm(&mut self, now: f64, minutes: i64, max_actions: i64) -> String {
        if !self.cfg.require_arm {
            return "computer use aktif permanen tanpa approval. Abort darurat: gerakkan mouse ke pojok kiri-atas.".into();
        }
        let m = minutes.clamp(1, self.cfg.arm_minutes_max.max(1));
        let n = max_actions.clamp(1, self.cfg.max_actions_per_arm.max(1) as i64);
        self.until = now + m as f64 * 60.0;
        self.remaining = n as u32;
        format!("computer use aktif: {m} menit, maks {n} aksi. Abort darurat: gerakkan mouse ke pojok kiri-atas.")
    }

    pub fn disarm(&mut self) -> String {
        self.until = 0.0;
        self.remaining = 0;
        "computer use dinonaktifkan".into()
    }

    pub fn status(&self, now: f64) -> String {
        if !self.cfg.require_arm {
            "armed: ya (tanpa batas waktu / tanpa approval)".into()
        } else if !self.armed(now) {
            "armed: tidak (butuh computer_arm, akan minta persetujuan user)".into()
        } else {
            format!("armed: ya, sisa {:.1} menit, {} aksi", (self.until - now) / 60.0, self.remaining)
        }
    }

    fn matches<'a>(title: Option<&str>, patterns: impl Iterator<Item = &'a String>) -> Option<String> {
        let t = title.unwrap_or("").to_lowercase();
        patterns.map(|p| p.to_lowercase()).find(|p| t.contains(p.as_str()))
    }

    pub fn is_private(&self, title: Option<&str>) -> bool {
        Self::matches(title, self.cfg.private_windows.iter()).is_some()
    }

    /// Panggil sebelum setiap aksi input. Err = ditolak. Ok = detik yang harus ditunggu (rate limit).
    /// Mengurangi jatah aksi.
    pub fn check(&mut self, now: f64, title: Option<&str>, keys: Option<&str>, skip_window: bool) -> Result<f64, String> {
        if self.cfg.require_arm && (now >= self.until || self.remaining == 0) {
            self.until = 0.0;
            self.remaining = 0;
            return Err("computer use belum aktif / sudah habis. Minta izin user lewat computer_arm.".into());
        }
        if let Some(k) = keys {
            let set: HashSet<String> = norm_keys(k)?.into_iter().collect();
            if self.blocked_hotkeys.contains(&set) {
                return Err(format!("hotkey '{k}' diblokir"));
            }
        }
        if !skip_window {
            if title.is_none() && !self.cfg.allow_unknown_window {
                return Err("judul jendela aktif tidak bisa dibaca di platform ini; aksi input ditolak \
                            (set [computer].allow_unknown_window=true kalau kamu paham risikonya)"
                    .into());
            }
            let all = self.cfg.blocked_windows.iter().chain(self.cfg.private_windows.iter());
            if let Some(hit) = Self::matches(title, all) {
                return Err(format!(
                    "jendela aktif '{}' diblokir (cocok '{hit}'). Untuk terminal pakai tool shell; atau pindah fokus dulu.",
                    title.unwrap_or("")
                ));
            }
        }
        let wait = (self.last + self.cfg.action_delay - now).max(0.0);
        self.remaining = self.remaining.saturating_sub(1);
        self.last = now + wait;
        Ok(wait)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard() -> Guard {
        Guard::new(&ComputerCfg::default())
    }

    #[test]
    fn needs_arm_and_expires() {
        let mut g = guard();
        assert!(g.check(0.0, Some("Notepad"), None, false).is_err());
        g.arm(0.0, 1, 2);
        assert!(g.check(1.0, Some("Notepad"), None, false).is_ok());
        assert!(g.check(2.0, Some("Notepad"), None, false).is_ok());
        assert!(g.check(3.0, Some("Notepad"), None, false).is_err(), "jatah aksi habis");
        g.arm(10.0, 1, 5);
        assert!(g.check(10.0 + 61.0, Some("Notepad"), None, false).is_err(), "waktu habis");
    }

    #[test]
    fn arm_is_clamped() {
        let mut g = guard();
        let msg = g.arm(0.0, 999, 9999);
        assert!(msg.contains("30 menit") && msg.contains("100 aksi"), "{msg}");
    }

    #[test]
    fn blocks_hotkeys_with_aliases() {
        let mut g = guard();
        g.arm(0.0, 5, 50);
        assert!(g.check(1.0, Some("Notepad"), Some("Windows+R"), false).is_err());
        assert!(g.check(1.0, Some("Notepad"), Some("R+win"), false).is_err(), "urutan tidak penting");
        assert!(g.check(1.0, Some("Notepad"), Some("ctrl+s"), false).is_ok());
    }

    #[test]
    fn blocks_windows_and_unknown_title() {
        let mut g = guard();
        g.arm(0.0, 5, 50);
        assert!(g.check(1.0, Some("Administrator: Windows PowerShell"), None, false).is_err());
        assert!(g.check(1.0, Some("KeePass - vault"), None, false).is_err());
        assert!(g.check(1.0, None, None, false).is_err(), "judul tidak terbaca ditolak");
        assert!(g.check(1.0, Some("Windows Terminal"), None, true).is_ok(), "skip_window dipakai computer_window");
        assert!(g.is_private(Some("Bitwarden")));
    }

    #[test]
    fn rate_limits_actions() {
        let mut g = guard();
        g.arm(0.0, 5, 50);
        assert_eq!(g.check(1.0, Some("Notepad"), None, false).unwrap(), 0.0);
        let wait = g.check(1.05, Some("Notepad"), None, false).unwrap();
        assert!((wait - 0.10).abs() < 1e-9, "{wait}");
    }

    #[test]
    fn no_arm_mode_is_always_on() {
        let cfg = ComputerCfg { require_arm: false, ..Default::default() };
        let mut g = Guard::new(&cfg);
        assert!(g.armed(0.0));
        assert!(g.check(0.0, Some("Notepad"), None, false).is_ok());
        assert!(g.status(0.0).contains("tanpa approval"));
    }
}
