"""Single source of truth for the three launcher design systems.

`python -I tokens.py` writes the W3C DTCG token files under docs/design/tokens/<a|b|c>/
and prints the WCAG contrast table used in the design-system documents.
Every value here is a design proposal, not an implemented contract.
"""
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "tokens")

LEVEL_NAMES = {
    "C0": "Unknown",
    "C1": "Disc identified",
    "C2": "Executable analysed",
    "C3": "Recompiled",
    "C4": "Boots",
    "C5": "Menus work",
    "C6": "Gameplay started",
    "C7": "Gameplay stable",
    "C8": "Campaign completed",
    "C9": "Full compatibility",
}

# Non-colour cue per level group (NFR-A11Y-002): the badge always carries the
# level code and name; the glyph is a second cue for the state group.
LEVEL_GLYPH = {
    "C0": "?", "C1": "◇", "C2": "◇", "C3": "◆", "C4": "▲", "C5": "▲",
    "C6": "●", "C7": "●", "C8": "★", "C9": "★",
}

SPACE = {"0": 0, "1": 4, "2": 8, "3": 12, "4": 16, "5": 20, "6": 24, "8": 32, "10": 40, "12": 48, "16": 64, "24": 96}

DS = {
    "a": {
        "name": "Arena",
        "title": "Design system A, Arena (console dashboard)",
        "modes": ["dark", "high-contrast"],
        "fonts": {"display": "Montserrat", "body": "Inter", "mono": "Liberation Mono"},
        "color": {
            "bg/base": {"dark": "#0A0C12", "high-contrast": "#000000"},
            "bg/raised": {"dark": "#121622", "high-contrast": "#000000"},
            "surface/default": {"dark": "#1A2030", "high-contrast": "#0D0D0D"},
            "surface/hover": {"dark": "#232B3F", "high-contrast": "#1F1F1F"},
            "surface/pressed": {"dark": "#2C3650", "high-contrast": "#333333"},
            "border/subtle": {"dark": "#2E374D", "high-contrast": "#8C8C8C"},
            "border/strong": {"dark": "#6A7590", "high-contrast": "#FFFFFF"},
            "text/primary": {"dark": "#F4F6FB", "high-contrast": "#FFFFFF"},
            "text/secondary": {"dark": "#AEB6C8", "high-contrast": "#E6E6E6"},
            "text/muted": {"dark": "#8E98AE", "high-contrast": "#CCCCCC"},
            "text/disabled": {"dark": "#5F687D", "high-contrast": "#8C8C8C"},
            "text/on-accent": {"dark": "#0A0C12", "high-contrast": "#000000"},
            "accent/default": {"dark": "#9B7FFF", "high-contrast": "#00E5FF"},
            "accent/hover": {"dark": "#B09AFF", "high-contrast": "#66F0FF"},
            "accent/pressed": {"dark": "#8466F0", "high-contrast": "#00B8CC"},
            "accent/secondary": {"dark": "#38D6F5", "high-contrast": "#FFFF00"},
            "focus/ring": {"dark": "#FFFFFF", "high-contrast": "#FFFF00"},
            "focus/glow": {"dark": "#9B7FFF", "high-contrast": "#FFFF00"},
            "status/success": {"dark": "#3DDC97", "high-contrast": "#00FF7F"},
            "status/warning": {"dark": "#FFC24B", "high-contrast": "#FFD700"},
            "status/danger": {"dark": "#FF6B78", "high-contrast": "#FF6B6B"},
            "status/info": {"dark": "#38D6F5", "high-contrast": "#00E5FF"},
            "scrim": {"dark": "#05060ACC", "high-contrast": "#000000E6"},
            # In-game F1 menu (TV variant): translucent layers over an arbitrary game frame.
            "overlay/scrim": {"dark": "#05060AB8", "high-contrast": "#000000D9"},
            "overlay/panel": {"dark": "#121622EB", "high-contrast": "#000000F5"},
            "overlay/hud": {"dark": "#0A0C12E6", "high-contrast": "#000000E6"},
        },
        # Solid chip with dark text in every mode.
        "compat": {
            "C0": "#8E98AE", "C1": "#B7BFD1", "C2": "#94AEFF", "C3": "#5CC8E8", "C4": "#FF9466",
            "C5": "#FFB547", "C6": "#C6E86B", "C7": "#6EE08A", "C8": "#3CCFA5", "C9": "#FFD54A",
        },
        "compat_fg": "#0A0C12",
        "type": {
            "display": ("display", "Bold", 56, 64, -1),
            "h1": ("display", "Bold", 40, 48, -0.5),
            "h2": ("display", "Semi Bold", 28, 36, 0),
            "h3": ("body", "Semi Bold", 22, 28, 0),
            "body": ("body", "Regular", 18, 28, 0),
            "body-strong": ("body", "Semi Bold", 18, 28, 0),
            "label": ("body", "Semi Bold", 16, 20, 0.2),
            "caption": ("body", "Medium", 14, 20, 0.2),
            "mono": ("mono", "Regular", 15, 22, 0),
        },
        "radius": {"none": 0, "sm": 6, "md": 12, "lg": 20, "pill": 999},
        "size": {"control-height": 56, "touch-min": 48, "focus-ring-width": 4, "focus-ring-offset": 4,
                 "tile-width": 264, "tile-height": 352, "nav-height": 88, "prompt-bar-height": 64},
        "shadow": {
            "1": {"x": 0, "y": 4, "blur": 12, "spread": 0, "color": "#00000066"},
            "2": {"x": 0, "y": 12, "blur": 32, "spread": 0, "color": "#00000080"},
            "focus-glow": {"x": 0, "y": 0, "blur": 32, "spread": 2, "color": "#9B7FFF99"},
        },
        "motion": {
            "duration": {"instant": 0, "fast": 120, "base": 200, "slow": 320},
            "easing": {"standard": [0.2, 0.0, 0.0, 1.0], "emphasis": [0.2, 0.9, 0.3, 1.15]},
            "focus-scale": 1.06,
        },
        "contrast_pairs": [
            ("text/primary", "bg/base", "text"), ("text/primary", "surface/default", "text"),
            ("text/secondary", "bg/base", "text"), ("text/secondary", "surface/default", "text"),
            ("text/muted", "bg/base", "text"), ("text/muted", "surface/default", "text"),
            ("text/on-accent", "accent/default", "text"), ("text/on-accent", "accent/hover", "text"),
            ("text/on-accent", "accent/pressed", "text"),
            ("text/primary", "surface/hover", "text"),
            ("status/success", "surface/default", "text"), ("status/warning", "surface/default", "text"),
            ("status/danger", "surface/default", "text"), ("status/info", "surface/default", "text"),
            ("focus/ring", "bg/base", "ui"), ("focus/ring", "surface/default", "ui"),
            ("accent/default", "bg/base", "ui"), ("border/strong", "bg/base", "ui"),
            ("text/disabled", "surface/default", "disabled"),
        ],
    },
    "b": {
        "name": "Shelf",
        "title": "Design system B, Shelf (clean desktop library)",
        "modes": ["light", "dark", "high-contrast"],
        "fonts": {"display": "Inter", "body": "Inter", "mono": "Liberation Mono"},
        "color": {
            "bg/base": {"light": "#F6F7F9", "dark": "#111318", "high-contrast": "#000000"},
            "bg/raised": {"light": "#FFFFFF", "dark": "#171A20", "high-contrast": "#000000"},
            "surface/default": {"light": "#FFFFFF", "dark": "#1C1F27", "high-contrast": "#0D0D0D"},
            "surface/sunken": {"light": "#EEF0F3", "dark": "#14161B", "high-contrast": "#000000"},
            "surface/hover": {"light": "#E9ECF1", "dark": "#252933", "high-contrast": "#1F1F1F"},
            "surface/pressed": {"light": "#DDE2EA", "dark": "#2E3340", "high-contrast": "#333333"},
            "surface/selected": {"light": "#E3EBFB", "dark": "#1F2B45", "high-contrast": "#00334D"},
            "border/subtle": {"light": "#DDE1E7", "dark": "#2A2F3A", "high-contrast": "#8C8C8C"},
            "border/strong": {"light": "#8A93A3", "dark": "#6E7788", "high-contrast": "#FFFFFF"},
            "text/primary": {"light": "#14171F", "dark": "#ECEEF2", "high-contrast": "#FFFFFF"},
            "text/secondary": {"light": "#454D5C", "dark": "#B4BAC6", "high-contrast": "#E6E6E6"},
            "text/muted": {"light": "#5F6777", "dark": "#959CAA", "high-contrast": "#CCCCCC"},
            "text/disabled": {"light": "#A0A6B1", "dark": "#5A606C", "high-contrast": "#8C8C8C"},
            "text/on-accent": {"light": "#FFFFFF", "dark": "#0B0E14", "high-contrast": "#000000"},
            "accent/default": {"light": "#2456C7", "dark": "#7FA6F8", "high-contrast": "#00E5FF"},
            "accent/hover": {"light": "#1D47A8", "dark": "#9BBBFA", "high-contrast": "#66F0FF"},
            "accent/pressed": {"light": "#173B8C", "dark": "#6690EE", "high-contrast": "#00B8CC"},
            "focus/ring": {"light": "#2456C7", "dark": "#9BBBFA", "high-contrast": "#FFFF00"},
            "focus/offset": {"light": "#FFFFFF", "dark": "#111318", "high-contrast": "#000000"},
            "status/success": {"light": "#1C7A44", "dark": "#5CD08F", "high-contrast": "#00FF7F"},
            "status/warning": {"light": "#8A5A00", "dark": "#F2BD4C", "high-contrast": "#FFD700"},
            "status/danger": {"light": "#B42335", "dark": "#FF8590", "high-contrast": "#FF6B6B"},
            "status/info": {"light": "#1F5FA8", "dark": "#6FB6F2", "high-contrast": "#00E5FF"},
            "scrim": {"light": "#14171F66", "dark": "#000000A6", "high-contrast": "#000000E6"},
            # In-game F1 menu: translucent layers over an arbitrary game frame (EPIC-021).
            "overlay/scrim": {"light": "#14171F66", "dark": "#0B0D12A3", "high-contrast": "#000000CC"},
            "overlay/panel": {"light": "#FFFFFFF0", "dark": "#171A20EB", "high-contrast": "#000000F5"},
            "overlay/hud": {"light": "#FFFFFFF2", "dark": "#0B0D12D9", "high-contrast": "#000000E6"},
        },
        # Tinted chip: (background, foreground) per mode.
        "compat": {
            "C0": {"light": ("#ECEEF2", "#4A5160"), "dark": ("#262A33", "#B4BAC6"), "high-contrast": ("#000000", "#FFFFFF")},
            "C1": {"light": ("#E8ECF4", "#3C4A66"), "dark": ("#232A38", "#B5C3DE"), "high-contrast": ("#000000", "#FFFFFF")},
            "C2": {"light": ("#E4E9FB", "#3446A0"), "dark": ("#222A47", "#AFC0FF"), "high-contrast": ("#000000", "#C9D4FF")},
            "C3": {"light": ("#DFF3F7", "#11616F"), "dark": ("#15343B", "#7FD8E8"), "high-contrast": ("#000000", "#00E5FF")},
            "C4": {"light": ("#FDE9DF", "#9A3B12"), "dark": ("#3D2419", "#FFAE8A"), "high-contrast": ("#000000", "#FFA07A")},
            "C5": {"light": ("#FDF1D8", "#7A5100"), "dark": ("#3A2E14", "#F7C661"), "high-contrast": ("#000000", "#FFD700")},
            "C6": {"light": ("#EDF6D8", "#466300"), "dark": ("#2C3517", "#C8E57A"), "high-contrast": ("#000000", "#D4FF6B")},
            "C7": {"light": ("#DFF5E6", "#1A6B3A"), "dark": ("#163423", "#7EDC9E"), "high-contrast": ("#000000", "#00FF7F")},
            "C8": {"light": ("#DBF4EC", "#0F6650"), "dark": ("#123329", "#6ED9B8"), "high-contrast": ("#000000", "#7FFFD4")},
            "C9": {"light": ("#FBF1C9", "#6E5600"), "dark": ("#3A3214", "#F5D766"), "high-contrast": ("#000000", "#FFFF00")},
        },
        "type": {
            "display": ("display", "Semi Bold", 32, 40, -0.5),
            "h1": ("display", "Semi Bold", 24, 32, -0.2),
            "h2": ("display", "Semi Bold", 20, 28, 0),
            "h3": ("body", "Semi Bold", 16, 24, 0),
            "body": ("body", "Regular", 14, 20, 0),
            "body-strong": ("body", "Semi Bold", 14, 20, 0),
            "label": ("body", "Medium", 13, 16, 0.1),
            "caption": ("body", "Regular", 12, 16, 0.1),
            "mono": ("mono", "Regular", 13, 18, 0),
        },
        "radius": {"none": 0, "sm": 4, "md": 8, "lg": 12, "pill": 999},
        "size": {"control-height": 36, "touch-min": 32, "focus-ring-width": 2, "focus-ring-offset": 2,
                 "tile-width": 184, "tile-height": 300, "sidebar-width": 248, "toolbar-height": 56},
        "shadow": {
            "1": {"x": 0, "y": 1, "blur": 2, "spread": 0, "color": "#14171F14"},
            "2": {"x": 0, "y": 4, "blur": 12, "spread": 0, "color": "#14171F1F"},
            "3": {"x": 0, "y": 16, "blur": 40, "spread": 0, "color": "#14171F33"},
        },
        "motion": {
            "duration": {"instant": 0, "fast": 100, "base": 160, "slow": 240},
            "easing": {"standard": [0.2, 0.0, 0.0, 1.0], "exit": [0.4, 0.0, 1.0, 1.0]},
            "focus-scale": 1.0,
        },
        "contrast_pairs": [
            ("text/primary", "bg/base", "text"), ("text/primary", "surface/default", "text"),
            ("text/secondary", "bg/base", "text"), ("text/secondary", "surface/default", "text"),
            ("text/muted", "bg/base", "text"), ("text/muted", "surface/default", "text"),
            ("text/muted", "surface/sunken", "text"), ("text/primary", "surface/selected", "text"),
            ("text/on-accent", "accent/default", "text"), ("text/on-accent", "accent/hover", "text"),
            ("text/on-accent", "accent/pressed", "text"), ("accent/default", "surface/default", "text"),
            ("status/success", "surface/default", "text"), ("status/warning", "surface/default", "text"),
            ("status/danger", "surface/default", "text"), ("status/info", "surface/default", "text"),
            ("focus/ring", "bg/base", "ui"), ("focus/ring", "surface/default", "ui"),
            ("border/strong", "surface/default", "ui"),
            ("text/disabled", "surface/default", "disabled"),
            # Version 2 (EPIC-030): surfaces the simple flow adds or uses for text.
            ("text/primary", "surface/sunken", "text"), ("text/secondary", "surface/sunken", "text"),
            ("text/primary", "bg/raised", "text"), ("text/secondary", "bg/raised", "text"),
            ("text/muted", "bg/raised", "text"),
            ("text/primary", "surface/hover", "text"), ("text/secondary", "surface/hover", "text"),
            ("text/secondary", "surface/selected", "text"),
            ("accent/default", "surface/selected", "text"), ("accent/default", "surface/sunken", "text"),
            ("status/success", "bg/base", "text"), ("status/warning", "bg/base", "text"),
            ("status/danger", "bg/base", "text"), ("status/info", "bg/base", "text"),
            ("status/danger", "surface/sunken", "text"), ("status/warning", "surface/sunken", "text"),
            ("focus/ring", "surface/sunken", "ui"), ("focus/ring", "surface/selected", "ui"),
            ("accent/default", "surface/sunken", "ui"),
        ],
        # Version 2 additions (EPIC-030). They only add tokens: no version 1 value changes, so
        # tokens/b/{color,dimension,typography,...}.json keep their exact content and the files
        # `typography.v2.json` and `dimension.v2.json` carry the new names until delivery 2 merges them.
        "v2": {
            "type": {
                "lead": ("body", "Regular", 18, 28, 0),
                "lead-strong": ("body", "Semi Bold", 18, 28, 0),
            },
            "size": {
                "control-height-lg": 48, "flow-width": 760, "drop-zone-height": 208,
                "dialog-width": 480, "dialog-width-lg": 600, "logo-width": 192, "logo-width-lg": 320,
            },
        },
    },
    "c": {
        "name": "Phosphor",
        "title": "Design system C, Phosphor (retro CRT, restrained)",
        "modes": ["dark", "high-contrast"],
        "fonts": {"display": "Liberation Mono", "body": "Source Sans 3", "mono": "Liberation Mono"},
        "color": {
            "bg/base": {"dark": "#0D0F0B", "high-contrast": "#000000"},
            "bg/raised": {"dark": "#12150F", "high-contrast": "#000000"},
            "surface/default": {"dark": "#171B13", "high-contrast": "#0D0D0D"},
            "surface/hover": {"dark": "#20261A", "high-contrast": "#1F1F1F"},
            "surface/pressed": {"dark": "#2A3122", "high-contrast": "#333333"},
            "border/subtle": {"dark": "#2F3627", "high-contrast": "#8C8C8C"},
            "border/strong": {"dark": "#6B735C", "high-contrast": "#FFFFFF"},
            "text/primary": {"dark": "#ECE8D6", "high-contrast": "#FFFFFF"},
            "text/secondary": {"dark": "#BDB8A0", "high-contrast": "#E6E6E6"},
            "text/muted": {"dark": "#9A9580", "high-contrast": "#CCCCCC"},
            "text/disabled": {"dark": "#5E5B4C", "high-contrast": "#8C8C8C"},
            "text/on-accent": {"dark": "#0D0F0B", "high-contrast": "#000000"},
            "accent/default": {"dark": "#FFB000", "high-contrast": "#FFFF00"},
            "accent/hover": {"dark": "#FFC233", "high-contrast": "#FFFF66"},
            "accent/pressed": {"dark": "#E09A00", "high-contrast": "#CCCC00"},
            "accent/secondary": {"dark": "#7CE38B", "high-contrast": "#00FF7F"},
            "focus/ring": {"dark": "#FFB000", "high-contrast": "#FFFF00"},
            "status/success": {"dark": "#7CE38B", "high-contrast": "#00FF7F"},
            "status/warning": {"dark": "#FFB000", "high-contrast": "#FFD700"},
            "status/danger": {"dark": "#FF7A5C", "high-contrast": "#FF6B6B"},
            "status/info": {"dark": "#8FD3E0", "high-contrast": "#00E5FF"},
            "scanline": {"dark": "#0000001F", "high-contrast": "#00000000"},
            "scrim": {"dark": "#0D0F0BD9", "high-contrast": "#000000E6"},
        },
        # Outlined chip: coloured text and border on surface/default.
        "compat": {
            "C0": "#9A9580", "C1": "#BDB8A0", "C2": "#D2CB9F", "C3": "#8FD3E0", "C4": "#FF9466",
            "C5": "#FFB000", "C6": "#D4E157", "C7": "#7CE38B", "C8": "#4FD8A8", "C9": "#FFE08A",
        },
        "type": {
            "display": ("display", "Bold", 36, 44, 0),
            "h1": ("display", "Bold", 28, 36, 0),
            "h2": ("display", "Bold", 20, 28, 0),
            "h3": ("display", "Bold", 16, 24, 0.5),
            "body": ("body", "Regular", 16, 24, 0),
            "body-strong": ("body", "Semi Bold", 16, 24, 0),
            "label": ("mono", "Regular", 14, 20, 0.5),
            "caption": ("body", "Regular", 14, 20, 0),
            "mono": ("mono", "Regular", 14, 20, 0),
        },
        "radius": {"none": 0, "sm": 2, "md": 2, "lg": 4, "pill": 2},
        "size": {"control-height": 40, "touch-min": 36, "focus-ring-width": 2, "focus-ring-offset": 2,
                 "row-height": 40, "statusline-height": 32, "list-width": 760},
        "shadow": {
            "glow": {"x": 0, "y": 0, "blur": 12, "spread": 0, "color": "#FFB00033"},
        },
        "motion": {
            "duration": {"instant": 0, "fast": 80, "base": 120, "slow": 200},
            "easing": {"standard": [0.0, 0.0, 1.0, 1.0], "steps": "steps(2)"},
            "focus-scale": 1.0,
        },
        "contrast_pairs": [
            ("text/primary", "bg/base", "text"), ("text/primary", "surface/default", "text"),
            ("text/secondary", "bg/base", "text"), ("text/secondary", "surface/default", "text"),
            ("text/muted", "bg/base", "text"), ("text/muted", "surface/default", "text"),
            ("text/on-accent", "accent/default", "text"), ("text/on-accent", "accent/hover", "text"),
            ("text/on-accent", "accent/pressed", "text"), ("accent/default", "bg/base", "text"),
            ("status/success", "surface/default", "text"), ("status/warning", "surface/default", "text"),
            ("status/danger", "surface/default", "text"), ("status/info", "surface/default", "text"),
            ("focus/ring", "bg/base", "ui"), ("focus/ring", "surface/default", "ui"),
            ("border/strong", "bg/base", "ui"),
            ("text/disabled", "surface/default", "disabled"),
        ],
    },
}


def _lin(c):
    c = c / 255.0
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def luminance(hexc):
    h = hexc.lstrip("#")[:6]
    r, g, b = (int(h[i:i + 2], 16) for i in (0, 2, 4))
    return 0.2126 * _lin(r) + 0.7152 * _lin(g) + 0.0722 * _lin(b)


def contrast(a, b):
    la, lb = luminance(a), luminance(b)
    hi, lo = max(la, lb), min(la, lb)
    return (hi + 0.05) / (lo + 0.05)


def compat_pairs(key, mode):
    """(level, fg, bg) for the level badge in a mode."""
    d = DS[key]
    out = []
    for lvl, v in d["compat"].items():
        if key == "a":
            out.append((lvl, d["compat_fg"] if mode != "high-contrast" else "#000000", v))
        elif key == "b":
            bg, fg = v[mode]
            out.append((lvl, fg, bg))
        else:
            fg = v if mode != "high-contrast" else "#FFFFFF"
            out.append((lvl, fg, d["color"]["surface/default"][mode]))
    return out


def composite(fg_rgba, bg_hex):
    """Alpha-blend an #RRGGBBAA colour over an opaque #RRGGBB colour."""
    h = fg_rgba.lstrip("#")
    a = int(h[6:8], 16) / 255 if len(h) == 8 else 1.0
    b = bg_hex.lstrip("#")[:6]
    out = []
    for i in (0, 2, 4):
        out.append(round(int(h[i:i + 2], 16) * a + int(b[i:i + 2], 16) * (1 - a)))
    return "#" + "".join(f"{c:02X}" for c in out)


OVERLAY_TEXT = ["text/primary", "text/secondary", "text/muted", "accent/default", "status/success",
                "status/warning", "status/danger", "focus/ring"]


def overlay_report(key):
    """Worst case for the F1 menu: each translucent layer composited directly over a pure white and a
    pure black game pixel, with no scrim and no blur counted (both only add contrast)."""
    d = DS[key]
    rows = []
    for mode in d["modes"]:
        if "overlay/panel" not in d["color"]:
            return rows
        for layer in ("overlay/panel", "overlay/hud"):
            for backdrop in ("#FFFFFF", "#000000"):
                bg = composite(d["color"][layer][mode], backdrop)
                for tok in OVERLAY_TEXT:
                    need = 3.0 if tok == "focus/ring" else 4.5
                    rows.append((mode, layer, backdrop, tok, bg, contrast(d["color"][tok][mode], bg), need))
    return rows


def contrast_report(key):
    d = DS[key]
    rows = []
    for mode in d["modes"]:
        for fg, bg, kind in d["contrast_pairs"]:
            r = contrast(d["color"][fg][mode], d["color"][bg][mode])
            need = {"text": 4.5, "ui": 3.0, "disabled": 0.0}[kind]
            rows.append((mode, fg, bg, kind, r, need))
        for lvl, fg, bg in compat_pairs(key, mode):
            rows.append((mode, f"compat/{lvl} text", "compat chip bg", "text", contrast(fg, bg), 4.5))
    return rows


def dtcg(key):
    d = DS[key]
    files = {}
    for mode in d["modes"]:
        tree = {}
        for path, vals in d["color"].items():
            node = tree
            for p in path.split("/")[:-1]:
                node = node.setdefault(p, {})
            node[path.split("/")[-1]] = {"$type": "color", "$value": vals[mode]}
        compat = tree.setdefault("compat", {})
        for lvl, fg, bg in compat_pairs(key, mode):
            compat[lvl] = {
                "$description": f"{lvl} {LEVEL_NAMES[lvl]} (glyph {LEVEL_GLYPH[lvl]})",
                "bg": {"$type": "color", "$value": bg},
                "fg": {"$type": "color", "$value": fg},
            }
            if key == "c":
                compat[lvl]["border"] = {"$type": "color", "$value": fg}
        files[f"color.{mode}.json"] = {"$description": f"{d['title']}: colour, mode {mode}", "color": tree}
    typo = {}
    for name, (fam, style, size, lh, ls) in d["type"].items():
        weight = {"Regular": 400, "Medium": 500, "Semi Bold": 600, "Bold": 700}[style]
        typo[name] = {"$type": "typography", "$value": {
            "fontFamily": d["fonts"][fam], "fontWeight": weight,
            "fontSize": {"value": size, "unit": "px"}, "lineHeight": round(lh / size, 4),
            "letterSpacing": {"value": ls, "unit": "px"}}}
    files["typography.json"] = {"typography": typo, "font": {
        k: {"$type": "fontFamily", "$value": v} for k, v in d["fonts"].items()}}
    dim = {"space": {k: {"$type": "dimension", "$value": {"value": v, "unit": "px"}} for k, v in SPACE.items()},
           "radius": {k: {"$type": "dimension", "$value": {"value": v, "unit": "px"}} for k, v in d["radius"].items()},
           "size": {k: {"$type": "dimension", "$value": {"value": v, "unit": "px"}} for k, v in d["size"].items()}}
    files["dimension.json"] = dim
    v2 = d.get("v2")
    if v2:
        typo2 = {}
        for name, (fam, style, size, lh, ls) in v2["type"].items():
            weight = {"Regular": 400, "Medium": 500, "Semi Bold": 600, "Bold": 700}[style]
            typo2[name] = {"$type": "typography", "$value": {
                "fontFamily": d["fonts"][fam], "fontWeight": weight,
                "fontSize": {"value": size, "unit": "px"}, "lineHeight": round(lh / size, 4),
                "letterSpacing": {"value": ls, "unit": "px"}}}
        files["typography.v2.json"] = {"$description": "Version 2 additions to typography.json (EPIC-030)", "typography": typo2}
        files["dimension.v2.json"] = {"$description": "Version 2 additions to dimension.json (EPIC-030)", "size": {
            k: {"$type": "dimension", "$value": {"value": v, "unit": "px"}} for k, v in v2["size"].items()}}
    sh = {}
    for k, s in d["shadow"].items():
        sh[k] = {"$type": "shadow", "$value": {"color": s["color"], "offsetX": {"value": s["x"], "unit": "px"},
                                               "offsetY": {"value": s["y"], "unit": "px"},
                                               "blur": {"value": s["blur"], "unit": "px"},
                                               "spread": {"value": s["spread"], "unit": "px"}}}
    files["shadow.json"] = {"shadow": sh}
    m = d["motion"]
    mot = {"duration": {k: {"$type": "duration", "$value": {"value": v, "unit": "ms"}} for k, v in m["duration"].items()},
           "easing": {}}
    for k, v in m["easing"].items():
        if isinstance(v, list):
            mot["easing"][k] = {"$type": "cubicBezier", "$value": v}
        else:
            mot["easing"][k] = {"$type": "string", "$value": v, "$description": "CSS-style easing keyword; not a DTCG type"}
    mot["focus-scale"] = {"$type": "number", "$value": m["focus-scale"]}
    mot["$description"] = "Reduced motion (OS setting or ui.reduce_motion): every duration resolves to 0 and focus-scale to 1."
    files["motion.json"] = {"motion": mot}
    return files


def main():
    for key in DS:
        os.makedirs(os.path.join(OUT, key), exist_ok=True)
        for fname, data in dtcg(key).items():
            with open(os.path.join(OUT, key, fname), "w", encoding="utf-8", newline="\n") as f:
                json.dump(data, f, indent="\t", ensure_ascii=False)
                f.write("\n")
    worst = []
    for key in DS:
        print(f"== {key}")
        for mode, fg, bg, kind, r, need in contrast_report(key):
            flag = "FAIL" if r < need else "ok"
            if r < need:
                worst.append((key, mode, fg, bg, r, need))
            print(f"{mode:14} {fg:28} on {bg:18} {kind:8} {r:5.2f} need {need} {flag}")
    print("FAILURES:", worst)


if __name__ == "__main__":
    main()
