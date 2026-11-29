"""Builder helpers over the FigCraft MCP driver: tokens as variables and styles, and the
core components of each design system as component sets with state variants."""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from tokens import DS, LEVEL_GLYPH, LEVEL_NAMES, SPACE, compat_pairs

WEIGHT_STYLE = {"Regular": "Regular", "Medium": "Medium", "Semi Bold": "Semi Bold", "Bold": "Bold"}
STATES = ["Default", "Hover", "Focus", "Pressed", "Disabled"]


def _j(res):
    return json.loads(res["content"][0]["text"])


class Builder:
    def __init__(self, fc, key, mode=None):
        self.fc = fc
        self.key = key
        self.d = DS[key]
        self.sets = {}
        # Mode used for literal colours (focus ring effects); frames switch modes with variable.setMode.
        self.mode0 = mode or self.d["modes"][0]

    # -- primitives -------------------------------------------------------
    def rc(self, cmd, params):
        return _j(self.fc.call_tool("run_command", {"command": cmd, "params": params}))

    def node(self, type_, parent=None, name=None, text=None, props=None, **kw):
        args = {"type": type_, "props": props or {}}
        if parent is not None:
            args["parent"] = parent
        if name:
            args["name"] = name
        if text is not None:
            args["text"] = text
        args.update(kw)
        return _j(self.fc.call_tool("create_node", args))["id"]

    def set(self, ids, **props):
        if not isinstance(ids, list):
            ids = [ids]
        self.fc.call_tool("set_properties", {"ids": ids, "props": props})

    def get(self, nid, depth=6):
        return _j(self.fc.call_tool("get_node", {"id": nid, "depth": depth, "fields": ["id", "name", "type", "characters"]}))

    def hexc(self, token, mode=None):
        return self.d["color"][token][mode or self.mode0]

    @staticmethod
    def var(token):
        return {"$var": token}

    def frame(self, parent, name, layout=None, gap=0, pad=0, fill=None, radius=0, w=None, h=None,
              sh="hug", sv="hug", stroke=None, sw=1, align=None, cross=None, **extra):
        props = {} if "fills" in extra and extra["fills"] else {"fill": self.var(fill) if fill else "none"}
        if "fills" in extra and not extra["fills"]:
            extra.pop("fills")
        if layout:
            props.update(layout=layout, gap=gap, padding=pad)
            if align:
                props["mainAlign"] = align
            if cross:
                props["crossAlign"] = cross
        if radius:
            props["cornerRadius"] = radius
        if stroke:
            props.update(stroke=self.var(stroke) if not stroke.startswith("#") else stroke,
                         strokeWeight=sw, strokeAlign="inside")
        props.setdefault("clip", False)
        props.update(extra)
        kw = {}
        if w is not None:
            kw["width"] = w
        if h is not None:
            kw["height"] = h
        nid = self.node("frame", parent, name, props=props, **kw)
        if w is not None and sh == "hug":
            sh = "fixed"
        if h is not None and sv == "hug":
            sv = "fixed"
        sizing = {"sizingH": sh, "sizingV": sv}
        if not layout:
            sizing = {k: v for k, v in sizing.items() if v != "hug"}
        if sizing:
            try:
                self.set(nid, **sizing)
            except RuntimeError:
                # "fill" only applies inside an auto-layout parent; keep the fixed size otherwise.
                sizing.pop("sizingH", None) if sh == "fill" else None
                sizing.pop("sizingV", None) if sv == "fill" else None
                if sizing:
                    self.set(nid, **sizing)
        return nid

    def text(self, parent, s, style="body", color="text/primary", name=None, w=None, fill_w=False, **extra):
        fam, weight, size, lh, ls = self.d["type"][style]
        props = {"fontFamily": self.d["fonts"][fam], "fontStyle": WEIGHT_STYLE[weight], "fontSize": size,
                 "lineHeight": lh, "letterSpacing": ls,
                 "fill": self.var(color) if not color.startswith("#") else color}
        props.update(extra)
        kw = {}
        if w:
            kw["width"] = w
            props["textAutoResize"] = "height"
        nid = self.node("text", parent, name or s[:40], text=s, props=props, **kw)
        try:
            self.rc("style.apply", {"ids": [nid], "style": f"Type/{style}"})
        except RuntimeError:
            pass
        if fill_w:
            self.set(nid, sizingH="fill", textAutoResize="height")
        return nid

    def rect(self, parent, name, w, h, fill=None, radius=0, **extra):
        props = {"fill": (self.var(fill) if fill and not fill.startswith("#") else fill) or "none"}
        if radius:
            props["cornerRadius"] = radius
        props.update(extra)
        return self.node("rectangle", parent, name, props=props, width=w, height=h)

    # -- tokens -----------------------------------------------------------
    def setup_tokens(self):
        d = self.d
        self.rc("variable.createCollection", {"name": "color", "modes": d["modes"]})
        for tok, vals in d["color"].items():
            self.rc("variable.create", {"collection": "color", "name": tok, "type": "color", "values": vals})
        per_mode = {m: {lvl: (fg, bg) for lvl, fg, bg in compat_pairs(self.key, m)} for m in d["modes"]}
        for lvl in LEVEL_NAMES:
            self.rc("variable.create", {"collection": "color", "name": f"compat/{lvl}/bg", "type": "color",
                                        "values": {m: per_mode[m][lvl][1] for m in d["modes"]},
                                        "description": f"{lvl} {LEVEL_NAMES[lvl]}"})
            self.rc("variable.create", {"collection": "color", "name": f"compat/{lvl}/fg", "type": "color",
                                        "values": {m: per_mode[m][lvl][0] for m in d["modes"]}})
        self.rc("variable.createCollection", {"name": "dimension", "modes": ["default"]})
        for k, v in SPACE.items():
            self.rc("variable.create", {"collection": "dimension", "name": f"space/{k}", "type": "number", "value": v})
        for k, v in d["radius"].items():
            self.rc("variable.create", {"collection": "dimension", "name": f"radius/{k}", "type": "number", "value": v})
        for k, v in d["size"].items():
            self.rc("variable.create", {"collection": "dimension", "name": f"size/{k}", "type": "number", "value": v})
        for k, v in d.get("v2", {}).get("size", {}).items():
            self.rc("variable.create", {"collection": "dimension", "name": f"size/{k}", "type": "number", "value": v})
        self.rc("variable.createCollection", {"name": "motion", "modes": ["default", "reduced"]})
        for k, v in d["motion"]["duration"].items():
            self.rc("variable.create", {"collection": "motion", "name": f"duration/{k}", "type": "number",
                                        "values": {"default": v, "reduced": 0}})
        self.rc("variable.create", {"collection": "motion", "name": "focus-scale", "type": "number",
                                    "values": {"default": d["motion"]["focus-scale"], "reduced": 1}})
        for name, (fam, weight, size, lh, ls) in d["type"].items():
            self.rc("style.create", {"type": "text", "name": f"Type/{name}", "value": {
                "fontFamily": d["fonts"][fam], "fontStyle": WEIGHT_STYLE[weight], "fontSize": size,
                "lineHeight": lh, "letterSpacing": ls}})
        for name, (fam, weight, size, lh, ls) in d.get("v2", {}).get("type", {}).items():
            self.rc("style.create", {"type": "text", "name": f"Type/{name}", "value": {
                "fontFamily": d["fonts"][fam], "fontStyle": WEIGHT_STYLE[weight], "fontSize": size,
                "lineHeight": lh, "letterSpacing": ls}})
        for k, s in d["shadow"].items():
            self.rc("style.create", {"type": "effect", "name": f"Elevation/{k}", "value": [self.shadow(s)]})
        self.rc("style.create", {"type": "effect", "name": "Focus/ring", "value": self.focus_fx()})

    @staticmethod
    def shadow(s):
        return {"type": "dropShadow", "color": s["color"], "offset": [s["x"], s["y"]], "radius": s["blur"], "spread": s["spread"]}

    def focus(self, nid, on="bg/base"):
        """Apply the focus ring; a spread shadow on an unfilled frame would trace its text, so fill it."""
        n = _j(self.fc.call_tool("get_node", {"id": nid, "depth": 0, "fields": ["fills"]}))
        if not n.get("fills"):
            self.set(nid, fill=self.var(on))
        self.set(nid, effects=self.focus_fx(on))

    def elev(self, n):
        sh = self.d["shadow"]
        for k in (str(n), "2", "1", "glow"):
            if k in sh:
                return self.shadow(sh[k])
        raise KeyError(n)

    def focus_fx(self, on="bg/base"):
        d = self.d
        ring = self.hexc("focus/ring")
        gap = self.hexc(on)
        w, off = d["size"]["focus-ring-width"], d["size"]["focus-ring-offset"]
        fx = [{"type": "dropShadow", "color": ring, "offset": [0, 0], "radius": 0, "spread": w + off},
              {"type": "dropShadow", "color": gap, "offset": [0, 0], "radius": 0, "spread": off}]
        if self.key == "a":
            fx.insert(0, self.shadow(d["shadow"]["focus-glow"]))
        return fx

    # -- components ---------------------------------------------------------
    def make_set(self, board, name, variants, columns):
        """variants: list of (variant name, builder(parent)->node id)."""
        ids = []
        for vname, fn in variants:
            nid = fn(board)
            self.set(nid, name=vname)
            ids.append(self.rc("component.create", {"ids": [nid]})["id"])
        sid = self.rc("component.combineVariants", {"ids": ids})["id"]
        self.set(sid, name=name, layout="grid", gridColumns=columns, gap=24, crossGap=24, padding=24,
                 sizingH="hug", sizingV="hug", fill="none")
        self.sets[name] = sid
        return sid

    def board(self, parent, title, note):
        b = self.frame(parent, f"Board/{title}", layout="vertical", gap=12, pad=24, fill="bg/raised", radius=8,
                       stroke="border/subtle")
        self.text(b, title, "h2")
        self.text(b, note, "caption", "text/secondary", w=900)
        return b

    def inst(self, set_name, parent, props=None, texts=None, name=None, **setp):
        iid = self.rc("instance.create", {"component": self.sets[set_name], "parent": parent})["id"]
        if props:
            self.rc("instance.setProperties", {"ids": [iid], "properties": props})
        if name:
            self.set(iid, name=name)
        if setp:
            self.set(iid, **setp)
        if texts:
            self.override(iid, texts)
        return iid

    def find(self, nid, names):
        tree = self.get(nid)
        found = {}

        def walk(n):
            if n.get("name") in names and n["name"] not in found:
                found[n["name"]] = n["id"]
            for c in n.get("children", []) or []:
                walk(c)
        walk(tree)
        return found

    def override(self, iid, texts):
        found = self.find(iid, set(texts))
        for k, v in texts.items():
            if k in found:
                if isinstance(v, dict):
                    self.set(found[k], **v)
                else:
                    self.set(found[k], characters=v)

    def nested(self, iid, child_name, props):
        found = self.find(iid, {child_name})
        if child_name in found:
            self.rc("instance.setProperties", {"ids": [found[child_name]], "properties": props})

    # Per-system component style
    def btn_style(self):
        return {
            "a": dict(h=56, pad=[0, 32, 0, 32], radius=999, font="body-strong"),
            "b": dict(h=36, pad=[0, 16, 0, 16], radius=8, font="body-strong"),
            "c": dict(h=40, pad=[0, 16, 0, 16], radius=2, font="label"),
        }[self.key]

    def button(self, parent, variant, state, label="Button", glyph=None):
        st = self.btn_style()
        fills = {
            "Primary": {"Default": "accent/default", "Hover": "accent/hover", "Focus": "accent/default",
                        "Pressed": "accent/pressed", "Disabled": "surface/default"},
            "Secondary": {"Default": "surface/default", "Hover": "surface/hover", "Focus": "surface/default",
                          "Pressed": "surface/pressed", "Disabled": "surface/default"},
            "Ghost": {"Default": None, "Hover": "surface/hover", "Focus": None, "Pressed": "surface/pressed",
                      "Disabled": None},
            "Danger": {"Default": "surface/default", "Hover": "surface/hover", "Focus": "surface/default",
                       "Pressed": "surface/pressed", "Disabled": "surface/default"},
        }[variant][state]
        stroke = None
        if variant in ("Secondary", "Danger") or (self.key == "c" and variant != "Ghost"):
            stroke = "border/strong" if variant != "Danger" else "status/danger"
            if state == "Disabled":
                stroke = "border/subtle"
            if self.key == "c" and variant == "Primary":
                stroke = None
        fg = {"Primary": "text/on-accent", "Secondary": "text/primary", "Ghost": "text/primary",
              "Danger": "status/danger"}[variant]
        if state == "Disabled":
            fg = "text/disabled"
        b = self.frame(parent, "Button", layout="horizontal", gap=8, pad=st["pad"], fill=fills, radius=st["radius"],
                       h=st["h"], sv="fixed", cross="center", align="center", stroke=stroke,
                       sw=2 if self.key != "b" else 1)
        if glyph:
            self.text(b, glyph, st["font"], fg, name="Glyph")
        txt = label.upper() if self.key == "c" else label
        self.text(b, txt, st["font"], fg, name="Label")
        if state == "Focus":
            self.focus(b)
        if state == "Pressed" and self.key == "a":
            self.set(b, effects=[])
        if state == "Hover" and self.key == "a" and variant == "Primary":
            self.set(b, effects=[self.shadow(self.d["shadow"]["1"])])
        return b

    def badge(self, parent, lvl, size="md"):
        k = self.key
        pad = {"a": [6, 12, 6, 12], "b": [3, 8, 3, 8], "c": [2, 8, 2, 8]}[k]
        rad = {"a": 999, "b": 4, "c": 0}[k]
        stroke = f"compat/{lvl}/fg" if k == "c" else None
        b = self.frame(parent, "CBadge", layout="horizontal", gap=6, pad=pad, fill=f"compat/{lvl}/bg", radius=rad,
                       cross="center", stroke=stroke, sw=1)
        fg = f"compat/{lvl}/fg"
        style = "caption" if k != "c" else "mono"
        self.text(b, LEVEL_GLYPH[lvl], style, fg, name="Glyph")
        self.text(b, lvl, "label" if k != "c" else "mono", fg, name="Code")
        if size == "md":
            self.text(b, LEVEL_NAMES[lvl], style, fg, name="Name")
            if k == "c":
                n = int(lvl[1])
                self.text(b, "▮" * n + "▯" * (9 - n), "mono", fg, name="Meter")
        return b

    def cover(self, parent, w, h, mono="GT", tone=0, empty=False):
        tones = self.cover_fills(tone)[0]["stops"]
        cv = self.frame(parent, "Cover", w=w, h=h, sh="fixed", sv="fixed", layout="vertical", align="center",
                        cross="center", gap=4, radius={"a": 12, "b": 6, "c": 0}[self.key],
                        fills=[{"type": "linearGradient", "stops": tones, "from": [0, 0], "to": [1, 1]}]
                        if not empty else None, fill="surface/hover" if empty else None,
                        stroke="border/subtle" if (empty or self.key == "c") else None, sw=1)
        if empty:
            self.text(cv, "+", "h1", "text/muted", name="Monogram")
            self.text(cv, "Add cover", "caption", "text/muted", name="CoverHint")
        else:
            col = "#FFFFFF" if self.key != "b" else "#14171F"
            self.text(cv, mono, "h1" if w >= 120 else ("label" if w >= 40 else "caption"), col, name="Monogram", opacity=0.55)
        return cv

    def cover_fills(self, tone):
        """Neutral placeholder gradients; never game art."""
        stops = {
            "a": [["#2B2F55", "#5B3FA8"], ["#163847", "#1F7A8C"], ["#3A2433", "#8C3B5E"], ["#2C3A1E", "#5E7A2C"]],
            "b": [["#C9D3E6", "#8EA3CC"], ["#CFE3DD", "#86B8A8"], ["#E6D6C9", "#C49A7A"], ["#DAD2E8", "#A08CC8"]],
            "c": [["#1E2418", "#3A4A2A"], ["#241E14", "#5A4318"], ["#14201F", "#2A4A46"], ["#22161A", "#4A2A32"]],
        }[self.key][tone % 4]
        return [{"type": "linearGradient", "stops": stops, "from": [0, 0], "to": [1, 1]}]

    def tile(self, parent, state, lvl="C6", title="Game Title", serial="SLUS-00000", tone=0):
        k = self.key
        w = self.d["size"].get("tile-width", 200)
        cover_h = {"a": 352, "b": 245, "c": 200}[k]
        if k == "c":
            w = 200
        t = self.frame(parent, "GameTile", layout="vertical", gap={"a": 12, "b": 8, "c": 6}[k],
                       pad={"a": 0, "b": 8, "c": 6}[k], w=w + (16 if k == "b" else 12 if k == "c" else 0),
                       sh="fixed", radius={"a": 12, "b": 10, "c": 0}[k],
                       fill={"Hover": "surface/hover", "Pressed": "surface/pressed", "Focus": "surface/default"}.get(state)
                       if k != "a" else None,
                       stroke="border/subtle" if k == "c" else None, clip=False)
        cv = self.cover(t, w, cover_h, tone=tone)
        if state == "Disabled":
            self.set(cv, opacity=0.4)
        meta = self.frame(t, "Meta", layout="vertical", gap=4, sh="fill")
        tcol = "text/disabled" if state == "Disabled" else "text/primary"
        self.text(meta, title, "body-strong" if k != "c" else "h3", tcol, name="Title")
        row = self.frame(meta, "Row", layout="horizontal", gap=8, cross="center", sh="fill")
        self.text(row, serial, "caption" if k != "c" else "mono", "text/secondary", name="Serial")
        self.inst("CBadge", row, {"Level": lvl, "Size": "sm"}, name="Badge")
        if state == "Focus":
            tgt = cv if k == "a" else t
            self.focus(tgt)
            if k == "c":
                self.set(t, fill=self.var("accent/default"))
                self.set(self.find(t, {"Title"})["Title"], fill=self.var("text/on-accent"))
                self.set(self.find(t, {"Serial"})["Serial"], fill=self.var("text/on-accent"))
        if state == "Hover" and k == "a":
            self.set(cv, effects=[self.shadow(self.d["shadow"]["2"])])
        return t

    def list_row(self, parent, state, lvl="C6", title="Game Title", serial="SLUS-00000", region="NTSC-U",
                 gstate="playable", last="2 days ago", tone=0, width=None):
        k = self.key
        h = {"a": 96, "b": 48, "c": 40}[k]
        fill = {"Default": None, "Hover": "surface/hover", "Focus": "surface/default" if k != "c" else "accent/default",
                "Pressed": "surface/pressed", "Disabled": None, "Selected": "surface/selected" if k == "b" else "surface/hover"}[state]
        r = self.frame(parent, "ListRow", layout="horizontal", gap={"a": 24, "b": 16, "c": 16}[k],
                       pad=[0, 16, 0, 16], h=h, w=width or {"a": 1728, "b": 1400, "c": 1100}[k], sh="fixed", sv="fixed",
                       cross="center", fill=fill, radius={"a": 12, "b": 6, "c": 0}[k])
        txt = "text/on-accent" if (state == "Focus" and k == "c") else ("text/disabled" if state == "Disabled" else "text/primary")
        sec = "text/on-accent" if (state == "Focus" and k == "c") else ("text/disabled" if state == "Disabled" else "text/secondary")
        if k == "c":
            self.text(r, "▶" if state == "Focus" else " ", "mono", txt, name="Caret")
        if k != "c":
            self.cover(r, {"a": 54, "b": 27}[k], {"a": 72, "b": 36}[k], tone=tone)
        tb = self.frame(r, "TitleBlock", layout="vertical" if k == "a" else "horizontal", gap=4 if k == "a" else 12,
                        sh="fill", cross="center" if k != "a" else None)
        self.text(tb, title, "body-strong" if k != "c" else "mono", txt, name="Title")
        if k == "a":
            self.text(tb, f"{serial} · {region}", "caption", sec, name="Serial")
        else:
            self.text(r, serial, "caption" if k == "b" else "mono", sec, name="Serial")
            self.text(r, region, "caption" if k == "b" else "mono", sec, name="Region")
        self.text(r, gstate, "caption" if k != "c" else "mono", sec, name="State")
        self.inst("CBadge", r, {"Level": lvl, "Size": "md" if k != "c" else "md"}, name="Badge")
        self.text(r, last, "caption" if k != "c" else "mono", sec, name="LastPlayed")
        if state == "Focus" and k != "c":
            self.focus(r)
        if state == "Focus" and k == "c":
            self.focus(r)
        return r

    def tab(self, parent, state, label="Tab"):
        k = self.key
        sel = state == "Selected"
        pad = {"a": [12, 24, 12, 24], "b": [8, 12, 8, 12], "c": [6, 12, 6, 12]}[k]
        fill = {"Hover": "surface/hover", "Pressed": "surface/pressed"}.get(state)
        if sel and k == "a":
            fill = "text/primary"
        if sel and k == "c":
            fill = "accent/default"
        t = self.frame(parent, "Tab", layout="vertical", gap=6, pad=pad, cross="center",
                       fill=fill, radius={"a": 999, "b": 6, "c": 0}[k])
        col = "text/secondary"
        if sel:
            col = {"a": "bg/base", "b": "text/primary", "c": "text/on-accent"}[k]
        if state == "Disabled":
            col = "text/disabled"
        if state in ("Hover", "Focus"):
            col = "text/primary"
        self.text(t, label.upper() if k == "c" else label, "label" if k != "a" else "body-strong", col, name="Label")
        if k == "b":
            self.rect(t, "Indicator", 24, 2, fill="accent/default" if sel else None, radius=1)
        if state == "Focus":
            self.focus(t)
        return t

    def nav_item(self, parent, state, label="Library", glyph="▦", count=None):
        k = self.key
        sel = state == "Selected"
        fill = {"Hover": "surface/hover", "Pressed": "surface/pressed", "Selected": "surface/selected" if k == "b" else "surface/default"}.get(state)
        if k == "c" and sel:
            fill = "surface/hover"
        n = self.frame(parent, "NavItem", layout="horizontal", gap=12, pad=[0, 12, 0, 12],
                       h={"a": 56, "b": 36, "c": 32}[k], w={"a": 280, "b": 224, "c": 220}[k], sh="fixed", sv="fixed",
                       cross="center", fill=fill, radius={"a": 12, "b": 6, "c": 0}[k])
        col = "text/primary" if (sel or state in ("Hover", "Focus", "Pressed")) else "text/secondary"
        if state == "Disabled":
            col = "text/disabled"
        if k == "c":
            self.text(n, "▶" if sel else " ", "mono", "accent/default", name="Caret")
        else:
            self.text(n, glyph, "body" if k == "b" else "h3", "accent/default" if sel else col, name="Glyph")
        lab = self.text(n, label.upper() if k == "c" else label, "body-strong" if k != "c" else "label", col, name="Label")
        self.set(lab, sizingH="fill")
        self.text(n, count or "", "caption", "text/secondary", name="Count")
        if state == "Focus":
            self.focus(n)
        return n

    def progress(self, parent, kind, value=0.6, width=480):
        k = self.key
        h = {"a": 12, "b": 6, "c": 16}[k]
        p = self.frame(parent, "ProgressBar", w=width, h=h, sh="fixed", sv="fixed", clip=True,
                       fill="surface/hover" if k != "c" else "bg/base",
                       radius={"a": 999, "b": 3, "c": 0}[k], stroke="border/strong" if k == "c" else None, sw=1)
        if kind == "Determinate":
            self.rect(p, "Fill", int(width * value), h, fill="accent/default", radius={"a": 999, "b": 3, "c": 0}[k])
        else:
            self.rect(p, "Fill", int(width * 0.3), h, fill="accent/default", radius={"a": 999, "b": 3, "c": 0}[k],
                      x=int(width * 0.35), y=0)
        return p

    def toast(self, parent, kind):
        k = self.key
        tone = {"Info": "status/info", "Success": "status/success", "Warning": "status/warning", "Danger": "status/danger"}[kind]
        glyph = {"Info": "i", "Success": "✓", "Warning": "!", "Danger": "✕"}[kind]
        msg = {"Info": ("Build queued", "Game Title 04 starts after the current job."),
               "Success": ("Build finished", "Game Title 03 reached C3 in 6 min 12 s."),
               "Warning": ("Image moved", "Relocate the disc image to keep building."),
               "Danger": ("Build failed at stage 3", "translate: see the log for RF-ENGINE-005.")}[kind]
        t = self.frame(parent, "Toast", layout="horizontal", gap=12, pad=16, w={"a": 520, "b": 400, "c": 480}[k], sh="fixed",
                       fill="surface/default", radius={"a": 16, "b": 8, "c": 0}[k], stroke=tone if k == "c" else "border/subtle",
                       sw=1, effects=[self.elev(2)] if k != "c" else [])
        if k != "c":
            self.rect(t, "Accent", 4, 40, fill=tone, radius=2)
        self.text(t, glyph if k != "c" else f"[{glyph}]", "body-strong" if k != "c" else "mono", tone, name="Glyph")
        col = self.frame(t, "Body", layout="vertical", gap=2, sh="fill")
        self.text(col, msg[0], "body-strong", "text/primary", name="Title")
        self.text(col, msg[1], "caption", "text/secondary", name="Message", fill_w=True)
        self.text(t, "Esc" if k != "a" else "B", "caption", "text/muted", name="Dismiss")
        return t

    def search(self, parent, state, width=None):
        k = self.key
        w = width or {"a": 480, "b": 320, "c": 360}[k]
        s = self.frame(parent, "SearchField", layout="horizontal", gap=8, pad=[0, 16, 0, 16], w=w, sh="fixed",
                       h={"a": 56, "b": 36, "c": 36}[k], sv="fixed", cross="center",
                       fill="surface/default" if k != "c" else "bg/base", radius={"a": 999, "b": 8, "c": 0}[k],
                       stroke="border/strong" if state != "Disabled" else "border/subtle", sw=1)
        col = "text/disabled" if state == "Disabled" else "text/muted"
        self.text(s, "⌕" if k != "c" else "/", "body", col, name="Glyph")
        filled = state == "Filled"
        lab = self.text(s, "title 0" if filled else ("Search by name or serial" if k != "c" else "search title or serial"),
                        "body" if k != "c" else "mono", "text/primary" if filled else col, name="Placeholder")
        self.set(lab, sizingH="fill")
        self.text(s, {"a": "Y", "b": "Ctrl F", "c": "F2"}[k], "caption", col, name="Shortcut")
        if state == "Focus":
            self.focus(s)
        if state == "Hover":
            self.set(s, fill=self.var("surface/hover"))
        return s

    def toggle(self, parent, state):
        k = self.key
        on = state in ("On", "Focus")
        if k == "c":
            t = self.frame(parent, "Toggle", layout="horizontal", gap=0, pad=[4, 8, 4, 8], cross="center",
                           fill="accent/default" if on and state != "Disabled" else None,
                           stroke="border/strong" if state != "Disabled" else "border/subtle", sw=1)
            self.text(t, "[ON ]" if on else "[OFF]", "mono",
                      "text/on-accent" if on and state != "Disabled" else ("text/disabled" if state == "Disabled" else "text/primary"),
                      name="Label")
        else:
            w, h = {"a": (64, 36), "b": (36, 20)}[k]
            t = self.frame(parent, "Toggle", layout="horizontal", pad=3, w=w, h=h, sh="fixed", sv="fixed",
                           align="max" if on else "min", cross="center", radius=999,
                           fill=("accent/default" if on else "surface/pressed") if state != "Disabled" else "surface/hover",
                           stroke="border/strong" if not on else None, sw=1)
            self.rect(t, "Knob", h - 6, h - 6, fill="text/on-accent" if on else "text/secondary", radius=999)
            if state == "Disabled":
                self.set(t, opacity=0.5)
        if state == "Focus":
            self.focus(t)
        return t

    def prompt(self, parent, device, glyph="A", label="Select"):
        k = self.key
        p = self.frame(parent, "ButtonPrompt", layout="horizontal", gap=8, cross="center")
        if device == "Gamepad":
            side = {"a": 32, "b": 22, "c": 24}[k]
            g = self.frame(p, "Key", layout="horizontal", pad=[0, 6, 0, 6], h=side, sv="fixed", align="center",
                           cross="center", radius=999, fill="text/primary", minWidth=side)
        else:
            g = self.frame(p, "Key", layout="horizontal", pad=[2, 8, 2, 8], h={"a": 32, "b": 22, "c": 24}[k], sv="fixed",
                           cross="center", radius={"a": 6, "b": 4, "c": 0}[k], stroke="text/secondary", sw=1)
        self.text(g, glyph, "label" if k != "c" else "mono", "bg/base" if device == "Gamepad" else "text/primary", name="Glyph")
        self.text(p, label, "label" if k != "c" else "mono", "text/secondary", name="Label")
        return p

    def tag(self, parent, tone, label):
        k = self.key
        col = {"Neutral": "text/secondary", "Info": "status/info", "Success": "status/success",
               "Warning": "status/warning", "Danger": "status/danger"}[tone]
        t = self.frame(parent, "Tag", layout="horizontal", gap=6, pad=[3, 10, 3, 10], cross="center",
                       radius={"a": 999, "b": 4, "c": 0}[k], stroke=col, sw=1)
        self.text(t, "●" if k != "c" else "■", "caption", col, name="Dot")
        self.text(t, label, "caption" if k != "c" else "mono", col, name="Label")
        return t

    def slider(self, parent, state, value=0.7, label="70 %", width=None):
        k = self.key
        w = width or {"a": 360, "b": 220, "c": 220}[k]
        rail_h = {"a": 8, "b": 4, "c": 6}[k]
        knob = {"a": 28, "b": 16, "c": 14}[k]
        s = self.frame(parent, "Slider", layout="horizontal", gap=12, cross="center")
        # Auto layout keeps the knob after the fill, so an instance only overrides Fill's width.
        tr = self.frame(s, "Track", layout="horizontal", gap=0, w=w, h=knob + 8, sh="fixed", sv="fixed", cross="center")
        on = "accent/default" if state != "Disabled" else "text/disabled"
        rr = rail_h if k != "c" else 0
        self.rect(tr, "Fill", max(int((w - knob) * value), 1), rail_h, fill=on, radius=rr)
        kn = self.node("ellipse" if k != "c" else "rectangle", tr, "Knob", width=knob, height=knob,
                       props={"fill": self.var("text/primary" if state != "Disabled" else "text/disabled")})
        rest = self.rect(tr, "Rest", 10, rail_h, fill="surface/pressed", radius=rr)
        self.set(rest, sizingH="fill")
        if state == "Focus":
            self.set(kn, effects=self.focus_fx())
        self.text(s, label, "body-strong" if k != "c" else "mono", "text/primary" if state != "Disabled" else "text/disabled",
                  name="Value")
        return s

    def select(self, parent, state, value="Option"):
        k = self.key
        st = self.btn_style()
        s = self.frame(parent, "Select", layout="horizontal", gap=8, pad=st["pad"], w={"a": 360, "b": 240, "c": 240}[k],
                       h=st["h"], sh="fixed", sv="fixed", cross="center",
                       fill="surface/default" if state != "Hover" else "surface/hover",
                       radius=min(st["radius"], 12), stroke="accent/default" if state == "Open" else
                       ("border/subtle" if state == "Disabled" else "border/strong"), sw=1)
        v = self.text(s, value, "body" if k != "c" else "mono", "text/disabled" if state == "Disabled" else "text/primary",
                      name="Value")
        self.set(v, sizingH="fill")
        self.text(s, "▾" if state != "Open" else "▴", "body", "text/secondary", name="Chevron")
        if state == "Focus":
            self.focus(s)
        return s

    def dialog(self, parent):
        k = self.key
        d = self.frame(parent, "Dialog", layout="vertical", gap=16, pad={"a": 40, "b": 24, "c": 24}[k],
                       w={"a": 720, "b": 480, "c": 560}[k], sh="fixed", fill="surface/default",
                       radius={"a": 24, "b": 12, "c": 0}[k], stroke="border/strong" if k == "c" else "border/subtle",
                       sw=2 if k == "c" else 1,
                       effects=[self.elev(3)])
        self.text(d, "Remove Game Title 07?" if k != "c" else "REMOVE GAME TITLE 07?", "h2", name="Title")
        self.text(d, "The library entry and its builds are deleted. Your disc image is never touched.", "body",
                  "text/secondary", name="Body", fill_w=True)
        row = self.frame(d, "Actions", layout="horizontal", gap=12, align="max", sh="fill")
        self.inst("Button", row, {"Variant": "Secondary", "State": "Focus"}, texts={"Label": "Cancel" if k != "c" else "CANCEL"})
        self.inst("Button", row, {"Variant": "Danger", "State": "Default"}, texts={"Label": "Remove entry" if k != "c" else "REMOVE ENTRY"})
        return d

    def build_components(self, page_parent):
        """Create every component set on the current page; returns the board ids."""
        P = page_parent
        boards = []

        def go(title, note, name, variants, cols):
            b = self.board(P, title, note)
            self.make_set(b, name, variants, cols)
            boards.append(b)

        go("CBadge", "Compatibility level badge. Always text (code, glyph, name), never colour alone. Size sm keeps the code and glyph.",
           "CBadge", [(f"Level={lvl}, Size={sz}", (lambda lvl, sz: lambda p: self.badge(p, lvl, sz))(lvl, sz))
                      for sz in ("md", "sm") for lvl in LEVEL_NAMES], 5)
        go("Button", "Variant x State. Focus adds the focus ring token; Disabled keeps the label readable but below 4.5:1 by design (WCAG exempts inactive controls).",
           "Button", [(f"Variant={v}, State={s}", (lambda v, s: lambda p: self.button(p, v, s, "Build"))(v, s))
                      for v in ("Primary", "Secondary", "Ghost", "Danger") for s in STATES], 5)
        go("Tag", "Game state tag; the label is the shared state name (FR-LIB-002).", "Tag",
           [(f"Tone={t}", (lambda t: lambda p: self.tag(p, t, {"Neutral": "imported", "Info": "building", "Success": "playable",
                                                               "Warning": "experimental", "Danger": "build-failed"}[t]))(t))
            for t in ("Neutral", "Info", "Success", "Warning", "Danger")], 5)
        go("GameTile", "Library tile. Cover is a neutral placeholder or the user's own local image; no art ships.", "GameTile",
           [(f"State={s}", (lambda s: lambda p: self.tile(p, s, "C6", "Game Title 01", "SLUS-00001"))(s)) for s in STATES], 5)
        go("ListRow", "Library list row.", "ListRow",
           [(f"State={s}", (lambda s: lambda p: self.list_row(p, s))(s)) for s in STATES + ["Selected"]], 1)
        go("Tab", "Tabs: Selected is the current section; Focus is the keyboard or gamepad cursor.", "Tab",
           [(f"State={s}", (lambda s: lambda p: self.tab(p, s, "Overview"))(s)) for s in ("Default", "Hover", "Focus", "Selected", "Disabled")], 5)
        go("NavItem", "Primary navigation item.", "NavItem",
           [(f"State={s}", (lambda s: lambda p: self.nav_item(p, s, "Library", "▦", "18"))(s)) for s in ("Default", "Hover", "Focus", "Selected", "Disabled")], 5)
        go("ProgressBar", "Determinate shows a known percent; Indeterminate moves (static under reduced motion).", "ProgressBar",
           [(f"Kind={kd}", (lambda kd: lambda p: self.progress(p, kd))(kd)) for kd in ("Determinate", "Indeterminate")], 2)
        go("SearchField", "Search by name or serial.", "SearchField",
           [(f"State={s}", (lambda s: lambda p: self.search(p, s))(s)) for s in ("Default", "Hover", "Focus", "Filled", "Disabled")], 5)
        go("Toggle", "Boolean setting.", "Toggle",
           [(f"State={s}", (lambda s: lambda p: self.toggle(p, s))(s)) for s in ("Off", "On", "Focus", "Disabled")], 4)
        go("ButtonPrompt", "Input hint that follows the active device (FR-INPUT-006).", "ButtonPrompt",
           [("Device=Gamepad", lambda p: self.prompt(p, "Gamepad", "A", "Select")),
            ("Device=Keyboard", lambda p: self.prompt(p, "Keyboard", "Enter", "Select"))], 2)
        go("Toast", "Transient notice; never the only place an error is reported.", "Toast",
           [(f"Kind={t}", (lambda t: lambda p: self.toast(p, t))(t)) for t in ("Info", "Success", "Warning", "Danger")], 2)
        go("Slider", "Continuous value (volume, scale). Left/Right or D-pad changes it in steps; the value is always printed.", "Slider",
           [(f"State={s}", (lambda s: lambda p: self.slider(p, s))(s)) for s in ("Default", "Focus", "Disabled")], 3)
        go("Select", "Choice from a list; opens a listbox. Unavailable options stay visible, disabled, with a reason.", "Select",
           [(f"State={s}", (lambda s: lambda p: self.select(p, s, "FSR 1"))(s)) for s in ("Default", "Hover", "Focus", "Open", "Disabled")], 5)
        b = self.board(P, "Dialog", "Modal dialog; Escape or gamepad B always closes it (FR-INPUT-003). Focus starts on the safe action.")
        dlg = self.dialog(b)
        self.rc("component.create", {"ids": [dlg]})
        boards.append(b)
        return boards
