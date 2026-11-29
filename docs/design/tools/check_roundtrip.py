"""Round-trip check: the variables exported back from FigCraft equal the token files.

Usage: python -I check_roundtrip.py [key]     (default: b)
Run `build_ds.py <key>` and `export_vars.py <key>` first. Reads tokens/<key>/figcraft-variables.css and
the DTCG files next to it, prints one line per collection and exits 1 on any difference.
"""
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
TOKENS = os.path.join(HERE, "..", "tokens")


def leaves(node, path=()):
    if isinstance(node, dict):
        if "$value" in node:
            yield "-".join(path), node["$value"]
            return
        for k, v in node.items():
            if not k.startswith("$"):
                yield from leaves(v, path + (k,))


def load(key, name):
    p = os.path.join(TOKENS, key, name)
    if not os.path.exists(p):
        return {}
    with open(p, encoding="utf-8") as f:
        return json.load(f)


def parse_css(text):
    """Returns {(kind, mode): {name: raw value}}; kind is color, dimension or motion."""
    out, cur, first_mode = {}, None, {}
    for line in text.splitlines():
        m = re.match(r"/\* (\w+) · (.+) \*/", line)
        if m:
            kind, first_mode = m.group(1), m.group(2)
            continue
        m = re.match(r'(:root|\[data-(\w+)="([\w-]+)"\]) \{', line)
        if m:
            mode = first_mode if m.group(1) == ":root" else m.group(3)
            cur = out.setdefault((kind, mode), {})
            continue
        m = re.match(r"\s+--([\w-]+): (.+);", line)
        if m and cur is not None:
            cur[m.group(1)] = m.group(2)
    return out


def css_color(raw):
    raw = raw.strip()
    if raw.startswith("#"):
        return raw.upper()
    r, g, b, a = [float(x) for x in re.findall(r"[\d.]+", raw)]
    return "#%02X%02X%02X%02X" % (int(r), int(g), int(b), round(a * 255))


def same_color(a, b):
    a, b = a.upper(), b.upper()
    if len(a) == 7:
        a += "FF"
    if len(b) == 7:
        b += "FF"
    return all(abs(int(a[i:i + 2], 16) - int(b[i:i + 2], 16)) <= 1 for i in (1, 3, 5, 7))


def num(raw):
    return float(re.match(r"-?[\d.]+", raw.strip()).group(0))


def main(key):
    css = parse_css(open(os.path.join(TOKENS, key, "figcraft-variables.css"), encoding="utf-8").read())
    bad, checked = [], 0
    modes = sorted({m for (k, m) in css if k == "color"})
    for mode in modes:
        want = {n[len("color-"):] if n.startswith("color-") else n: v
                for n, v in leaves(load(key, f"color.{mode}.json").get("color", {}))}
        got = css[("color", mode)]
        # Compatibility tokens are written compat-<Cn>-bg in DTCG and compat-<cn>-bg in the export.
        want = {k.lower() if k.startswith("compat-") else k: v for k, v in want.items()}
        want = {k.replace("/", "-"): v for k, v in want.items()}
        for name, value in want.items():
            checked += 1
            if name not in got or not same_color(css_color(got[name]), value):
                bad.append(f"color {mode} {name}: token {value}, FigCraft {got.get(name)}")
        for name in got:
            if name not in want:
                bad.append(f"color {mode} {name}: in FigCraft, no token")
        print(f"color {mode}: {len(want)} tokens")
    dims = {}
    for fname in ("dimension.json", "dimension.v2.json"):
        for name, v in leaves(load(key, fname)):
            dims[name] = v["value"]
    got = css[("dimension", "default")]
    for name, value in dims.items():
        checked += 1
        if name not in got or num(got[name]) != value:
            bad.append(f"dimension {name}: token {value}, FigCraft {got.get(name)}")
    for name in got:
        if name not in dims:
            bad.append(f"dimension {name}: in FigCraft, no token")
    print(f"dimension: {len(dims)} tokens")
    motion = {}
    for name, v in leaves(load(key, "motion.json").get("motion", {})):
        if isinstance(v, dict) and "value" in v:
            motion[name] = v["value"]
        elif isinstance(v, (int, float)) and not isinstance(v, bool):
            motion[name] = v
    for mode, scale in (("default", None), ("reduced", 1)):
        got = css[("motion", mode)]
        for name, value in motion.items():
            if name.startswith("easing"):
                continue
            want = 0 if (mode == "reduced" and name.startswith("duration")) else (scale if mode == "reduced" else value)
            checked += 1
            if name not in got or num(got[name]) != want:
                bad.append(f"motion {mode} {name}: token {want}, FigCraft {got.get(name)}")
    print(f"motion: {len(motion)} tokens in two modes (the exporter writes numbers with a px suffix; compared as numbers)")
    print(f"checked {checked} values, {len(bad)} differences")
    for line in bad:
        print("DIFF", line)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1] if len(sys.argv) > 1 else "b"))
