"""Backend computer use. Abstraksi tipis supaya core/guard bisa dites tanpa layar (FakeBackend di tests)."""
from __future__ import annotations

import ctypes
import os
import shutil
import subprocess
import sys
import time
import webbrowser
from abc import ABC, abstractmethod


class ComputerUseUnavailable(RuntimeError):
    pass


class Backend(ABC):
    @abstractmethod
    def size(self) -> tuple[int, int]:
        """Ukuran layar utama dalam koordinat yang dipakai mouse."""

    @abstractmethod
    def grab(self):
        """PIL.Image RGB layar utama penuh."""

    @abstractmethod
    def click(self, x: int, y: int, button: str = "left", clicks: int = 1) -> None: ...
    @abstractmethod
    def move(self, x: int, y: int) -> None: ...
    @abstractmethod
    def drag(self, x1: int, y1: int, x2: int, y2: int) -> None: ...
    @abstractmethod
    def scroll(self, x: int, y: int, amount: int) -> None: ...
    @abstractmethod
    def type_text(self, text: str) -> None: ...
    @abstractmethod
    def press(self, keys: list[str]) -> None: ...

    @abstractmethod
    def active_window_title(self) -> str | None:
        """None = tidak bisa dibaca (guard menolak aksi input kecuali dikonfigurasi lain)."""

    def list_windows(self) -> list[str]:
        return []

    def focus_window(self, title: str) -> bool:
        return False

    def open_app(self, command: str) -> None:
        raise NotImplementedError

    def open_url(self, url: str) -> None:
        webbrowser.open(url)


# ---------------- helper Windows (ctypes murni, tanpa dependensi tambahan) ----------------
def _win_title(h) -> str:
    u = ctypes.windll.user32
    n = u.GetWindowTextLengthW(h)
    buf = ctypes.create_unicode_buffer(n + 1)
    u.GetWindowTextW(h, buf, n + 1)
    return buf.value


def _win_windows() -> list[tuple[int, str]]:
    u = ctypes.windll.user32
    out: list[tuple[int, str]] = []
    proc_t = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

    def cb(h, _):
        if u.IsWindowVisible(h) and u.GetWindowTextLengthW(h):
            out.append((h, _win_title(h)))
        return True

    u.EnumWindows(proc_t(cb), 0)
    return out


def _win_focus(sub: str) -> bool:
    u = ctypes.windll.user32
    for h, t in _win_windows():
        if sub.lower() in t.lower():
            if u.IsIconic(h):
                u.ShowWindow(h, 9)          # SW_RESTORE hanya kalau minimized
            u.keybd_event(0x12, 0, 0, 0)    # trik ALT supaya SetForegroundWindow tidak diblok Windows
            u.SetForegroundWindow(h)
            u.keybd_event(0x12, 0, 2, 0)
            return True
    return False


class PyAutoGUIBackend(Backend):
    """pyautogui (input) + mss (screenshot). Layar utama saja."""

    def __init__(self) -> None:
        if sys.platform == "win32":     # koordinat fisik konsisten antara mss dan pyautogui
            try:
                ctypes.windll.shcore.SetProcessDpiAwareness(2)
            except Exception:
                try:
                    ctypes.windll.user32.SetProcessDPIAware()
                except Exception:
                    pass
        try:
            import mss  # noqa: F401
            import pyautogui
            from PIL import Image  # noqa: F401
        except ImportError as e:
            raise ComputerUseUnavailable(
                "butuh: pip install pyautogui mss pillow (opsional: pyperclip, pywinauto di Windows)") from e
        pyautogui.FAILSAFE = True       # mouse ke pojok kiri-atas = abort darurat
        pyautogui.PAUSE = 0
        self.pg = pyautogui

    def size(self):
        w, h = self.pg.size()
        return int(w), int(h)

    def grab(self):
        import mss
        from PIL import Image
        with mss.mss() as s:
            shot = s.grab(s.monitors[1])
            return Image.frombytes("RGB", shot.size, shot.bgra, "raw", "BGRX")

    def click(self, x, y, button="left", clicks=1):
        self.pg.click(x, y, clicks=clicks, button=button)

    def move(self, x, y):
        self.pg.moveTo(x, y, duration=0.1)

    def drag(self, x1, y1, x2, y2):
        self.pg.moveTo(x1, y1, duration=0.1)
        self.pg.dragTo(x2, y2, duration=0.4, button="left")

    def scroll(self, x, y, amount):
        self.pg.moveTo(x, y, duration=0.05)
        self.pg.scroll(amount)

    def type_text(self, text):
        if text.isascii():
            self.pg.write(text, interval=0.008)
            return
        try:
            import pyperclip
        except ImportError as e:
            raise ComputerUseUnavailable("teks non-ASCII butuh: pip install pyperclip") from e
        old = pyperclip.paste()
        pyperclip.copy(text)
        self.pg.hotkey("command" if sys.platform == "darwin" else "ctrl", "v")
        time.sleep(0.15)
        pyperclip.copy(old)

    def press(self, keys):
        if len(keys) == 1:
            self.pg.press(keys[0])
        else:
            self.pg.hotkey(*keys)

    def active_window_title(self):
        if sys.platform == "win32":
            return _win_title(ctypes.windll.user32.GetForegroundWindow())
        if shutil.which("xdotool"):
            try:
                r = subprocess.run(["xdotool", "getactivewindow", "getwindowname"],
                                   capture_output=True, text=True, timeout=2)
                return r.stdout.strip()
            except Exception:
                return None
        return None

    def list_windows(self):
        return [t for _, t in _win_windows()] if sys.platform == "win32" else []

    def focus_window(self, title):
        return _win_focus(title) if sys.platform == "win32" else False

    def open_app(self, command):
        if sys.platform == "win32":
            os.startfile(command)       # noqa: S606 - command hanya dari allowlist config
        else:
            subprocess.Popen([command])
