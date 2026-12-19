//! Backend Windows: FFI langsung ke user32/gdi32 (tanpa dependensi tambahan).
//! UI Automation lewat PowerShell. Dikompilasi di Windows; di OS lain hanya untuk type-check (`--cfg winck`).
#![allow(non_snake_case, clippy::too_many_arguments)]
use super::{
    backend::{Backend, RawImage},
    uia,
};
use anyhow::{anyhow, bail, Context, Result};
use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    flags: u32,
    time: u32,
    extra: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct KeybdInput {
    vk: u16,
    scan: u16,
    flags: u32,
    time: u32,
    extra: usize,
}

#[repr(C)]
union InputUnion {
    mi: MouseInput,
    ki: KeybdInput,
}

#[repr(C)]
struct Input {
    kind: u32,
    u: InputUnion,
}

#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_ppm: i32,
    y_ppm: i32,
    clr_used: u32,
    clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

type EnumProc = unsafe extern "system" fn(isize, isize) -> i32;

#[link(name = "user32")]
extern "system" {
    fn SetProcessDPIAware() -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetCursorPos(p: *mut Point) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
    fn GetForegroundWindow() -> isize;
    fn GetWindowTextLengthW(hwnd: isize) -> i32;
    fn GetWindowTextW(hwnd: isize, buf: *mut u16, max: i32) -> i32;
    fn EnumWindows(cb: EnumProc, param: isize) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, dc: isize) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn CreateCompatibleBitmap(dc: isize, w: i32, h: i32) -> isize;
    fn SelectObject(dc: isize, obj: isize) -> isize;
    fn BitBlt(dst: isize, x: i32, y: i32, w: i32, h: i32, src: isize, sx: i32, sy: i32, rop: u32) -> i32;
    fn GetDIBits(dc: isize, bmp: isize, start: u32, lines: u32, bits: *mut u8, info: *mut BitmapInfo, usage: u32) -> i32;
    fn DeleteObject(obj: isize) -> i32;
    fn DeleteDC(dc: isize) -> i32;
}

const INPUT_MOUSE: u32 = 0;
const INPUT_KEYBOARD: u32 = 1;
const MOUSE_LEFT_DOWN: u32 = 0x0002;
const MOUSE_LEFT_UP: u32 = 0x0004;
const MOUSE_RIGHT_DOWN: u32 = 0x0008;
const MOUSE_RIGHT_UP: u32 = 0x0010;
const MOUSE_WHEEL: u32 = 0x0800;
const KEY_EXTENDED: u32 = 0x0001;
const KEY_UP: u32 = 0x0002;
const KEY_UNICODE: u32 = 0x0004;
const SRCCOPY: u32 = 0x00CC_0020;
const CAPTUREBLT: u32 = 0x4000_0000;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct Win;

fn mouse(flags: u32, data: i32) -> Input {
    Input { kind: INPUT_MOUSE, u: InputUnion { mi: MouseInput { dx: 0, dy: 0, mouse_data: data as u32, flags, time: 0, extra: 0 } } }
}

fn key(vk: u16, scan: u16, flags: u32) -> Input {
    Input { kind: INPUT_KEYBOARD, u: InputUnion { ki: KeybdInput { vk, scan, flags, time: 0, extra: 0 } } }
}

fn send(inputs: &[Input]) -> Result<()> {
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<Input>() as i32) };
    if sent as usize != inputs.len() {
        bail!("SendInput hanya mengirim {sent} dari {} input (jendela dengan hak lebih tinggi?)", inputs.len());
    }
    Ok(())
}

fn window_title(hwnd: isize) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hwnd);
        if n <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; n as usize + 1];
        let got = GetWindowTextW(hwnd, buf.as_mut_ptr(), n + 1);
        String::from_utf16_lossy(&buf[..got.max(0) as usize])
    }
}

unsafe extern "system" fn collect(hwnd: isize, param: isize) -> i32 {
    let out = &mut *(param as *mut Vec<(isize, String)>);
    if IsWindowVisible(hwnd) != 0 && GetWindowTextLengthW(hwnd) > 0 {
        out.push((hwnd, window_title(hwnd)));
    }
    1
}

fn windows() -> Vec<(isize, String)> {
    let mut out: Vec<(isize, String)> = Vec::new();
    unsafe {
        EnumWindows(collect, &mut out as *mut _ as isize);
    }
    out
}

/// (vk, extended) untuk nama tombol.
fn vk(name: &str) -> Option<(u16, bool)> {
    let fixed = match name {
        "ctrl" => (0x11, false),
        "shift" => (0x10, false),
        "alt" => (0x12, false),
        "win" => (0x5B, true),
        "enter" => (0x0D, false),
        "esc" => (0x1B, false),
        "tab" => (0x09, false),
        "space" => (0x20, false),
        "backspace" => (0x08, false),
        "delete" => (0x2E, true),
        "insert" => (0x2D, true),
        "home" => (0x24, true),
        "end" => (0x23, true),
        "pageup" => (0x21, true),
        "pagedown" => (0x22, true),
        "left" => (0x25, true),
        "up" => (0x26, true),
        "right" => (0x27, true),
        "down" => (0x28, true),
        _ => (0, false),
    };
    if fixed.0 != 0 {
        return Some(fixed);
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=12).contains(n)) {
        return Some((0x70 + n - 1, false));
    }
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => Some((c.to_ascii_uppercase() as u16, false)),
        _ => None,
    }
}

fn run_with_timeout(mut cmd: Command, secs: u64) -> Result<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().context("powershell tidak bisa dijalankan")?;
    let start = Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            break;
        }
        if start.elapsed() > Duration::from_secs(secs) {
            let _ = child.kill();
            bail!("UI Automation melewati batas {secs} detik (jendela terlalu kompleks?)");
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

impl Win {
    pub fn new() -> Self {
        // Koordinat fisik konsisten antara screenshot dan input.
        unsafe {
            SetProcessDPIAware();
        }
        Win
    }
}

impl Backend for Win {
    fn size(&self) -> (i32, i32) {
        unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) }
    }

    fn grab(&self) -> Result<RawImage> {
        let (w, h) = self.size();
        if w <= 0 || h <= 0 {
            bail!("ukuran layar tidak terbaca");
        }
        unsafe {
            let screen = GetDC(0);
            let mem = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(mem, bmp);
            let copied = BitBlt(mem, 0, 0, w, h, screen, 0, 0, SRCCOPY | CAPTUREBLT);
            let mut info = BitmapInfo {
                header: BitmapInfoHeader {
                    size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    width: w,
                    height: -h, // top-down
                    planes: 1,
                    bit_count: 32,
                    compression: 0,
                    size_image: 0,
                    x_ppm: 0,
                    y_ppm: 0,
                    clr_used: 0,
                    clr_important: 0,
                },
                colors: [0],
            };
            let mut bgra = vec![0u8; w as usize * h as usize * 4];
            let lines = GetDIBits(mem, bmp, 0, h as u32, bgra.as_mut_ptr(), &mut info, 0);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
            ReleaseDC(0, screen);
            if copied == 0 || lines == 0 {
                bail!("gagal mengambil screenshot (layar terkunci atau sesi remote?)");
            }
            let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
            for px in bgra.chunks_exact(4) {
                rgb.extend_from_slice(&[px[2], px[1], px[0]]);
            }
            Ok(RawImage { w: w as u32, h: h as u32, rgb })
        }
    }

    fn click(&self, x: i32, y: i32, right: bool, clicks: u32) -> Result<()> {
        unsafe {
            SetCursorPos(x, y);
        }
        let (down, up) = if right { (MOUSE_RIGHT_DOWN, MOUSE_RIGHT_UP) } else { (MOUSE_LEFT_DOWN, MOUSE_LEFT_UP) };
        for n in 0..clicks.max(1) {
            if n > 0 {
                std::thread::sleep(Duration::from_millis(40));
            }
            send(&[mouse(down, 0), mouse(up, 0)])?;
        }
        Ok(())
    }

    fn drag(&self, x1: i32, y1: i32, x2: i32, y2: i32) -> Result<()> {
        unsafe {
            SetCursorPos(x1, y1);
        }
        std::thread::sleep(Duration::from_millis(100));
        send(&[mouse(MOUSE_LEFT_DOWN, 0)])?;
        const STEPS: i32 = 20;
        for i in 1..=STEPS {
            unsafe {
                SetCursorPos(x1 + (x2 - x1) * i / STEPS, y1 + (y2 - y1) * i / STEPS);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        send(&[mouse(MOUSE_LEFT_UP, 0)])
    }

    fn scroll(&self, x: i32, y: i32, amount: i32) -> Result<()> {
        unsafe {
            SetCursorPos(x, y);
        }
        std::thread::sleep(Duration::from_millis(50));
        send(&[mouse(MOUSE_WHEEL, amount.saturating_mul(120))])
    }

    fn type_text(&self, text: &str) -> Result<()> {
        for ch in text.chars() {
            match ch {
                '\r' => {}
                '\n' => self.press(&["enter".to_string()])?,
                '\t' => self.press(&["tab".to_string()])?,
                c => {
                    let mut units = [0u16; 2];
                    for unit in c.encode_utf16(&mut units).iter() {
                        send(&[key(0, *unit, KEY_UNICODE), key(0, *unit, KEY_UNICODE | KEY_UP)])?;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        Ok(())
    }

    fn press(&self, keys: &[String]) -> Result<()> {
        let mut codes = Vec::new();
        for k in keys {
            codes.push(vk(k).ok_or_else(|| anyhow!("tombol '{k}' tidak dikenal"))?);
        }
        let mut seq = Vec::new();
        for (code, ext) in &codes {
            seq.push(key(*code, 0, if *ext { KEY_EXTENDED } else { 0 }));
        }
        for (code, ext) in codes.iter().rev() {
            seq.push(key(*code, 0, KEY_UP | if *ext { KEY_EXTENDED } else { 0 }));
        }
        send(&seq)
    }

    fn active_window_title(&self) -> Option<String> {
        let h = unsafe { GetForegroundWindow() };
        (h != 0).then(|| window_title(h))
    }

    fn list_windows(&self) -> Vec<String> {
        windows().into_iter().map(|(_, t)| t).collect()
    }

    fn focus_window(&self, title: &str) -> bool {
        let needle = title.to_lowercase();
        let Some((hwnd, _)) = windows().into_iter().find(|(_, t)| t.to_lowercase().contains(&needle)) else {
            return false;
        };
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, 9); // SW_RESTORE hanya kalau minimized
            }
            // Trik ALT supaya SetForegroundWindow tidak diblok Windows.
            keybd_event(0x12, 0, 0, 0);
            SetForegroundWindow(hwnd);
            keybd_event(0x12, 0, KEY_UP, 0);
        }
        true
    }

    fn open_app(&self, command: &str) -> Result<()> {
        // command hanya dari allowlist config.
        Command::new(command).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().with_context(|| format!("gagal membuka {command}"))?;
        Ok(())
    }

    fn open_url(&self, url: &str) -> Result<()> {
        // explorer membuka URL di browser default tanpa melewati shell.
        Command::new("explorer.exe").arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().context("gagal membuka URL")?;
        Ok(())
    }

    fn cursor_pos(&self) -> Option<(i32, i32)> {
        let mut p = Point { x: 0, y: 0 };
        (unsafe { GetCursorPos(&mut p) } != 0).then_some((p.x, p.y))
    }

    fn set_cursor_pos(&self, x: i32, y: i32) {
        unsafe {
            SetCursorPos(x, y);
        }
    }

    fn ui_elements(&self) -> Result<Vec<uia::Raw>> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd == 0 {
            bail!("tidak ada jendela aktif");
        }
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", uia::SCRIPT]).env("ZERO_HWND", hwnd.to_string());
        uia::parse(&run_with_timeout(cmd, 20)?)
    }
}
