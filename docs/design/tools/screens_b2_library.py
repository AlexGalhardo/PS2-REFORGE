"""Library and game page screens of the REFORGEON launcher (EPIC-030 TASK-595): grid and list with a
console badge and a plain status, the empty and loading states, the game page with its one "Details" control."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from copy_b2 import T  # noqa: E402
from screens_b2_common import FOCUSED, GAMES, GUEST_PS2, card, disclosure, main_area, new_screen, sidebar  # noqa: E402
from tokens import LEVEL_NAMES, SPACE  # noqa: E402

STATUS = {"built": T["status.built"], "imported": T["status.imported"], "building": T["status.building"],
          "failed": T["status.failed"], "checking": T["status.checking"], "unsupported": T["status.unsupported"],
          "update": T["status.update"]}
COUNT = 18
COL_CONSOLE, COL_STATUS, COL_PLAYED = 176, 152, 96


def tile(ctx, parent, idx, state="Default"):
    title, guest, status, tone, last, tint = GAMES[idx]
    iid = ctx.inst("GameTile", parent, {"State": state})
    ctx.b.nested(iid, "Console", {"Guest": guest, "Size": "sm"})
    ctx.b.nested(iid, "Status", {"Tone": tone})
    ctx.b.override(iid, {"Title": title, "Monogram": title[-2:], "Label": STATUS[status],
                         "Cover": {"fills": ctx.b.cover_fills(tint)}})
    return iid


def row(ctx, parent, idx, state="Default"):
    title, guest, status, tone, last, tint = GAMES[idx]
    iid = ctx.inst("ListRow", parent, {"State": state}, sizingH="fill")
    ctx.b.nested(iid, "Console", {"Guest": guest, "Size": "md"})
    ctx.b.nested(iid, "Status", {"Tone": tone})
    ctx.b.override(iid, {"Title": title, "Monogram": title[-2:], "Label": STATUS[status], "LastPlayed": last,
                         "Cover": {"fills": ctx.b.cover_fills(tint)}})
    return iid


def toolbar(ctx, main, title, view="grid", enabled=True):
    tb = ctx.frame(main, "Toolbar", layout="horizontal", gap=SPACE["3"], pad=[0, SPACE["8"], 0, SPACE["8"]], h=64, sh="fill", sv="fixed",
                   cross="center", stroke="border/subtle", sw=1)
    ctx.text(tb, title, "h1", name="Title")
    ctx.frame(tb, "Spacer", layout="horizontal", h=1, sh="fill", sv="fixed")
    ctx.inst("SearchField", tb, {"State": "Default" if enabled else "Disabled"}, width=220 if ctx.small else 280,
             texts={"Placeholder": T["library.search"], "Shortcut": ""})
    ctx.inst("Button", tb, {"Variant": "Secondary", "State": "Default" if enabled else "Disabled"}, texts={"Label": T["library.sort"] + " ▾"})
    seg = ctx.frame(tb, "ViewToggle", layout="horizontal", gap=2, pad=2, radius=8, fill="surface/sunken")
    ctx.inst("Tab", seg, {"State": "Selected" if view == "grid" else "Default"}, texts={"Label": "▦ " + T["library.grid"]})
    ctx.inst("Tab", seg, {"State": "Selected" if view == "list" else "Default"}, texts={"Label": "☰ " + T["library.list"]})
    ctx.inst("Button", tb, {"Variant": "Primary", "State": "Default"}, texts={"Label": T["library.add"]})
    return tb


def console_filter(ctx, parent, count_text):
    f = ctx.frame(parent, "ConsoleFilter", layout="horizontal", gap=SPACE["1"], cross="center", sh="fill")
    for i, label in enumerate((T["library.all"], "PlayStation 2", "PlayStation Portable")):
        ctx.inst("Tab", f, {"State": "Selected" if i == 0 else "Default"}, texts={"Label": label})
    sp = ctx.frame(f, "Spacer", layout="horizontal", h=1, sh="fill", sv="fixed")
    ctx.text(f, count_text, "body", "text/secondary", name="Count")
    return f


def tray(ctx, main):
    tr = ctx.frame(main, "Tray", layout="horizontal", gap=SPACE["4"], pad=[0, SPACE["8"], 0, SPACE["8"]], h=52, sh="fill", sv="fixed",
                   cross="center", fill="bg/raised", stroke="border/subtle", sw=1)
    ctx.inst("Tag", tr, {"Tone": "Info"}, texts={"Label": T["status.building"]})
    t = ctx.text(tr, T["tray.text"], "body", name="Text")
    ctx.b.set(t, sizingH="fill")
    ctx.inst("Button", tr, {"Variant": "Ghost", "State": "Default"}, texts={"Label": T["tray.show"]})


def library(ctx, name, x, view="grid", state="normal", with_tray=False):
    root, win = new_screen(ctx, name, x)
    sidebar(ctx, win, "Library", library_count="0" if state == "empty" else str(COUNT))
    main = main_area(ctx, win)
    toolbar(ctx, main, T["library.title"], view, enabled=state not in ("empty", "loading"))
    content = ctx.frame(main, "Content", layout="vertical", gap=SPACE["4"], pad=[SPACE["4"], SPACE["8"], SPACE["6"], SPACE["8"]],
                        sh="fill", sv="fill", clip=True)
    if state == "empty":
        ctx.b.set(content, crossAlign="center", mainAlign="center")
        box = card(ctx, content, "Empty", pad=SPACE["10"], gap=SPACE["3"], w=ctx.sz("flow-width") - 2 * SPACE["16"])
        ctx.b.set(box, crossAlign="center")
        ctx.text(box, "▦", "display", "text/secondary", name="Glyph")
        ctx.text(box, T["library.empty_title"], "h1", name="Title")
        ctx.text(box, T["library.empty_text"], "lead", "text/secondary", name="Text")
        ctx.inst("ButtonLarge", box, {"Variant": "Primary", "State": "Focus"}, on="surface/default", texts={"Label": T["library.add"]})
    elif state == "loading":
        console_filter(ctx, content, T["library.loading"])
        g = ctx.frame(content, "Skeleton", layout="horizontal", gap=SPACE["6"], wrap=True, sh="fill", crossGap=SPACE["6"])
        for _ in range(7 if not ctx.small else 4):
            s = ctx.frame(g, "SkeletonTile", layout="vertical", gap=SPACE["2"], pad=SPACE["2"])
            ctx.b.rect(s, "Cover", ctx.sz("tile-width"), 245, fill="surface/hover", radius=6)
            ctx.b.rect(s, "Title", 120, 14, fill="surface/hover", radius=4)
            ctx.b.rect(s, "Meta", 80, 12, fill="surface/hover", radius=4)
    else:
        console_filter(ctx, content, T["library.count"].format(n=COUNT))
        if view == "grid":
            g = ctx.frame(content, "Grid", layout="horizontal", gap=SPACE["6"], wrap=True, sh="fill", crossGap=SPACE["4"])
            for i in range(COUNT if not ctx.small else 10):
                tile(ctx, g, i, "Focus" if i == FOCUSED else "Hover" if i == 9 else "Default")
        else:
            tbl = ctx.frame(content, "Table", layout="vertical", gap=2, sh="fill")
            hdr = ctx.frame(tbl, "Header", layout="horizontal", gap=16, pad=[SPACE["2"], 16, SPACE["2"], 59], sh="fill", stroke="border/subtle", sw=1)
            t = ctx.text(hdr, T["library.col_title"] + " ▲", "label", "text/secondary")
            ctx.b.set(t, sizingH="fill")
            for label, w in ((T["library.col_console"], COL_CONSOLE), (T["library.col_status"], COL_STATUS), (T["library.col_played"], COL_PLAYED)):
                ctx.text(hdr, label, "label", "text/secondary", w=w)
            for i in range(COUNT - 2 if not ctx.small else 9):
                row(ctx, tbl, i, "Focus" if i == FOCUSED else "Selected" if i == 5 else "Default")
    if with_tray:
        tray(ctx, main)
    return root


def l01_grid(ctx, name, x):
    return library(ctx, name, x, "grid", with_tray=True)


def l02_list(ctx, name, x):
    return library(ctx, name, x, "list")


def l03_empty(ctx, name, x):
    return library(ctx, name, x, state="empty")


def l04_loading(ctx, name, x):
    return library(ctx, name, x, state="loading")


# -- game page ---------------------------------------------------------------------------------------------------------------------

# A built game has reached C3: the build finished. Whether it starts and plays has not been checked (the note on the page).
REACHED = 3
EVIDENCE = {"C1": "disc identified", "C2": "main program analysed", "C3": "build finished, 6 of 6 steps",
            "C4": "first picture reached", "C5": "menu input changes the picture", "C6": "you confirmed gameplay",
            "C7": "30 minute run, stable", "C8": "campaign finished", "C9": "per-game criteria"}


def game_page(ctx, name, x, details=False):
    title, guest, status, tone, last, tint = GAMES[FOCUSED]
    root, win = new_screen(ctx, name, x)
    sidebar(ctx, win, "Library")
    main = main_area(ctx, win)
    tb = ctx.frame(main, "Toolbar", layout="horizontal", gap=SPACE["3"], pad=[0, SPACE["8"], 0, SPACE["8"]], h=64, sh="fill", sv="fixed",
                   cross="center", stroke="border/subtle", sw=1)
    ctx.inst("Button", tb, {"Variant": "Ghost", "State": "Default"}, texts={"Label": "‹ " + T["game.back"]})
    ctx.text(tb, title, "h1", "text/secondary", name="Title")
    content = ctx.frame(main, "Content", layout="vertical", gap=SPACE["3"] if ctx.small else SPACE["5"], pad=[SPACE["6"], SPACE["8"], SPACE["6"], SPACE["8"]],
                        sh="fill", sv="fill", clip=True)
    head = ctx.frame(content, "Header", layout="horizontal", gap=SPACE["8"], sh="fill")
    ctx.b.cover(head, 120 if ctx.small else 160, 160 if ctx.small else 213, mono=title[-2:], tone=tint)
    info = ctx.frame(head, "Identity", layout="vertical", gap=SPACE["3"], sh="fill")
    ctx.text(info, title, "display", name="Title")
    meta = ctx.frame(info, "Meta", layout="horizontal", gap=SPACE["2"], cross="center")
    ctx.inst("ConsoleBadge", meta, {"Guest": guest, "Size": "md"})
    ctx.inst("Tag", meta, {"Tone": tone}, texts={"Label": STATUS[status]})
    act = ctx.frame(info, "Actions", layout="horizontal", gap=SPACE["3"], cross="center")
    ctx.inst("ButtonLarge", act, {"Variant": "Primary", "State": "Focus"}, texts={"Label": T["game.start"]})
    ctx.inst("ButtonLarge", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": T["game.again"]})
    ctx.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": T["game.folder"]})
    ctx.text(info, T["game.note"], "caption", "text/secondary", name="Note", w=620)
    if not (details and ctx.small):
        last_card = card(ctx, content, "LastBuild", pad=SPACE["4"], gap=SPACE["1"])
        ctx.text(last_card, T["game.last"], "h3", name="Title")
        ctx.text(last_card, T["game.last_text"], "body", "text/secondary", name="Text", fill_w=True)
    row_ = ctx.frame(content, "More", layout="horizontal", gap=SPACE["3"], cross="center", sh="fill")
    disclosure(ctx, row_, details)
    ctx.frame(row_, "Spacer", layout="horizontal", h=1, sh="fill", sv="fixed")
    ctx.inst("Button", row_, {"Variant": "Ghost", "State": "Default"}, texts={"Label": T["game.remove"] + "..."})
    if details:
        tabs = ctx.frame(content, "Sections", layout="horizontal", gap=SPACE["1"], sh="fill", stroke="border/subtle", sw=1)
        for i, key in enumerate(("overview", "builds", "saves", "patches", "mods", "reports")):
            ctx.inst("Tab", tabs, {"State": "Selected" if i == 0 else "Default"}, texts={"Label": T[f"game.tab.{key}"]})
        cols = ctx.frame(content, "Columns", layout="horizontal", gap=SPACE["6"], sh="fill")
        comp = card(ctx, cols, "Compatibility", gap=SPACE["1"], pad=SPACE["4"])
        ctx.text(comp, "Compatibility", "h3", name="Title")
        for n in range(1, 10):
            lv = f"C{n}"
            r = ctx.frame(comp, f"Level/{lv}", layout="horizontal", gap=SPACE["3"], sh="fill", cross="center")
            bw = ctx.frame(r, "BadgeColumn", layout="horizontal", w=64, sh="fixed")
            ctx.inst("CBadge", bw, {"Level": lv, "Size": "sm"})
            nm = ctx.text(r, LEVEL_NAMES[lv], "body-strong" if n <= REACHED else "body", "text/primary" if n <= REACHED else "text/secondary", w=150 if ctx.small else 180)
            e = ctx.text(r, ("✓ " if n <= REACHED else "○ ") + EVIDENCE[lv], "caption", "text/secondary")
            ctx.b.set(e, sizingH="fill")
        right = ctx.frame(cols, "Right", layout="vertical", gap=SPACE["4"], w=400 if ctx.small else 520, sh="fixed")
        ident = card(ctx, right, "Identity", gap=SPACE["2"], pad=SPACE["4"])
        ctx.text(ident, "Identity", "h3", name="Title")
        for k, v in (("Game state", "built"), ("Disc ID", "PS2-00003"), ("Main program", "BOOT-03"), ("Disc image", "Documents\\Discs\\image-03.iso"),
                     ("Build tools", "reference 3f2a9c1")):
            r = ctx.frame(ident, f"KV/{k}", layout="horizontal", gap=SPACE["4"], sh="fill", cross="center")
            ctx.text(r, k, "caption", "text/secondary", w=120)
            ctx.text(r, v, "body", name=f"Value/{k}", fill_w=True)
        tools = ctx.frame(right, "Tools", layout="horizontal", gap=SPACE["3"], sh="fill")
        ctx.inst("Button", tools, {"Variant": "Secondary", "State": "Default"}, texts={"Label": T["game.analyse"]})
        ctx.inst("Button", tools, {"Variant": "Secondary", "State": "Default"}, texts={"Label": T["game.settings"]})
    return root


def l05_game(ctx, name, x):
    return game_page(ctx, name, x, False)


def l06_game_details(ctx, name, x):
    return game_page(ctx, name, x, True)


SCREENS = [
    ("L01", "Library grid", l01_grid),
    ("L02", "Library list", l02_list),
    ("L03", "Library empty", l03_empty),
    ("L04", "Library loading", l04_loading),
    ("L05", "Game page", l05_game),
    ("L06", "Game page with Details", l06_game_details),
]
