"""Licence inventory of an engine source (EPIC-026 TASK-491, ADR-0014).

inventory.py --repo DIR --base REV --candidate REV --report FILE [--notices PATH]
             [--deny REGEX]... [--game REGEX]... [--large-bytes N] [--history-blocks] [--force]

Lists every blob that the history of BASE and CANDIDATE ever held (deleted files and old
versions included) once, with all its paths and a licence status. It reads the repository
and never writes to it. The report holds only paths, sizes, git ids, counts and short names
from the notices table: no file content, no e-mail address, no machine path.

Status of a blob: `project` (no third-party marker, covered by the root licence),
`licence-document`, `third-party-credited`, `unresolved` (a blob of the candidate tree with at
least one blocking reason) or `history` (only in older commits; reasons are kept and block only
the methods that import history). Review flags never block.

Exit 0: no blocking reason in the candidate tree (and, with --history-blocks, in history).
Exit 1: blocking reasons found; the report is still written. Exit 2: usage or input error.
"""

import argparse
import pathlib
import re
import subprocess
import sys

DEFAULT_DENY = [r"^docs/urban-reign/", r"(?i)\.pnach$"]
DEFAULT_GAME = [r"(?i)(^|[/_.\-])(gt4|gow2|gh3|urban-reign)([/_.\-]|$)", r"(?i)\.pnach$"]
DEFAULT_NOTICES = "THIRD_PARTY_NOTICES.md"
DEFAULT_LARGE = 1 << 20
ID_MIN = 12

DOCUMENT_NAME = re.compile(r"(?i)^(licen[sc]e|notice|copying|third_party_notices|authors)(\..*)?$")
UNCONFIRMED = re.compile(r"(?i)to be confirmed|could not be confirmed|licen[sc]e unknown|unknown licen[sc]e")
EMAIL = re.compile(rb"[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)*\.[A-Za-z]{2,}")
EMAIL_TEXT = re.compile(r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)*\.[A-Za-z]{2,}")
LOCAL_PATH = re.compile(rb"[A-Za-z]:\\{1,2}Users\\{1,2}|/home/[A-Za-z_][\w.\-]*/|/Users/[A-Za-z][\w.\-]*/")
SERIAL = re.compile(rb"\b(?:SL[UEP]S|SCUS|SCES|SCPS|SLPM|SLPS|SCAJ|PBPX)[-_ ]?\d{5}\b")
COPYLEFT = re.compile(rb"GNU (?:Lesser |Library |Affero )?General Public Licen[sc]e", re.I)
GPL_WORD = re.compile(rb"\b[AL]?GPL\b")
SPDX = re.compile(rb"SPDX-License-Identifier:\s*([A-Za-z0-9.+\-]+)")
NAMES_LICENCE = re.compile(
	rb"Academic Free Licen[sc]e|Apache Licen[sc]e|BSD[- ]?[23]|MIT licen[sc]e|zlib licen[sc]e|ISC licen[sc]e", re.I)
PUBLIC_DOMAIN = re.compile(rb"public domain", re.I)
FAMILIES = {
	"bsd": re.compile(rb"Redistribution and use in source and binary forms", re.I),
	"mit": re.compile(rb"Permission is hereby granted, free of charge", re.I),
	"zlib": re.compile(rb"provided ['\"]as-is['\"]", re.I),
	"isc": re.compile(rb"Permission to use, copy, modify, and(?:/or)? distribute this software", re.I),
	"apache": re.compile(rb"Licensed under the Apache Licen[sc]e", re.I),
	"afl": re.compile(rb"Licensed under the Academic Free Licen[sc]e", re.I),
}
SPDX_FAMILY = {"mit": "mit", "zlib": "zlib", "isc": "isc", "apache-2.0": "apache", "afl-2.0": "afl", "afl-3.0": "afl"}


class InputError(Exception):
	pass


class Entry:
	def __init__(self, blob, size, scope):
		self.blob = blob
		self.size = size
		self.scope = scope
		self.paths = set()
		self.tree_paths = set()
		self.modes = set()
		self.flags = set()
		self.unresolved = []
		self.status = "project"

	def add_unresolved(self, reason, detail=""):
		if (reason, detail) not in self.unresolved:
			self.unresolved.append((reason, detail))


class Result:
	def __init__(self):
		self.entries = []
		self.gitlink_entries = []
		self.gitlinks = []
		self.base = self.candidate = ""
		self.commits = 0
		self.notices_blob = None
		self.rows = []
		self.deny = []
		self.game = []

	def blocking(self, scope):
		found = [e for e in self.entries if e.scope == scope and e.unresolved]
		if scope == "candidate":
			found += self.gitlink_entries
		return found

	def game_specific(self, scope="candidate"):
		hit = set()
		for e in self.entries:
			if e.scope == scope and e.flags & {"game-named-path", "serial-in-content"}:
				hit |= e.paths if scope == "history" else e.tree_paths
		return sorted(hit)


def unsafe_path(path):
	if not path or path.startswith("/") or "\\" in path or re.match(r"^[A-Za-z]:", path):
		return True
	parts = path.split("/")
	return any(p in ("", ".", "..", ".git") for p in parts)


def run_git(repo, *args, input=None):
	try:
		proc = subprocess.run(
			["git", "-c", "core.quotepath=off", "-C", str(repo), *args],
			capture_output=True, input=input, check=False,
		)
	except OSError as error:
		raise InputError(f"git could not run: {error.strerror}")
	if proc.returncode != 0:
		raise InputError(f"git {args[0]} failed: {proc.stderr.decode('utf-8', 'replace').strip()[:200]}")
	return proc.stdout


def resolve(repo, rev):
	out = run_git_checked(repo, "rev-parse", "--verify", "--quiet", rev + "^{commit}", what=rev)
	return out.decode().strip()


def run_git_checked(repo, *args, what):
	try:
		return run_git(repo, *args)
	except InputError:
		raise InputError(f"revision not found: {what}")


def parse_notices(text, known_paths):
	rows = []
	for line in text.splitlines():
		if not line.startswith("|"):
			continue
		cells = [c.strip() for c in line.strip().strip("|").split("|")]
		if len(cells) < 2 or all(re.fullmatch(r":?-+:?", c) for c in cells):
			continue
		tokens = []
		for token in re.findall(r"`([^`\s|]+)`", line):
			prefix = token if token.endswith("/") else token + "/"
			if token in known_paths or any(p.startswith(prefix) for p in known_paths):
				tokens.append(token)
		rows.append({
			"name": EMAIL_TEXT.sub("[removed]", cells[0])[:80],
			"tokens": tokens,
			"unconfirmed": bool(UNCONFIRMED.search(line)),
			"afl": bool(re.search(r"(?i)academic free", cells[1])),
		})
	return rows


def row_covers(row, path):
	for token in row["tokens"]:
		if path == token or path.startswith(token if token.endswith("/") else token + "/"):
			return True
	return False


def read_history(repo, revs):
	"""Every (blob, mode, path) that any commit of the history introduced."""
	out = run_git(repo, "log", "--no-renames", "-m", "--raw", "--no-abbrev", "--root", "--format=", "-z", *revs)
	tokens = out.decode("utf-8", "surrogateescape").split("\0")
	pairs = []
	i = 0
	while i < len(tokens):
		token = tokens[i]
		if token.startswith(":"):
			fields = token[1:].split()
			path = tokens[i + 1]
			i += 2
			new_mode, new_sha = fields[1], fields[3]
			if set(new_sha) != {"0"}:
				pairs.append((new_sha, new_mode, path))
		else:
			i += 1
	return pairs


def read_tree(repo, rev):
	out = run_git(repo, "ls-tree", "-r", "-z", "--long", rev).decode("utf-8", "surrogateescape")
	items = []
	for record in out.split("\0"):
		if not record:
			continue
		meta, path = record.split("\t", 1)
		mode, kind, sha, size = meta.split()
		items.append((mode, kind, sha, path))
	return items


def read_blobs(repo, shas):
	shas = sorted(shas)
	if not shas:
		return {}
	data = run_git(repo, "cat-file", "--batch", input=("\n".join(shas) + "\n").encode())
	found = {}
	pos = 0
	while pos < len(data):
		eol = data.index(b"\n", pos)
		header = data[pos:eol].split()
		if header[1] == b"missing":
			raise InputError("object missing: " + header[0].decode())
		size = int(header[2])
		found[header[0].decode()] = data[eol + 1:eol + 1 + size]
		pos = eol + 1 + size + 1
	return found


def families_of(content):
	found = {name for name, rx in FAMILIES.items() if rx.search(content)}
	copyleft = bool(COPYLEFT.search(content))
	for match in SPDX.finditer(content):
		ident = match.group(1).decode().lower()
		if re.match(r"^(a|l)?gpl", ident):
			copyleft = True
		else:
			found.add(SPDX_FAMILY.get(ident, "spdx:" + ident))
	return found, copyleft


def scan(repo, base, candidate, deny=None, game=None, notices=DEFAULT_NOTICES, large_bytes=DEFAULT_LARGE):
	if not pathlib.Path(repo).is_dir():
		raise InputError("repository not found")
	deny_rx = [re.compile(p) for p in (DEFAULT_DENY if deny is None else deny)]
	game_rx = [re.compile(p) for p in (DEFAULT_GAME if game is None else game)]
	result = Result()
	result.base, result.candidate = resolve(repo, base), resolve(repo, candidate)
	result.deny, result.game = [r.pattern for r in deny_rx], [r.pattern for r in game_rx]
	revs = sorted({result.base, result.candidate})
	result.commits = int(run_git(repo, "rev-list", "--count", *revs).decode())

	pairs = read_history(repo, revs)
	tree = read_tree(repo, result.candidate)
	modes, history_paths, tree_paths = {}, {}, {}
	for sha, mode, path in pairs:
		if mode == "160000":
			continue
		history_paths.setdefault(sha, set()).add(path)
		modes.setdefault(sha, set()).add(mode)
	for mode, kind, sha, path in tree:
		if kind == "commit":
			result.gitlinks.append(path)
			entry = Entry(sha, 0, "candidate")
			entry.paths.add(path)
			entry.tree_paths.add(path)
			entry.status = "unresolved"
			entry.add_unresolved("gitlink", "submodule entry")
			result.gitlink_entries.append(entry)
			continue
		history_paths.setdefault(sha, set()).add(path)
		tree_paths.setdefault(sha, set()).add(path)
		modes.setdefault(sha, set()).add(mode)
	result.gitlinks.sort()

	contents = read_blobs(repo, history_paths)
	known = set().union(*history_paths.values()) if history_paths else set()
	notices_text = ""
	try:
		out = run_git(repo, "rev-parse", "--verify", "--quiet", f"{result.candidate}:{notices}")
		result.notices_blob = out.decode().strip()
		notices_text = read_blobs(repo, [result.notices_blob])[result.notices_blob].decode("utf-8", "replace")
	except InputError:
		pass
	result.rows = parse_notices(notices_text, known)

	lowered = {}
	for sha, paths in tree_paths.items():
		for p in paths:
			lowered.setdefault(p.lower(), set()).add(p)
	collisions = {p for group in lowered.values() if len(group) > 1 for p in group}

	for sha in sorted(history_paths):
		content = contents[sha]
		scope = "candidate" if sha in tree_paths else "history"
		entry = Entry(sha, len(content), scope)
		entry.paths = set(history_paths[sha])
		entry.tree_paths = set(tree_paths.get(sha, ()))
		entry.modes = modes[sha]
		result.entries.append(entry)
		classify(entry, content, result, deny_rx, game_rx, collisions, large_bytes)
	result.entries.sort(key=lambda e: (e.scope != "candidate", sorted(e.paths)[0], e.blob))
	return result


def classify(entry, content, result, deny_rx, game_rx, collisions, large_bytes):
	paths = entry.tree_paths if entry.scope == "candidate" else entry.paths
	for path in sorted(paths):
		if any(rx.search(path) for rx in deny_rx):
			entry.add_unresolved("disallowed-path", "")
		if unsafe_path(path):
			entry.add_unresolved("unsafe-path", "")
		if path in collisions and entry.scope == "candidate":
			entry.add_unresolved("case-collision", "")
		if any(p.startswith(".") for p in path.split("/")):
			entry.flags.add("hidden-path")
		if any(rx.search(path) for rx in game_rx):
			entry.flags.add("game-named-path")
	if "120000" in entry.modes:
		entry.add_unresolved("symlink", "")
	if "100755" in entry.modes:
		entry.flags.add("executable")
	if entry.size > large_bytes:
		entry.flags.add("large")
	binary = b"\0" in content[:8000]
	if binary:
		entry.add_unresolved("binary-content", "")
	document = all(DOCUMENT_NAME.match(p.rsplit("/", 1)[-1]) for p in paths)

	covering = [r for r in result.rows if any(row_covers(r, p) for p in paths)]
	for row in covering:
		if row["unconfirmed"]:
			entry.add_unresolved("licence-unconfirmed", row["name"])
		if row["afl"]:
			entry.flags.add("afl-row")
	if not binary and not document:
		if EMAIL.search(content):
			entry.flags.add("email-text")
		if LOCAL_PATH.search(content):
			entry.flags.add("local-path")
		if SERIAL.search(content):
			entry.flags.add("serial-in-content")
		if GPL_WORD.search(content):
			entry.flags.add("gpl-word")
		if NAMES_LICENCE.search(content):
			entry.flags.add("names-a-licence")
		if PUBLIC_DOMAIN.search(content):
			entry.flags.add("public-domain-claim")
		found, copyleft = families_of(content)
		if copyleft:
			entry.add_unresolved("copyleft-text", "")
		elif len(found) > 1:
			entry.add_unresolved("ambiguous-licence", ", ".join(sorted(found)))
		elif found and not covering:
			entry.add_unresolved("notice-missing", next(iter(found)))
		credited = bool(found) or bool(covering)
	else:
		credited = False

	if entry.scope == "history":
		entry.status = "history"
	elif entry.unresolved:
		entry.status = "unresolved"
	elif document:
		entry.status = "licence-document"
	elif credited:
		entry.status = "third-party-credited"
	else:
		entry.status = "project"


def safe(text):
	return "".join(c if c.isprintable() and c != "|" else f"\\x{ord(c):02x}" if ord(c) < 256 else "?" for c in text)


def short_ids(entries):
	length = ID_MIN
	blobs = [e.blob for e in entries]
	while len({b[:length] for b in blobs}) != len(set(blobs)):
		length += 1
	return length


def render(result):
	lines = ["# Engine licence inventory", ""]
	lines += [
		"Generated by `tools/engine-import/inventory.py`. It lists every blob of the history once, "
		"with its paths and licence status. It holds only paths, sizes, git ids and counts: no file "
		"content, no e-mail address and no machine path. Blob ids are shortened to a unique prefix.",
		"",
		"## Inputs",
		"",
		f"- Base commit: `{result.base}`",
		f"- Candidate commit: `{result.candidate}`",
		f"- Commits walked: {result.commits}",
		f"- Notices file blob: {'`' + result.notices_blob + '`' if result.notices_blob else 'absent'}"
		f", with {len(result.rows)} table rows and {sum(1 for r in result.rows if r['tokens'])} rows that name paths",
		f"- Disallowed path patterns: {', '.join('`' + safe(p) + '`' for p in result.deny) or 'none'}",
		"",
	]
	counts = {}
	for e in result.entries:
		counts[(e.scope, e.status)] = counts.get((e.scope, e.status), 0) + 1
	lines += ["## Totals", "", "| Scope | Status | Blobs |", "| --- | --- | --- |"]
	for (scope, status), n in sorted(counts.items()):
		lines.append(f"| {scope} | {status} | {n} |")
	cand = sum(1 for e in result.entries if e.scope == "candidate")
	lines += [
		"",
		f"Blobs: {len(result.entries)} ({cand} in the candidate tree, {len(result.entries) - cand} only in history). "
		f"Submodule entries in the candidate tree: {len(result.gitlinks)}.",
		"",
	]
	length = short_ids(result.entries)
	for scope, title, note in (
		("candidate", "Blocking items in the candidate tree",
		 "Each blocks the import by every method until it is cleared."),
		("history", "Blocking items that exist only in history",
		 "Each blocks the methods that import history (A and B). Method C imports no history."),
	):
		lines += [f"## {title}", "", note, ""]
		items = result.blocking(scope)
		if not items:
			lines += ["None.", ""]
			continue
		lines += ["| Reason | Detail | Blob | Paths |", "| --- | --- | --- | --- |"]
		for e in sorted(items, key=lambda e: (sorted(e.paths)[0], e.blob)):
			for reason, detail in e.unresolved:
				lines.append(f"| {reason} | {safe(detail)} | {e.blob[:length]} | {safe(', '.join(sorted(e.paths)))} |")
		lines.append("")
	flags = {}
	for e in result.entries:
		for f in e.flags:
			flags.setdefault(f, []).append(e)
	lines += ["## Review flags", "",
		"These never block by themselves. A person reads each listed file before the import.", ""]
	if flags:
		lines += ["| Flag | Blobs in the tree | Blobs only in history | Paths in the candidate tree |", "| --- | --- | --- | --- |"]
		for f in sorted(flags):
			tree = [e for e in flags[f] if e.scope == "candidate"]
			where = sorted(set().union(*[e.tree_paths for e in tree])) if tree else []
			shown = ", ".join(safe(p) for p in where[:40]) + (f", and {len(where) - 40} more" if len(where) > 40 else "")
			lines.append(f"| {f} | {len(tree)} | {len(flags[f]) - len(tree)} | {shown} |")
	else:
		lines.append("None.")
	lines += ["", "## Game-specific files", ""]
	for scope in ("candidate", "history"):
		names = result.game_specific(scope)
		lines.append(f"- {scope}: " + (", ".join(safe(n) for n in names) if names else "none"))
	lines += ["", "## All blobs", "",
		"| Blob | Bytes | Scope | Status | Flags | Paths |", "| --- | --- | --- | --- | --- | --- |"]
	for e in result.entries:
		lines.append(
			f"| `{e.blob[:length]}` | {e.size} | {e.scope} | {e.status} | {' '.join(sorted(e.flags))} | "
			f"{safe(', '.join(sorted(e.paths)))} |")
	return "\n".join(lines) + "\n"


def main(argv=None):
	parser = argparse.ArgumentParser(description="Licence inventory of an engine source.")
	parser.add_argument("--repo", required=True)
	parser.add_argument("--base", required=True)
	parser.add_argument("--candidate", required=True)
	parser.add_argument("--report", required=True)
	parser.add_argument("--notices", default=DEFAULT_NOTICES)
	parser.add_argument("--deny", action="append")
	parser.add_argument("--game", action="append")
	parser.add_argument("--large-bytes", type=int, default=DEFAULT_LARGE)
	parser.add_argument("--history-blocks", action="store_true")
	parser.add_argument("--force", action="store_true")
	args = parser.parse_args(argv)
	report = pathlib.Path(args.report)
	try:
		if report.exists() and not args.force:
			raise InputError("report file exists; use --force to replace it")
		result = scan(args.repo, args.base, args.candidate, args.deny, args.game, args.notices, args.large_bytes)
	except InputError as error:
		print(f"inventory: {error}", file=sys.stderr)
		return 2
	report.write_text(render(result), encoding="utf-8", newline="\n")
	blocked = result.blocking("candidate") + (result.blocking("history") if args.history_blocks else [])
	print(f"inventory: {len(result.entries)} blobs, {len(result.blocking('candidate'))} blocking in the tree, "
		f"{len(result.blocking('history'))} only in history")
	return 1 if blocked else 0


if __name__ == "__main__":
	sys.exit(main())
