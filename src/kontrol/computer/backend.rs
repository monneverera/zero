//! Abstraksi tipis supaya guard dan tool bisa dites tanpa layar (FakeBackend). Implementasi Windows ada di win.rs.
use super::uia::Raw;
use anyhow::{bail, Result};
use std::sync::Arc;

pub struct RawImage {
    pub w: u32,
    pub h: u32,
    /// RGB 8 bit, baris demi baris.
    pub rgb: Vec<u8>,
}

pub trait Backend: Send + Sync {
    /// Ukuran layar utama dalam koordinat yang dipakai mouse.
    fn size(&self) -> (i32, i32);
    fn grab(&self) -> Result<RawImage>;
    fn click(&self, x: i32, y: i32, right: bool, clicks: u32) -> Result<()>;
    fn drag(&self, x1: i32, y1: i32, x2: i32, y2: i32) -> Result<()>;
    fn scroll(&self, x: i32, y: i32, amount: i32) -> Result<()>;
    fn type_text(&self, text: &str) -> Result<()>;
    fn press(&self, keys: &[String]) -> Result<()>;
    /// None = tidak terbaca (guard menolak aksi input kecuali dikonfigurasi lain).
    fn active_window_title(&self) -> Option<String>;
    fn list_windows(&self) -> Vec<String>;
    fn focus_window(&self, title: &str) -> bool;
    fn open_app(&self, command: &str) -> Result<()>;
    fn open_url(&self, url: &str) -> Result<()>;
    fn cursor_pos(&self) -> Option<(i32, i32)>;
    fn set_cursor_pos(&self, x: i32, y: i32);
    fn ui_elements(&self) -> Result<Vec<Raw>>;
}

/// Backend native. Hanya Windows yang punya implementasi.
pub fn default_backend() -> Result<Arc<dyn Backend>> {
    #[cfg(windows)]
    {
        Ok(Arc::new(super::win::Win::new()))
    }
    #[cfg(not(windows))]
    {
        bail!("computer use hanya tersedia di Windows")
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::Mutex;

    /// Mencatat semua aksi; judul jendela bisa diatur.
    pub struct Fake {
        pub log: Mutex<Vec<String>>,
        pub title: Mutex<Option<String>>,
        pub screen: (i32, i32),
        pub cursor: Mutex<(i32, i32)>,
        pub elements: Mutex<Vec<Raw>>,
    }

    impl Fake {
        pub fn new(title: &str) -> Arc<Self> {
            Arc::new(Self {
                log: Mutex::new(Vec::new()),
                title: Mutex::new(Some(title.into())),
                screen: (2560, 1440),
                cursor: Mutex::new((700, 500)),
                elements: Mutex::new(Vec::new()),
            })
        }

        pub fn calls(&self) -> Vec<String> {
            self.log.lock().unwrap().clone()
        }

        fn note(&self, s: String) {
            self.log.lock().unwrap().push(s);
        }
    }

    impl Backend for Fake {
        fn size(&self) -> (i32, i32) {
            self.screen
        }
        fn grab(&self) -> Result<RawImage> {
            let (w, h) = (self.screen.0 as u32, self.screen.1 as u32);
            Ok(RawImage { w, h, rgb: vec![128; (w * h * 3) as usize] })
        }
        fn click(&self, x: i32, y: i32, right: bool, clicks: u32) -> Result<()> {
            *self.cursor.lock().unwrap() = (x, y);
            self.note(format!("click {x},{y} right={right} n={clicks}"));
            Ok(())
        }
        fn drag(&self, x1: i32, y1: i32, x2: i32, y2: i32) -> Result<()> {
            self.note(format!("drag {x1},{y1}->{x2},{y2}"));
            Ok(())
        }
        fn scroll(&self, x: i32, y: i32, amount: i32) -> Result<()> {
            self.note(format!("scroll {x},{y} {amount}"));
            Ok(())
        }
        fn type_text(&self, text: &str) -> Result<()> {
            self.note(format!("type {text}"));
            Ok(())
        }
        fn press(&self, keys: &[String]) -> Result<()> {
            self.note(format!("press {}", keys.join("+")));
            Ok(())
        }
        fn active_window_title(&self) -> Option<String> {
            self.title.lock().unwrap().clone()
        }
        fn list_windows(&self) -> Vec<String> {
            vec!["Notepad".into(), "Calculator".into()]
        }
        fn focus_window(&self, title: &str) -> bool {
            self.note(format!("focus {title}"));
            title.eq_ignore_ascii_case("notepad")
        }
        fn open_app(&self, command: &str) -> Result<()> {
            self.note(format!("open_app {command}"));
            Ok(())
        }
        fn open_url(&self, url: &str) -> Result<()> {
            self.note(format!("open_url {url}"));
            Ok(())
        }
        fn cursor_pos(&self) -> Option<(i32, i32)> {
            Some(*self.cursor.lock().unwrap())
        }
        fn set_cursor_pos(&self, x: i32, y: i32) {
            *self.cursor.lock().unwrap() = (x, y);
            self.note(format!("cursor {x},{y}"));
        }
        fn ui_elements(&self) -> Result<Vec<Raw>> {
            Ok(self.elements.lock().unwrap().clone())
        }
    }
}
