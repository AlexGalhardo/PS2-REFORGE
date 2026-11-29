"""Launcher model C, Phosphor: technical recompilation studio with a restrained CRT voice.
Keyboard first (function keys, panes), status line on top, key hints at the bottom."""
from screens_common import ENGINE_REF, FOCUSED, GAMES, LOG, STAGES, kv, row_inst, screen, tile_inst  # noqa: F401
from tokens import LEVEL_NAMES

SECTIONS = ["F1 LIBRARY", "F3 JOBS", "F4 ENGINE", "F9 SETTINGS"]


def shell(b, name, x, active="F1 LIBRARY", w=1920, h=1080, hints=None, status=None):  # noqa: PLR0913
    s = screen(b, name, w, h, x, 0)
    top = b.frame(s, "StatusLine", layout="horizontal", gap=24, pad=[0, 24, 0, 24], h=36, sh="fill", sv="fixed",
                  cross="center", fill="surface/default", stroke="border/subtle", sw=1)
    b.text(top, "REFORGEON 0.2", "label", "accent/default")
    for sec in SECTIONS:
        sel = sec == active
        t = b.frame(top, f"Section/{sec}", layout="horizontal", pad=[2, 8, 2, 8], fill="accent/default" if sel else None)
        b.text(t, sec, "label", "text/on-accent" if sel else "text/secondary")
    b.frame(top, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
    for lab, tok in (status or [(f"ENGINE ready {ENGINE_REF}", "status/success"), ("NET offline", "text/secondary"),
                                ("JOBS 1 running", "status/info")]):
        b.text(top, lab, "label", tok)
    body = b.frame(s, "Body", layout="horizontal", gap=0, sh="fill", sv="fill", clip=True)
    bot = b.frame(s, "KeyHints", layout="horizontal", gap=28, pad=[0, 24, 0, 24], h=36, sh="fill", sv="fixed",
                  cross="center", fill="surface/default", stroke="border/subtle", sw=1)
    if hints is None and w < 1920:
        hints = [("Enter", "open"), ("F2", "search"), ("F5", "build"), ("F6", "run"), ("Esc", "back")]
    for k, lab in (hints or [("Enter", "open"), ("F2", "search"), ("F5", "build"), ("F6", "run"), ("F7", "report"),
                             ("Tab", "next pane"), ("G", "grid/list"), ("Esc", "back")]):
        b.inst("ButtonPrompt", bot, {"Device": "Keyboard"}, texts={"Glyph": k, "Label": lab})
    b.frame(bot, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
    if w >= 1920:
        b.text(bot, "gamepad: A open · B back · X build · Y search", "label", "text/muted")
    return s, body


def pane(b, parent, title, w=None, fill=False, focused=False, pad=20, gap=12):
    p = b.frame(parent, f"Pane/{title}", layout="vertical", gap=gap, pad=pad, w=w, sh="fill" if fill or not w else "fixed",
                sv="fill", stroke="accent/default" if focused else "border/subtle", sw=1)
    hdr = b.frame(p, "PaneTitle", layout="horizontal", gap=8, sh="fill", cross="center")
    b.text(hdr, ("▌ " if focused else "  ") + title.upper(), "h3", "accent/default" if focused else "text/secondary")
    return p, hdr


def filter_bar(b, parent, view, compact=False):
    fb = b.frame(parent, "FilterBar", layout="horizontal", gap=12, sh="fill", cross="center")
    b.inst("SearchField", fb, {"State": "Filled"}, texts={"Placeholder": "title"}, width=320)
    b.text(fb, "state=any  level>=C0  region=any  sort=title" if not compact else "3 filters", "mono", "text/secondary")
    b.frame(fb, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
    for lab in ("LIST", "GRID"):
        b.inst("Tab", fb, {"State": "Selected" if lab.lower() == view else "Default"}, texts={"Label": lab})


def inspector(b, parent, idx, compact=False):
    t, serial, region, gstate, lvl, last, tone = GAMES[idx]
    p, _ = pane(b, parent, "Inspector", fill=True)
    top = b.frame(p, "Top", layout="horizontal", gap=20, sh="fill")
    if not compact:
        b.cover(top, 150, 200, mono=t[-2:], tone=tone)
    col = b.frame(top, "Id", layout="vertical", gap=8, sh="fill")
    b.text(col, t.upper(), "h1" if not compact else "h2")
    b.inst("CBadge", col, {"Level": lvl, "Size": "md" if not compact else "sm"})
    b.text(col, f"state {gstate}", "mono", "text/secondary")
    kv(b, p, [("SERIAL", serial), ("REGION", region), ("DISC VERSION", "1.01"), ("LAST BUILD", "2026-11-26 21:14 ok 6/6"),
              ("ENGINE", f"{ENGINE_REF} pinned"), ("LAST PLAYED", last), ("BUILDS", "2 (824 MB)")],
       key_w=170 if not compact else 120, key_style="label", val_style="mono")
    act = b.frame(p, "Actions", layout="horizontal" if not compact else "vertical", gap=12)
    b.inst("Button", act, {"Variant": "Primary", "State": "Default"}, texts={"Label": "F6 RUN"})
    b.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "F5 REBUILD"})
    b.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "F7 REPORT"})
    return p


def library_list(b, x):
    s, body = shell(b, "C — Library list", x)
    left, hdr = pane(b, body, "Library 18", w=1180, focused=True)
    filter_bar(b, left, "list")
    head = b.frame(left, "Header", layout="horizontal", gap=16, pad=[0, 16, 0, 16], sh="fill")
    for lab, fill in (("  TITLE", True), ("SERIAL", False), ("REGION", False), ("STATE", False), ("LEVEL", False), ("PLAYED", False)):
        tt = b.text(head, lab, "label", "text/muted")
        if fill:
            b.set(tt, sizingH="fill")
    for i in range(18):
        row_inst(b, left, i, "Focus" if i == FOCUSED else "Default", sizingH="fill")
    inspector(b, body, FOCUSED)
    return s


def library_grid(b, x, w=1920, h=1080, name="C — Library grid"):
    s, body = shell(b, name, x, w=w, h=h)
    left, _ = pane(b, body, "Library 18", w=1180 if w >= 1920 else 800, focused=True)
    filter_bar(b, left, "grid", compact=w < 1920)
    g = b.frame(left, "Grid", layout="horizontal", gap=16, crossGap=16, wrap=True, sh="fill")
    for i in range(10 if w >= 1920 else 8):
        tile_inst(b, g, i, "Focus" if i == FOCUSED else "Default")
    inspector(b, body, FOCUSED, compact=w < 1920)
    return s


def detail(b, x):
    t, serial, region, gstate, lvl, last, tone = GAMES[FOCUSED]
    s, body = shell(b, "C — Game detail", x, hints=[("F6", "run"), ("F5", "rebuild"), ("F7", "report"), ("F8", "game settings"),
                                                   ("Tab", "next pane"), ("Esc", "back to library")])
    left, _ = pane(b, body, f"{t} · {serial}", w=980, focused=True)
    head = b.frame(left, "Head", layout="horizontal", gap=24, sh="fill")
    b.cover(head, 180, 240, mono="03", tone=tone)
    col = b.frame(head, "Id", layout="vertical", gap=10, sh="fill")
    b.text(col, t.upper(), "display")
    b.text(col, f"{serial}  {region}  v1.01  state {gstate}", "mono", "text/secondary")
    b.inst("CBadge", col, {"Level": lvl, "Size": "md"})
    act = b.frame(col, "Actions", layout="horizontal", gap=12)
    b.inst("Button", act, {"Variant": "Primary", "State": "Focus"}, texts={"Label": "F6 RUN"})
    b.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "F5 REBUILD"})
    b.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "F7 REPORT"})
    b.inst("Button", act, {"Variant": "Ghost", "State": "Default"}, texts={"Label": "DEL REMOVE"})
    b.text(left, "COMPATIBILITY LADDER", "h3", "text/secondary")
    ev = {"C1": "identity.json", "C2": "analysis.json", "C3": "build-manifest.json 6/6", "C4": "first frame, exit 0",
          "C5": "menu input recording", "C6": "confirmed 2026-11-26", "C7": "needs 30 min run + frame times",
          "C8": "needs campaign completion", "C9": "needs per-game criteria"}
    for n in range(1, 10):
        lv = f"C{n}"
        r = b.frame(left, f"Ladder/{lv}", layout="horizontal", gap=16, sh="fill", cross="center")
        done = n <= int(lvl[1])
        b.text(r, "[x]" if done else "[ ]", "mono", "status/success" if done else "text/muted")
        b.inst("CBadge", r, {"Level": lv, "Size": "sm"})
        b.text(r, LEVEL_NAMES[lv].ljust(22), "mono", "text/primary" if done else "text/muted", w=260)
        b.text(r, ev[lv], "mono", "text/secondary" if done else "text/muted")
    right = b.frame(body, "Right", layout="vertical", sh="fill", sv="fill")
    p, _ = pane(b, right, "Builds")
    b.set(p, sizingV="hug")
    for i, (bid, when, res, size, active) in enumerate((("build-02", "2026-11-26 21:14", "ok 6/6", "412 MB", True),
                                                       ("build-01", "2026-11-20 18:02", "ok 6/6", "412 MB", False))):
        r = b.frame(p, f"Build/{bid}", layout="horizontal", gap=16, sh="fill")
        b.text(r, ("* " if active else "  ") + bid, "mono", "accent/default" if active else "text/primary", w=140)
        b.text(r, f"{when}  {res}  {ENGINE_REF}  {size}", "mono", "text/secondary")
    b.text(p, "* active build · Enter switch · Del delete inactive", "label", "text/muted")
    p2, _ = pane(b, right, "Sections")
    b.set(p2, sizingV="hug")
    for lab, val in (("SAVES", "3 slots, last 2 days ago"), ("PATCHES", "none"), ("MODS", "none"),
                     ("REPORTS", "4, latest C6 on 2026-11-26"), ("SETTINGS", "2 per-game overrides")):
        r = b.frame(p2, f"Sec/{lab}", layout="horizontal", gap=16, sh="fill")
        b.text(r, lab, "label", "text/secondary", w=140)
        b.text(r, val, "mono")
    p3, _ = pane(b, right, "Last run")
    kv(b, p3, [("EXIT", "0 after 1 h 40 min"), ("FRAME TIME", "mean 16.6 ms  p95 18.1  p99 22.4"), ("LOG", "logs/run-0412.txt")],
       key_w=170, key_style="label", val_style="mono")
    return s


def build_progress(b, x):
    s, body = shell(b, "C — Build progress", x, active="F3 JOBS",
                    hints=[("Ctrl C", "cancel build"), ("B", "background"), ("L", "follow log"), ("Esc", "back")])
    left, _ = pane(b, body, "Build · Game Title 03", w=760, focused=True)
    b.text(left, f"job-01J8…  started 21:08  elapsed 04:12\nengine {ENGINE_REF}  jobs 8", "mono", "text/secondary")
    for i, (nm, st, dur) in enumerate(STAGES, 1):
        r = b.frame(left, f"Stage/{nm}", layout="horizontal", gap=16, pad=[8, 12, 8, 12], sh="fill", cross="center",
                    fill="surface/hover" if st == "running" else None,
                    stroke="accent/default" if st == "running" else None, sw=1)
        b.text(r, {"ok": "[ OK ]", "running": "[ .. ]", "pending": "[    ]"}[st], "mono",
               {"ok": "status/success", "running": "accent/default", "pending": "text/muted"}[st])
        n = b.text(r, f"{i}/6 {nm}", "mono", "text/primary" if st != "pending" else "text/muted")
        b.set(n, sizingH="fill")
        b.text(r, dur, "mono", "text/secondary")
    b.text(left, "OVERALL", "h3", "text/secondary")
    row = b.frame(left, "Overall", layout="horizontal", gap=12, sh="fill", cross="center")
    pb = b.inst("ProgressBar", row, {"Kind": "Determinate"}, sizingH="fill")
    b.override(pb, {"Fill": {"width": 360}})
    b.text(row, "58%", "mono", "accent/default")
    b.text(left, "▮▮▮▮▮▮▮▮▮▮▮▮▮▮▯▯▯▯▯▯▯▯▯▯  stage 4/6 explore", "mono", "accent/default")
    act = b.frame(left, "Actions", layout="horizontal", gap=12)
    b.inst("Button", act, {"Variant": "Secondary", "State": "Focus"}, texts={"Label": "B BACKGROUND"})
    b.inst("Button", act, {"Variant": "Danger", "State": "Default"}, texts={"Label": "CTRL C CANCEL"})
    right, hdr = pane(b, body, "Log · following", fill=True, gap=2)
    b.set(right, fill={"$var": "bg/base"})
    lines = LOG + ["[engine] explore: queue 1 842 functions, 214 jump tables resolved",
                   "[engine] explore: 63 % of discovered functions visited",
                   "[reforgeon] memory 1.9 GiB of 32 GiB, cores 8 busy",
                   "[engine] explore: indirect call targets refined (pass 2)",
                   "[engine] explore: 64 % of discovered functions visited",
                   "[engine] explore: 66 % …"]
    for i, line in enumerate(lines):
        b.text(right, f"{i + 1:04d}  {line}", "mono", "text/secondary" if i < len(lines) - 1 else "accent/default")
    b.text(right, "█", "mono", "accent/default", name="Cursor")
    return s


def engine(b, x):
    s, body = shell(b, "C — Engine status", x, active="F4 ENGINE", status=[("ENGINE preparing", "status/warning"),
                                                                          ("NET online", "text/secondary"), ("JOBS 1", "status/info")],
                    hints=[("Enter", "prepare"), ("Ctrl C", "cancel"), ("O", "toggle offline"), ("Esc", "back")])
    left, _ = pane(b, body, "Engine", w=760)
    kv(b, left, [("KIND", "native-recomp"), ("REFERENCE", f"{ENGINE_REF} (pinned by release)"), ("PREPARED", "no"),
                 ("TOOLCHAIN", "1/2 verified"), ("LOCATION", "<data>/engine/3f2a9c1/"), ("UPDATE-AVAILABLE", "1 game")],
       key_w=200, key_style="label", val_style="mono")
    b.text(left, "NETWORK", "h3", "text/secondary")
    for lab, st in (("offline mode", "Off"), ("allow toolchain download", "Focus"), ("allow patch lookup", "Disabled")):
        r = b.frame(left, f"Net/{lab}", layout="horizontal", gap=16, sh="fill", cross="center")
        tt = b.text(r, lab, "mono")
        b.set(tt, sizingH="fill")
        b.inst("Toggle", r, {"State": st})
    right, _ = pane(b, body, "Prepare · 2 artifacts", fill=True, focused=True)
    b.text(right, "Fetch the pinned toolchain and engine snapshot, check SHA-256, unpack under the data folder. "
                  "Only these two files are requested; no game data is sent.", "body", "text/secondary", fill_w=True)
    head = b.frame(right, "Head", layout="horizontal", gap=16, sh="fill")
    for lab, w in (("#", 40), ("ARTIFACT", 280), ("SIZE", 200), ("STATE", 260), ("SHA-256", 0)):
        b.text(head, lab, "label", "text/muted", w=w or None)
    for i, (nm, size, state, sha, frac) in enumerate((("toolchain-archive", "260/412 MB", "downloading 12.4 MB/s", "pending", 0.63),
                                                     ("engine-snapshot", "38/38 MB", "verified", "match", 1.0)), 1):
        r = b.frame(right, f"Artifact/{nm}", layout="vertical", gap=6, sh="fill")
        rr = b.frame(r, "Row", layout="horizontal", gap=16, sh="fill")
        for v, w, tok in ((str(i), 40, "text/secondary"), (nm, 280, "text/primary"), (size, 200, "text/secondary"),
                          (state, 260, "status/success" if frac == 1 else "accent/default"),
                          (sha, 0, "status/success" if sha == "match" else "text/muted")):
            b.text(rr, v, "mono", tok, w=w or None)
        pb = b.inst("ProgressBar", r, {"Kind": "Determinate"}, sizingH="fill")
        b.override(pb, {"Fill": {"width": int(1000 * frac) if frac < 1 else 4000}})
    act = b.frame(right, "Actions", layout="horizontal", gap=12)
    b.inst("Button", act, {"Variant": "Secondary", "State": "Focus"}, texts={"Label": "P PAUSE"})
    b.inst("Button", act, {"Variant": "Danger", "State": "Default"}, texts={"Label": "CTRL C CANCEL"})
    return s


def settings(b, x):
    s, body = shell(b, "C — Settings", x, active="F9 SETTINGS",
                    hints=[("↑↓", "move"), ("Enter", "edit"), ("Space", "toggle"), ("R", "reset to default"), ("Esc", "back")])
    left, _ = pane(b, body, "Categories", w=320)
    for lab in ["general", "library", "engine", "graphics", "input", "accessibility", "network", "about"]:
        b.inst("NavItem", left, {"State": "Selected" if lab == "general" else "Default"},
               texts={"Label": lab.upper(), "Count": ""}, sizingH="fill")
    right, _ = pane(b, body, "config.toml · global", fill=True, focused=True, gap=4)
    head = b.frame(right, "Head", layout="horizontal", gap=16, pad=[8, 12, 8, 12], sh="fill")
    for lab, w in (("KEY", 380), ("VALUE", 420), ("SCOPE", 200), ("NOTE", 0)):
        b.text(head, lab, "label", "text/muted", w=w or None)
    rows = [("ui.theme", "dark", "global", "dark · high-contrast"), ("ui.language", "en", "global", ""),
            ("ui.reduce_motion", "system", "global", "planned key"), ("ui.text_scale", "100 %", "global", "planned key"),
            ("paths.library_dirs", "[D:\\Discs]", "global", "read-only use"), ("engine.jobs", "0 (auto = 8)", "global", ""),
            ("network.allow_toolchain_download", "true", "global", ""), ("network.allow_patch_lookup", "false", "global + game", "sends serial + CRC"),
            ("run.scale", "1", "global + game", ""), ("run.fullscreen", "false", "global + game", "not applied by engine yet"),
            ("run.backend", "auto", "global + game", "not applied by engine yet")]
    for i, (k, v, sc, note) in enumerate(rows):
        focus = i == 2
        r = b.frame(right, f"Key/{k}", layout="horizontal", gap=16, pad=[8, 12, 8, 12], sh="fill", cross="center",
                    fill="accent/default" if focus else None)
        tok = "text/on-accent" if focus else "text/primary"
        b.text(r, ("▶ " if focus else "  ") + k, "mono", tok, w=380)
        b.text(r, v, "mono", tok if focus else "accent/default", w=420)
        b.text(r, sc, "mono", tok if focus else "text/secondary", w=200)
        b.text(r, note, "mono", tok if focus else "text/muted")
        if focus:
            b.focus(r)
    b.text(right, "Values are validated on save; an invalid value shows RF-CFG-002 inline and is not written.", "caption",
           "text/secondary")
    return s


def first_run(b, x):
    s, body = shell(b, "C — First run", x, active="F1 LIBRARY", status=[("ENGINE not prepared", "status/warning"),
                                                                          ("NET unused", "text/secondary")],
                    hints=[("↑↓", "move"), ("Enter", "select"), ("Space", "check"), ("Esc", "quit")])
    b.set(body, mainAlign="center", crossAlign="center")
    p, _ = pane(b, body, "First run · 1/3", w=920, focused=True, pad=32, gap=16)
    b.set(p, sizingV="hug")
    b.text(p, "LIBRARY EMPTY.", "display", "accent/default")
    b.text(p, "REFORGEON builds a native PC version of a disc image you own, on this computer.\n"
              "It never downloads games, BIOS files or cover art, and never modifies your image.", "body", "text/secondary", fill_w=True)
    steps = [("[x]", "I own the discs I add", "text/primary"), ("[ ]", "Choose data folder   C:\\Users\\you\\AppData\\Local\\reforgeon", "text/primary"),
             ("[ ]", "Choose library folder (optional)", "text/primary"),
             ("[ ]", "Allow engine download (asked on step 3, nothing fetched before)", "text/muted")]
    for mark, lab, tok in steps:
        r = b.frame(p, f"Check/{lab[:20]}", layout="horizontal", gap=12, sh="fill")
        b.text(r, mark, "mono", "status/success" if mark == "[x]" else "text/secondary")
        b.text(r, lab, "mono", tok)
    drop = b.frame(p, "DropZone", layout="vertical", gap=8, pad=28, sh="fill", cross="center",
                   stroke="border/strong", sw=1, dashes=[4, 4])
    b.text(drop, "> drop an ISO or CHD image here_", "mono", "text/primary")
    b.text(drop, "or press Enter to choose a file, S to scan a folder", "caption", "text/secondary")
    act = b.frame(p, "Actions", layout="horizontal", gap=12)
    b.inst("Button", act, {"Variant": "Primary", "State": "Focus"}, texts={"Label": "ENTER ADD DISC IMAGE"})
    b.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "S SCAN FOLDER"})
    return s


def build_all(b):
    x = 0
    for fn in (library_list, library_grid, detail, build_progress, engine, settings, first_run):
        fn(b, x)
        x += 2120
    library_grid(b, x, 1280, 720, name="C — Library grid 1280x720")
