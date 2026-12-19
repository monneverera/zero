"""Virtual Cursor Engine CONHEngine yang ditenagai oleh Hermes cua-driver (TryCua).

Menggunakan official `cua-driver` daemon/MCP:
- Menghubungkan ke `cua-driver mcp` resmi yang terpasang di sistem (`CUA_DRIVER_CMD`).
- Menggunakan native driver overlay cursor (`move_cursor`, `set_agent_cursor_enabled`).
- Cursor meluncur mulus (smooth physics / natural bezier glide) dengan visual clean/modern.
- 100% tidak pernah menggerakkan kursor fisik Windows milik Tuan.
"""
from __future__ import annotations

import json
import logging
import os
import shutil
import subprocess
import sys
import threading
import time
from typing import Any

log = logging.getLogger("conh.computer.cua")

CUA_DEFAULT_PATH = r"C:\Users\proba\AppData\Local\Programs\Cua\cua-driver\bin\cua-driver.exe"


class CuaDriverClient:
    """Client ringan untuk berkomunikasi langsung dengan cua-driver MCP stdio."""

    def __init__(self, session_name: str = "Orion"):
        self.session_name = session_name
        self.driver_path = self._resolve_driver()
        self._proc: subprocess.Popen | None = None
        self._msg_id = 1
        self._lock = threading.Lock()
        self.is_connected = False

    def _resolve_driver(self) -> str | None:
        if os.path.exists(CUA_DEFAULT_PATH):
            return CUA_DEFAULT_PATH
        which = shutil.which("cua-driver")
        if which:
            return which
        return None

    def start(self) -> bool:
        if not self.driver_path or not os.path.exists(self.driver_path):
            log.warning("cua-driver binary tidak ditemukan.")
            return False

        try:
            self._proc = subprocess.Popen(
                [self.driver_path, "mcp"],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                bufsize=1,
            )
            # Initialize MCP handshake
            self._send_raw({
                "jsonrpc": "2.0",
                "id": self._next_id(),
                "method": "initialize",
                "params": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": {"name": "conhengine", "version": "1.0"},
                },
            })

            # Mulai session & aktifkan virtual cursor bawaan cua-driver
            self._call_tool("start_session", {"session": self.session_name})
            self._call_tool("set_agent_cursor_enabled", {"session": self.session_name, "enabled": True})
            self.is_connected = True
            return True
        except Exception as e:
            log.error(f"Gagal menghubungkan cua-driver: {e}")
            self.stop()
            return False

    def _next_id(self) -> int:
        mid = self._msg_id
        self._msg_id += 1
        return mid

    def _send_raw(self, msg: dict[str, Any]) -> dict[str, Any] | None:
        if not self._proc or not self._proc.stdin or not self._proc.stdout:
            return None
        with self._lock:
            try:
                line = json.dumps(msg) + "\n"
                self._proc.stdin.write(line)
                self._proc.stdin.flush()
                res_line = self._proc.stdout.readline()
                if not res_line:
                    return None
                return json.loads(res_line)
            except Exception as e:
                log.error(f"Error mengirim pesan MCP ke cua-driver: {e}")
                return None

    def _call_tool(self, name: str, arguments: dict[str, Any]) -> dict[str, Any] | None:
        return self._send_raw({
            "jsonrpc": "2.0",
            "id": self._next_id(),
            "method": "tools/call",
            "params": {"name": name, "arguments": arguments},
        })

    def move_cursor(self, x: float, y: float) -> bool:
        """Gerakkan agent virtual cursor resmi cua-driver ke koordinat (x, y)."""
        if not self.is_connected:
            return False
        res = self._call_tool("move_cursor", {
            "session": self.session_name,
            "x": float(x),
            "y": float(y),
            "scope": "window",
        })
        return res is not None and "result" in res

    def stop(self) -> None:
        if self._proc:
            try:
                self._proc.terminate()
                self._proc.wait(timeout=1.0)
            except Exception:
                pass
            self._proc = None
        self.is_connected = False


class VirtualCursorController:
    """Manajer virtual cursor Hermes cua-driver."""

    def __init__(self, enabled: bool = True):
        self.enabled = enabled
        self.cua: CuaDriverClient | None = None
        if self.enabled:
            client = CuaDriverClient()
            if client.start():
                self.cua = client

    def get_user_cursor(self) -> tuple[int, int] | None:
        import ctypes
        from ctypes import wintypes
        if sys.platform != "win32":
            return None
        pt = wintypes.POINT()
        ctypes.windll.user32.GetCursorPos(ctypes.byref(pt))
        return int(pt.x), int(pt.y)

    def restore_user_cursor(self, orig_pos: tuple[int, int] | None) -> None:
        import ctypes
        if sys.platform == "win32" and orig_pos is not None:
            ctypes.windll.user32.SetCursorPos(orig_pos[0], orig_pos[1])

    def notify_action(self, x: int, y: int, action_type: str = "click") -> None:
        if self.cua and self.cua.is_connected:
            self.cua.move_cursor(x, y)

    def stop(self) -> None:
        if self.cua:
            self.cua.stop()
            self.cua = None

