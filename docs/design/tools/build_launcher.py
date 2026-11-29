"""Build docs/design/figcraft/launcher-<key>.figcraft from design system <key>.

The launcher file carries the same variables, styles and component sets as ds-<key>.figcraft
(built by the same code), then a Screens page of instances.

Usage: python -I build_launcher.py a|b|c
"""
import importlib
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from fcbuild import Builder  # noqa: E402
from fcmcp import UI_ROOT, FigCraft  # noqa: E402
from tokens import DS  # noqa: E402

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))


def main(key: str) -> None:
    out = os.path.join(UI_ROOT, f"launcher-{key}", f"launcher-{key}.figcraft")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    mod = importlib.import_module(f"screens_{key}")
    with FigCraft() as fc:
        b = Builder(fc, key)
        b.setup_tokens()
        pid = b.rc("page.add", {"name": "Screens"})["id"]
        b.rc("page.select", {"index": 0})
        b.rc("page.rename", {"name": "Components"})
        holder = b.frame(None, "Components", layout="vertical", gap=40, pad=64, fill="bg/base", w=2400, sh="fixed")
        b.text(holder, f"{DS[key]['title']} — components used by launcher {key.upper()}", "display")
        b.build_components(holder)
        b.rc("page.select", {"id": pid})
        mod.build_all(b)
        fc.call_tool("save_file", {"path": out})
        print("saved", out)


if __name__ == "__main__":
    main(sys.argv[1])
