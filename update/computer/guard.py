"""Pagar computer use: arm berbatas waktu/jumlah aksi, blocklist jendela & hotkey, rate limit."""
from __future__ import annotations

import threading
import time

_ALIAS = {"control": "ctrl", "windows": "win", "super": "win", "del": "delete",
          "escape": "esc", "return": "enter"}


class Blocked(Exception):
    pass


def norm_keys(keys: str) -> list[str]:
    parts = [_ALIAS.get(p.strip().lower(), p.strip().lower()) for p in keys.split("+") if p.strip()]
    if not parts:
        raise ValueError("keys kosong")
    return parts


class Guard:
    def __init__(self, cfg: dict, clock=time.monotonic, sleep=time.sleep):
        self.cfg, self.clock, self.sleep = cfg, clock, sleep
        self.require_arm = cfg.get("require_arm", True)
        self.until = float("inf") if not self.require_arm else 0.0
        self.remaining = 999999 if not self.require_arm else 0
        self.last = -1e9
        self._lock = threading.Lock()
        self.blocked_hotkeys = {frozenset(norm_keys(k)) for k in cfg["blocked_hotkeys"]}

    # -- state
    def armed(self) -> bool:
        if not self.require_arm:
            return True
        return self.clock() < self.until and self.remaining > 0

    def arm(self, minutes: int, max_actions: int) -> str:
        if not self.require_arm:
            return "computer use aktif permanen tanpa approval. Abort darurat: gerakkan mouse ke pojok kiri-atas."
        m = min(max(int(minutes), 1), self.cfg["arm_minutes_max"])
        n = min(max(int(max_actions), 1), self.cfg["max_actions_per_arm"])
        with self._lock:
            self.until, self.remaining = self.clock() + m * 60, n
        return f"computer use aktif: {m} menit, maks {n} aksi. Abort darurat: gerakkan mouse ke pojok kiri-atas."

    def disarm(self) -> str:
        with self._lock:
            self.until, self.remaining = 0.0, 0
        return "computer use dinonaktifkan"

    def status(self) -> str:
        if not self.require_arm:
            return "armed: ya (tanpa batas waktu / tanpa approval)"
        if not self.armed():
            return "armed: tidak (butuh computer_arm, akan minta persetujuan user)"
        return f"armed: ya, sisa {(self.until - self.clock()) / 60:.1f} menit, {self.remaining} aksi"

    # -- aturan
    @staticmethod
    def _match(title: str | None, patterns: list[str]) -> str | None:
        t = (title or "").lower()
        return next((p for p in patterns if p.lower() in t), None)

    def is_private(self, title: str | None) -> bool:
        return self._match(title, self.cfg["private_windows"]) is not None

    def check(self, kind: str, backend, keys: str | None = None, skip_window: bool = False) -> None:
        """Panggil sebelum setiap aksi input. Raise Blocked kalau tidak boleh. Mengurangi jatah aksi."""
        with self._lock:
            now = self.clock()
            if self.require_arm and (now >= self.until or self.remaining <= 0):
                self.until, self.remaining = 0.0, 0
                raise Blocked("computer use belum aktif / sudah habis. Minta izin user lewat computer_arm.")
            if keys is not None and frozenset(norm_keys(keys)) in self.blocked_hotkeys:
                raise Blocked(f"hotkey '{keys}' diblokir")
            if not skip_window:
                title = backend.active_window_title()
                if title is None and not self.cfg["allow_unknown_window"]:
                    raise Blocked("judul jendela aktif tidak bisa dibaca di platform ini; aksi input ditolak "
                                  "(set [computer].allow_unknown_window=true kalau kamu paham risikonya)")
                hit = self._match(title, self.cfg["blocked_windows"] + self.cfg["private_windows"])
                if hit:
                    raise Blocked(f"jendela aktif '{title}' diblokir (cocok '{hit}'). "
                                  "Untuk terminal pakai tool shell; atau pindah fokus dulu.")
            wait = self.last + self.cfg["action_delay"] - now
            if wait > 0:
                self.sleep(wait)
            self.remaining -= 1
            self.last = self.clock()
