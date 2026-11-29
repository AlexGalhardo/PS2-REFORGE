"""Placeholder data and layout helpers shared by the three launcher models.

All names are generic: no real game titles, serials, covers or trademarks."""

# (title, serial, region, state, level, last played, tone)
GAMES = [
    ("Game Title 01", "SLUS-00001", "NTSC-U", "playable", "C7", "yesterday", 0),
    ("Game Title 02", "SLES-00002", "PAL", "experimental", "C5", "3 days ago", 1),
    ("Game Title 03", "SLUS-00003", "NTSC-U", "playable", "C6", "2 days ago", 2),
    ("Game Title 04", "SLPS-00004", "NTSC-J", "building", "C2", "never", 3),
    ("Game Title 05", "SLUS-00005", "NTSC-U", "built", "C3", "never", 0),
    ("Game Title 06", "SLES-00006", "PAL", "imported", "C1", "never", 1),
    ("Game Title 07", "SLUS-00007", "NTSC-U", "build-failed", "C2", "never", 2),
    ("Game Title 08", "SLUS-00008", "NTSC-U", "unsupported", "C4", "last month", 3),
    ("Game Title 09", "SLES-00009", "PAL", "playable", "C8", "last week", 0),
    ("Game Title 10", "SLUS-00010", "NTSC-U", "update-available", "C6", "5 days ago", 1),
    ("Game Title 11", "SLPS-00011", "NTSC-J", "analyzing", "C1", "never", 2),
    ("Game Title 12", "SLUS-00012", "NTSC-U", "playable", "C9", "today", 3),
    ("Game Title 13", "SLES-00013", "PAL", "experimental", "C4", "2 weeks ago", 0),
    ("Game Title 14", "SLUS-00014", "NTSC-U", "built", "C3", "never", 1),
    ("Game Title 15", "SLUS-00015", "NTSC-U", "imported", "C1", "never", 2),
    ("Game Title 16", "SLPS-00016", "NTSC-J", "playable", "C6", "last week", 3),
    ("Game Title 17", "SLES-00017", "PAL", "experimental", "C5", "yesterday", 0),
    ("Game Title 18", "SLUS-00018", "NTSC-U", "imported", "C0", "never", 1),
]

STAGES = [
    ("disc", "ok", "0:04"), ("executable", "ok", "0:21"), ("translate", "ok", "2:48"),
    ("explore", "running", "0:59"), ("vector-units", "pending", "—"), ("build", "pending", "—"),
]

LOG = [
    "[engine] == [1/6] disc",
    "[engine] == [2/6] executable",
    "[engine] == [3/6] translate",
    "[reforgeon] stage translate ok in 2 min 48 s",
    "[engine] == [4/6] explore",
    "[engine] explore: 61 % of discovered functions visited",
]

ENGINE_REF = "3f2a9c1"  # placeholder short reference, not a real commit
FOCUSED = 2  # index of Game Title 03

STATE_TONE = {
    "playable": "Success", "experimental": "Warning", "unsupported": "Danger", "build-failed": "Danger",
    "building": "Info", "analyzing": "Info", "analysis-pending": "Info", "built": "Neutral",
    "imported": "Neutral", "update-available": "Info", "running": "Info",
}


def screen(b, name, w, h, x, y, layout="vertical", fill="bg/base"):
    s = b.frame(None, name, layout=layout, w=w, h=h, sh="fixed", sv="fixed", fill=fill, clip=True, x=x, y=y)
    return s


def tile_inst(b, parent, idx, state="Default"):
    t, serial, region, gstate, lvl, last, tone = GAMES[idx]
    iid = b.inst("GameTile", parent, {"State": state}, texts={
        "Title": t, "Serial": serial, "Monogram": t[-2:],
        "Cover": {"fills": b.cover_fills(tone)}})
    b.nested(iid, "Badge", {"Level": lvl, "Size": "sm"})
    return iid


def row_inst(b, parent, idx, state="Default", **setp):
    t, serial, region, gstate, lvl, last, tone = GAMES[idx]
    iid = b.inst("ListRow", parent, {"State": state}, texts={
        "Title": t, "Serial": serial if b.key != "a" else f"{serial} · {region}", "Region": region,
        "State": gstate, "LastPlayed": last, "Monogram": t[-2:]}, **setp)
    b.nested(iid, "Badge", {"Level": lvl, "Size": "md"})
    return iid


def kv(b, parent, rows, key_w=200, key_style="caption", val_style="body", gap=8):
    box = b.frame(parent, "KeyValue", layout="vertical", gap=gap, sh="fill")
    for k, v in rows:
        r = b.frame(box, f"KV/{k}", layout="horizontal", gap=16, sh="fill", cross="center")
        b.text(r, k, key_style, "text/secondary", w=key_w)
        b.text(r, v, val_style, "text/primary", name=f"Value/{k}")
    return box
