"""REFORGEON launcher screens, version 2 of model B (EPIC-030). Builds every screen on four pages:
light and dark at 1920x1080, a high-contrast check, and light at 1280x720."""
import importlib
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from screens_b2_common import Ctx, ensure_brand  # noqa: E402

MODULES = ["screens_b2_flow", "screens_b2_library", "screens_b2_setup"]

# Screens repeated in high contrast: the focus ring, the primary action and a dense screen.
HC_IDS = ("F05", "F09", "L01")

# (page name, colour mode, width, height, only these ids or None, export folder)
PAGES = [
    ("Light 1920x1080", "light", 1920, 1080, None, "light"),
    ("Dark 1920x1080", "dark", 1920, 1080, None, "dark"),
    ("High contrast 1920x1080", "high-contrast", 1920, 1080, HC_IDS, "high-contrast"),
    ("Small 1280x720", "light", 1280, 720, None, "small-1280x720"),
]


def screens():
    out = []
    for m in MODULES:
        out += importlib.import_module(m).SCREENS
    return out


def build_all(b):
    """Builds the pages; returns [(page name, export folder name)]."""
    ensure_brand()
    done = []
    for page, mode, w, h, only, folder in PAGES:
        pid = b.rc("page.add", {"name": page})["id"]
        b.rc("page.select", {"id": pid})
        ctx = Ctx(b, mode, w, h)
        x = 0
        for sid, title, fn in screens():
            if only and sid not in only:
                continue
            suffix = f"{mode}, {w}x{h}" if w < 1920 else mode
            fn(ctx, f"{sid} {title} ({suffix})", x)
            x += w + 120
        done.append((page, folder))
    return done
