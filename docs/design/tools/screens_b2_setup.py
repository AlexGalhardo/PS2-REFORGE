"""Setup screens of the REFORGEON launcher (EPIC-030 TASK-596): the download consent, engine preparation,
the key-file prompt, the reduced settings and the Details entry of the sidebar."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from copy_b2 import T  # noqa: E402
from screens_b2_common import (GUEST_PS2, GUEST_PSP, card, dialog_actions, dialog_panel, flow_content, found_panel,  # noqa: E402
                               main_area, new_screen, notice, overlay, running_step_time, sidebar)
from screens_b2_flow import STEPS, home_screen  # noqa: E402
from tokens import SPACE  # noqa: E402

# Example download list for the consent dialog: ten files whose sizes add up to the 361 MB of the text.
FILES = [("Build tools, part 1", "112 MB", "github.com"), ("Build tools, part 2", "74 MB", "github.com"),
         ("Build tools, part 3", "61 MB", "github.com"), ("Build tools, part 4", "38 MB", "github.com"),
         ("Build tools, part 5", "29 MB", "github.com"), ("Build tools, part 6", "21 MB", "www.python.org"),
         ("Build tools, part 7", "12 MB", "frippery.org"), ("Build tools, part 8", "8 MB", "github.com"),
         ("Build tools, part 9", "4 MB", "github.com"), ("Build tools, part 10", "2 MB", "github.com")]


def background(ctx, name, x, guest=GUEST_PS2):
    root = home_screen(ctx, name, x, disc="found", folder="filled", build="Default", reason=T["build.ready"], tools_ready=False)
    return root


def file_list(ctx, parent):
    """The disclosure content: name, size and host of each file, in a box that scrolls."""
    wrap = ctx.frame(parent, "FileList", layout="horizontal", gap=SPACE["2"], sh="fill", sv="fixed", h=176 if not ctx.small else 112)
    box = ctx.frame(wrap, "Files", layout="vertical", gap=0, sh="fill", sv="fill", clip=True, fill="surface/sunken", radius=8,
                    pad=SPACE["2"])
    for n, size, host in FILES:
        r = ctx.frame(box, f"File/{n}", layout="horizontal", gap=SPACE["3"], pad=[SPACE["1"], SPACE["2"], SPACE["1"], SPACE["2"]],
                      sh="fill", cross="center")
        t = ctx.text(r, n, "body", name="Name")
        ctx.b.set(t, sizingH="fill")
        ctx.text(r, size, "body", "text/secondary", name="Size", w=64)
        ctx.text(r, host, "body", "text/secondary", name="Host", w=128)
    track = ctx.frame(wrap, "ScrollTrack", layout="vertical", w=6, sh="fixed", sv="fill", fill="surface/sunken", radius=3)
    ctx.b.rect(track, "ScrollThumb", 6, 64, fill="border/strong", radius=3)
    return wrap


def e01_consent(ctx, name, x, expanded=False):
    root = background(ctx, name, x)
    ov = overlay(ctx, root)
    d = dialog_panel(ctx, ov, T["consent.title"], "dialog-width-lg")
    ctx.text(d, T["consent.title"], "h2", name="Title")
    ctx.text(d, T["consent.text"], "body", "text/secondary", name="Body", fill_w=True)
    ctx.text(d, T["consent.size"], "body-strong", name="Size", fill_w=True)
    ctx.text(d, T["consent.hosts"], "caption", "text/secondary", name="Hosts", fill_w=True)
    ctx.inst("Disclosure", d, {"State": "Default", "Shown": "Yes" if expanded else "No"}, texts={"Label": T["consent.list"]})
    if expanded:
        file_list(ctx, d)
    dialog_actions(ctx, d, [("Secondary", T["consent.no"], "Default"), ("Primary", T["consent.go"], "Focus")])
    return root


def e02_consent_list(ctx, name, x):
    return e01_consent(ctx, name, x, True)


def e03_preparing(ctx, name, x):
    root, win = new_screen(ctx, name, x)
    sidebar(ctx, win, "Home", tools_ready=False)
    col = flow_content(ctx, main_area(ctx, win))
    ctx.text(col, T["prepare.title"], "display", name="Title", fill_w=True)
    c = card(ctx, col, "Progress", pad=SPACE["6"], gap=SPACE["4"])
    ctx.text(c, T["prepare.line"].format(done=2, total=10, size_done="186 MB", size_total="361 MB"), "lead-strong", name="Line", fill_w=True)
    pb = ctx.inst("ProgressBar", c, {"Kind": "Determinate"}, width=ctx.sz("flow-width") - 2 * SPACE["6"] - 2)
    ctx.b.override(pb, {"Fill": {"width": round((ctx.sz("flow-width") - 2 * SPACE["6"] - 2) * 186 / 361)}})
    ctx.text(c, T["prepare.next"], "body", "text/secondary", name="Next", fill_w=True)
    foot = ctx.frame(col, "Foot", layout="horizontal", gap=SPACE["4"], cross="center", sh="fill")
    n = ctx.text(foot, T["prepare.note"], "body", "text/secondary", name="Note")
    ctx.b.set(n, sizingH="fill")
    ctx.inst("Button", foot, {"Variant": "Secondary", "State": "Default"}, texts={"Label": T["prepare.stop"]})
    return root


def key_dialog(ctx, name, x, missing):
    root, win = new_screen(ctx, name, x)
    sidebar(ctx, win, "Home")
    col = flow_content(ctx, main_area(ctx, win))
    ctx.text(col, T["home.title"], "display", name="Title", fill_w=True)
    found = ctx.frame(col, "Disc", layout="vertical", sh="fill")
    found_panel(ctx, found, GUEST_PSP)
    ov = overlay(ctx, root)
    d = dialog_panel(ctx, ov, T["key.title"], "dialog-width-lg")
    ctx.text(d, T["key.title"], "h2", name="Title", fill_w=True)
    ctx.text(d, T["key.text"], "body", "text/secondary", name="Body", fill_w=True)
    ctx.text(d, T["key.place"], "body", name="Place", fill_w=True)
    if missing:
        notice(ctx, d, "Warning", T["key.missing_title"], T["key.missing_text"])
    ctx.text(d, T["key.private"], "caption", "text/secondary", name="Private", fill_w=True)
    dialog_actions(ctx, d, [("Ghost", T["key.cancel"], "Default"), ("Secondary", T["key.open"], "Default"),
                            ("Primary", T["key.again"], "Focus")])
    return root


def e04_key_file(ctx, name, x):
    return key_dialog(ctx, name, x, False)


def e05_key_file_missing(ctx, name, x):
    return key_dialog(ctx, name, x, True)


# -- settings and Details ----------------------------------------------------------------------------------------------

def titled(ctx, name, x, active, title):
    root, win = new_screen(ctx, name, x)
    sidebar(ctx, win, active)
    main = main_area(ctx, win)
    tb = ctx.frame(main, "Toolbar", layout="horizontal", pad=[0, SPACE["8"], 0, SPACE["8"]], h=64, sh="fill", sv="fixed", cross="center",
                   stroke="border/subtle", sw=1)
    ctx.text(tb, title, "h1", name="Title")
    content = ctx.frame(main, "Content", layout="vertical", gap=SPACE["5"], pad=[SPACE["6"], SPACE["8"], SPACE["6"], SPACE["8"]],
                        sh="fill", sv="fill", clip=True)
    return root, content


def setting_row(ctx, parent, label, text, first=False):
    r = ctx.frame(parent, f"Row/{label}", layout="horizontal", gap=SPACE["4"], pad=[SPACE["3"], 0, SPACE["3"], 0], sh="fill", cross="center",
                  stroke=None if first else "border/subtle", sw=1, **({} if first else {"strokeSides": [1, 0, 0, 0]}))
    tx = ctx.frame(r, "Text", layout="vertical", gap=2, sh="fill")
    ctx.text(tx, label, "body-strong", name="Label")
    ctx.text(tx, text, "caption", "text/secondary", name="Description", fill_w=True)
    return r


def s01_settings(ctx, name, x):
    root, content = titled(ctx, name, x, T["nav.settings"], T["settings.title"])
    col = ctx.frame(content, "Column", layout="vertical", gap=SPACE["5"], w=ctx.sz("flow-width") + 120, sh="fixed")
    a = card(ctx, col, "Appearance", pad=SPACE["5"], gap=SPACE["1"])
    ctx.text(a, T["settings.appearance"], "h3", name="Title")
    r = setting_row(ctx, a, T["settings.theme"], T["settings.theme_text"], True)
    seg = ctx.frame(r, "ThemeChoice", layout="horizontal", gap=2, pad=2, radius=8, fill="surface/sunken")
    for i, key in enumerate(("system", "light", "dark", "contrast")):
        ctx.inst("Tab", seg, {"State": "Selected" if i == 0 else "Default"}, texts={"Label": T[f"settings.theme_{key}"]})
    u = card(ctx, col, "Updates", pad=SPACE["5"], gap=SPACE["1"])
    ctx.text(u, T["settings.updates"], "h3", name="Title")
    r = setting_row(ctx, u, T["settings.auto"], T["settings.auto_text"], True)
    ctx.inst("Toggle", r, {"State": "Off"})
    ab = card(ctx, col, "About", pad=SPACE["5"], gap=SPACE["2"])
    ctx.text(ab, T["settings.about"], "h3", name="Title")
    ctx.text(ab, T["settings.version"], "body-strong", name="Version")
    ctx.text(ab, T["settings.licence"], "body", "text/secondary", name="Licence", fill_w=True)
    ctx.inst("Button", ab, {"Variant": "Secondary", "State": "Default"}, texts={"Label": T["settings.licences"]})
    return root


def details_tabs(ctx, content, active):
    tabs = ctx.frame(content, "Sections", layout="horizontal", gap=SPACE["1"], sh="fill", stroke="border/subtle", sw=1)
    for key in ("builds", "tools"):
        ctx.inst("Tab", tabs, {"State": "Selected" if key == active else "Default"}, texts={"Label": T[f"details.tab.{key}"]})


def s02_details_builds(ctx, name, x):
    root, content = titled(ctx, name, x, T["nav.details"], T["details.title"])
    details_tabs(ctx, content, "builds")
    cols = ctx.frame(content, "Columns", layout="horizontal", gap=SPACE["6"], sh="fill", sv="fill")
    q = ctx.frame(cols, "Queue", layout="vertical", gap=SPACE["2"], w=380 if not ctx.small else 300, sh="fixed")
    for i, (game, tone, label, sub) in enumerate((("Game Title 04", "Info", "Building", "Step 3 of 6, 4:12"),
                                                  ("Game Title 07", "Danger", "Build failed", "Step 3 of 6, stopped"),
                                                  ("Game Title 01", "Success", "Built", "6 min 12 s"))):
        r = ctx.frame(q, f"Job/{game}", layout="vertical", gap=SPACE["1"], pad=[SPACE["3"], SPACE["4"], SPACE["3"], SPACE["4"]], sh="fill",
                      radius=8, fill="surface/selected" if i == 0 else "surface/default", stroke="border/subtle", sw=1)
        top = ctx.frame(r, "Top", layout="horizontal", gap=SPACE["2"], sh="fill", cross="center")
        t = ctx.text(top, game, "body-strong")
        ctx.b.set(t, sizingH="fill")
        ctx.inst("Tag", top, {"Tone": tone}, texts={"Label": label})
        ctx.text(r, sub, "caption", "text/secondary")
    d = card(ctx, cols, "JobDetail", pad=SPACE["5"], gap=SPACE["3"])
    ctx.b.set(d, sizingV="fill")
    ctx.text(d, "Game Title 04", "h2", name="Title")
    ctx.text(d, "Time so far: 4:12. Build tools reference 3f2a9c1.", "body", "text/secondary", name="Meta")
    steps = ctx.frame(d, "Steps", layout="vertical", gap=0, sh="fill")
    for i in range(1, 7):
        s = "Done" if i < 3 else "Running" if i == 3 else "Waiting"
        ctx.inst("StepRow", steps, {"State": s}, sizingH="fill", texts={"Name": f"{i}. {STEPS[i - 1]}", "Time": "0:21" if s == "Done" else
                                                                       running_step_time("4:12", 2) if s == "Running" else "waiting"})
    log = ctx.frame(d, "Log", layout="vertical", gap=2, pad=SPACE["3"], sh="fill", fill="surface/sunken", radius=8)
    for line in ("[build] step 3 of 6: converting the program", "[build] 61 percent of the program parts visited"):
        ctx.text(log, line, "mono", "text/secondary", name="LogLine", fill_w=True)
    act = ctx.frame(d, "Actions", layout="horizontal", gap=SPACE["3"], sh="fill", align="max")
    ctx.inst("Button", act, {"Variant": "Secondary", "State": "Default"}, texts={"Label": T["failed.copy"]})
    ctx.inst("Button", act, {"Variant": "Danger", "State": "Default"}, texts={"Label": T["building.stop"]})
    return root


def s03_details_tools(ctx, name, x):
    root, content = titled(ctx, name, x, T["nav.details"], T["details.title"])
    details_tabs(ctx, content, "tools")
    col = ctx.frame(content, "Column", layout="vertical", gap=SPACE["5"], w=ctx.sz("flow-width") + 120, sh="fixed")
    c = card(ctx, col, "BuildTools", pad=SPACE["5"], gap=SPACE["2"])
    ctx.text(c, T["details.tab.tools"], "h3", name="Title")
    for k, v in (("State", T["details.tools_state"]), ("Reference", "3f2a9c1"), ("Used space", "about 2.2 GB"),
                 ("Downloads", "Allowed after you agree")):
        r = ctx.frame(c, f"KV/{k}", layout="horizontal", gap=SPACE["4"], sh="fill", cross="center")
        ctx.text(r, k, "caption", "text/secondary", w=120)
        ctx.text(r, v, "body", name=f"Value/{k}", fill_w=True)
    return root


SCREENS = [
    ("E01", "Download needed", e01_consent),
    ("E02", "Download needed, file list", e02_consent_list),
    ("E03", "Getting ready", e03_preparing),
    ("E04", "Key file needed", e04_key_file),
    ("E05", "Key file not found yet", e05_key_file_missing),
    ("S01", "Settings", s01_settings),
    ("S02", "Details, builds", s02_details_builds),
    ("S03", "Details, build tools", s03_details_tools),
]
