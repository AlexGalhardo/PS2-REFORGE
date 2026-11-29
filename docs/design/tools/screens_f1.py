"""In-game F1 settings menu (EPIC-021): three designs over a placeholder game frame.

1 Side panel (design system B, dark), 2 Full overlay (TV mode: design system A sizes),
3 Menu bar + floating windows (design system B, dark, dense)."""

SECTIONS = [("Performance", "◔"), ("Graphics", "▣"), ("Audio", "♪"), ("Controls", "⌨"), ("System", "⏻")]

SUMMARY = {"Performance": "60 fps cap · VSync on", "Graphics": "Borderless · 3× · FSR 1", "Audio": "Master 80 %",
           "Controls": "Gamepad 1 · default", "System": "Resume · quit"}


def rows(section, d=1):
    pos = ["Top left", "Top right", "Bottom left", "Bottom right"]
    if section == "Performance":
        return [
            ("Show FPS counter", "Corner HUD while playing", ("toggle", "On")),
            ("Counter position", None, ("seg", pos if d != 2 else ["↖", "↗", "↙", "↘"], 0 if d == 1 else 1)),
            ("Detail", "FPS only, FPS with frame time, or full", ("seg", ["FPS", "Frame time", "Full"], 1)),
            ("Frame-time graph", "Last 2 s of frames; spikes in amber", ("toggle", "On")),
            ("Maximum FPS (cap)", "Off, 30, 60, 120, 144 or custom", ("select", "60 fps")),
            ("Minimum FPS warning", "The HUD turns amber below this", ("select", "50 fps")),
            ("VSync", None, ("seg", ["Off", "On", "Adaptive"], 1)),
            ("Frame pacing", "Even spacing reduces stutter; low latency trades it for input lag", ("select", "Even (recommended)")),
        ]
    if section == "Graphics":
        return [
            ("Display mode", None, ("seg", ["Fullscreen", "Borderless", "Windowed"], 1)),
            ("Resolution", "Output size of the window", ("select", "1920 × 1080 (native)")),
            ("Internal resolution", "Rendering scale 1× to 8×; applies after a short reload", ("slider", 2 / 7, "3× · 1920 × 1344")),
            ("Aspect ratio", None, ("seg", ["4:3", "16:9", "Stretch"], 0)),
            ("Upscaling filter", "DLSS needs an NVIDIA RTX GPU; not detected on this system", ("select", "FSR 1")),
            ("Texture filtering", None, ("select", "Anisotropic 16×")),
            ("Anti-aliasing", None, ("select", "MSAA 4×")),
        ]
    if section == "Audio":
        return [
            ("Master volume", None, ("slider", 0.8, "80 %")),
            ("Music", None, ("slider", 0.6, "60 %")),
            ("Effects", None, ("slider", 0.9, "90 %")),
            ("Mute when unfocused", "Silence the game when another window is active", ("toggle", "On")),
            ("Latency", "Lower is more responsive; raise it if you hear crackles", ("select", "Normal · 64 ms")),
            ("Output device", None, ("select", "System default (Speakers)")),
        ]
    if section == "Controls":
        return [
            ("Active device", "Prompts follow the device you used last", ("note", "Gamepad 1 · connected")),
            ("Remap controls", "Per-game profile; keyboard and gamepad", ("button", "Remap…")),
            ("Profile", None, ("select", "Default")),
            ("Open this menu (keyboard)", None, ("select", "F1")),
            ("Open this menu (gamepad)", "A chord the game does not use", ("select", "Select + Start (hold)")),
            ("Vibration", None, ("toggle", "On")),
        ]
    return [
        ("Resume", "Or press F1, Esc or gamepad B", ("button-primary", "Resume")),
        ("Save state", "Not supported by this build", ("button-disabled", "Save state")),
        ("Load state", "Not supported by this build", ("button-disabled", "Load state")),
        ("Restart game", "Progress since the last in-game save is lost", ("button", "Restart…")),
        ("Quit to launcher", "Progress since the last in-game save is lost", ("button-danger", "Quit…")),
    ]


def control(b, parent, spec, focus=False):
    kind = spec[0]
    if kind == "toggle":
        return b.inst("Toggle", parent, {"State": "Focus" if focus else spec[1]})
    if kind == "select":
        return b.inst("Select", parent, {"State": "Focus" if focus else "Default"}, texts={"Value": spec[1]})
    if kind == "slider":
        sid = b.inst("Slider", parent, {"State": "Focus" if focus else "Default"}, texts={"Value": spec[2]})
        w = {"a": 360, "b": 220, "c": 220}[b.key]
        kn = {"a": 28, "b": 16, "c": 14}[b.key]
        b.override(sid, {"Fill": {"width": max(int((w - kn) * spec[1]), 1)}})
        return sid
    if kind == "seg":
        sg = b.frame(parent, "Segmented", layout="horizontal", gap=2, pad=2, radius=8 if b.key == "b" else 999,
                     fill="surface/sunken" if b.key == "b" else "bg/base")
        for i, o in enumerate(spec[1]):
            st = "Selected" if i == spec[2] else "Default"
            if focus and i == spec[2]:
                st = "Focus"
            b.inst("Tab", sg, {"State": st}, texts={"Label": o})
        return sg
    if kind == "note":
        return b.inst("Tag", parent, {"Tone": "Success"}, texts={"Label": spec[1]})
    variant, state = {"button": ("Secondary", "Default"), "button-primary": ("Primary", "Default"),
                      "button-disabled": ("Secondary", "Disabled"), "button-danger": ("Danger", "Default")}[kind]
    return b.inst("Button", parent, {"Variant": variant, "State": "Focus" if focus else state}, texts={"Label": spec[1]})


def game_frame(b, s, w, h):
    """Neutral placeholder scene with bright and dark areas (worst case for legibility)."""
    b.rect(s, "Game/Sky", w, h, fills=[{"type": "linearGradient", "stops": ["#9EC3E6", "#F4EFE2"], "from": [0, 0], "to": [0, 1]}], x=0, y=0)
    b.node("ellipse", s, "Game/Sun", width=int(h * 0.3), height=int(h * 0.3), x=int(w * 0.72), y=int(h * 0.06),
           props={"fill": "#FFF8DC"})
    gy = int(h * 0.62)
    b.rect(s, "Game/Ground", w, h - gy, fills=[{"type": "linearGradient", "stops": ["#5E7B45", "#25331C"], "from": [0, 0], "to": [0, 1]}], x=0, y=gy)
    for i, (bx, bw, bh, c) in enumerate(((0.08, 0.10, 0.30, "#7A808A"), (0.20, 0.07, 0.22, "#5F6570"), (0.55, 0.12, 0.36, "#8C929C"),
                                         (0.70, 0.06, 0.18, "#E8E4DA"))):
        b.rect(s, f"Game/Block{i}", int(w * bw), int(h * bh), fill=c, x=int(w * bx), y=gy - int(h * bh))
    b.rect(s, "Game/Figure", int(h * 0.05), int(h * 0.12), fill="#C2413A", radius=int(h * 0.025), x=int(w * 0.44), y=gy - int(h * 0.11))
    b.text(s, "PLACEHOLDER GAME FRAME", "caption", "#14171F", name="Game/Label", x=24, y=h - 32)


def hud(b, s, x, y, warn=False):
    k = b.key
    hd = b.frame(s, "PerfHUD", layout="vertical", gap=6, pad=[10, 14, 10, 14], fill="overlay/hud", radius=8 if k == "b" else 12,
                 x=x, y=y)
    top = b.frame(hd, "Numbers", layout="horizontal", gap=12, cross="center")
    b.text(top, "59.9", "h2" if k == "b" else "h3", "status/warning" if warn else "text/primary", name="FPS")
    b.text(top, "FPS", "label", "text/secondary")
    b.text(top, "16.7 ms", "mono", "text/primary", name="FrameTime")
    g = b.frame(hd, "Graph", layout="horizontal", gap=2, cross="max", h=28, sv="fixed")
    heights = [10, 11, 10, 12, 10, 11, 10, 10, 24, 11, 10, 12, 10, 11, 10, 10, 11, 12, 10, 11, 10, 10, 11, 10, 18, 11, 10, 10, 11, 10]
    for i, hv in enumerate(heights):
        b.rect(g, f"Bar{i}", 4, hv, fill="status/warning" if hv > 16 else "status/success")
    b.text(hd, "1% low 52 · cap 60 · VSync", "caption", "text/secondary", name="Detail")
    return hd


def hint_toast(b, s, x, y):
    t = b.frame(s, "HintToast", layout="horizontal", gap=12, pad=[10, 18, 10, 18], fill="overlay/hud", radius=999,
                cross="center", x=x, y=y)
    b.text(t, "Press", "body", "text/primary")
    b.inst("ButtonPrompt", t, {"Device": "Keyboard"}, texts={"Glyph": "F1", "Label": "for settings"})
    b.text(t, "·", "body", "text/muted")
    b.inst("ButtonPrompt", t, {"Device": "Gamepad"}, texts={"Glyph": "⧉", "Label": "Select + Start"})
    return t


def base(b, name, x, y, w, h, mode=None):
    s = b.frame(None, name, w=w, h=h, sh="fixed", sv="fixed", clip=True, x=x, y=y, fill="bg/base")
    if mode:
        b.rc("variable.setMode", {"ids": [s], "collection": "color", "mode": mode})
    game_frame(b, s, w, h)
    return s


# ---------------------------------------------------------------- design 1: side panel
def d1(b, name, x, section, w=1920, h=1080, focus_row=None, mode="dark"):
    s = base(b, name, x, 0, w, h, mode)
    pw = 760 if w >= 1920 else 600
    b.rect(s, "Scrim", w, h, fills=[{"type": "linearGradient", "stops": ["#0B0D1233", "#0B0D12A3"], "from": [0, 0], "to": [1, 0]}], x=0, y=0)
    if section == "Performance":
        hud(b, s, 24, 24)
    p = b.frame(s, "SidePanel", layout="horizontal", w=pw, h=h, sh="fixed", sv="fixed", fill="overlay/panel", x=w - pw, y=0,
                stroke="border/subtle", sw=1, effects=[{"type": "backgroundBlur", "radius": 24}])
    rail = b.frame(p, "Rail", layout="vertical", gap=4, pad=[24, 12, 24, 12], w=210 if w >= 1920 else 180, sh="fixed", sv="fill",
                   stroke="border/subtle", sw=1)
    b.inst("Tag", rail, {"Tone": "Info"}, texts={"Label": "Paused"})
    b.frame(rail, "Gap", h=12, w=1, layout="vertical")
    for sec, g in SECTIONS:
        b.inst("NavItem", rail, {"State": "Selected" if sec == section else "Default"}, texts={"Label": sec, "Glyph": g, "Count": ""},
               sizingH="fill")
    b.frame(rail, "Spacer", w=1, sv="fill", layout="vertical")
    b.inst("ButtonPrompt", rail, {"Device": "Keyboard" if focus_row is None else "Gamepad"},
           texts={"Glyph": "F1" if focus_row is None else "B", "Label": "Resume"})
    b.inst("ButtonPrompt", rail, {"Device": "Keyboard" if focus_row is None else "Gamepad"},
           texts={"Glyph": "Tab" if focus_row is None else "RB", "Label": "Section"})
    c = b.frame(p, "Content", layout="vertical", gap=4, pad=[24, 28, 24, 28], sh="fill", sv="fill", clip=True)
    b.text(c, section, "h1")
    b.text(c, "Game Title 03 · changes apply immediately; ↺ restores defaults", "caption", "text/secondary")
    b.frame(c, "Gap", h=8, w=1, layout="vertical")
    outer = c
    # Rows scroll inside the panel; header and footer stay fixed.
    c = b.frame(outer, "Scroll", layout="vertical", gap=4, sh="fill", sv="fill", clip=True)
    for i, (lab, desc, spec) in enumerate(rows(section, 1 if w >= 1920 else 2)):
        foc = focus_row == i
        r = b.frame(c, f"Row/{lab}", layout="horizontal", gap=12, pad=[10 if w >= 1920 else 6, 12, 10 if w >= 1920 else 6, 12],
                    sh="fill", cross="center", radius=8, fill="surface/hover" if foc else None)
        tx = b.frame(r, "Text", layout="vertical", gap=2, sh="fill")
        b.text(tx, lab, "body-strong")
        if desc and w >= 1920:
            b.text(tx, desc, "caption", "text/secondary", fill_w=True)
        control(b, r, spec, focus=foc)
        if foc and section == "Graphics":
            lb = b.frame(c, "Listbox", layout="vertical", gap=2, pad=6, sh="fill", radius=8, fill="surface/default",
                         stroke="accent/default", sw=1)
            for o, st, note in (("None", "Default", ""), ("Bilinear", "Default", ""), ("FSR 1", "Focus", "selected"),
                                ("DLSS", "Disabled", "unavailable: needs an NVIDIA RTX GPU")):
                it = b.frame(lb, f"Option/{o}", layout="horizontal", gap=12, pad=[6, 10, 6, 10], sh="fill", cross="center",
                             radius=6, fill="surface/hover" if st == "Focus" else None)
                tt = b.text(it, o, "body-strong" if st == "Focus" else "body", "text/disabled" if st == "Disabled" else "text/primary")
                b.set(tt, sizingH="fill")
                b.text(it, note, "caption", "text/secondary" if st == "Disabled" else "accent/default")
                if st == "Focus":
                    b.focus(it, on="surface/default")
    if section == "Performance":
        live = b.frame(c, "LiveStats", layout="horizontal", gap=24, pad=12, sh="fill", radius=8, fill="surface/sunken")
        for k_, v_ in (("Now", "59.9 fps"), ("Average", "16.7 ms"), ("1 % low", "52 fps"), ("Dropped", "3 frames")):
            col = b.frame(live, f"Stat/{k_}", layout="vertical", gap=2)
            b.text(col, k_, "caption", "text/secondary")
            b.text(col, v_, "mono")
    c = outer
    if w < 1920:
        b.text(c, "▾ more below", "caption", "text/secondary")
    foot = b.frame(c, "Footer", layout="horizontal", gap=8, sh="fill", align="max")
    b.inst("Button", foot, {"Variant": "Ghost", "State": "Default"}, texts={"Label": "Quit to launcher…"})
    b.inst("Button", foot, {"Variant": "Primary", "State": "Default"}, texts={"Label": "Resume"})
    return s


# ---------------------------------------------------------------- design 2: full overlay (TV)
def d2(b, name, x, section, w=1920, h=1080, focus_row=None, open_list=False):
    s = base(b, name, x, 0, w, h)
    ov = b.frame(s, "Overlay", layout="vertical", gap=24, w=w, h=h, sh="fixed", sv="fixed", fill="overlay/scrim", x=0, y=0,
                 effects=[{"type": "backgroundBlur", "radius": 32}])
    pad = 96 if w >= 1920 else 48
    top = b.frame(ov, "TopBar", layout="horizontal", gap=24, pad=[32, pad, 0, pad], sh="fill", cross="center")
    b.inst("Tag", top, {"Tone": "Info"}, texts={"Label": "Paused"})
    b.text(top, "Game Title 03", "h2")
    b.frame(top, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
    b.text(top, "59.9 fps · 16.7 ms", "mono", "text/secondary")
    tiles = b.frame(ov, "Categories", layout="horizontal", gap=16, pad=[0, pad, 0, pad], sh="fill")
    for sec, g in SECTIONS:
        sel = sec == section
        t = b.frame(tiles, f"Category/{sec}", layout="vertical", gap=6, pad=[16, 20, 16, 20], sh="fill",
                    fill="text/primary" if sel else "overlay/panel", radius=20, stroke=None if sel else "border/subtle", sw=1)
        col = "bg/base" if sel else "text/primary"
        b.text(t, g, "h2", col)
        b.text(t, sec, "h3", col)
        if w >= 1920:
            b.text(t, SUMMARY[sec], "caption", "bg/base" if sel else "text/secondary")
    body = b.frame(ov, "Body", layout="vertical", gap=6, pad=[24, 32, 24, 32], sh="fill", sv="fill", fill="overlay/panel",
                   radius=24, clip=True)
    b.set(ov, paddingLeft=0)
    holder = body
    b.set(body, name="Body")
    for i, (lab, desc, spec) in enumerate(rows(section, 2)):
        foc = focus_row == i
        r = b.frame(holder, f"Row/{lab}", layout="horizontal", gap=24, pad=[8, 20, 8, 20], sh="fill", cross="center", radius=16,
                    fill="surface/default" if foc else None)
        tx = b.frame(r, "Text", layout="vertical", gap=2, sh="fill")
        b.text(tx, lab, "body-strong")
        if desc and w >= 1920:
            b.text(tx, desc, "caption", "text/secondary", fill_w=True)
        control(b, r, spec, focus=foc and not open_list)
        if foc:
            b.focus(r, on="overlay/panel" if False else "bg/base")
    bar = b.frame(ov, "PromptBar", layout="horizontal", gap=36, pad=[0, pad, 0, pad], h=64, sh="fill", sv="fixed",
                  cross="center", align="max", fill="bg/raised")
    for g_, lab_ in (("A", "Select"), ("B", "Resume"), ("LB RB", "Category"), ("Y", "Defaults"), ("≡", "Quit to launcher")):
        b.inst("ButtonPrompt", bar, {"Device": "Gamepad"}, texts={"Glyph": g_, "Label": lab_})
    # Body margins: wrap body in a padded row so it does not touch the edges.
    b.set(body, sizingH="fixed", width=w - 2 * pad)
    b.set(ov, crossAlign="center")
    for fid in (top, tiles, bar):
        b.set(fid, sizingH="fill")
    if open_list:
        lb = b.frame(s, "Listbox", layout="vertical", gap=2, pad=8, w=420, fill="surface/default", radius=16,
                     stroke="accent/default", sw=2, x=w - pad - 32 - 20 - 420, y=640, effects=[b.elev(2)])
        for o, st, note in (("None", "Default", ""), ("Bilinear", "Default", ""), ("FSR 1", "Focus", "✓"),
                            ("DLSS", "Disabled", "needs NVIDIA RTX")):
            it = b.frame(lb, f"Option/{o}", layout="horizontal", gap=12, pad=[12, 16, 12, 16], sh="fill", cross="center",
                         radius=12, fill="surface/hover" if st == "Focus" else None)
            tt = b.text(it, o, "body-strong", "text/disabled" if st == "Disabled" else "text/primary")
            b.set(tt, sizingH="fill")
            b.text(it, note, "caption", "text/disabled" if st == "Disabled" else "accent/default")
            if st == "Focus":
                b.focus(it, on="surface/default")
    return s


# ---------------------------------------------------------------- design 3: menu bar + floating windows
def window(b, s, title, x, y, w, section, focus_row=None, dense=True):
    win = b.frame(s, f"Window/{title}", layout="vertical", gap=0, w=w, sh="fixed", fill="overlay/panel", radius=8,
                  stroke="border/strong", sw=1, x=x, y=y, effects=[{"type": "backgroundBlur", "radius": 16}, b.elev(3)])
    tb = b.frame(win, "TitleBar", layout="horizontal", gap=8, pad=[6, 12, 6, 12], sh="fill", cross="center", fill="surface/sunken",
                 radius=8)
    t = b.text(tb, title, "label")
    b.set(t, sizingH="fill")
    b.text(tb, "↺  ✕", "label", "text/secondary")
    body = b.frame(win, "Body", layout="vertical", gap=0, pad=[6, 12, 10, 12], sh="fill")
    for i, (lab, desc, spec) in enumerate(rows(section, 3)):
        foc = focus_row == i
        r = b.frame(body, f"Row/{lab}", layout="horizontal", gap=10, pad=[5, 6, 5, 6], sh="fill", cross="center", radius=4,
                    fill="surface/hover" if foc else None)
        lt = b.text(r, lab, "body", "text/primary")
        b.set(lt, sizingH="fill")
        if desc and spec[0] in ("select",) and "DLSS" in desc:
            b.text(r, "ⓘ", "body", "text/muted")
        control(b, r, spec, focus=foc)
    return win, body


def d3(b, name, x, section, w=1920, h=1080, focus_row=None, menu_open=True, mode="dark"):
    s = base(b, name, x, 0, w, h, mode)
    b.rect(s, "Scrim", w, h, fill="#0B0D1252", x=0, y=0)
    bar = b.frame(s, "MenuBar", layout="horizontal", gap=4, pad=[0, 12, 0, 12], w=w, h=36, sh="fixed", sv="fixed",
                  cross="center", fill="overlay/panel", x=0, y=0, stroke="border/subtle", sw=1,
                  effects=[{"type": "backgroundBlur", "radius": 16}])
    b.text(bar, "REFORGEON", "label", "accent/default")
    for sec, _ in SECTIONS:
        b.inst("Tab", bar, {"State": "Selected" if (sec == section and menu_open) else "Default"}, texts={"Label": sec})
    b.frame(bar, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
    b.text(bar, "Game Title 03 · paused · 59.9 fps · F1 hide", "caption", "text/secondary")
    hud(b, s, w - 260, 52)
    wx = (560 if w >= 1920 else 440) if menu_open else 120
    win, body = window(b, s, section, wx, 72, 640 if w >= 1920 else 560, section, focus_row)
    if menu_open:
        idx = [n for n, _ in SECTIONS].index(section)
        dd = b.frame(s, "Dropdown", layout="vertical", gap=0, pad=6, w=320, fill="overlay/panel", radius=6, stroke="border/strong",
                     sw=1, x=100 + idx * 104, y=36, effects=[b.elev(3)])
        items = {"Performance": [("☑", "Show FPS counter", "Ctrl F1"), ("", "Position", "▸ Top right"), ("☑", "Frame-time graph", ""),
                                 ("", "Detail", "▸ Frame time"), ("-", "", ""), ("", "Maximum FPS", "▸ 60"),
                                 ("", "VSync", "▸ On"), ("", "Frame pacing", "▸ Even"), ("-", "", ""),
                                 ("", "Performance window…", "")],
                 "Audio": [("", "Master 80 %", ""), ("☐", "Mute all", "Ctrl M"), ("-", "", ""), ("", "Audio window…", "")]}.get(section)
        for i, (chk, lab, sc) in enumerate(items or []):
            if chk == "-":
                b.rect(dd, "Separator", 308, 1, fill="border/subtle")
                continue
            it = b.frame(dd, f"Item/{lab}", layout="horizontal", gap=8, pad=[6, 8, 6, 8], sh="fill", cross="center", radius=4,
                         fill="surface/selected" if i == 0 else None)
            b.text(it, chk or " ", "body", "accent/default", w=16)
            lt = b.text(it, lab, "body")
            b.set(lt, sizingH="fill")
            b.text(it, sc, "caption", "text/secondary")
    if section == "Performance":
        g = b.frame(body, "FrameTimeGraph", layout="horizontal", gap=2, cross="max", pad=[8, 6, 4, 6], sh="fill", h=72, sv="fixed",
                    fill="surface/sunken", radius=4)
        import math
        for i in range(120):
            hv = 22 + int(6 * math.sin(i / 3.0)) + (36 if i in (40, 41, 96) else 0)
            b.rect(g, f"Bar{i}", 3, hv, fill="status/warning" if hv > 40 else "status/success")
        b.text(body, "16.7 ms average · 1 % low 52 fps · 3 dropped · VPS 60", "mono", "text/secondary")
    if section == "Graphics":
        tip = b.frame(s, "Tooltip", layout="vertical", gap=4, pad=[8, 12, 8, 12], w=340, fill="surface/default", radius=6,
                      stroke="border/strong", sw=1, x=wx + 640 + 8, y=320, effects=[b.elev(2)])
        b.text(tip, "DLSS unavailable", "body-strong")
        b.text(tip, "Needs an NVIDIA RTX GPU and driver support; none detected. FSR 1 works on every GPU.", "caption",
               "text/secondary", fill_w=True)
    sb = b.frame(s, "StatusHints", layout="horizontal", gap=20, pad=[6, 12, 6, 12], fill="overlay/hud", radius=6, cross="center",
                 x=12, y=h - 44)
    for g_, lab_ in (("F1", "hide"), ("Alt ←→", "menus"), ("Tab", "next control"), ("Esc", "close window")) if focus_row is None else \
            (("Back", "hide"), ("LB RB", "menus"), ("D-pad", "move"), ("A", "change"), ("B", "close window")):
        b.inst("ButtonPrompt", sb, {"Device": "Keyboard" if focus_row is None else "Gamepad"}, texts={"Glyph": g_, "Label": lab_})
    return s


def hud_screen(b, name, x, corner="tr", w=1920, h=1080, mode=None):
    s = base(b, name, x, 0, w, h, mode)
    pos = {"tl": (24, 24), "tr": (w - 270, 24)}[corner]
    hud(b, s, *pos)
    hint_toast(b, s, w // 2 - 330, h - 120)
    return s


def build_design(b, n):
    x = 0
    step = 2120
    if n == 1:
        d1(b, "F1-1 — Performance", x, "Performance"); x += step
        d1(b, "F1-1 — Graphics (gamepad focus)", x, "Graphics", focus_row=4); x += step
        d1(b, "F1-1 — Audio", x, "Audio"); x += step
        d1(b, "F1-1 — Controls", x, "Controls"); x += step
        d1(b, "F1-1 — System", x, "System"); x += step
        hud_screen(b, "F1-1 — Corner HUD and hint", x, "tl", mode="dark"); x += step
        d1(b, "F1-1 — Performance 1280x720", x, "Performance", 1280, 720)
    elif n == 2:
        d2(b, "F1-2 — Performance", x, "Performance"); x += step
        d2(b, "F1-2 — Graphics (gamepad focus)", x, "Graphics", focus_row=4, open_list=True); x += step
        d2(b, "F1-2 — Audio", x, "Audio"); x += step
        d2(b, "F1-2 — Controls", x, "Controls"); x += step
        d2(b, "F1-2 — System", x, "System", focus_row=0); x += step
        hud_screen(b, "F1-2 — Corner HUD and hint", x, "tr"); x += step
        d2(b, "F1-2 — Performance 1280x720", x, "Performance", 1280, 720)
    else:
        d3(b, "F1-3 — Performance", x, "Performance"); x += step
        d3(b, "F1-3 — Graphics (gamepad focus)", x, "Graphics", focus_row=4, menu_open=False); x += step
        d3(b, "F1-3 — Audio", x, "Audio"); x += step
        d3(b, "F1-3 — Controls", x, "Controls", menu_open=False); x += step
        d3(b, "F1-3 — System", x, "System", menu_open=False); x += step
        hud_screen(b, "F1-3 — Corner HUD and hint", x, "tr", mode="dark"); x += step
        d3(b, "F1-3 — Performance 1280x720", x, "Performance", 1280, 720)
