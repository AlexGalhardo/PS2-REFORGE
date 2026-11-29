"""Launcher model A, Arena: console dashboard, gamepad-first, top tabs and a prompt bar."""
from screens_common import ENGINE_REF, FOCUSED, GAMES, LOG, STAGES, STATE_TONE, kv, row_inst, screen, tile_inst

TABS = ["Library", "Jobs", "Engine", "Settings"]


def shell(b, name, x, active="Library", w=1920, h=1080, tabs=True, prompts=None,
          status=(("Success", "Engine ready"), ("Neutral", "Offline mode on"))):
    s = screen(b, name, w, h, x, 0)
    pad = 96 if w >= 1920 else 48
    top = b.frame(s, "TopBar", layout="horizontal", gap=32, pad=[0, pad, 0, pad], h=88, sh="fill", sv="fixed",
                  cross="center", fill="bg/raised")
    b.text(top, "REFORGEON", "h2", "text/primary", name="Wordmark")
    if tabs:
        tb = b.frame(top, "Tabs", layout="horizontal", gap=8, cross="center")
        b.inst("ButtonPrompt", tb, {"Device": "Gamepad"}, texts={"Glyph": "LB", "Label": ""})
        for t in TABS:
            b.inst("Tab", tb, {"State": "Selected" if t == active else "Default"}, texts={"Label": t})
        b.inst("ButtonPrompt", tb, {"Device": "Gamepad"}, texts={"Glyph": "RB", "Label": ""})
    sp = b.frame(top, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
    st = b.frame(top, "Status", layout="horizontal", gap=12, cross="center")
    for tone, lab in status:
        b.inst("Tag", st, {"Tone": tone}, texts={"Label": lab})
    content = b.frame(s, "Content", layout="vertical", gap=32, pad=[32, pad, 32, pad], sh="fill", sv="fill", clip=True)
    bar = b.frame(s, "PromptBar", layout="horizontal", gap=40, pad=[0, pad, 0, pad], h=64, sh="fill", sv="fixed",
                  cross="center", align="max", fill="bg/raised")
    for g, lab in (prompts or [("A", "Select"), ("B", "Back"), ("X", "Build"), ("Y", "Search"), ("≡", "Menu")]):
        b.inst("ButtonPrompt", bar, {"Device": "Gamepad"}, texts={"Glyph": g, "Label": lab})
    return s, content


def toolbar(b, parent, view, w):
    tb = b.frame(parent, "Toolbar", layout="horizontal", gap=12, sh="fill", cross="center")
    for lab, st in (("All 18", "Selected"), ("Playable 6", "Default"), ("Experimental 4", "Default"),
                    ("Not built 5", "Default"), ("Update available 1", "Default")):
        if w < 1920 and lab.startswith(("Not", "Update")):
            continue
        b.inst("Tab", tb, {"State": st}, texts={"Label": lab})
    b.frame(tb, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
    sf = b.inst("SearchField", tb, {"State": "Default"}, width=360 if w >= 1920 else 260)
    if w < 1920:
        b.override(sf, {"Placeholder": "Search"})
    vt = b.frame(tb, "ViewToggle", layout="horizontal", gap=4, pad=4, radius=999, fill="surface/default")
    b.inst("Tab", vt, {"State": "Selected" if view == "grid" else "Default"}, texts={"Label": "▦ Grid"})
    b.inst("Tab", vt, {"State": "Selected" if view == "list" else "Default"}, texts={"Label": "≣ List"})


def hero(b, parent, idx):
    t, serial, region, gstate, lvl, last, tone = GAMES[idx]
    h = b.frame(parent, "Hero", layout="horizontal", gap=48, sh="fill", cross="center")
    col = b.frame(h, "HeroText", layout="vertical", gap=16, sh="fill")
    b.text(col, "FOCUSED GAME", "caption", "accent/default")
    b.text(col, t, "display")
    meta = b.frame(col, "Meta", layout="horizontal", gap=16, cross="center")
    b.text(meta, f"{serial}  ·  {region}  ·  last played {last}", "body", "text/secondary")
    b.inst("CBadge", meta, {"Level": lvl, "Size": "md"})
    b.inst("Tag", meta, {"Tone": STATE_TONE[gstate]}, texts={"Label": gstate})
    act = b.frame(col, "Actions", layout="horizontal", gap=16)
    b.inst("Button", act, {"Variant": "Primary", "State": "Default"}, texts={"Label": "Play"})
    b.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "Details"})
    card = b.frame(h, "LastBuild", layout="vertical", gap=12, pad=24, w=520, fill="surface/default", radius=20)
    b.text(card, "Last build", "h3")
    kv(b, card, [("Finished", "2026-11-26 21:14"), ("Engine", f"pinned {ENGINE_REF}"),
                 ("Stages", "6 of 6 ok in 6 min 12 s"), ("Size on disk", "412 MB")], key_w=160)


def library_grid(b, x, w=1920, h=1080):
    s, c = shell(b, f"A — Library grid {w}x{h}", x, w=w, h=h)
    if h >= 1080:
        hero(b, c, FOCUSED)
    toolbar(b, c, "grid", w)
    g = b.frame(c, "Grid", layout="horizontal", gap=24, crossGap=32, wrap=True, sh="fill")
    n = 12 if w >= 1920 else 8
    for i in range(n):
        tile_inst(b, g, i, "Focus" if i == FOCUSED else ("Disabled" if GAMES[i][3] == "unsupported" else "Default"))
    return s


def library_list(b, x):
    s, c = shell(b, "A — Library list", x)
    toolbar(b, c, "list", 1920)
    lst = b.frame(c, "List", layout="vertical", gap=8, sh="fill")
    hdr = b.frame(lst, "Header", layout="horizontal", gap=24, pad=[0, 16, 0, 94], sh="fill")
    for lab, fill in (("Title", True), ("State", False), ("Compatibility", False), ("Last played", False)):
        tt = b.text(hdr, lab, "caption", "text/muted")
        if fill:
            b.set(tt, sizingH="fill")
    for i in range(8):
        row_inst(b, lst, i, "Focus" if i == FOCUSED else "Default", sizingH="fill")
    return s


def ladder(b, parent, lvl, big=True):
    reached = int(lvl[1])
    lad = b.frame(parent, "CompatLadder", layout="vertical", gap=12, sh="fill")
    b.text(lad, f"Compatibility: {lvl} reached on engine {ENGINE_REF}", "h3")
    row = b.frame(lad, "Steps", layout="horizontal", gap=8, sh="fill")
    for n in range(1, 10):
        on = n <= reached
        st = b.frame(row, f"Step/C{n}", layout="vertical", gap=4, pad=[10, 12, 10, 12], sh="fill",
                     fill=f"compat/C{n}/bg" if on else "surface/default", radius=12,
                     stroke=None if on else "border/subtle", sw=1)
        col = f"compat/C{n}/fg" if on else "text/muted"
        b.text(st, f"C{n} {'✓' if on else '·'}", "label", col)
        from tokens import LEVEL_NAMES
        b.text(st, LEVEL_NAMES[f"C{n}"], "caption", col, fill_w=True)
    b.text(lad, "Next: C7 needs 30 minutes of gameplay without a crash, with frame time recorded.", "body", "text/secondary")


def detail(b, x):
    t, serial, region, gstate, lvl, last, tone = GAMES[FOCUSED]
    s, c = shell(b, "A — Game detail", x, prompts=[("A", "Play"), ("X", "Build again"), ("Y", "Game settings"), ("B", "Back")])
    top = b.frame(c, "Top", layout="horizontal", gap=56, sh="fill")
    b.set(b.cover(top, 360, 480, mono="03", tone=tone), effects=[b.elev(2)])
    col = b.frame(top, "Info", layout="vertical", gap=20, sh="fill")
    b.text(col, "LIBRARY  ›  GAME TITLE 03", "caption", "text/muted")
    b.text(col, t, "display")
    meta = b.frame(col, "Meta", layout="horizontal", gap=16, cross="center")
    b.text(meta, f"{serial}  ·  {region}  ·  disc version 1.01", "body", "text/secondary")
    b.inst("Tag", meta, {"Tone": "Success"}, texts={"Label": gstate})
    act = b.frame(col, "Actions", layout="horizontal", gap=16)
    b.inst("Button", act, {"Variant": "Primary", "State": "Focus"}, texts={"Label": "Play"})
    b.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "Build again"})
    b.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "Game settings"})
    b.inst("Button", act, {"Variant": "Ghost", "State": "Default"}, texts={"Label": "Remove…"})
    tabs = b.frame(col, "Sections", layout="horizontal", gap=8)
    for i, lab in enumerate(["Overview", "Builds", "Saves", "Patches", "Mods", "Reports"]):
        b.inst("Tab", tabs, {"State": "Selected" if i == 0 else "Default"}, texts={"Label": lab})
    ladder(b, col, lvl)
    cards = b.frame(col, "Cards", layout="horizontal", gap=24, sh="fill")
    for title, rows in (("Last build", [("Finished", "2026-11-26 21:14"), ("Result", "6 of 6 stages ok"), ("Took", "6 min 12 s")]),
                        ("Builds", [("Active", "build 2 of 2"), ("Disk use", "824 MB total"), ("Engine", f"{ENGINE_REF} (pinned)")]),
                        ("Play time", [("Last played", last), ("Session", "1 h 40 min"), ("Saves", "3 slots")])):
        cd = b.frame(cards, f"Card/{title}", layout="vertical", gap=12, pad=24, sh="fill", fill="surface/default", radius=20)
        b.text(cd, title, "h3")
        kv(b, cd, rows, key_w=120)
    return s


def build_progress(b, x):
    s, c = shell(b, "A — Build progress", x, active="Jobs",
                 prompts=[("A", "Keep in background"), ("X", "Cancel build"), ("Y", "Full log"), ("B", "Back")])
    b.set(c, crossAlign="center")
    card = b.frame(c, "BuildCard", layout="vertical", gap=28, pad=48, w=1400, fill="surface/default", radius=24)
    b.text(card, "BUILDING", "caption", "accent/default")
    b.text(card, "Game Title 03", "h1")
    b.text(card, f"Job started 21:08  ·  elapsed 04:12  ·  engine {ENGINE_REF}  ·  8 parallel jobs", "body", "text/secondary")
    tr = b.frame(card, "StageTracker", layout="horizontal", gap=12, sh="fill")
    for i, (name, st, dur) in enumerate(STAGES, 1):
        fill = {"ok": "status/success", "running": "accent/default", "pending": None}[st]
        stp = b.frame(tr, f"Stage/{name}", layout="vertical", gap=10, pad=20, sh="fill", radius=16,
                      fill="bg/raised", stroke="accent/default" if st == "running" else "border/subtle", sw=2 if st == "running" else 1)
        dot = b.frame(stp, "Dot", layout="horizontal", w=40, h=40, align="center", cross="center", radius=999,
                      fill=fill, stroke="border/strong" if not fill else None, sw=2)
        b.text(dot, {"ok": "✓", "running": "●", "pending": str(i)}[st], "label",
               "text/on-accent" if fill else "text/secondary")
        b.text(stp, f"{i}  {name}", "body-strong", "text/primary" if st != "pending" else "text/secondary")
        b.text(stp, {"ok": f"ok · {dur}", "running": f"running · {dur}", "pending": "waiting"}[st], "caption",
               {"ok": "status/success", "running": "accent/default", "pending": "text/muted"}[st])
    pr = b.frame(card, "Overall", layout="vertical", gap=10, sh="fill")
    row = b.frame(pr, "Label", layout="horizontal", sh="fill")
    b.text(row, "Stage 4 of 6 · explore", "body-strong")
    b.frame(row, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
    b.text(row, "58 %", "body-strong", "accent/default")
    pb = b.inst("ProgressBar", pr, {"Kind": "Determinate"}, sizingH="fill")
    b.override(pb, {"Fill": {"width": int(1304 * 0.58)}})
    log = b.frame(card, "Log", layout="vertical", gap=4, pad=20, sh="fill", fill="bg/base", radius=12)
    for line in LOG:
        b.text(log, line, "mono", "text/secondary")
    act = b.frame(card, "Actions", layout="horizontal", gap=16)
    b.inst("Button", act, {"Variant": "Secondary", "State": "Focus"}, texts={"Label": "Keep in background"})
    b.inst("Button", act, {"Variant": "Danger", "State": "Default"}, texts={"Label": "Cancel build"})
    b.text(act, "Up next: Game Title 04 (queued)", "body", "text/secondary")
    return s


def engine(b, x):
    s, c = shell(b, "A — Engine status", x, active="Engine",
                 prompts=[("A", "Select"), ("X", "Cancel download"), ("B", "Back")],
                 status=(("Info", "Engine preparing"), ("Neutral", "Network on")))
    b.text(c, "Engine", "h1")
    row = b.frame(c, "Columns", layout="horizontal", gap=32, sh="fill")
    left = b.frame(row, "Status", layout="vertical", gap=16, pad=32, w=640, fill="surface/default", radius=20)
    b.text(left, "Status", "h2")
    kv(b, left, [("Engine", "native-recomp"), ("Pinned reference", f"{ENGINE_REF} (release default)"),
                 ("Prepared", "not yet"), ("Toolchain", "downloading"), ("Games to rebuild", "1 update-available")], key_w=220)
    for lab, st, desc in (("Offline mode", "Off", "Forbid every network access"),
                          ("Allow toolchain download", "Focus", "Only the pinned archives, checked by SHA-256")):
        r = b.frame(left, f"Setting/{lab}", layout="horizontal", gap=16, pad=[12, 16, 12, 16], sh="fill", cross="center",
                    radius=12, fill="bg/raised")
        tx = b.frame(r, "Text", layout="vertical", gap=2, sh="fill")
        b.text(tx, lab, "body-strong")
        b.text(tx, desc, "caption", "text/secondary")
        b.inst("Toggle", r, {"State": st})
    right = b.frame(row, "Prepare", layout="vertical", gap=20, pad=32, sh="fill", fill="surface/default", radius=20)
    b.text(right, "Preparing the engine", "h2")
    b.text(right, "Downloading and verifying the pinned toolchain and engine snapshot. Nothing about your games is sent.",
           "body", "text/secondary", fill_w=True)
    for name, done, total, frac, status in (("toolchain archive  1 of 2", "260 MB", "412 MB", 0.63, "downloading"),
                                           ("engine snapshot  2 of 2", "38 MB", "38 MB", 1.0, "verified ✓ SHA-256 matches")):
        a = b.frame(right, f"Artifact/{name}", layout="vertical", gap=8, sh="fill")
        r2 = b.frame(a, "Row", layout="horizontal", sh="fill")
        b.text(r2, name, "body-strong")
        b.frame(r2, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
        b.text(r2, f"{done} of {total} · {status}", "caption", "status/success" if frac == 1 else "text/secondary")
        pb = b.inst("ProgressBar", a, {"Kind": "Determinate"}, sizingH="fill")
        b.override(pb, {"Fill": {"width": int(1000 * frac) if frac < 1 else 4000}})
    act = b.frame(right, "Actions", layout="horizontal", gap=16)
    b.inst("Button", act, {"Variant": "Primary", "State": "Disabled"}, texts={"Label": "Prepare engine"})
    b.inst("Button", act, {"Variant": "Danger", "State": "Default"}, texts={"Label": "Cancel download"})
    return s


def settings(b, x):
    s, c = shell(b, "A — Settings", x, active="Settings", prompts=[("A", "Change"), ("RT", "Next category"), ("B", "Back")])
    row = b.frame(c, "Columns", layout="horizontal", gap=48, sh="fill", sv="fill")
    nav = b.frame(row, "Categories", layout="vertical", gap=8)
    for lab in ["General", "Library folders", "Engine", "Graphics", "Input", "Accessibility", "Network and privacy", "About"]:
        b.inst("NavItem", nav, {"State": "Selected" if lab == "Accessibility" else "Default"},
               texts={"Label": lab, "Glyph": "›", "Count": ""})
    panel = b.frame(row, "Options", layout="vertical", gap=12, sh="fill")
    b.text(panel, "Accessibility", "h1")
    b.text(panel, "Changes apply at once and are stored in config.toml.", "body", "text/secondary")
    opts = [("Theme", "Dark, or high contrast for maximum legibility", "seg", ["Dark", "High contrast"]),
            ("Reduce motion", "Follows the system setting; turns off transitions and focus zoom", "toggle", "On"),
            ("Text size", "Scales every screen up to 200 %", "step", "125 %"),
            ("Button prompts", "Show prompts for the device you used last", "seg", ["Auto", "Keyboard", "Gamepad"]),
            ("Language", "Interface language (ui.language)", "value", "English"),
            ("Screen reader names", "Every control exposes a name and role", "value", "Always on")]
    for i, (lab, desc, kind, val) in enumerate(opts):
        focus = i == 1
        r = b.frame(panel, f"Row/{lab}", layout="horizontal", gap=24, pad=[16, 24, 16, 24], sh="fill", cross="center",
                    radius=16, fill="surface/default" if focus else "bg/raised")
        tx = b.frame(r, "Text", layout="vertical", gap=4, sh="fill")
        b.text(tx, lab, "body-strong")
        b.text(tx, desc, "caption", "text/secondary")
        if kind == "seg":
            sg = b.frame(r, "Segmented", layout="horizontal", gap=4, pad=4, radius=999, fill="bg/base")
            for j, v in enumerate(val):
                b.inst("Tab", sg, {"State": "Selected" if j == 0 else "Default"}, texts={"Label": v})
        elif kind == "toggle":
            b.inst("Toggle", r, {"State": "On"})
        elif kind == "step":
            st = b.frame(r, "Stepper", layout="horizontal", gap=16, cross="center")
            b.inst("Button", st, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "−"})
            b.text(st, val, "body-strong")
            b.inst("Button", st, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "+"})
        else:
            b.text(r, val + "  ›", "body", "text/secondary")
        if focus:
            b.focus(r)
    return s


def first_run(b, x):
    s, c = shell(b, "A — First run", x, tabs=False, prompts=[("A", "Select"), ("B", "Quit")],
                 status=(("Warning", "Engine not prepared"), ("Neutral", "No network used yet")))
    b.set(c, crossAlign="center", mainAlign="center")
    steps = b.frame(c, "Stepper", layout="horizontal", gap=16, cross="center")
    for i, lab in enumerate(["1  Your discs", "2  Folders", "3  Engine download"]):
        b.inst("Tab", steps, {"State": "Selected" if i == 0 else "Disabled"}, texts={"Label": lab})
    b.text(c, "Bring your own discs", "display")
    b.text(c, "REFORGEON turns a disc image you own into a native PC build on this computer. It never downloads games, "
              "BIOS files or cover art, and it never changes your image.", "body", "text/secondary", w=920, textAlign="center")
    drop = b.frame(c, "DropZone", layout="vertical", gap=16, pad=48, w=920, cross="center", radius=24,
                   stroke="border/strong", sw=2, dashes=[10, 8], fill="bg/raised")
    shelf = b.frame(drop, "EmptyShelf", layout="horizontal", gap=24)
    for _ in range(3):
        b.frame(shelf, "Slot", w=120, h=160, radius=12, stroke="border/subtle", sw=2, dashes=[6, 6])
    b.text(drop, "Your library is empty", "h2")
    b.text(drop, "Add an ISO or CHD image, or drop it here. You can also scan a folder.", "body", "text/secondary")
    own = b.frame(c, "Ownership", layout="horizontal", gap=16, cross="center")
    b.inst("Toggle", own, {"State": "On"})
    b.text(own, "I own the discs I add to this library", "body-strong")
    act = b.frame(c, "Actions", layout="horizontal", gap=16)
    b.inst("Button", act, {"Variant": "Primary", "State": "Focus"}, texts={"Label": "Add disc image"})
    b.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "Scan a folder"})
    b.text(c, "Nothing is downloaded until you confirm on step 3.", "caption", "text/muted")
    return s


def build_all(b):
    x = 0
    out = []
    for fn in (library_grid, library_list, detail, build_progress, engine, settings, first_run):
        out.append(fn(b, x))
        x += 2120
    out.append(library_grid(b, x, 1280, 720))
    return out
