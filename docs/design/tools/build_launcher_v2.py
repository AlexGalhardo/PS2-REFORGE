"""Build development/launcher-ui/launcher-b2/launcher-b2.figcraft from design system B version 2, export
every screen to PNG, and leave nothing running.

The file carries the same variables, styles and component sets as ds-b.figcraft (built by the same code),
a Components page, and one page per set of screens (screens_b2.py). The PNG exports go to
development/launcher-ui/launcher-b2/<light|dark|high-contrast|small-1280x720>/.

Usage: python -I docs/design/tools/build_launcher_v2.py     (from any folder)
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from fcbuild_b2 import BuilderB2  # noqa: E402
from fcmcp import UI_ROOT, FigCraft, export_png  # noqa: E402
from screens_b2 import build_all  # noqa: E402
from tokens import DS  # noqa: E402


def main() -> None:
    out_dir = os.path.join(UI_ROOT, "launcher-b2")
    out = os.path.join(out_dir, "launcher-b2.figcraft")
    os.makedirs(out_dir, exist_ok=True)
    with FigCraft() as fc:
        b = BuilderB2(fc, "b")
        b.setup_tokens()
        b.rc("page.rename", {"name": "Components"})
        holder = b.frame(None, "Components", layout="vertical", gap=40, pad=64, fill="bg/base", w=2400, sh="fixed")
        b.text(holder, f"{DS['b']['title']} version 2: components used by the REFORGEON launcher", "display")
        b.build_components(holder)
        pages = build_all(b)
        fc.call_tool("save_file", {"path": out})
        print("saved", out)
    count = 0
    for page, folder in pages:
        files = export_png(out, page, os.path.join(out_dir, folder))
        count += len(files)
    print("exported", count, "PNG files under", out_dir)


if __name__ == "__main__":
    main()
