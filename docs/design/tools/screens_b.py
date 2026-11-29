"""Launcher model B, Shelf: clean desktop library, sidebar + toolbar, mouse and keyboard first,
fully keyboard and gamepad navigable, light and dark."""
from screens_common import ENGINE_REF, FOCUSED, GAMES, LOG, STAGES, STATE_TONE, kv, row_inst, screen, tile_inst
from tokens import LEVEL_NAMES

NAV = [("Library", "▦", "18"), ("Jobs", "◷", "1"), ("Engine", "⚙", "ready"), ("Settings", "☰", "")]


def shell(b, name, x, y=0, active="Library", w=1920, h=1080, filters=True, count="18", title="Library",
          tray=True, engine_label="ready", offline="On", jobs="1"):
    s = screen(b, name, w, h, x, y, layout="horizontal")
    side = b.frame(s, "Sidebar", layout="vertical", gap=4, pad=[20, 12, 20, 12], w=248 if w >= 1920 else 216, sh="fixed",
                   sv="fill", fill="bg/raised", stroke="border/subtle", sw=1)
    b.text(side, "REFORGEON", "h2", name="Wordmark")
    b.frame(side, "Gap", h=12, w=1, layout="vertical")
    for lab, g, cnt in NAV:
        cnt = count if lab == "Library" else (engine_label if lab == "Engine" else (jobs if lab == "Jobs" else cnt))
        b.inst("NavItem", side, {"State": "Selected" if lab == active else "Default"},
               texts={"Label": lab, "Glyph": g, "Count": cnt}, sizingH="fill")
    if filters:
        b.frame(side, "Gap", h=16, w=1, layout="vertical")
        b.text(side, "FILTERS", "caption", "text/muted")
        for grp, items in (("State", ["☑ playable  6", "☑ experimental  4", "☑ built  2", "☐ imported  3", "☐ build-failed  1"]),
                           ("Compatibility", ["☐ C6–C9  playable", "☐ C4–C5  experimental", "☐ C0–C3  not judged"]),
                           ("Region", ["☐ NTSC-U", "☐ PAL", "☐ NTSC-J"])):
            b.text(side, grp, "label", "text/secondary")
            for it in items:
                r = b.frame(side, f"Filter/{it}", layout="horizontal", pad=[6, 8, 6, 8], sh="fill", radius=6)
                b.text(r, it, "body", "text/primary")
    b.frame(side, "Spacer", w=1, sv="fill", layout="vertical")
    off = b.frame(side, "Offline", layout="horizontal", gap=8, pad=[8, 8, 8, 8], sh="fill", cross="center")
    t = b.text(off, "Offline mode", "body")
    b.set(t, sizingH="fill")
    b.inst("Toggle", off, {"State": offline})
    main = b.frame(s, "Main", layout="vertical", sh="fill", sv="fill")
    tb = b.frame(main, "Toolbar", layout="horizontal", gap=12, pad=[0, 32, 0, 32], h=64, sh="fill", sv="fixed",
                 cross="center", stroke="border/subtle", sw=1)
    b.text(tb, title, "h1")
    content = b.frame(main, "Content", layout="vertical", gap=24, pad=32, sh="fill", sv="fill", clip=True)
    if tray:
        tr = b.frame(main, "JobsTray", layout="horizontal", gap=16, pad=[0, 32, 0, 32], h=52, sh="fill", sv="fixed",
                     cross="center", fill="bg/raised", stroke="border/subtle", sw=1)
        b.inst("Tag", tr, {"Tone": "Info"}, texts={"Label": "building"})
        b.text(tr, "Game Title 03 · stage 4 of 6, explore", "body")
        pb = b.inst("ProgressBar", tr, {"Kind": "Determinate"}, width=280)
        b.override(pb, {"Fill": {"width": 162}})
        b.text(tr, "58 %", "body-strong", "accent/default")
        b.frame(tr, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
        b.inst("Button", tr, {"Variant": "Ghost", "State": "Default"}, texts={"Label": "Show job"})
    return s, tb, content


def library_tools(b, tb, view, w=1920):
    b.text(tb, "18 games", "body", "text/secondary")
    b.frame(tb, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
    sf = b.inst("SearchField", tb, {"State": "Default"}, width=320 if w >= 1920 else 220)
    if w < 1920:
        b.override(sf, {"Placeholder": "Search"})
    b.inst("Button", tb, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "Sort: Name ▾"})
    seg = b.frame(tb, "ViewToggle", layout="horizontal", gap=2, pad=2, radius=8, fill="surface/sunken")
    b.inst("Tab", seg, {"State": "Selected" if view == "grid" else "Default"}, texts={"Label": "▦ Grid"})
    b.inst("Tab", seg, {"State": "Selected" if view == "list" else "Default"}, texts={"Label": "≣ List"})
    b.inst("Button", tb, {"Variant": "Primary", "State": "Default"}, texts={"Label": "+ Add disc"})


def library_grid(b, x, y=0, w=1920, h=1080, name="B — Library grid", mode=None):
    s, tb, c = shell(b, name, x, y, w=w, h=h, filters=w >= 1920)
    if mode:
        b.rc("variable.setMode", {"ids": [s], "collection": "color", "mode": mode})
    library_tools(b, tb, "grid", w)
    g = b.frame(c, "Grid", layout="horizontal", gap=24, crossGap=24, wrap=True, sh="fill")
    for i in range(18 if w >= 1920 else 8):
        st = "Focus" if i == FOCUSED else ("Hover" if i == 9 else "Default")
        tile_inst(b, g, i, st)
    return s


def library_list(b, x):
    s, tb, c = shell(b, "B — Library list", x)
    library_tools(b, tb, "list")
    tbl = b.frame(c, "Table", layout="vertical", gap=2, sh="fill")
    hdr = b.frame(tbl, "Header", layout="horizontal", gap=16, pad=[8, 16, 8, 59], sh="fill", stroke="border/subtle", sw=1)
    for lab, fill in (("Title ▲", True), ("Serial", False), ("Region", False), ("State", False), ("Compatibility", False),
                      ("Last played", False)):
        t = b.text(hdr, lab, "label", "text/secondary")
        if fill:
            b.set(t, sizingH="fill")
    for i in range(16):
        st = "Focus" if i == FOCUSED else ("Selected" if i == 5 else "Default")
        row_inst(b, tbl, i, st, sizingH="fill")
    return s


def card(b, parent, title, w=None, fill=True):
    cd = b.frame(parent, f"Card/{title}", layout="vertical", gap=12, pad=20, w=w, sh="fill" if fill and not w else "fixed",
                 fill="surface/default", radius=12, stroke="border/subtle", sw=1)
    b.text(cd, title, "h3")
    return cd


def detail(b, x):
    t, serial, region, gstate, lvl, last, tone = GAMES[FOCUSED]
    s, tb, c = shell(b, "B — Game detail", x, filters=False)
    b.set(tb, name="Toolbar")
    b.override(s, {})
    b.text(tb, "›  Game Title 03", "h1", "text/secondary")
    head = b.frame(c, "Header", layout="horizontal", gap=32, sh="fill")
    b.cover(head, 200, 267, mono="03", tone=tone)
    info = b.frame(head, "Identity", layout="vertical", gap=12, sh="fill")
    b.text(info, t, "display")
    meta = b.frame(info, "Meta", layout="horizontal", gap=12, cross="center")
    b.text(meta, f"{serial} · {region} · disc version 1.01 · last played {last}", "body", "text/secondary")
    tags = b.frame(info, "Tags", layout="horizontal", gap=8)
    b.inst("CBadge", tags, {"Level": lvl, "Size": "md"})
    b.inst("Tag", tags, {"Tone": STATE_TONE[gstate]}, texts={"Label": gstate})
    act = b.frame(info, "Actions", layout="horizontal", gap=8)
    b.inst("Button", act, {"Variant": "Primary", "State": "Focus"}, texts={"Label": "▶ Play"})
    b.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "Build again"})
    b.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "Settings"})
    b.inst("Button", act, {"Variant": "Ghost", "State": "Default"}, texts={"Label": "Remove…"})
    tabs = b.frame(c, "Sections", layout="horizontal", gap=4, sh="fill", stroke="border/subtle", sw=1)
    for i, lab in enumerate(["Overview", "Builds 2", "Saves 3", "Patches 0", "Mods 0", "Reports 4"]):
        b.inst("Tab", tabs, {"State": "Selected" if i == 0 else "Default"}, texts={"Label": lab})
    cols = b.frame(c, "Columns", layout="horizontal", gap=24, sh="fill")
    cl = card(b, cols, "Compatibility")
    b.text(cl, f"Highest confirmed level on engine {ENGINE_REF}. Each level needs the evidence below.", "body", "text/secondary", fill_w=True)
    ev = {"C1": "identity.json", "C2": "analysis.json", "C3": "build-manifest.json, 6 of 6 stages",
          "C4": "first frame reached, exit 0", "C5": "menu input changes frames", "C6": "you confirmed gameplay on 2026-11-26",
          "C7": "30 min stable run with frame times", "C8": "campaign finished", "C9": "per-game criteria"}
    for n in range(1, 10):
        lv = f"C{n}"
        r = b.frame(cl, f"Level/{lv}", layout="horizontal", gap=12, sh="fill", cross="center", pad=[4, 0, 4, 0])
        b.inst("CBadge", r, {"Level": lv, "Size": "sm"})
        nm = b.text(r, LEVEL_NAMES[lv], "body-strong" if n <= 6 else "body", "text/primary" if n <= 6 else "text/muted", w=200)
        e = b.text(r, ("✓ " if n <= 6 else "○ ") + ev[lv], "body", "text/secondary" if n <= 6 else "text/muted")
        b.set(e, sizingH="fill")
    right = b.frame(cols, "Right", layout="vertical", gap=24, w=620, sh="fixed")
    lb = card(b, right, "Last build")
    kv(b, lb, [("Finished", "2026-11-26 21:14 (succeeded)"), ("Engine", f"native-recomp {ENGINE_REF}, pinned"),
               ("Stages", "6 of 6 ok in 6 min 12 s"), ("Size on disk", "412 MB"), ("Active build", "yes, 1 older build (412 MB)")], key_w=140)
    idc = card(b, right, "Identity")
    kv(b, idc, [("Serial", serial), ("Region", region), ("Boot file", "SLUS_000.03"), ("Image", "D:\\Discs\\image-03.iso"),
                ("Image check", "unchanged since import")], key_w=140)
    return s


def build_progress(b, x):
    s, tb, c = shell(b, "B — Build progress", x, active="Jobs", filters=False, title="Jobs", tray=False)
    b.frame(tb, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
    b.inst("Button", tb, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "Clear finished"})
    cols = b.frame(c, "Columns", layout="horizontal", gap=24, sh="fill", sv="fill")
    q = b.frame(cols, "Queue", layout="vertical", gap=8, w=440, sh="fixed")
    for i, (gt, kind, st, tone, sub) in enumerate((("Game Title 03", "build", "running", "Info", "stage 4 of 6 · 58 %"),
                                                   ("Game Title 04", "build", "queued", "Neutral", "waits for the current job"),
                                                   ("Game Title 11", "analyze", "running", "Info", "reading executable"),
                                                   ("Game Title 07", "build", "failed", "Danger", "stage 3 translate · RF-ENGINE-005"),
                                                   ("Game Title 01", "report", "finished", "Success", "C7 recorded"))):
        r = b.frame(q, f"Job/{gt}", layout="vertical", gap=4, pad=[12, 16, 12, 16], sh="fill", radius=8,
                    fill="surface/selected" if i == 0 else "surface/default", stroke="border/subtle", sw=1)
        top = b.frame(r, "Top", layout="horizontal", gap=8, sh="fill", cross="center")
        tt = b.text(top, f"{gt} · {kind}", "body-strong")
        b.set(tt, sizingH="fill")
        b.inst("Tag", top, {"Tone": tone}, texts={"Label": st})
        b.text(r, sub, "caption", "text/secondary")
    d = b.frame(cols, "JobDetail", layout="vertical", gap=20, pad=24, sh="fill", sv="fill", fill="surface/default",
                radius=12, stroke="border/subtle", sw=1)
    b.text(d, "Building Game Title 03", "h1")
    b.text(d, f"Started 21:08 · elapsed 04:12 · engine {ENGINE_REF} · engine.jobs automatic (8)", "body", "text/secondary")
    pr = b.frame(d, "Overall", layout="horizontal", gap=12, sh="fill", cross="center")
    pb = b.inst("ProgressBar", pr, {"Kind": "Determinate"}, sizingH="fill")
    b.override(pb, {"Fill": {"width": 560}})
    b.text(pr, "58 %", "body-strong", "accent/default")
    stg = b.frame(d, "Stages", layout="vertical", gap=0, sh="fill", radius=8, stroke="border/subtle", sw=1)
    for i, (nm, st, dur) in enumerate(STAGES, 1):
        r = b.frame(stg, f"Stage/{nm}", layout="horizontal", gap=12, pad=[10, 16, 10, 16], sh="fill", cross="center",
                    fill="surface/selected" if st == "running" else None)
        b.text(r, {"ok": "✓", "running": "◐", "pending": "○"}[st], "body-strong",
               {"ok": "status/success", "running": "accent/default", "pending": "text/muted"}[st])
        n = b.text(r, f"{i}. {nm}", "body", "text/primary" if st != "pending" else "text/secondary")
        b.set(n, sizingH="fill")
        b.text(r, {"ok": f"ok · {dur}", "running": f"running · {dur}", "pending": "waiting"}[st], "caption", "text/secondary")
    b.text(d, "Log", "h3")
    log = b.frame(d, "Log", layout="vertical", gap=2, pad=16, sh="fill", sv="fill", fill="surface/sunken", radius=8)
    for line in LOG:
        b.text(log, line, "mono", "text/secondary")
    act = b.frame(d, "Actions", layout="horizontal", gap=8, sh="fill", align="max")
    b.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": "Copy log"})
    b.inst("Button", act, {"Variant": "Danger", "State": "Focus"}, texts={"Label": "Cancel build"})
    return s


def engine(b, x):
    s, tb, c = shell(b, "B — Engine status", x, active="Engine", filters=False, title="Engine", tray=False,
                     engine_label="setup", offline="Off")
    b.set(c, maxWidth=1200)
    st = b.frame(c, "Banner", layout="horizontal", gap=12, pad=16, sh="fill", radius=8, fill="surface/default",
                 stroke="status/warning", sw=1, cross="center")
    b.text(st, "!", "h3", "status/warning")
    tx = b.text(st, "The engine is not prepared. Builds start once the pinned toolchain is downloaded and verified.", "body")
    b.set(tx, sizingH="fill")
    cards = b.frame(c, "Cards", layout="horizontal", gap=24, sh="fill")
    for title, rows in (("Engine", [("Kind", "native-recomp"), ("Reference", f"{ENGINE_REF}, pinned by this release"),
                                   ("Prepared", "no")]),
                        ("Toolchain", [("State", "downloading 1 of 2"), ("Verified", "1 of 2 archives"),
                                       ("Location", "<data>/engine/3f2a9c1/")]),
                        ("Network", [("Offline mode", "off"), ("Toolchain download", "allowed"), ("Patch lookup", "off")])):
        cd = card(b, cards, title)
        kv(b, cd, rows, key_w=140)
    prep = card(b, c, "Prepare engine")
    b.text(prep, "Downloads only the pinned archives listed below and checks each SHA-256 before unpacking. No game data leaves this computer.",
           "body", "text/secondary", fill_w=True)
    for name, txt, frac, ok in (("toolchain-archive", "260 MB of 412 MB · 12.4 MB/s", 0.63, False),
                                ("engine-snapshot", "38 MB · verified, SHA-256 matches", 1.0, True)):
        r = b.frame(prep, f"Artifact/{name}", layout="vertical", gap=6, sh="fill")
        top = b.frame(r, "Top", layout="horizontal", sh="fill")
        n = b.text(top, name, "body-strong")
        b.set(n, sizingH="fill")
        b.text(top, txt, "caption", "status/success" if ok else "text/secondary")
        pb = b.inst("ProgressBar", r, {"Kind": "Determinate"}, sizingH="fill")
        b.override(pb, {"Fill": {"width": int(1100 * frac) if frac < 1 else 4000}})
    act = b.frame(prep, "Actions", layout="horizontal", gap=8, sh="fill", align="max")
    b.inst("Button", act, {"Variant": "Secondary", "State": "Focus"}, texts={"Label": "Pause"})
    b.inst("Button", act, {"Variant": "Danger", "State": "Default"}, texts={"Label": "Cancel"})
    return s


def settings(b, x):
    s, tb, c = shell(b, "B — Settings", x, active="Settings", filters=False, title="Settings", tray=False)
    cols = b.frame(c, "Columns", layout="horizontal", gap=32, sh="fill", sv="fill")
    nav = b.frame(cols, "Categories", layout="vertical", gap=2, w=224, sh="fixed")
    for lab in ["General", "Library folders", "Engine", "Graphics", "Input", "Accessibility", "Network and privacy", "About"]:
        b.inst("NavItem", nav, {"State": "Selected" if lab == "General" else "Default"},
               texts={"Label": lab, "Glyph": "", "Count": ""}, sizingH="fill")
    form = b.frame(cols, "Form", layout="vertical", gap=24, w=880, sh="fixed")

    def section(title, rows):
        sec = card(b, form, title)
        for i, (lab, desc, ctrl, val) in enumerate(rows):
            r = b.frame(sec, f"Row/{lab}", layout="horizontal", gap=16, pad=[10, 0, 10, 0], sh="fill", cross="center",
                        stroke="border/subtle" if i else None, sw=1, strokeSides=[1, 0, 0, 0] if i else None)
            tx = b.frame(r, "Text", layout="vertical", gap=2, sh="fill")
            b.text(tx, lab, "body-strong")
            b.text(tx, desc, "caption", "text/secondary")
            if ctrl == "toggle":
                b.inst("Toggle", r, {"State": val})
            elif ctrl == "select":
                b.inst("Button", r, {"Variant": "Secondary", "State": "Focus" if val.endswith("*") else "Default"},
                       texts={"Label": val.rstrip("*") + "  ▾"})
            elif ctrl == "folders":
                fl = b.frame(r, "Folders", layout="vertical", gap=6)
                for p in val:
                    b.text(fl, p, "mono", "text/primary")
                b.inst("Button", fl, {"Variant": "Ghost", "State": "Default"}, texts={"Label": "+ Add folder"})
    section("Appearance", [("Theme", "System follows the OS light or dark setting", "select", "System*"),
                           ("Language", "ui.language", "select", "English"),
                           ("Reduce motion", "Off by default; also follows the OS setting", "toggle", "Off")])
    section("Library", [("Library folders", "Scanned only when you ask; never written to", "folders", ["D:\\Discs", "E:\\Backups\\Discs"]),
                        ("Data folder", "Builds, saves and reports live here", "select", "C:\\Users\\you\\AppData\\Local\\reforgeon")])
    section("Network and privacy", [("Offline mode", "Forbid every network access", "toggle", "On"),
                                    ("Toolchain download", "Allow engine prepare to fetch the pinned archives", "toggle", "Off"),
                                    ("Online patch lookup", "Sends the serial and executable CRC to a third party", "toggle", "Disabled")])
    return s


def first_run(b, x):
    s, tb, c = shell(b, "B — First run", x, filters=False, count="0", tray=False, engine_label="setup", jobs="0")
    b.frame(tb, "Spacer", h=1, sh="fill", sv="fixed", layout="horizontal")
    b.inst("Button", tb, {"Variant": "Primary", "State": "Default"}, texts={"Label": "+ Add disc"})
    b.set(c, crossAlign="center", mainAlign="center")
    w = b.frame(c, "Welcome", layout="vertical", gap=20, pad=40, w=760, fill="surface/default", radius=16,
                stroke="border/subtle", sw=1, effects=[b.elev(3)])
    b.text(w, "STEP 1 OF 3", "caption", "accent/default")
    b.text(w, "Welcome. Your library is empty.", "display", fill_w=True)
    b.text(w, "REFORGEON builds a native PC version of a disc you own, on this computer. It never downloads games, BIOS files or cover art, and it never modifies your disc image.",
           "body", "text/secondary", fill_w=True)
    drop = b.frame(w, "DropZone", layout="vertical", gap=8, pad=32, sh="fill", cross="center", radius=12,
                   stroke="border/strong", sw=1, dashes=[6, 6], fill="surface/sunken")
    b.text(drop, "⤓", "display", "text/muted")
    b.text(drop, "Drop an ISO or CHD image here", "h3")
    b.text(drop, "or choose a file, or scan a folder", "caption", "text/secondary")
    chk = b.frame(w, "Ownership", layout="horizontal", gap=10, cross="center")
    b.text(chk, "☑", "h3", "accent/default")
    b.text(chk, "I own the discs I add", "body-strong")
    kv(b, w, [("Data folder", "C:\\Users\\you\\AppData\\Local\\reforgeon   Change…"), ("Library folder", "none yet   Choose…")], key_w=140)
    act = b.frame(w, "Actions", layout="horizontal", gap=8, sh="fill", align="max")
    b.inst("Button", act, {"Variant": "Ghost", "State": "Default"}, texts={"Label": "Scan a folder"})
    b.inst("Button", act, {"Variant": "Primary", "State": "Focus"}, texts={"Label": "Choose disc image…"})
    b.text(w, "The engine download is asked for on step 3; nothing is fetched before you confirm.", "caption", "text/muted")
    return s


def build_all(b):
    x = 0
    for fn in (library_grid, library_list, detail, build_progress, engine, settings, first_run):
        fn(b, x)
        x += 2120
    library_grid(b, x, 0, name="B — Library grid dark", mode="dark")
    x += 2120
    library_grid(b, x, 0, 1280, 720, name="B — Library grid 1280x720")
