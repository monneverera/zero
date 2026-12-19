"""Pohon UI via Windows UI Automation (pywinauto). Jalur TEKS: model bisa 'melihat' tanpa vision dan klik lewat id.
rank_elements() murni (bisa dites); foreground_elements() adapter tipis ke pywinauto."""
from __future__ import annotations

import sys

from .backend import ComputerUseUnavailable

INTERACTIVE = {"Button", "Edit", "MenuItem", "ListItem", "CheckBox", "ComboBox", "Hyperlink",
               "TabItem", "RadioButton", "TreeItem", "SplitButton", "Document"}


def rank_elements(raw: list[dict], screen: tuple[int, int], max_n: int) -> list[dict]:
    sw, sh = screen
    items = []
    for r in raw:
        if r.get("type") not in INTERACTIVE or not r.get("enabled", True):
            continue
        if r["right"] - r["left"] <= 2 or r["bottom"] - r["top"] <= 2:
            continue
        cx, cy = (r["left"] + r["right"]) // 2, (r["top"] + r["bottom"]) // 2
        if not (0 <= cx < sw and 0 <= cy < sh):
            continue
        name = (r.get("name") or r.get("auto_id") or "").strip()
        if not name and r["type"] not in ("Edit", "Document"):
            continue
        items.append({"type": r["type"], "name": name[:60], "x": cx, "y": cy})
    items.sort(key=lambda i: (i["y"] // 20, i["x"]))      # urutan baca kasar: baris lalu kiri-kanan
    items = items[:max_n]
    for n, it in enumerate(items, 1):
        it["id"] = n
    return items


def foreground_elements() -> list[dict]:
    if sys.platform != "win32":
        raise ComputerUseUnavailable("computer_ui_tree hanya untuk Windows (UI Automation)")
    try:
        import ctypes
        from pywinauto import Desktop
    except ImportError as e:
        raise ComputerUseUnavailable("computer_ui_tree butuh: pip install pywinauto") from e
    hwnd = ctypes.windll.user32.GetForegroundWindow()
    w = Desktop(backend="uia").window(handle=hwnd).wrapper_object()
    try:
        els = w.descendants(depth=10)
    except TypeError:
        els = w.descendants()
    raw = []
    for e in els:
        try:
            info, r = e.element_info, e.rectangle()
            raw.append({"type": info.control_type, "name": info.name, "auto_id": info.automation_id,
                        "left": r.left, "top": r.top, "right": r.right, "bottom": r.bottom,
                        "enabled": e.is_enabled()})
        except Exception:
            continue
    return raw
