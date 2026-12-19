"""Tool browser automation (toolset 'browser').
Catatan: JANGAN pakai `from __future__ import annotations` di file ini (skema dibaca dari type hint).
"""
import copy
import logging
import urllib.parse
from pathlib import Path
from typing import Annotated as A, Literal, Optional

from ..tools.registry import Permission, ToolRegistry
from .backend import (
    AgentBrowserBackend,
    BrowserBackend,
    BrowserUnavailable,
    find_browser_executable,
)

log = logging.getLogger("conh.browser")

DEFAULTS: dict = {
    "enabled": True,
    "engine": "brave",         # Brave Browser (prioritas utama via agent-browser)
    "headed": False,
    "session": "conh",
    "executable_path": "C:/Program Files/BraveSoftware/Brave-Browser/Application/brave.exe",
    "agent_browser_path": "",
    "profile": "C:/Users/proba/.conhengine/browser_profile",
    "browser_args": "--disable-blink-features=AutomationControlled",
    "timeout": 30,
    "max_snapshot_chars": 4000,
    "screenshot_dir": "",
    "auto_highlight": True,
    "allowed_domains": [],
    "blocked_domains": [],
}


def _merge(base: dict, over: dict) -> dict:
    for k, v in over.items():
        if isinstance(v, dict) and isinstance(base.get(k), dict):
            _merge(base[k], v)
        else:
            base[k] = v
    return base


def register_browser(
    reg: ToolRegistry,
    cfg: dict,
    backend: Optional[BrowserBackend] = None,
) -> Optional[BrowserBackend]:
    c = _merge(copy.deepcopy(DEFAULTS), cfg.get("browser") or {})
    cfg["browser"] = c
    if not c["enabled"]:
        return None

    if backend is None:
        exe = find_browser_executable(c.get("executable_path") or "")
        try:
            b: BrowserBackend = AgentBrowserBackend(
                cli_path=c.get("agent_browser_path") or None,
                browser_executable=exe,
                session_name=c.get("session", "conh"),
                headed=bool(c.get("headed", False)),
                profile=c.get("profile") or None,
                browser_args=c.get("browser_args") or None,
                timeout=int(c.get("timeout", 30)),
            )
        except BrowserUnavailable as e:
            log.warning("browser automation dilewati: %s", e)
            c["available"] = False
            return None
        except Exception as e:
            log.warning("browser automation gagal inisialisasi: %s", e)
            c["available"] = False
            return None
    else:
        b = backend

    c["available"] = True
    if "browser" not in cfg["agent"]["toolsets"]:
        cfg["agent"]["toolsets"].append("browser")

    R, W = Permission.READ, Permission.WRITE

    def _check_domain(url: str) -> None:
        if not url.startswith(("http://", "https://")):
            raise ValueError("URL harus diawali dengan http:// atau https://")
        parsed = urllib.parse.urlparse(url)
        host = (parsed.hostname or "").lower()
        blocked = c.get("blocked_domains") or []
        for b_dom in blocked:
            if b_dom.lower() in host:
                raise ValueError(f"Domain '{host}' diblokir oleh kebijakan keamanan.")
        allowed = c.get("allowed_domains") or []
        if allowed:
            if not any(a_dom.lower() in host for a_dom in allowed):
                raise ValueError(f"Domain '{host}' di luar domain yang diizinkan: {allowed}")

    # ---------------- browser tools ----------------

    @reg.tool(permission=R, toolset="browser")
    async def browser_navigate(
        url: A[str, "URL target yang ingin dibuka (wajib http:// atau https://)"]
    ) -> str:
        """Buka URL di peramban. Mengembalikan status navigasi, judul halaman, dan snapshot elemen interaktif (@e1, @e2, dst)."""
        _check_domain(url)
        data = await b.navigate(url)
        curr_url = data.get("url", url)
        title = data.get("title", "")
        snap = data.get("snapshot", "")
        limit = int(c.get("max_snapshot_chars", 12000))
        if len(snap) > limit:
            snap = snap[:limit] + f"\n... [snapshot dipotong, {len(snap) - limit} karakter lagi]"
        return (
            f"Navigasi berhasil ke: {curr_url}\n"
            f"Judul: {title}\n"
            f"URL: {curr_url}\n\n"
            f"[Elemen Interaktif]:\n{snap}"
        )

    @reg.tool(permission=R, toolset="browser")
    async def browser_snapshot(
        interactive_only: A[bool, "True: hanya tampilkan elemen interaktif (@e1, link, button, input). False: seluruh accessibility tree"] = True,
        compact: A[bool, "True: buang elemen struktural kosong"] = True,
    ) -> str:
        """Ambil snapshot representasi accessibility tree halaman saat ini dengan ID referensi @eN untuk aksi klik/ketik."""
        snap = await b.snapshot(interactive_only=interactive_only, compact=compact)
        limit = int(c.get("max_snapshot_chars", 12000))
        if len(snap) > limit:
            snap = snap[:limit] + f"\n... [snapshot dipotong, {len(snap) - limit} karakter lagi]"
        return snap or "(halaman kosong atau tidak ada elemen yang sesuai)"

    @reg.tool(permission=W, toolset="browser")
    async def browser_click(
        target: A[str, "Ref ID elemen dari snapshot (misal: '@e1' atau 'e1') atau CSS selector"]
    ) -> str:
        """Klik elemen pada halaman browser aktif menggunakan ref ID snapshot atau selector."""
        if c.get("auto_highlight", True):
            try:
                await b.highlight(target)
            except Exception:
                pass
        res = await b.click(target)
        return res or f"OK: elemen '{target}' diklik."

    @reg.tool(permission=W, toolset="browser")
    async def browser_type(
        target: A[str, "Ref ID elemen dari snapshot (misal: '@e1') atau selector input field"],
        text: A[str, "Teks yang ingin dimasukkan"],
        clear: A[bool, "Hapus/kosongkan isi field sebelum mengetik"] = True,
        press_enter: A[bool, "Tekan tombol Enter setelah teks selesai diketik"] = False,
    ) -> str:
        """Ketik teks ke dalam field input, search bar, textarea, atau form pada halaman aktif. SELALU gunakan tool ini untuk mengisi teks atau form daripada mengevaluasi JS manual."""
        if c.get("auto_highlight", True):
            try:
                await b.highlight(target)
            except Exception:
                pass
        res = await b.type_text(target, text, clear=clear, press_enter=press_enter)
        return res or f"OK: teks dimasukkan ke '{target}'."

    @reg.tool(permission=R, toolset="browser")
    async def browser_highlight(
        target: A[str, "Ref ID elemen dari snapshot (misal: '@e1') atau CSS selector untuk diberi kotak sorotan visual"]
    ) -> str:
        """Beri kotak sorotan visual (highlight) pada elemen tertentu di layar peramban."""
        res = await b.highlight(target)
        return res or f"OK: elemen '{target}' disorot visual."

    @reg.tool(permission=W, toolset="browser")
    async def browser_press(
        key: A[str, "Nama tombol keyboard (misal: 'Enter', 'Tab', 'Escape', 'ArrowDown', 'Backspace')"]
    ) -> str:
        """Kirim penekanan tombol keyboard ke peramban."""
        res = await b.press_key(key)
        return res or f"OK: tombol '{key}' ditekan."

    @reg.tool(permission=R, toolset="browser")
    async def browser_scroll(
        direction: A[Literal["up", "down", "left", "right"], "Arah gulir halaman"] = "down",
        amount: A[int, "Jarak gulir dalam pixel"] = 500,
    ) -> str:
        """Gulir tampilan halaman web ke atas, bawah, kiri, atau kanan."""
        res = await b.scroll(direction, amount)
        return res or f"OK: gulir {direction} {amount}px."

    @reg.tool(permission=R, toolset="browser")
    async def browser_back() -> str:
        """Kembali ke halaman sebelumnya di riwayat navigasi peramban."""
        res = await b.back()
        return res or "OK: kembali ke halaman sebelumnya."

    @reg.tool(permission=R, toolset="browser")
    async def browser_forward() -> str:
        """Maju ke halaman berikutnya di riwayat navigasi peramban."""
        res = await b.forward()
        return res or "OK: maju ke halaman berikutnya."

    @reg.tool(permission=R, toolset="browser")
    async def browser_reload() -> str:
        """Muat ulang (refresh) halaman aktif saat ini."""
        res = await b.reload()
        return res or "OK: halaman dimuat ulang."

    @reg.tool(permission=W, toolset="browser")
    async def browser_eval(
        script: A[str, "Kode ekspresi JavaScript yang akan dievaluasi di console peramban"]
    ) -> str:
        """Jalankan ekspresi JavaScript di halaman aktif dan dapatkan hasilnya. PENTING: Jangan gunakan tool ini untuk mengetik teks atau mengklik tombol — gunakan browser_type dan browser_click."""
        return await b.evaluate(script)

    @reg.tool(
        permission=R,
        toolset="browser",
        paths=lambda a: [Path(a["path"]).expanduser()] if a.get("path") else [],
    )
    async def browser_screenshot(
        path: A[Optional[str], "File path tujuan penyimpanan gambar (.png/.jpg). Jika kosong, disimpan otomatis ke folder screenshots"] = None,
        annotate: A[bool, "Jika True, tambahkan kotak bounding box dan nomor label [N] pada semua elemen interaktif"] = False,
    ) -> str:
        """Ambil tangkapan layar (screenshot) halaman web saat ini."""
        target_path = path or c.get("screenshot_dir") or None
        saved = await b.screenshot(target_path, annotate=annotate)
        return f"OK: screenshot disimpan ke '{saved}'."

    @reg.tool(permission=R, toolset="browser")
    async def browser_get_text(
        target: A[Optional[str], "Ref ID elemen atau selector (opsional). Jika kosong, ambil seluruh teks halaman"] = None
    ) -> str:
        """Ekstrak teks terbaca dari seluruh halaman atau elemen tertentu."""
        res = await b.get_text(target)
        return res or "(teks kosong)"

    @reg.tool(permission=R, toolset="browser")
    async def browser_wait(
        target_or_ms: A[str, "Selector elemen yang ditunggu (misal '@e1', '#content') atau durasi dalam milidetik (misal '2000')"]
    ) -> str:
        """Tunggu hingga elemen muncul di halaman atau jeda selama waktu tertentu."""
        res = await b.wait(target_or_ms)
        return res or f"OK: selesai menunggu '{target_or_ms}'."

    @reg.tool(permission=R, toolset="browser")
    async def browser_close() -> str:
        """Tutup sesi peramban dan bersihkan proses peramban."""
        res = await b.close()
        return res or "OK: browser ditutup."

    return b


def setup_browser(
    reg: ToolRegistry,
    cfg: dict,
    backend: Optional[BrowserBackend] = None,
) -> Optional[BrowserBackend]:
    """Inisialisasi dan daftarkan toolset browser ke ToolRegistry."""
    return register_browser(reg, cfg, backend)
