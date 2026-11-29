"""Write the copy deck of docs/design/launcher-reforgeon.md from copy_b2.py, and check the copy.

Usage:
    python -I docs/design/tools/gen_copy_deck.py           rewrite the deck between its two markers
    python -I docs/design/tools/gen_copy_deck.py --check   exit 1 if the document differs from copy_b2.py

The check also fails when a key belongs to no group, or when a text of the main path holds a word the
simple flow does not use: an error code, a compatibility level, evidence, an engine name, a stage name,
or a claim that a game plays.
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from copy_b2 import T  # noqa: E402

DOC = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "launcher-reforgeon.md")
START, END = "<!-- copy-deck:start -->", "<!-- copy-deck:end -->"

# (heading, screens, keys or prefixes). A key matches the first group that lists it or its prefix.
GROUPS = [
    ("Shell", "every screen", ["nav.", "status.tools_", "status.offline"]),
    ("Home and the three steps", "F01 to F18", ["home.", "step.disc", "step.folder", "step.build", "folder.chosen",
                                                "target.label", "target.value", "target.change", "build."]),
    ("Drop zone", "F01, F02, F06, F17", ["zone."]),
    ("Checking and recognised", "F03, F04, F05", ["check.", "found.", "read.title"]),
    ("Notices of the flow", "F06, F07, F08, F17 and step 1 or 2", ["invalid.", "unsupported.", "space.", "unavailable.", "several.",
                                                                  "already.", "relocated.", "samegame.", "picker.", "folder.",
                                                                  "tools."]),
    ("Building and saving", "F09, F10, F11, F18", ["building.", "step.", "stop.", "saving."]),
    ("How it ends", "F12, F13, F14", ["cancelled.", "failed.", "finished."]),
    ("Behind Details", "F13, L06, S02, S03", ["details."]),
    ("Offline, download and preparing", "F15, E01, E02, E03", ["offline.", "consent.", "prepare."]),
    ("Target picker", "F16", ["target."]),
    ("Key file", "E04, E05", ["key."]),
    ("Library", "L01 to L04", ["library.", "tray.", "status."]),
    ("Game page", "L05, L06", ["game."]),
    ("Settings", "S01", ["settings."]),
]

# Words that do not belong on the main path (principle 2 of the epic). Behind Details they are allowed.
BANNED = re.compile(r"RF-|engine|compatib|playable|ready to play|evidence|\bC[0-9]\b|\blevel\b|\bstage\b|\bfake\b", re.I)
DETAILS_KEYS = ("details.", "game.tab.", "game.analyse", "game.settings")


def group_of(key):
    for i, (_, _, pats) in enumerate(GROUPS):
        if any(key == p or (p.endswith(".") and key.startswith(p)) or (not p.endswith(".") and key.startswith(p)) for p in pats):
            return i
    raise SystemExit(f"copy key without a group: {key}")


def cell(text):
    """Host names are written in code spans, so a Markdown linter does not take them for bare links."""
    return re.sub(r"(?:www\.)?[a-z]+\.(?:org|com)", lambda m: f"`{m.group(0)}`", text)


def deck():
    by = {i: [] for i in range(len(GROUPS))}
    for key, text in T.items():
        by[group_of(key)].append((key, text))
    out = []
    for i, (heading, screens, _) in enumerate(GROUPS):
        out += [f"### 6.{i + 1} {heading}", "", f"Screens: {screens}.", "", "| Key | English text |", "| --- | --- |"]
        out += [f"| `{k}` | {cell(t)} |" for k, t in by[i]]
        out.append("")
    return "\n".join(out)


def banned():
    bad = []
    for key, text in T.items():
        if key.startswith(DETAILS_KEYS):
            continue
        m = BANNED.search(text)
        if m:
            bad.append((key, m.group(0)))
    return bad


def main(check):
    bad = banned()
    for key, word in bad:
        print(f"main-path text with a banned word: {key}: {word!r}")
    with open(DOC, encoding="utf-8", newline="") as f:
        doc = f.read()
    if START not in doc or END not in doc:
        raise SystemExit("markers not found in launcher-reforgeon.md")
    head, rest = doc.split(START, 1)
    tail = rest.split(END, 1)[1]
    new = head + START + "\n\n" + deck() + "\n" + END + tail
    if check:
        if new != doc:
            print("launcher-reforgeon.md is out of date: run gen_copy_deck.py")
            return 1
        print(f"copy deck up to date: {len(T)} strings")
        return 1 if bad else 0
    with open(DOC, "w", encoding="utf-8", newline="") as f:
        f.write(new)
    print(f"wrote the copy deck: {len(T)} strings")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main("--check" in sys.argv))
