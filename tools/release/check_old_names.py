"""Old-names check (EPIC-028 TASK-550, ADR-0019).

check_old_names.py [--root DIR] [--allowlist FILE] [--list-allowed]

Searches every file tracked by git, and every tracked path, for the names the project
had before REFORGEON: any `reforge` that is not followed by `on` (this covers
`ps2-reforge`, `reforge-core`, `reforge_core`, `REFORGE_` and the rest), and the doubled
`reforgeonon` that a mechanical rename run twice leaves behind. An occurrence passes only
when an entry of the allow-list (tools/release/old_names_allowlist.toml) covers it.

Entry fields: `path` (glob; `*` also matches `/`), `line` (optional regular expression; each
old name on the line, or in the path for a path occurrence, must lie inside one of its matches)
and `reason` (required). An entry
that covers nothing is reported too, so the list cannot go stale.

Files that are not valid UTF-8 text (a NUL byte in the first 8 KiB) are skipped.
Exit 0 on pass, 1 on findings, 2 on a usage or input error.
"""

import argparse
import fnmatch
import pathlib
import re
import subprocess
import sys
import tomllib

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent.parent
DEFAULT_ALLOWLIST = HERE / "old_names_allowlist.toml"

OLD_NAME = re.compile(r"reforge(?!on)", re.IGNORECASE)
DOUBLED_NAME = re.compile(r"reforgeonon", re.IGNORECASE)
SHOWN_LIMIT = 200


class InputError(Exception):
	pass


def load_allowlist(path):
	try:
		data = tomllib.loads(pathlib.Path(path).read_text(encoding="utf-8"))
	except (OSError, tomllib.TOMLDecodeError) as err:
		raise InputError(f"cannot read the allow-list {path}: {err}") from err
	entries = []
	for index, raw in enumerate(data.get("allow", []), start=1):
		unknown = set(raw) - {"path", "line", "reason"}
		if unknown:
			raise InputError(f"allow entry {index}: unknown fields {sorted(unknown)}")
		if not isinstance(raw.get("path"), str) or not raw["path"]:
			raise InputError(f"allow entry {index}: `path` is required")
		if not isinstance(raw.get("reason"), str) or not raw["reason"].strip():
			raise InputError(f"allow entry {index} ({raw['path']}): `reason` is required")
		line = None
		if "line" in raw:
			try:
				line = re.compile(raw["line"])
			except (re.error, TypeError) as err:
				raise InputError(f"allow entry {index} ({raw['path']}): bad `line` pattern: {err}") from err
		entries.append({"path": raw["path"], "line": line, "reason": raw["reason"].strip(), "hits": 0})
	return entries


def tracked_files(root):
	try:
		out = subprocess.run(
			["git", "ls-files", "-z"], cwd=root, check=True, capture_output=True,
		).stdout
	except (OSError, subprocess.CalledProcessError) as err:
		raise InputError(f"cannot list the files tracked by git in {root}: {err}") from err
	return [name for name in out.decode("utf-8", errors="surrogateescape").split("\0") if name]


def find_occurrences(root, names):
	"""Returns (path, line number, text) for every old name; line number 0 means the path."""
	found = []
	for name in names:
		if OLD_NAME.search(name) or DOUBLED_NAME.search(name):
			found.append((name, 0, name))
		file = pathlib.Path(root) / name
		if file.is_symlink() or not file.is_file():
			continue
		data = file.read_bytes()
		if b"\0" in data[:8192]:
			continue
		for number, text in enumerate(data.decode("utf-8", errors="replace").splitlines(), start=1):
			if OLD_NAME.search(text) or DOUBLED_NAME.search(text):
				found.append((name, number, text))
	return found


def old_name_spans(text):
	"""The (start, end) of every old name in `text`."""
	return [m.span() for pattern in (OLD_NAME, DOUBLED_NAME) for m in pattern.finditer(text)]


def covering_entry(path, text, span, entries):
	"""The first entry for `path` whose pattern matches around the old name at `span`."""
	for entry in entries:
		if not fnmatch.fnmatchcase(path, entry["path"]):
			continue
		if entry["line"] is None:
			return entry
		for found in entry["line"].finditer(text):
			if found.start() <= span[0] and span[1] <= found.end():
				return entry
	return None


def classify(occurrences, entries):
	"""Splits occurrences into (rejected, allowed); counts hits on the entries.

	A line passes only when every old name on it lies inside a match of an entry's `line` pattern,
	so an allowed name cannot hide another one on the same line.
	"""
	rejected, allowed = [], []
	for path, number, text in occurrences:
		covering = [covering_entry(path, text, span, entries) for span in old_name_spans(text)]
		if covering and all(covering):
			covering[0]["hits"] += 1
			allowed.append((path, number, covering[0]))
			for entry in covering[1:]:
				if entry is not covering[0]:
					entry["hits"] += 1
		else:
			rejected.append((path, number, text))
	return rejected, allowed


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("--root", type=pathlib.Path, default=REPO)
	parser.add_argument("--allowlist", type=pathlib.Path, default=DEFAULT_ALLOWLIST)
	parser.add_argument("--list-allowed", action="store_true", help="print the occurrences each allow entry covers")
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	try:
		entries = load_allowlist(args.allowlist)
		occurrences = find_occurrences(args.root, tracked_files(args.root))
	except InputError as err:
		print(f"check_old_names: {err}", file=sys.stderr)
		return 2
	rejected, allowed = classify(occurrences, entries)
	unused = [entry for entry in entries if entry["hits"] == 0]

	for path, number, text in rejected[:SHOWN_LIMIT]:
		where = f"{path}:{number}" if number else f"{path} (path)"
		print(f"{where}: {text.strip()[:160]}")
	if len(rejected) > SHOWN_LIMIT:
		print(f"... and {len(rejected) - SHOWN_LIMIT} more")
	for entry in unused:
		print(f"unused allow entry: {entry['path']} ({entry['reason']})")
	if args.list_allowed:
		for entry in entries:
			pattern = entry["line"].pattern if entry["line"] else "(whole file)"
			print(f"allowed {entry['hits']:5} x {entry['path']} {pattern} -- {entry['reason']}")

	files = len({path for path, _, _ in rejected})
	print(
		f"old names: {len(rejected)} occurrences in {files} files not allowed; "
		f"{len(allowed)} allowed by {len(entries) - len(unused)} entries; {len(unused)} unused entries"
	)
	return 1 if rejected or unused else 0


if __name__ == "__main__":
	sys.exit(main())
