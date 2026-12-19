"""Re-export ImageBridge dari modul conh.vision.bridge untuk backward-compatibility."""
from __future__ import annotations

from ..vision.bridge import ImageBridge, _image_part, ensure_image_bridge

__all__ = ["ImageBridge", "ensure_image_bridge", "_image_part"]
