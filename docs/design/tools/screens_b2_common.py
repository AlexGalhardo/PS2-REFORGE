"""Shared pieces of the REFORGEON launcher screens (EPIC-030): window, sidebar, the three-step flow
column, dialogs and the placeholder library. Placeholder data only: no game art, titles or serials."""
import os
import shutil
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from copy_b2 import T  # noqa: E402
from fcmcp import ROOT, UI_ROOT  # noqa: E402
from tokens import SPACE  # noqa: E402

BRAND_SRC = os.path.abspath(os.path.join(ROOT, "..", "assets", "brand"))
BRAND_DST = os.path.join(UI_ROOT, "brand")

# 18 placeholder games, as in the first design gate, now from two guests.
# (title, guest, status key, tone, last played, cover tint)
GUEST_PS2, GUEST_PSP = "PlayStation 2", "PlayStation Portable"
GAMES = [
    ("Game Title 01", GUEST_PS2, "built", "Success", "Yesterday", 0),
    ("Game Title 02", GUEST_PSP, "built", "Success", "3 days ago", 1),
    ("Game Title 03", GUEST_PS2, "built", "Success", "2 days ago", 2),
    ("Game Title 04", GUEST_PS2, "building", "Info", "Never", 3),
    ("Game Title 05", GUEST_PSP, "built", "Success", "Never", 0),
    ("Game Title 06", GUEST_PS2, "imported", "Neutral", "Never", 1),
    ("Game Title 07", GUEST_PSP, "failed", "Danger", "Never", 2),
    ("Game Title 08", GUEST_PS2, "unsupported", "Warning", "Last month", 3),
    ("Game Title 09", GUEST_PS2, "built", "Success", "Last week", 0),
    ("Game Title 10", GUEST_PSP, "update", "Info", "5 days ago", 1),
    ("Game Title 11", GUEST_PS2, "checking", "Info", "Never", 2),
    ("Game Title 12", GUEST_PS2, "built", "Success", "Today", 3),
    ("Game Title 13", GUEST_PSP, "built", "Success", "2 weeks ago", 0),
    ("Game Title 14", GUEST_PS2, "built", "Success", "Never", 1),
    ("Game Title 15", GUEST_PSP, "imported", "Neutral", "Never", 2),
    ("Game Title 16", GUEST_PS2, "built", "Success", "Last week", 3),
    ("Game Title 17", GUEST_PSP, "built", "Success", "Yesterday", 0),
    ("Game Title 18", GUEST_PS2, "imported", "Neutral", "Never", 1),
]
FOCUSED = 2

SERIAL = "PS2-00003"


def seconds_text(total):
    """H:MM:SS above an hour, M:SS below."""
    h, rem = divmod(total, 3600)
    m, s = divmod(rem, 60)
    return f"{h}:{m:02d}:{s:02d}" if h else f"{m}:{s:02d}"


def seconds_of(text):
    parts = [int(p) for p in text.split(":")]
    total = 0
    for p in parts:
        total = total * 60 + p
    return total


STEP_DONE_SECONDS = 21


def running_step_time(elapsed, done):
    """The time of the running step, so that the steps add up to the time so far."""
    return seconds_text(seconds_of(elapsed) - done * STEP_DONE_SECONDS)


class Ctx:
    """One screen being built: the builder, the colour mode and the window size."""

    def __init__(self, b, mode, w, h):
        self.b, self.mode, self.w, self.h = b, mode, w, h
        self.small = w < 1920
        self.light = mode == b.d["modes"][0]

    def sz(self, name):
        return self.b.d["size"][name]

    def inst(self, set_name, parent, props=None, texts=None, on="bg/base", **setp):
        """Instance of a component set. Focus rings inside components are drawn in the first mode's
        colours, so in another mode the ring is set again with this mode's colours."""
        iid = self.b.inst(set_name, parent, props, texts=texts, **setp)
        if props and props.get("State") == "Focus" and not self.light:
            self.b.set(iid, effects=self.b.focus_fx(on))
        return iid

    def text(self, parent, s, style="body", color="text/primary", **kw):
        return self.b.text(parent, s, style, color, **kw)

    def frame(self, parent, name, **kw):
        return self.b.frame(parent, name, **kw)


def ensure_brand():
    """The approved logo files are versioned in docs/assets/brand; FigCraft may read only the design
    and local-only folders, so the two files are copied to the local-only folder."""
    os.makedirs(BRAND_DST, exist_ok=True)
    for n in ("logo-light.png", "logo-dark.png"):
        shutil.copyfile(os.path.join(BRAND_SRC, n), os.path.join(BRAND_DST, n))


def png_size(path):
    with open(path, "rb") as f:
        return struct.unpack(">II", f.read(24)[16:24])


def logo(ctx, parent, width):
    """The approved logo: the black file in light mode, the white file in dark and high contrast."""
    name = "logo-light.png" if ctx.light else "logo-dark.png"
    path = os.path.join(BRAND_DST, name)
    pw, ph = png_size(path)
    return ctx.b.rc("image.place", {"path": path, "parent": parent, "width": width, "height": round(width * ph / pw),
                                    "name": "Logo REFORGEON"})["id"]


def new_screen(ctx, name, x):
    """A window-sized frame without auto layout: the Window frame holds the layout, overlays sit beside it."""
    b = ctx.b
    b.mode0 = ctx.mode
    root = b.frame(None, name, w=ctx.w, h=ctx.h, sh="fixed", sv="fixed", fill="bg/base", clip=True, x=x, y=0)
    b.rc("variable.setMode", {"ids": [root], "collection": "color", "mode": ctx.mode})
    win = b.frame(root, "Window", layout="horizontal", w=ctx.w, h=ctx.h, sh="fixed", sv="fixed", x=0, y=0)
    return root, win


def sidebar(ctx, win, active="Home", tools_ready=True, offline=False, library_count="18"):
    side = ctx.frame(win, "Sidebar", layout="vertical", gap=SPACE["1"], pad=[SPACE["6"], SPACE["4"], SPACE["6"], SPACE["4"]],
                     w=ctx.sz("sidebar-width"), sh="fixed", sv="fill", fill="bg/raised", stroke="border/subtle", sw=1)
    logo(ctx, side, ctx.sz("logo-width"))
    ctx.frame(side, "Gap", layout="vertical", h=SPACE["6"], w=1)
    for key, glyph, count in (("nav.home", "⌂", ""), ("nav.library", "▦", library_count), ("nav.settings", "☰", ""),
                              ("nav.details", "⚙", "")):
        label = T[key]
        ctx.inst("NavItem", side, {"State": "Selected" if label == active else "Default"},
                 texts={"Label": label, "Glyph": glyph, "Count": count}, sizingH="fill")
    ctx.frame(side, "Spacer", w=1, sv="fill", layout="vertical")
    foot = ctx.frame(side, "Status", layout="vertical", gap=SPACE["2"], pad=[SPACE["2"], SPACE["3"], SPACE["2"], SPACE["3"]], sh="fill")
    if offline:
        ctx.inst("Tag", foot, {"Tone": "Warning"}, texts={"Label": T["status.offline"]})
    ctx.text(foot, T["status.tools_ready"] if tools_ready else T["status.tools_missing"], "caption", "text/secondary",
             name="BuildTools", fill_w=True)
    return side


def main_area(ctx, win, title=None, pad=None):
    main = ctx.frame(win, "Main", layout="vertical", sh="fill", sv="fill")
    return main


def flow_content(ctx, main, gap=None):
    """The centred reading column of Home: flow-width wide, content padding from the top."""
    content = ctx.frame(main, "Content", layout="vertical", pad=[SPACE["6"] if ctx.small else SPACE["10"], SPACE["8"], SPACE["4"] if ctx.small else SPACE["6"], SPACE["8"]],
                        sh="fill", sv="fill", cross="center", clip=True)
    col = ctx.frame(content, "Flow", layout="vertical", gap=gap if gap is not None else (SPACE["3"] if ctx.small else SPACE["6"]),
                    w=ctx.sz("flow-width"), sh="fixed")
    return col


def step_head(ctx, parent, n, text, done=False):
    """A step: a vertical group whose first child is the numbered heading; the step's widget goes in the group."""
    group = ctx.frame(parent, f"Step {n}", layout="vertical", gap=SPACE["3"], sh="fill")
    row = ctx.frame(group, "Heading", layout="horizontal", gap=SPACE["3"], cross="center")
    if done:
        chip = ctx.frame(row, "Number", layout="horizontal", w=28, h=28, sh="fixed", sv="fixed", align="center", cross="center",
                         radius=999, stroke="status/success", sw=2)
        ctx.text(chip, "✓", "label", "status/success", name="Done")
    else:
        chip = ctx.frame(row, "Number", layout="horizontal", w=28, h=28, sh="fixed", sv="fixed", align="center", cross="center",
                         radius=999, fill="accent/default")
        ctx.text(chip, str(n), "label", "text/on-accent", name="Number")
    ctx.text(row, text, "h3", name="Title")
    return group


def heading(ctx, parent, title, lead=None):
    box = ctx.frame(parent, "Heading", layout="vertical", gap=SPACE["1"], sh="fill")
    ctx.text(box, title, "display", name="Title", fill_w=True)
    if lead:
        ctx.text(box, lead, "lead", "text/secondary", name="Lead", fill_w=True)
    return box


def card(ctx, parent, name, gap=None, pad=None, w=None, fill="surface/default", **kw):
    return ctx.frame(parent, name, layout="vertical", gap=gap if gap is not None else SPACE["3"],
                     pad=pad if pad is not None else SPACE["6"], w=w, sh="fill" if w is None else "fixed", fill=fill,
                     radius=12, stroke="border/subtle", sw=1, **kw)


def found_panel(ctx, parent, guest=GUEST_PS2, name_line=True):
    p = card(ctx, parent, "DiscFound", pad=SPACE["5"])
    row = ctx.frame(p, "Row", layout="horizontal", gap=SPACE["4"], cross="center", sh="fill")
    info = ctx.frame(row, "Info", layout="vertical", gap=SPACE["2"], sh="fill")
    if ctx.small:
        # Compact: the console badge sits on the same line as the sentence.
        line = ctx.frame(info, "Line", layout="horizontal", gap=SPACE["3"], cross="center", sh="fill")
        ctx.text(line, T["found.title"].format(console=guest), "lead-strong", name="Title")
        ctx.inst("ConsoleBadge", line, {"Guest": guest, "Size": "md"})
    else:
        ctx.inst("ConsoleBadge", info, {"Guest": guest, "Size": "md"})
        ctx.text(info, T["found.title"].format(console=guest), "lead-strong", name="Title", fill_w=True)
    ctx.text(info, (T["found.name"] + ". " if name_line else "") + T["found.facts"], "body", "text/secondary", name="Facts", fill_w=True)
    ctx.inst("Button", row, {"Variant": "Ghost", "State": "Default"}, texts={"Label": T["found.change"]})
    return p


def checking_panel(ctx, parent):
    p = card(ctx, parent, "Checking", pad=SPACE["6"], gap=SPACE["4"])
    top = ctx.frame(p, "Row", layout="horizontal", gap=SPACE["4"], cross="center", sh="fill")
    info = ctx.frame(top, "Info", layout="vertical", gap=SPACE["1"], sh="fill")
    ctx.text(info, T["check.title"], "lead-strong", name="Title", fill_w=True)
    ctx.text(info, T["check.file"], "body", "text/secondary", name="File", fill_w=True)
    ctx.inst("Button", top, {"Variant": "Secondary", "State": "Focus"}, texts={"Label": T["check.stop"]}, on="surface/default")
    ctx.inst("ProgressBar", p, {"Kind": "Indeterminate"}, width=ctx.sz("flow-width") - 2 * SPACE["6"] - 2)
    return p


def notice(ctx, parent, kind, title, text, actions=None):
    n = ctx.inst("Notice", parent, {"Kind": kind}, texts={"Title": title, "Message": text})
    # The text wraps to more lines than the component's own sample text: ask for the height to be laid out again.
    ctx.b.set(n, sizingH="fill", sizingV="hug")
    if actions:
        row = ctx.frame(parent, "Actions", layout="horizontal", gap=SPACE["3"], sh="fill", cross="center")
        for variant, label, state in actions:
            ctx.inst("Button", row, {"Variant": variant, "State": state}, texts={"Label": label})
    return n


def target_row(ctx, parent, open_=False, focus=False):
    row = ctx.frame(parent, "Target", layout="horizontal", gap=SPACE["2"], cross="center", sh="fill")
    ctx.text(row, T["target.label"], "body", "text/secondary", name="Label")
    ctx.text(row, T["target.value"], "body-strong", name="Value")
    ctx.inst("Button", row, {"Variant": "Ghost", "State": "Focus" if focus else "Default"}, texts={"Label": T["target.change"] + (" ▴" if open_ else " ▾")})
    return row


def build_row(ctx, parent, state="Disabled", reason=None, label=None):
    row = ctx.frame(parent, "BuildRow", layout="horizontal", gap=SPACE["4"], cross="center", sh="fill")
    ctx.inst("ButtonLarge", row, {"Variant": "Primary", "State": state}, texts={"Label": label or T["build.button"]})
    if reason:
        ctx.text(row, reason, "body", "text/secondary", name="Reason", fill_w=True)
    return row


def disclosure(ctx, parent, shown=False, state="Default"):
    return ctx.inst("Disclosure", parent, {"State": state, "Shown": "Yes" if shown else "No"})


def overlay(ctx, root):
    """Scrim over the whole window with a centred layer: its child is centred by auto layout."""
    return ctx.frame(root, "Overlay", layout="vertical", w=ctx.w, h=ctx.h, sh="fixed", sv="fixed", align="center", cross="center",
                     fill="scrim", x=0, y=0)


def dialog_panel(ctx, parent, title, width_key="dialog-width"):
    return ctx.frame(parent, "Dialog", layout="vertical", gap=SPACE["4"], pad=SPACE["6"], w=ctx.sz(width_key), sh="fixed",
                     fill="surface/default", radius=12, stroke="border/subtle", sw=1, effects=[ctx.b.elev(3)])


def dialog_actions(ctx, parent, buttons):
    row = ctx.frame(parent, "Actions", layout="horizontal", gap=SPACE["3"], align="max", sh="fill")
    for variant, label, state in buttons:
        ctx.inst("Button", row, {"Variant": variant, "State": state}, texts={"Label": label}, on="surface/default")
    return row


def spacer(ctx, parent, horizontal=True):
    return ctx.frame(parent, "Spacer", layout="horizontal" if horizontal else "vertical", **({"h": 1, "sh": "fill", "sv": "fixed"} if horizontal else {"w": 1, "sv": "fill"}))
