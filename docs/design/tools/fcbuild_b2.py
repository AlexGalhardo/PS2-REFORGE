"""Design system B, version 2 (EPIC-030): the components the simple flow adds or changes.

BuilderB2 extends the Builder of fcbuild.py for key "b" only. Design systems A and C, and the first
launcher model B (build_launcher.py), keep using Builder, so their output does not change.

Added component sets: ConsoleBadge, ButtonLarge, DropZone, PathField, TargetOption, Notice, Disclosure,
StepRow. Changed: GameTile and ListRow carry a console badge and a plain status instead of the level badge.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from fcbuild import STATES, Builder  # noqa: E402
from tokens import SPACE  # noqa: E402

GUESTS = {"PlayStation 2": "PS2", "PlayStation Portable": "PSP"}
# Neutral glyph for the console badge: a plain rounded square, never a console logo.
CONSOLE_GLYPH = "▢"

NOTICE_TONE = {"Info": "status/info", "Success": "status/success", "Warning": "status/warning", "Danger": "status/danger"}
NOTICE_GLYPH = {"Info": "i", "Success": "✓", "Warning": "!", "Danger": "✕"}

STEPS = ["Reading the disc files", "Finding the game's main program", "Converting the game's program",
         "Searching for more program parts", "Converting more program parts", "Building the program"]


class BuilderB2(Builder):
    def __init__(self, fc, key="b", mode=None):
        assert key == "b", "version 2 exists for design system B only"
        super().__init__(fc, key, mode)
        self._lg = False

    # -- tokens ---------------------------------------------------------------
    def setup_tokens(self):
        super().setup_tokens()  # creates the v2 variables and styles from DS["b"]["v2"]
        d = dict(self.d)
        d["type"] = {**d["type"], **d["v2"]["type"]}
        d["size"] = {**d["size"], **d["v2"]["size"]}
        self.d = d

    def sz(self, name):
        return self.d["size"][name]

    # -- large button -----------------------------------------------------------
    def btn_style(self):
        if self._lg:
            return dict(h=self.sz("control-height-lg"), pad=[0, SPACE["6"], 0, SPACE["6"]], radius=8, font="lead-strong")
        return super().btn_style()

    def button_lg(self, parent, variant, state, label="Build", glyph=None):
        self._lg = True
        try:
            return self.button(parent, variant, state, label, glyph)
        finally:
            self._lg = False

    # -- console badge ------------------------------------------------------------
    def console_badge(self, parent, guest, size="md"):
        pad = [3, 8, 3, 8] if size == "md" else [2, 6, 2, 6]
        b = self.frame(parent, "ConsoleBadge", layout="horizontal", gap=6, pad=pad, fill="surface/sunken", radius=4,
                       cross="center")
        self.text(b, CONSOLE_GLYPH, "caption", "text/secondary", name="Glyph")
        self.text(b, guest if size == "md" else GUESTS[guest], "label" if size == "md" else "caption", "text/secondary",
                  name="Name")
        return b

    # -- drop zone ------------------------------------------------------------------
    def drop_zone(self, parent, state):
        fill = {"Hover": "surface/hover", "DragOver": "surface/selected"}.get(state, "surface/default")
        stroke = {"Hover": "accent/default", "DragOver": "accent/default", "WrongType": "status/danger",
                  "Disabled": "border/subtle"}.get(state, "border/strong")
        glyph, title, sub = "⤓", "Drop your disc image here", "or click to choose one"
        if state == "DragOver":
            glyph, title, sub = "⤓", "Drop the file to use it.", None
        if state == "WrongType":
            glyph, title, sub = "✕", "This is not a disc image.", "Drop a .iso or .chd file."
        z = self.frame(parent, "DropZone", layout="vertical", gap=SPACE["2"], pad=SPACE["8"], w=self.sz("flow-width"),
                       h=self.sz("drop-zone-height"), sh="fixed", sv="fixed", cross="center", align="center",
                       fill=fill, radius=12, stroke=stroke, sw=2, dashes=[8, 6])
        off = state == "Disabled"
        tone = {"WrongType": "status/danger", "DragOver": "accent/default", "Hover": "accent/default"}.get(state, "text/secondary")
        self.text(z, glyph, "display", "text/disabled" if off else tone, name="Glyph")
        self.text(z, title, "lead-strong", "text/disabled" if off else "text/primary", name="Title", textAlign="center")
        if sub:
            self.text(z, sub, "body", "text/disabled" if off else "text/secondary", name="Subtitle", textAlign="center")
        if state in ("Default", "Hover", "Focus", "Disabled"):
            self.text(z, "A disc image is a file copy of a game disc, usually ending in .iso or .chd. Use only discs you own.",
                      "caption", "text/disabled" if off else "text/secondary", name="Hint", w=640, textAlign="center")
        if state == "Focus":
            self.focus(z, "bg/base")
        return z

    # -- path field -------------------------------------------------------------------
    def path_field(self, parent, state):
        fill = "surface/hover" if state == "Hover" else "surface/default"
        stroke = {"Error": "status/danger", "Disabled": "border/subtle"}.get(state, "border/strong")
        col = self.frame(parent, "PathField", layout="vertical", gap=SPACE["2"], w=self.sz("flow-width"), sh="fixed")
        f = self.frame(col, "Field", layout="horizontal", gap=SPACE["3"], pad=[0, SPACE["2"], 0, SPACE["4"]],
                       h=self.sz("control-height-lg"), sh="fill", sv="fixed", cross="center", fill=fill, radius=8,
                       stroke=stroke, sw=1)
        off = state == "Disabled"
        filled = state in ("Filled", "Hover", "Focus")
        t = self.text(f, "Documents\\Built games" if filled else "No folder chosen yet", "lead" if filled else "body",
                      "text/disabled" if off else ("text/primary" if filled else "text/secondary"), name="Path")
        self.set(t, sizingH="fill")
        self.inst("Button", f, {"Variant": "Secondary", "State": "Disabled" if off else "Default"},
                  texts={"Label": "Choose folder"})
        if state == "Error":
            row = self.frame(col, "Message", layout="horizontal", gap=SPACE["2"], cross="center")
            self.text(row, "✕", "body-strong", "status/danger", name="Glyph")
            self.text(row, "That folder does not exist. Choose another folder.", "body", "status/danger", name="Text")
        if state == "Focus":
            self.focus(f, "bg/base")
        return col

    # -- target option -------------------------------------------------------------------
    def target_option(self, parent, state):
        w = self.sz("dialog-width") - 2 * SPACE["6"]
        sel = state == "Selected"
        fill = {"Selected": "surface/selected", "Hover": "surface/hover"}.get(state, "surface/default")
        off = state == "Disabled"
        r = self.frame(parent, "TargetOption", layout="horizontal", gap=SPACE["3"], pad=[SPACE["3"], SPACE["4"], SPACE["3"], SPACE["4"]],
                       w=w, sh="fixed", cross="center", fill=fill, radius=8,
                       stroke="accent/default" if sel else "border/subtle", sw=2 if sel else 1)
        self.text(r, "●" if sel else "○", "h3", "text/disabled" if off else ("accent/default" if sel else "text/secondary"),
                  name="Radio", w=SPACE["6"], textAlign="center")
        tx = self.frame(r, "Text", layout="vertical", gap=2, sh="fill")
        self.text(tx, "Android" if off else "This computer", "body-strong", "text/disabled" if off else "text/primary", name="Label")
        self.text(tx, "Not available yet" if off else "Build here and play on this computer", "caption", "text/secondary",
                  name="Detail")
        if state == "Focus":
            self.focus(r, "surface/default")
        return r

    # -- notice ------------------------------------------------------------------------------
    def notice(self, parent, kind):
        tone = NOTICE_TONE[kind]
        n = self.frame(parent, "Notice", layout="horizontal", gap=SPACE["3"], pad=SPACE["4"], w=self.sz("flow-width"), sh="fixed",
                       fill="surface/default", radius=8, stroke="border/subtle", sw=1)
        bar = self.rect(n, "Accent", 4, 40, fill=tone, radius=2)
        self.set(bar, sizingV="fill")
        self.text(n, NOTICE_GLYPH[kind], "h3", tone, name="Glyph")
        body = self.frame(n, "Body", layout="vertical", gap=SPACE["1"], sh="fill")
        title, msg = {
            "Info": ("This folder is synced online", "The saved game would be uploaded to your OneDrive. You can choose another folder."),
            "Success": ("This disc is already in your library", "Using it as it is."),
            "Warning": ("A key file is needed", "REFORGEON cannot provide this file."),
            "Danger": ("The build did not finish", "Something went wrong. Open Details for the error code and the log, then try again."),
        }[kind]
        self.text(body, title, "body-strong", "text/primary", name="Title")
        self.text(body, msg, "body", "text/secondary", name="Message", fill_w=True)
        return n

    # -- disclosure ------------------------------------------------------------------------------
    def disclosure(self, parent, state, shown):
        fill = {"Hover": "surface/hover"}.get(state)
        d = self.frame(parent, "Disclosure", layout="horizontal", gap=SPACE["2"], pad=[SPACE["2"], SPACE["3"], SPACE["2"], SPACE["3"]],
                       cross="center", fill=fill, radius=8)
        self.text(d, "▾" if shown else "▸", "lead-strong", "text/secondary", name="Chevron", w=SPACE["4"], textAlign="center")
        self.text(d, "Details", "body-strong", "text/primary", name="Label")
        if state == "Focus":
            self.focus(d, "bg/base")
        return d

    # -- step row ---------------------------------------------------------------------------------
    def step_row(self, parent, state, n=1, name=None, elapsed="0:04"):
        name = name or STEPS[n - 1]
        glyph, col = {"Done": ("✓", "status/success"), "Running": ("◐", "accent/default"),
                      "Waiting": ("○", "text/secondary"), "Failed": ("✕", "status/danger")}[state]
        r = self.frame(parent, "StepRow", layout="horizontal", gap=SPACE["3"], pad=[SPACE["3"], SPACE["4"], SPACE["3"], SPACE["4"]],
                       w=self.sz("flow-width"), sh="fixed", cross="center",
                       fill="surface/selected" if state == "Running" else None, radius=8)
        self.text(r, glyph, "lead-strong", col, name="Marker", w=SPACE["6"], textAlign="center")
        t = self.text(r, f"{n}. {name}", "lead-strong" if state == "Running" else "lead",
                      "text/primary" if state in ("Running", "Failed") else "text/secondary" if state == "Waiting" else "text/primary",
                      name="Name")
        self.set(t, sizingH="fill")
        self.text(r, {"Done": elapsed, "Running": elapsed, "Waiting": "waiting", "Failed": "stopped"}[state], "body",
                  "text/secondary", name="Time")
        return r

    # -- changed: game tile and list row --------------------------------------------------------------
    def tile(self, parent, state, *_legacy, guest="PlayStation 2", status="Built", tone="Success", title="Game Title 01", tint=0):
        w = self.sz("tile-width")
        t = self.frame(parent, "GameTile", layout="vertical", gap=8, pad=8, w=w + 16, sh="fixed", radius=10,
                       fill={"Hover": "surface/hover", "Pressed": "surface/pressed", "Focus": "surface/default"}.get(state), clip=False)
        cv = self.cover(t, w, 245, tone=tint)
        if state == "Disabled":
            self.set(cv, opacity=0.4)
        meta = self.frame(t, "Meta", layout="vertical", gap=6, sh="fill")
        self.text(meta, title, "body-strong", "text/disabled" if state == "Disabled" else "text/primary", name="Title")
        row = self.frame(meta, "Row", layout="horizontal", gap=8, cross="center", sh="fill", wrap=True, crossGap=4)
        self.inst("ConsoleBadge", row, {"Guest": guest, "Size": "sm"}, name="Console")
        self.inst("Tag", row, {"Tone": tone}, texts={"Label": status}, name="Status")
        if state == "Focus":
            self.focus(t, "bg/base")
        return t

    def list_row(self, parent, state, *_legacy, guest="PlayStation 2", status="Built", tone="Success", title="Game Title 01",
                 last="2 days ago", tint=0, width=None):
        fill = {"Hover": "surface/hover", "Focus": "surface/default", "Pressed": "surface/pressed",
                "Selected": "surface/selected"}.get(state)
        r = self.frame(parent, "ListRow", layout="horizontal", gap=16, pad=[0, 16, 0, 16], h=48, w=width or 1400, sh="fixed",
                       sv="fixed", cross="center", fill=fill, radius=6)
        self.cover(r, 27, 36, tone=tint)
        t = self.text(r, title, "body-strong", "text/disabled" if state == "Disabled" else "text/primary", name="Title")
        self.set(t, sizingH="fill")
        # Fixed columns, so the console, status and last played line up from row to row.
        c1 = self.frame(r, "ConsoleColumn", layout="horizontal", w=176, sh="fixed")
        self.inst("ConsoleBadge", c1, {"Guest": guest, "Size": "md"}, name="Console")
        c2 = self.frame(r, "StatusColumn", layout="horizontal", w=152, sh="fixed")
        self.inst("Tag", c2, {"Tone": tone}, texts={"Label": status}, name="Status")
        self.text(r, last, "caption", "text/disabled" if state == "Disabled" else "text/secondary", name="LastPlayed", w=96)
        if state == "Focus":
            self.focus(r, "bg/base")
        return r

    # -- the sets ----------------------------------------------------------------------------------------
    def build_components(self, page_parent):
        P = page_parent
        boards = []

        def go(title, note, name, variants, cols):
            b = self.board(P, title, note)
            self.make_set(b, name, variants, cols)
            boards.append(b)

        go("ConsoleBadge", "Version 2. The console, detected from the disc and never asked. Text first, with a neutral glyph; no console logo. Size sm uses the short name.",
           "ConsoleBadge", [(f"Guest={g}, Size={s}", (lambda g, s: lambda p: self.console_badge(p, g, s))(g, s))
                            for s in ("md", "sm") for g in GUESTS], 2)
        boards += super().build_components(P)
        go("ButtonLarge", "Version 2. The one primary action of a screen (Build, Start the game): 48 px high, 18 px label.",
           "ButtonLarge", [(f"Variant={v}, State={s}", (lambda v, s: lambda p: self.button_lg(p, v, s, "Build"))(v, s))
                           for v in ("Primary", "Secondary") for s in STATES], 5)
        go("DropZone", "Version 2. Choose or drop the disc image. A button: Enter or Space opens the file chooser. Drag over and wrong type change the words, not only the colour.",
           "DropZone", [(f"State={s}", (lambda s: lambda p: self.drop_zone(p, s))(s))
                        for s in ("Default", "Hover", "Focus", "DragOver", "WrongType", "Disabled")], 2)
        go("PathField", "Version 2. The folder row: the chosen folder and the Choose folder button. Error adds a plain sentence under the field.",
           "PathField", [(f"State={s}", (lambda s: lambda p: self.path_field(p, s))(s))
                         for s in ("Empty", "Filled", "Hover", "Focus", "Error", "Disabled")], 2)
        go("TargetOption", "Version 2. One row of the target picker. This computer is preselected; Android is listed, disabled, with the reason beside it.",
           "TargetOption", [(f"State={s}", (lambda s: lambda p: self.target_option(p, s))(s))
                            for s in ("Selected", "Default", "Hover", "Focus", "Disabled")], 3)
        go("Notice", "Version 2. Information, success, warning and error with a glyph and a title, so colour is never the only cue. Actions sit under it, outside the component.",
           "Notice", [(f"Kind={k}", (lambda k: lambda p: self.notice(p, k))(k)) for k in NOTICE_TONE], 2)
        go("Disclosure", "Version 2. The one Details control. Enter or Space toggles it; the state is announced as expanded or collapsed.",
           "Disclosure", [(f"State={s}, Shown={sh}", (lambda s, sh: lambda p: self.disclosure(p, s, sh == "Yes"))(s, sh))
                          for sh in ("No", "Yes") for s in ("Default", "Hover", "Focus")], 3)
        go("StepRow", "Version 2. One of the six build steps in plain words, with its elapsed time. Never a percentage.",
           "StepRow", [(f"State={s}", (lambda s: lambda p: self.step_row(p, s, 3))(s))
                       for s in ("Done", "Running", "Waiting", "Failed")], 1)
        return boards
