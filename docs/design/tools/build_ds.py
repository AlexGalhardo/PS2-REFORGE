"""Build docs/design/figcraft/ds-<key>.figcraft: tokens as variables and styles, a Tokens
page with swatches and ramps, and a Components page with every component set.

Usage: python -I build_ds.py a|b|c
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from fcbuild import Builder
from fcbuild_b2 import BuilderB2
from fcmcp import UI_ROOT, FigCraft, export_png
from tokens import DS, LEVEL_NAMES, SPACE, contrast

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))


def tokens_page(b: Builder) -> None:
    d = b.d
    for mode in d["modes"]:
        page = b.frame(None, f"Tokens — {mode}", layout="vertical", gap=40, pad=64, fill="bg/base", w=1920, sh="fixed")
        b.rc("variable.setMode", {"ids": [page], "collection": "color", "mode": mode})
        b.text(page, f"{d['title']}", "display")
        b.text(page, f"Colour mode: {mode}. Every swatch is bound to its variable; ratios are WCAG 2.x against bg/base.",
               "body", "text/secondary")
        b.text(page, "Colour", "h1")
        grid = b.frame(page, "Swatches", layout="horizontal", gap=16, sh="fill", wrap=True, crossGap=16)
        for tok, vals in d["color"].items():
            sw = b.frame(grid, f"Swatch/{tok}", layout="vertical", gap=6, pad=12, w=200, sh="fixed",
                         fill="surface/default", radius=8, stroke="border/subtle")
            b.rect(sw, "Chip", 176, 56, fill=tok, radius=6, stroke=b.hexc("border/subtle", mode), strokeWeight=1)
            b.text(sw, tok, "label")
            hexv = vals[mode]
            ratio = contrast(hexv[:7], d["color"]["bg/base"][mode])
            b.text(sw, f"{hexv}  {ratio:.2f}:1", "caption", "text/secondary")
        b.text(page, "Compatibility levels C0–C9", "h1")
        row = b.frame(page, "CompatRow", layout="horizontal", gap=16, sh="fill", wrap=True, crossGap=16)
        for lvl in LEVEL_NAMES:
            b.inst("CBadge", row, {"Level": lvl, "Size": "md"})
        if mode != d["modes"][0]:
            continue
        b.text(page, "Typography", "h1")
        for name, (fam, weight, size, lh, ls) in d["type"].items():
            r = b.frame(page, f"Type/{name}", layout="horizontal", gap=32, cross="center", sh="fill")
            b.text(r, f"{name}  {d['fonts'][fam]} {weight} {size}/{lh}", "caption", "text/secondary", w=360)
            b.text(r, "Game Title 03 — SLUS-00003", name)
        b.text(page, "Spacing (4 px base)", "h1")
        sp = b.frame(page, "Spacing", layout="horizontal", gap=24, cross="max")
        for k, v in SPACE.items():
            c = b.frame(sp, f"space/{k}", layout="vertical", gap=6, cross="center")
            b.rect(c, "Bar", max(v, 1), max(v, 1), fill="accent/default")
            b.text(c, f"{k}\n{v}px", "caption", "text/secondary", textAlign="center")
        b.text(page, "Radius", "h1")
        rr = b.frame(page, "Radius", layout="horizontal", gap=24)
        for k, v in d["radius"].items():
            c = b.frame(rr, f"radius/{k}", layout="vertical", gap=6, cross="center")
            b.rect(c, "Box", 96, 64, fill="surface/hover", radius=min(v, 32), stroke=b.hexc("border/strong"), strokeWeight=1)
            b.text(c, f"{k} {v}px", "caption", "text/secondary")
        b.text(page, "Elevation and focus", "h1")
        el = b.frame(page, "Elevation", layout="horizontal", gap=48, pad=24)
        for k, s in d["shadow"].items():
            c = b.frame(el, f"shadow/{k}", layout="vertical", gap=8, pad=24, w=220, sh="fixed", fill="surface/default",
                        radius=8, effects=[b.shadow(s)])
            b.text(c, f"Elevation/{k}", "label")
            b.text(c, f"{s['x']} {s['y']} {s['blur']} {s['spread']} {s['color']}", "caption", "text/secondary")
        c = b.frame(el, "focus/ring", layout="vertical", gap=8, pad=24, w=220, sh="fixed", fill="surface/default",
                    radius=8, effects=b.focus_fx())
        b.text(c, "Focus/ring", "label")
        b.text(c, f"{d['size']['focus-ring-width']} px ring, {d['size']['focus-ring-offset']} px offset", "caption", "text/secondary")
        b.text(page, "Motion", "h1")
        m = d["motion"]
        lines = [f"duration/{k}: {v} ms" for k, v in m["duration"].items()]
        lines += [f"easing/{k}: {v}" for k, v in m["easing"].items()]
        lines += [f"focus-scale: {m['focus-scale']}", "Reduced motion: every duration 0 ms, focus-scale 1 (variable mode 'reduced')."]
        b.text(page, "\n".join(lines), "mono", "text/secondary")


def main(key: str) -> None:
    out = os.path.join(UI_ROOT, f"ds-{key}", f"ds-{key}.figcraft")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with FigCraft() as fc:
        b = BuilderB2(fc, key) if key == "b" else Builder(fc, key)
        b.setup_tokens()
        b.rc("page.rename", {"name": "Components"})
        holder = b.frame(None, "Components", layout="vertical", gap=40, pad=64, fill="bg/base", w=2400, sh="fixed")
        b.text(holder, f"{DS[key]['title']} — components", "display")
        b.build_components(holder)
        pid = b.rc("page.add", {"name": "Tokens"})["id"]
        b.rc("page.select", {"id": pid})
        tokens_page(b)
        fc.call_tool("save_file", {"path": out})
        print("saved", out)
    if key == "b":
        for page in ("Components", "Tokens"):
            export_png(out, page, os.path.dirname(out))
        print("exported", ", ".join(f for f in sorted(os.listdir(os.path.dirname(out))) if f.endswith(".png")))


if __name__ == "__main__":
    main(sys.argv[1])
