"""Export each design system's FigCraft variables as CSS custom properties (round-trip check).

Usage: python -I export_vars.py [keys]   (default: abc)
Reads development/launcher-ui/ds-<k>/ds-<k>.figcraft, writes docs/design/tokens/<k>/figcraft-variables.css.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from fcmcp import ROOT, UI_ROOT, FigCraft  # noqa: E402

for k in (sys.argv[1] if len(sys.argv) > 1 else "abc"):
    with FigCraft() as fc:
        fc.call_tool("open_file", {"path": os.path.join(UI_ROOT, f"ds-{k}", f"ds-{k}.figcraft")})
        out = os.path.join(ROOT, "tokens", k, "figcraft-variables.css")
        r = fc.call_tool("run_command", {"command": "variable.export", "params": {"format": "css", "path": out}})
        print(k, r["content"][0]["text"].replace("\n", " ")[:160])
