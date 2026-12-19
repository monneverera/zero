"""Tool computer use (toolset 'computer'). Catatan: JANGAN pakai `from __future__ import annotations` di file ini."""
import copy
import importlib.util
import logging
import re
import time
from pathlib import Path
from typing import Annotated as A, Literal, Optional

from .. import paths
from ..tools.registry import Permission, ToolRegistry
from . import uia
from .backend import Backend, PyAutoGUIBackend
from .guard import Blocked, Guard, norm_keys
from .virtual_cursor import VirtualCursorController
from .vision import ImageBridge, ensure_image_bridge

log = logging.getLogger("conh.computer")

DEFAULTS: dict = {
    "enabled": True,
    "require_arm": True,           # Jika false: computer use jalan langsung tanpa perlu konfirmasi/arm
    "virtual_cursor": True,        # Tampilkan kursor virtual terpisah tanpa membajak kursor fisik user
    "vision": False,               # True kalau model API kamu menerima gambar
    "screenshot_max_width": 1280,
    "screenshot_quality": 70,
    "keep_images": 1,              # jumlah screenshot terakhir yang dilampirkan ke model
    "action_delay": 0.15,
    "launch_wait": 1.0,
    "arm_minutes_max": 30,
    "max_actions_per_arm": 100,
    "allow_unknown_window": False,
    "blocked_windows": ["powershell", "command prompt", "cmd.exe", "windows terminal", "terminal",
                        "regedit", "registry editor", "task manager"],
    "private_windows": ["keepass", "bitwarden", "1password", "lastpass", "dashlane", "password", "bank"],
    "blocked_hotkeys": ["win+r", "win+x", "ctrl+alt+delete", "ctrl+shift+esc"],
    "apps": {"notepad": "notepad.exe", "calc": "calc.exe", "explorer": "explorer.exe"},
    "uia_max_elements": 80,
}

_ACTIONS = Literal["click", "double_click", "right_click", "move", "drag", "scroll", "type", "key", "ui_click", "wait"]


def _merge(base: dict, over: dict) -> dict:
    for k, v in over.items():
        if isinstance(v, dict) and isinstance(base.get(k), dict):
            _merge(base[k], v)
        else:
            base[k] = v
    return base


def _shot_size(sw: int, sh: int, max_w: int) -> tuple[int, int]:
    tw = min(sw, max_w)
    return tw, max(1, round(sh * tw / sw))


def _prune(d: Path, keep: int = 20) -> None:
    files = sorted(d.glob("*.jpg"))
    for f in files[:-keep]:
        f.unlink(missing_ok=True)


def register_computer_use(reg: ToolRegistry, cfg: dict, backend: Optional[Backend] = None,
                          guard: Optional[Guard] = None, clock=time.monotonic) -> Optional[Guard]:
    c = _merge(copy.deepcopy(DEFAULTS), cfg.get("computer") or {})
    cfg["computer"] = c
    if not c["enabled"]:
        return None
    if backend is None and not all(importlib.util.find_spec(m) for m in ("pyautogui", "mss", "PIL")):
        log.warning("computer use dilewati: pip install pyautogui mss pillow")
        c["available"] = False
        return None
    c["available"] = True
    if "computer" not in cfg["agent"]["toolsets"]:
        cfg["agent"]["toolsets"].append("computer")

    W, C = Permission.WRITE, Permission.CONFIRM
    g = guard or Guard(c, clock=clock)
    holder: dict = {"be": backend, "tree": None, "vc": None}

    def vc() -> VirtualCursorController:
        if holder["vc"] is None:
            holder["vc"] = VirtualCursorController(enabled=bool(c.get("virtual_cursor", True)))
        return holder["vc"]

    def be() -> Backend:
        if holder["be"] is None:
            holder["be"] = PyAutoGUIBackend()
        return holder["be"]

    def to_screen(b: Backend, x: int, y: int) -> tuple[int, int]:
        sw, sh = b.size()
        tw, th = _shot_size(sw, sh, c["screenshot_max_width"])
        if not (0 <= x < tw and 0 <= y < th):
            raise ValueError(f"koordinat ({x},{y}) di luar ruang aksi {tw}x{th}")
        return round(x * sw / tw), round(y * sh / th)

    def settle() -> None:
        time.sleep(c["action_delay"])

    # ---------------- kontrol izin ----------------
    arm_perm = Permission.READ if not c.get("require_arm", True) else C
    @reg.tool(permission=arm_perm, toolset="computer")
    def computer_arm(minutes: A[int, "Durasi izin (menit)"] = 5,
                     max_actions: A[int, "Batas jumlah aksi"] = 30) -> str:
        """Aktifkan computer use untuk jendela waktu terbatas. Selalu minta persetujuan user.
        Tanpa ini semua aksi mouse/keyboard ditolak."""
        be()    # gagal cepat kalau dependensi tidak ada
        return g.arm(minutes, max_actions)

    @reg.tool(toolset="computer")
    def computer_disarm() -> str:
        """Matikan computer use sekarang (tanpa konfirmasi)."""
        return g.disarm()

    # ---------------- melihat ----------------
    @reg.tool(toolset="computer")
    def computer_status() -> str:
        """Status computer use: izin, ukuran layar, ruang koordinat aksi, jendela aktif dan jendela lain."""
        b = be()
        sw, sh = b.size()
        tw, th = _shot_size(sw, sh, c["screenshot_max_width"])
        title = b.active_window_title()
        others = [w for w in b.list_windows() if w != title][:15]
        return "\n".join([g.status(), f"layar: {sw}x{sh}; ruang koordinat aksi: {tw}x{th}",
                          f"vision: {'on' if c['vision'] else 'off'}", f"jendela aktif: {title!r}",
                          "jendela lain: " + ("; ".join(others) or "-")])

    @reg.tool(toolset="computer")
    def computer_screenshot() -> str:
        """Screenshot layar utama. Koordinat untuk computer_act memakai ukuran gambar yang dilaporkan di sini."""
        b = be()
        title = b.active_window_title()
        if g.is_private(title):
            return f"DENIED: jendela aktif '{title}' ditandai privat; screenshot tidak diambil."
        sw, sh = b.size()
        tw, th = _shot_size(sw, sh, c["screenshot_max_width"])
        img = b.grab().convert("RGB").resize((tw, th))
        d = paths.home() / "screenshots"
        d.mkdir(parents=True, exist_ok=True)
        f = d / f"{time.strftime('%Y%m%d-%H%M%S')}-{int(time.time() * 1000) % 1000:03d}.jpg"
        img.save(f, "JPEG", quality=c["screenshot_quality"])
        _prune(d)
        head = (f"Screenshot {tw}x{th} (layar asli {sw}x{sh}). Koordinat aksi memakai ruang {tw}x{th}. "
                f"Jendela aktif: {title!r}.")
        return head + (f"\n[[image:{f}]]" if c["vision"] else
                       "\nvision nonaktif: pakai computer_ui_tree untuk melihat elemen.")

    @reg.tool(toolset="computer")
    def computer_ui_tree(max_elements: Optional[int] = None) -> str:
        """Daftar elemen interaktif di jendela aktif (Windows UI Automation), tanpa perlu vision.
        Klik dengan computer_act action=ui_click id=N. Untuk browser, pakai screenshot."""
        b = be()
        title = b.active_window_title()
        if g.is_private(title):
            return f"DENIED: jendela aktif '{title}' ditandai privat."
        n = min(max_elements or c["uia_max_elements"], c["uia_max_elements"] * 2)
        items = uia.rank_elements(uia.foreground_elements(), b.size(), n)
        holder["tree"] = {"title": title, "items": items}
        if not items:
            return f"Jendela: {title!r}\n(tidak ada elemen interaktif terdeteksi; coba computer_screenshot)"
        return f"Jendela: {title!r}\n" + "\n".join(f"{i['id']}. [{i['type']}] {i['name']}" for i in items)

    # ---------------- bertindak ----------------
    @reg.tool(permission=W, toolset="computer")
    def computer_act(action: _ACTIONS,
                     x: A[Optional[int], "X di ruang screenshot"] = None,
                     y: A[Optional[int], "Y di ruang screenshot"] = None,
                     x2: A[Optional[int], "drag: X tujuan"] = None,
                     y2: A[Optional[int], "drag: Y tujuan"] = None,
                     text: A[Optional[str], "type: teks (maks 500 karakter)"] = None,
                     keys: A[Optional[str], "key: mis. enter, ctrl+s, alt+tab"] = None,
                     amount: A[Optional[int], "scroll: positif=atas, negatif=bawah"] = None,
                     id: A[Optional[int], "ui_click: id dari computer_ui_tree"] = None,
                     seconds: A[Optional[float], "wait: detik (maks 10)"] = None) -> str:
        """Aksi mouse/keyboard. Butuh computer_arm aktif. Koordinat di ruang screenshot terakhir.
        click/double_click/right_click/move: x,y. drag: x,y,x2,y2. scroll: x,y,amount. type: text. key: keys.
        ui_click: id. wait: seconds."""
        b = be()
        if action == "wait":
            s = min(max(seconds or 1.0, 0.0), 10.0)
            time.sleep(s)
            return f"OK: menunggu {s}s"

        def need(**kw):
            missing = [k for k, v in kw.items() if v is None]
            if missing:
                raise ValueError(f"'{action}' butuh: {', '.join(missing)}")

        try:
            g.check(action, b, keys=keys if action == "key" else None)
            vctrl = vc()
            orig_mouse = vctrl.get_user_cursor() if vctrl.enabled else None

            if action in ("click", "double_click", "right_click", "move"):
                need(x=x, y=y)
                px, py = to_screen(b, x, y)
                vctrl.notify_action(px, py, action)
                if action == "move":
                    # Gerakkan virtual pointer tanpa mengganggu kursor fisik user
                    pass
                else:
                    try:
                        b.click(px, py, "right" if action == "right_click" else "left",
                                2 if action == "double_click" else 1)
                        time.sleep(0.08)
                    finally:
                        vctrl.restore_user_cursor(orig_mouse)
            elif action == "drag":
                need(x=x, y=y, x2=x2, y2=y2)
                (ax, ay), (bx, by) = to_screen(b, x, y), to_screen(b, x2, y2)
                vctrl.notify_action(ax, ay, "click")
                try:
                    b.drag(ax, ay, bx, by)
                finally:
                    vctrl.notify_action(bx, by, "move")
                    vctrl.restore_user_cursor(orig_mouse)
            elif action == "scroll":
                need(x=x, y=y, amount=amount)
                px, py = to_screen(b, x, y)
                vctrl.notify_action(px, py, "move")
                try:
                    b.scroll(px, py, amount)
                finally:
                    vctrl.restore_user_cursor(orig_mouse)
            elif action == "type":
                need(text=text)
                if len(text) > 500:
                    raise ValueError("teks maks 500 karakter per aksi")
                b.type_text(text)
            elif action == "key":
                need(keys=keys)
                b.press(norm_keys(keys))
            elif action == "ui_click":
                need(id=id)
                tree = holder["tree"]
                if not tree:
                    raise ValueError("panggil computer_ui_tree dulu")
                if tree["title"] != b.active_window_title():
                    raise ValueError("jendela aktif berubah sejak computer_ui_tree; panggil lagi")
                hit = next((i for i in tree["items"] if i["id"] == id), None)
                if hit is None:
                    raise ValueError(f"id {id} tidak ada")
                vctrl.notify_action(hit["x"], hit["y"], "click")
                try:
                    b.click(hit["x"], hit["y"])
                finally:
                    vctrl.restore_user_cursor(orig_mouse)
        except Blocked as e:
            return f"DENIED: {e}"
        except Exception as e:
            if type(e).__name__ == "FailSafeException":
                g.disarm()
                return "ABORT: failsafe (mouse di pojok kiri-atas). computer use dinonaktifkan."
            raise
        settle()
        return f"OK {action}. Jendela aktif: {b.active_window_title()!r}. Sisa aksi: {g.remaining}"

    @reg.tool(permission=W, toolset="computer")
    def computer_window(action: Literal["focus", "open_app", "open_url"],
                        target: A[str, "focus: potongan judul; open_app: nama dari [computer].apps; open_url: URL http(s)"]) -> str:
        """Pindah fokus jendela, buka aplikasi dari allowlist config, atau buka URL. Butuh computer_arm aktif."""
        b = be()
        try:
            g.check("window_" + action, b, skip_window=True)
        except Blocked as e:
            return f"DENIED: {e}"
        if action == "focus":
            ok = b.focus_window(target)
            settle()
            return f"OK: fokus ke '{target}'" if ok else f"ERROR: jendela '{target}' tidak ditemukan"
        if action == "open_app":
            apps = {k.lower(): v for k, v in c["apps"].items()}
            cmd = apps.get(target.lower())
            if not cmd:
                raise ValueError(f"app '{target}' tidak ada di [computer].apps (tersedia: {', '.join(apps)})")
            b.open_app(cmd)
        else:
            if not re.match(r"https?://", target):
                raise ValueError("hanya http/https")
            b.open_url(target)
        time.sleep(c["launch_wait"])
        return f"OK: {action} '{target}'. Jendela aktif: {b.active_window_title()!r}"

    return g


def setup_computer_use(reg: ToolRegistry, cfg: dict, chain, backend: Optional[Backend] = None):
    """Satu pintu untuk app.py: daftarkan tool + bungkus chain dengan ensure_image_bridge kalau vision aktif."""
    if register_computer_use(reg, cfg, backend) is not None and cfg["computer"]["vision"]:
        return ensure_image_bridge(chain, keep=cfg["computer"]["keep_images"])
    return chain
