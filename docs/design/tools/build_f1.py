"""Build development/launcher-ui/f1-menu/f1-menu-<n>.figcraft (n = 1, 2, 3).

Design 1 and 3 use design system B in dark mode; design 2 is the TV variant (design system A sizes).
Usage: python -I build_f1.py 1|2|3
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from fcbuild import Builder  # noqa: E402
from fcmcp import UI_ROOT, FigCraft  # noqa: E402
from screens_f1 import build_design  # noqa: E402

KEY = {1: ("b", "dark"), 2: ("a", "dark"), 3: ("b", "dark")}


def main(n: int) -> None:
    key, mode = KEY[n]
    out = os.path.join(UI_ROOT, "f1-menu", f"f1-menu-{n}.figcraft")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with FigCraft() as fc:
        b = Builder(fc, key, mode)
        b.setup_tokens()
        pid = b.rc("page.add", {"name": "Screens"})["id"]
        b.rc("page.select", {"index": 0})
        b.rc("page.rename", {"name": "Components"})
        holder = b.frame(None, "Components", layout="vertical", gap=40, pad=64, fill="bg/base", w=2400, sh="fixed")
        b.rc("variable.setMode", {"ids": [holder], "collection": "color", "mode": mode})
        b.text(holder, f"F1 menu {n}: components (design system {key.upper()}, {mode})", "display")
        b.build_components(holder)
        b.rc("page.select", {"id": pid})
        build_design(b, n)
        fc.call_tool("save_file", {"path": out})
        print("saved", out)


if __name__ == "__main__":
    main(int(sys.argv[1]))
