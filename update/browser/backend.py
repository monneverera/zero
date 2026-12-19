"""Backend peramban (browser automation) untuk CONHEngine.
Mendukung abstraksi Backend:
- BrowserBackend (ABC)
- AgentBrowserBackend (berbasis agent-browser CLI)
- MockBrowserBackend (in-memory mock untuk unit test / testing tanpa browser fisik)
"""
from __future__ import annotations

import asyncio
import os
import re
import shutil
import subprocess
import sys
import time
from abc import ABC, abstractmethod
from pathlib import Path
from typing import Any, Optional
import httpx


class BrowserError(RuntimeError):
    """Kesalahan umum saat eksekusi peramban."""
    pass


class BrowserUnavailable(BrowserError):
    """Executable peramban atau agent-browser CLI tidak ditemukan."""
    pass


def normalize_target(target: str) -> str:
    """Normalisasi ID referensi dari snapshot (misal 'e1' -> '@e1')."""
    t = target.strip()
    if re.match(r"^e\d+$", t, re.IGNORECASE):
        return f"@{t.lower()}"
    return t


def find_node_executable() -> str | None:
    """Cari binary node di PATH, instalasi standar, atau direktori bin internal CONH."""
    found = shutil.which("node")
    if found:
        return found
    from .. import paths
    conh_bin = paths.bin_dir() / "node.exe"
    if conh_bin.is_file():
        return str(conh_bin.resolve())
    for p_str in (r"C:\Program Files\nodejs\node.exe", r"C:\Program Files (x86)\nodejs\node.exe"):
        if Path(p_str).is_file():
            return p_str
    local_app_data = os.environ.get("LOCALAPPDATA")
    if local_app_data:
        tools_dir = Path(local_app_data) / "hermes" / "tools"
        if tools_dir.is_dir():
            for p in tools_dir.glob("node-*/node.exe"):
                if p.is_file():
                    return str(p.resolve())
    return None


def resolve_agent_browser_cmd(custom_path: str = "") -> list[str] | None:
    """Cari dan selesaikan urutan token eksekusi untuk agent-browser CLI."""
    if custom_path:
        p = Path(custom_path).expanduser().resolve()
        if p.is_file():
            if p.suffix.lower() in (".js", ".cjs", ".mjs"):
                for sib in p.parent.glob("agent-browser*.exe"):
                    if sib.is_file():
                        return [str(sib.resolve())]
                node = find_node_executable()
                if node:
                    return [node, str(p)]
            return [str(p)]

    from .. import paths
    # 1. Cek direktori internal CONHEngine bin
    conh_bin = paths.bin_dir()
    for name in ("agent-browser.exe", "agent-browser-win32-x64.exe", "agent-browser.cmd"):
        target = conh_bin / name
        if target.is_file():
            return [str(target.resolve())]

    # 2. Cek di PATH untuk .exe / .cmd
    for name in ("agent-browser.exe", "agent-browser.cmd"):
        found = shutil.which(name)
        if found:
            return [found]

    # 3. Cek di ~/.agent-browser
    home_dir = Path.home()
    for exe in (home_dir / ".agent-browser").glob("**/agent-browser*.exe"):
        if exe.is_file():
            return [str(exe.resolve())]

    # 4. Fallback: shutil.which("agent-browser")
    found = shutil.which("agent-browser")
    if found:
        p = Path(found)
        if p.suffix.lower() in (".js", ".cjs", ".mjs"):
            for sib in p.parent.glob("agent-browser*.exe"):
                if sib.is_file():
                    return [str(sib.resolve())]
            node = find_node_executable()
            if node:
                return [node, str(p)]
        return [found]

    # 5. Fallback sekunder: tools AppData jika tersedia
    local_app_data = os.environ.get("LOCALAPPDATA")
    if local_app_data:
        tools_dir = Path(local_app_data) / "hermes" / "tools"
        if tools_dir.is_dir():
            for exe in tools_dir.glob("agent-browser-*/bin/agent-browser*.exe"):
                if exe.is_file():
                    return [str(exe.resolve())]

    return None


def find_agent_browser_cli(custom_path: str = "") -> str | None:
    """Cari path executable agent-browser CLI."""
    cmd = resolve_agent_browser_cmd(custom_path)
    if cmd:
        return cmd[-1]
    return None


def find_browser_executable(custom_path: str = "") -> str | None:
    """Cari browser Chromium (Edge, Chrome, Brave, Chromium) di sistem."""
    if custom_path:
        p = Path(custom_path).expanduser().resolve()
        if p.is_file():
            return str(p)

    # 1. Lokasi standar Windows (Prioritas: Brave -> Chrome -> Edge)
    paths_to_check = [
        # Brave Browser
        r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe",
        str(Path.home() / "AppData" / "Local" / "BraveSoftware" / "Brave-Browser" / "Application" / "brave.exe"),
        # Google Chrome
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        str(Path.home() / "AppData" / "Local" / "Google" / "Chrome" / "Application" / "chrome.exe"),
        # Microsoft Edge (fallback terakhir)
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ]

    for p_str in paths_to_check:
        p = Path(p_str)
        if p.is_file():
            return str(p)

    # 2. Cek PATH
    for name in ("brave", "chrome", "chromium", "msedge"):
        found = shutil.which(name)
        if found:
            return found

    return None


class BrowserBackend(ABC):
    """Antarmuka dasar untuk kontrol browser."""

    @abstractmethod
    async def navigate(self, url: str) -> dict:
        """Buka URL dan kembalikan dict berisi url, title, snapshot."""

    @abstractmethod
    async def snapshot(self, interactive_only: bool = True, compact: bool = True) -> str:
        """Ambil accessibility tree snapshot halaman saat ini."""

    @abstractmethod
    async def click(self, target: str) -> str:
        """Klik elemen berdasarkan ref ID (@e1) atau selector."""

    @abstractmethod
    async def type_text(self, target: str, text: str, clear: bool = True, press_enter: bool = False) -> str:
        """Ketik teks ke input field."""

    @abstractmethod
    async def press_key(self, key: str) -> str:
        """Kirim penekanan tombol keyboard."""

    @abstractmethod
    async def scroll(self, direction: str = "down", amount: int = 500) -> str:
        """Scroll halaman web."""

    @abstractmethod
    async def back(self) -> str:
        """Kembali ke riwayat sebelumnya."""

    @abstractmethod
    async def forward(self) -> str:
        """Maju ke riwayat berikutnya."""

    @abstractmethod
    async def reload(self) -> str:
        """Reload halaman."""

    @abstractmethod
    async def evaluate(self, script: str) -> str:
        """Evaluasi JavaScript di halaman."""

    @abstractmethod
    async def highlight(self, target: str) -> str:
        """Beri kotak sorotan visual (highlight) pada elemen tertentu."""

    @abstractmethod
    async def screenshot(self, path: str | Path | None = None, annotate: bool = False) -> str:
        """Ambil screenshot halaman dan kembalikan absolute path file."""

    @abstractmethod
    async def get_text(self, target: str | None = None) -> str:
        """Ambil teks dari elemen atau seluruh halaman."""

    @abstractmethod
    async def wait(self, target_or_ms: str) -> str:
        """Tunggu elemen atau jeda waktu."""

    @abstractmethod
    async def close(self) -> str:
        """Tutup sesi browser."""

    @abstractmethod
    async def get_url(self) -> str:
        """URL halaman saat ini."""

    @abstractmethod
    async def get_title(self) -> str:
        """Judul halaman saat ini."""

    async def import_cookies(self, cookies: list[dict]) -> dict:
        """Impor cookies ke sesi peramban."""
        raise NotImplementedError("import_cookies tidak didukung oleh backend ini.")

    async def save_session(self) -> dict:
        """Simpan cookies dan session state ke disk."""
        return {"ok": True}


class AgentBrowserBackend(BrowserBackend):
    """Implementasi BrowserBackend menggunakan CLI agent-browser."""

    def __init__(
        self,
        cli_path: str | None = None,
        browser_executable: str | None = None,
        session_name: str = "conh",
        headed: bool = False,
        profile: str | None = None,
        browser_args: str | None = None,
        timeout: int = 30,
    ) -> None:
        self.cli_cmd = resolve_agent_browser_cmd(cli_path or "")
        if not self.cli_cmd:
            raise BrowserUnavailable("agent-browser CLI tidak ditemukan di sistem.")
        self.cli_path = self.cli_cmd[-1]
        self.browser_executable = find_browser_executable(browser_executable or "")
        self.session_name = session_name
        self.headed = headed
        self.profile = profile
        self.browser_args = browser_args or "--disable-blink-features=AutomationControlled"
        self.timeout = timeout

    async def _run_cli(self, *args: str, timeout: Optional[float] = None) -> str:
        cli_cmd = self.cli_cmd
        if not cli_cmd:
            raise BrowserUnavailable("agent-browser CLI tidak tersedia.")
        cmd = list(cli_cmd)
        if self.session_name:
            cmd.extend(["--session", self.session_name])
        if self.profile:
            cmd.extend(["--profile", self.profile])
        if self.browser_args:
            cmd.extend(["--args", self.browser_args])
        if self.browser_executable:
            cmd.extend(["--executable-path", self.browser_executable])
        if self.headed:
            cmd.append("--headed")
        cmd.extend(args)

        tout = timeout if timeout is not None else self.timeout

        from .. import paths
        work_dir = paths.browser_dir() / self.session_name
        work_dir.mkdir(parents=True, exist_ok=True)
        tag = os.urandom(4).hex()
        stdout_path = work_dir / f"_out_{tag}.txt"
        stderr_path = work_dir / f"_err_{tag}.txt"

        out_fd = os.open(str(stdout_path), os.O_WRONLY | os.O_CREAT | os.O_TRUNC)
        err_fd = os.open(str(stderr_path), os.O_WRONLY | os.O_CREAT | os.O_TRUNC)

        popen_extra = {}
        if sys.platform == "win32":
            si = subprocess.STARTUPINFO()
            si.dwFlags |= subprocess.STARTF_USESHOWWINDOW
            si.wShowWindow = subprocess.SW_HIDE
            popen_extra["startupinfo"] = si
            popen_extra["creationflags"] = subprocess.CREATE_NO_WINDOW

        def _exec_sync() -> int:
            try:
                proc = subprocess.Popen(
                    cmd,
                    stdout=out_fd,
                    stderr=err_fd,
                    stdin=subprocess.DEVNULL,
                    close_fds=True,
                    **popen_extra,
                )
                try:
                    proc.wait(timeout=tout)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()
                    raise TimeoutError(f"Aksi browser timeout setelah {tout}s")
                return proc.returncode
            finally:
                os.close(out_fd)
                os.close(err_fd)

        try:
            rc = await asyncio.to_thread(_exec_sync)
        except TimeoutError:
            raise BrowserError(f"Aksi browser timeout setelah {tout}s: {' '.join(args)}")
        except Exception as e:
            raise BrowserError(f"Gagal menjalankan perintah browser: {e}")

        out_text = ""
        err_text = ""
        try:
            if stdout_path.exists():
                out_text = stdout_path.read_text(encoding="utf-8", errors="replace")
        except Exception:
            pass
        try:
            if stderr_path.exists():
                err_text = stderr_path.read_text(encoding="utf-8", errors="replace")
        except Exception:
            pass

        try:
            stdout_path.unlink(missing_ok=True)
            stderr_path.unlink(missing_ok=True)
        except Exception:
            pass

        # Filter baris peringatan teknis daemon
        cleaned_lines = []
        full_output = out_text + ("\n" + err_text if err_text else "")
        for line in full_output.splitlines():
            line_str = line.strip()
            if not line_str:
                continue
            if line_str.startswith("⚠") and "ignored: daemon already running" in line_str:
                continue
            if line_str.startswith("⚠ --executable-path ignored:"):
                continue
            cleaned_lines.append(line_str)
        cleaned = "\n".join(cleaned_lines).strip()

        if rc != 0:
            raise BrowserError(cleaned or f"Proses keluar dengan status {rc}")

        return cleaned

    async def navigate(self, url: str) -> dict:
        await self._run_cli("open", url)
        try:
            curr_url = await self.get_url()
        except Exception:
            curr_url = url
        try:
            curr_title = await self.get_title()
        except Exception:
            curr_title = curr_url
        try:
            snap = await self.snapshot(interactive_only=True, compact=True)
        except Exception:
            snap = "(snapshot tidak tersedia)"

        return {"url": curr_url, "title": curr_title, "snapshot": snap}

    async def snapshot(self, interactive_only: bool = True, compact: bool = True) -> str:
        args = ["snapshot"]
        if interactive_only:
            args.append("-i")
        if compact:
            args.append("-c")
        return await self._run_cli(*args)

    async def click(self, target: str) -> str:
        tgt = normalize_target(target)
        return await self._run_cli("click", tgt)

    async def type_text(self, target: str, text: str, clear: bool = True, press_enter: bool = False) -> str:
        tgt = normalize_target(target)
        if clear:
            res = await self._run_cli("fill", tgt, text)
        else:
            res = await self._run_cli("type", tgt, text)
        if press_enter:
            await self.press_key("Enter")
        return res

    async def press_key(self, key: str) -> str:
        return await self._run_cli("press", key)

    async def scroll(self, direction: str = "down", amount: int = 500) -> str:
        if direction not in ("up", "down", "left", "right"):
            raise ValueError(f"Arah scroll tidak valid: {direction}")
        return await self._run_cli("scroll", direction, str(amount))

    async def back(self) -> str:
        return await self._run_cli("back")

    async def forward(self) -> str:
        return await self._run_cli("forward")

    async def reload(self) -> str:
        return await self._run_cli("reload")

    async def evaluate(self, script: str) -> str:
        return await self._run_cli("eval", script)

    async def highlight(self, target: str) -> str:
        tgt = normalize_target(target)
        return await self._run_cli("highlight", tgt)

    async def screenshot(self, path: str | Path | None = None, annotate: bool = False) -> str:
        if path is None:
            from .. import paths
            p = paths.screenshots_dir() / f"screenshot_{int(time.time() * 1000)}.png"
        else:
            p = Path(path).expanduser().resolve()
        p.parent.mkdir(parents=True, exist_ok=True)
        args = ["screenshot"]
        if annotate:
            args.append("--annotate")
        args.append(str(p))
        await self._run_cli(*args)
        return str(p)

    async def get_text(self, target: str | None = None) -> str:
        args = ["get", "text"]
        if target:
            args.append(normalize_target(target))
        return await self._run_cli(*args)

    async def wait(self, target_or_ms: str) -> str:
        return await self._run_cli("wait", target_or_ms)

    async def close(self) -> str:
        return await self._run_cli("close")

    async def get_url(self) -> str:
        return await self._run_cli("get", "url")

    async def get_title(self) -> str:
        return await self._run_cli("get", "title")


class MockBrowserBackend(BrowserBackend):
    """Implementasi mock in-memory untuk pengujian unit dan lingkungan tanpa peramban."""

    def __init__(self, initial_url: str = "about:blank") -> None:
        self.current_url = initial_url
        self.title = "Mock Page"
        self.history = [initial_url]
        self.history_index = 0
        self.elements: dict[str, dict] = {
            "@e1": {"type": "link", "text": "Example Link", "target": "https://example.com/page2"},
            "@e2": {"type": "textbox", "label": "Search Box", "value": ""},
            "@e3": {"type": "button", "text": "Submit Button", "clicked": False},
        }
        self.eval_results: dict[str, Any] = {"document.title": "Mock Page"}
        self.scroll_position: dict[str, int] = {"x": 0, "y": 0}
        self.last_pressed_key: str | None = None
        self.closed: bool = False
        self.cookies: list[dict] = []

    async def import_cookies(self, cookies: list[dict]) -> dict:
        self.cookies = cookies
        return {"ok": True, "imported": len(cookies)}

    async def navigate(self, url: str) -> dict:
        self.current_url = url
        self.title = f"Page: {url}"
        if self.history_index < len(self.history) - 1:
            self.history = self.history[: self.history_index + 1]
        self.history.append(url)
        self.history_index = len(self.history) - 1
        snap = await self.snapshot(interactive_only=True)
        return {"url": self.current_url, "title": self.title, "snapshot": snap}

    async def snapshot(self, interactive_only: bool = True, compact: bool = True) -> str:
        lines = []
        for ref, el in self.elements.items():
            t = el["type"]
            if t == "link":
                lines.append(f"- link \"{el.get('text', '')}\" [ref={ref[1:]}]")
            elif t == "textbox":
                val = f": {el['value']}" if el.get("value") else ""
                lines.append(f"- textbox \"{el.get('label', '')}\" [ref={ref[1:]}]{val}")
            elif t == "button":
                lines.append(f"- button \"{el.get('text', '')}\" [ref={ref[1:]}]")
        return "\n".join(lines) if lines else "(tidak ada elemen)"

    async def click(self, target: str) -> str:
        tgt = normalize_target(target)
        if tgt not in self.elements:
            raise BrowserError(f"Elemen '{target}' tidak ditemukan")
        el = self.elements[tgt]
        if el["type"] == "link" and "target" in el:
            await self.navigate(el["target"])
            return f"OK: mengklik link {tgt} -> navigasi ke {el['target']}"
        if el["type"] == "button":
            el["clicked"] = True
            return f"OK: tombol {tgt} diklik."
        return f"OK: elemen {tgt} diklik."

    async def type_text(self, target: str, text: str, clear: bool = True, press_enter: bool = False) -> str:
        tgt = normalize_target(target)
        if tgt not in self.elements:
            raise BrowserError(f"Elemen '{target}' tidak ditemukan")
        el = self.elements[tgt]
        if clear:
            el["value"] = text
        else:
            el["value"] = el.get("value", "") + text
        msg = f"OK: teks dimasukkan ke {tgt}: '{text}'"
        if press_enter:
            self.last_pressed_key = "Enter"
            msg += " [Enter ditekan]"
        return msg

    async def press_key(self, key: str) -> str:
        self.last_pressed_key = key
        return f"OK: tombol '{key}' ditekan."

    async def scroll(self, direction: str = "down", amount: int = 500) -> str:
        if direction == "down":
            self.scroll_position["y"] += amount
        elif direction == "up":
            self.scroll_position["y"] = max(0, self.scroll_position["y"] - amount)
        elif direction == "right":
            self.scroll_position["x"] += amount
        elif direction == "left":
            self.scroll_position["x"] = max(0, self.scroll_position["x"] - amount)
        return f"OK: scroll {direction} {amount}px (posisi: y={self.scroll_position['y']})"

    async def back(self) -> str:
        if self.history_index > 0:
            self.history_index -= 1
            self.current_url = self.history[self.history_index]
            self.title = f"Page: {self.current_url}"
            return f"OK: kembali ke {self.current_url}"
        return f"OK: sudah di halaman awal ({self.current_url})"

    async def forward(self) -> str:
        if self.history_index < len(self.history) - 1:
            self.history_index += 1
            self.current_url = self.history[self.history_index]
            self.title = f"Page: {self.current_url}"
            return f"OK: maju ke {self.current_url}"
        return f"OK: sudah di halaman akhir ({self.current_url})"

    async def reload(self) -> str:
        return f"OK: halaman {self.current_url} dimuat ulang"

    async def evaluate(self, script: str) -> str:
        return str(self.eval_results.get(script, f"eval({script})"))

    async def highlight(self, target: str) -> str:
        tgt = normalize_target(target)
        if tgt not in self.elements:
            raise BrowserError(f"Elemen '{target}' tidak ditemukan")
        self.elements[tgt]["highlighted"] = True
        return f"OK: elemen {tgt} di-highlight."

    async def screenshot(self, path: str | Path | None = None, annotate: bool = False) -> str:
        if path is None:
            from .. import paths
            p = paths.screenshots_dir() / f"screenshot_{int(time.time() * 1000)}.png"
        else:
            p = Path(path).expanduser().resolve()
        p.parent.mkdir(parents=True, exist_ok=True)
        # 1x1 transparent PNG
        p.write_bytes(
            b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15c4"
            b"\x00\x00\x00\nIDATx\x9cc\x00\x01\x00\x00\x05\x00\x01\r\n-\xb4\x00\x00\x00\x00IEND\xaeB`\x82"
        )
        return str(p)

    async def get_text(self, target: str | None = None) -> str:
        if target:
            tgt = normalize_target(target)
            if tgt in self.elements:
                return str(self.elements[tgt].get("text") or self.elements[tgt].get("value") or "")
            return ""
        return "Mock page content text."

    async def wait(self, target_or_ms: str) -> str:
        return f"OK: selesai menunggu '{target_or_ms}'"

    async def close(self) -> str:
        self.closed = True
        return "OK: browser ditutup."

    async def get_url(self) -> str:
        return self.current_url

    async def get_title(self) -> str:
        return self.title
