"""Licence inventory of an engine source (EPIC-026 TASK-491, ADR-0014).

inventory.py --repo DIR --base REV --candidate REV --report FILE
             [--notices PATH | --no-notices] [--deny REGEX]... [--game REGEX]...
             [--large-bytes N] [--history-blocks] [--force]

Lists every blob that the history of BASE and CANDIDATE ever held (deleted files and old
versions included) once, with all its paths and a licence status. It reads the repository
and never writes to it. Everything it prints or writes holds only paths, sizes, git ids,
counts and short names from the notices table, with e-mail addresses and user directories
removed (a path that needed it carries the review flag `redacted-path`; the blob id finds
the original locally). It never prints file content.

Every (blob, path, mode) of the history is checked, not only the ones of the candidate tree.
A reason found only in an old path or mode of a blob is a history reason: it blocks the
methods that import history (A and B) and is kept apart from the reasons of the tree.

Status of a blob: `project`, `licence-document`, `third-party-credited`, `unresolved` (a blob
of the candidate tree with at least one blocking reason) or `history` (only in older commits).
Review flags never block.

The notices file is required (it carries the "to be confirmed" rows); a repository without one
needs the explicit option --no-notices.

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

# Known licence documents: exact names, no extension or .txt, .md, .rst. Nothing else is exempt.
DOCUMENT_NAME = re.compile(r"(?i)^(licen[sc]es?|notice|copying|third_party_notices|authors)(\.(txt|md|rst))?$")
UNCONFIRMED = re.compile(r"(?i)to be confirmed|could not be confirmed|licen[sc]e unknown|unknown licen[sc]e")
EMAIL = re.compile(rb"[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)*\.[A-Za-z]{2,}")
EMAIL_TEXT = re.compile(r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)*\.[A-Za-z]{2,}")
LOCAL_PATH = re.compile(rb"[A-Za-z]:\\{1,2}Users\\{1,2}|/home/[A-Za-z_][\w.\-]*/|/Users/[A-Za-z][\w.\-]*/")
USER_DIR_TEXT = re.compile(
	r"[A-Za-z]:\\{1,2}Users\\{1,2}[^\\/\s]+|(?:(?<=/)|^)(?:home|Users)/[^/\s]+|/(?:home|Users)/[^/\s]+")
SERIAL = re.compile(rb"\b(?:SL[UEP]S|SCUS|SCES|SCPS|SLPM|SLPS|SCAJ|PBPX)[-_ ]?\d{5}\b")
COPYLEFT = re.compile(rb"GNU (?:Lesser |Library |Affero )?General Public Licen[sc]e", re.I)
GPL_WORD = re.compile(rb"\b[AL]?GPL\b")
SPDX_TAG = re.compile(rb"SPDX-License-Identifier:([^\r\n]*)")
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
SPDX_ID = re.compile(r"^[A-Za-z0-9.\-:]+\+?$")
SPDX_COPYLEFT = re.compile(r"(?i)^[al]?gpl")
LINE_PREFIX = re.compile(rb"^[ \t]*(?:(?:/\*+|\*+/?|//+|#+|;+|--+|<!--)[ \t]*)+")
LINE_SUFFIX = re.compile(rb"[ \t]*(?:\*+/|-->)[ \t]*$")
TERMINATOR = re.compile(rb"[ \t]*(?:\*+/|-->|\"\"\"|''')[ \t]*$")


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
		self.history_unresolved = []
		self.status = "project"
		self.in_tree = scope == "candidate"

	def add_unresolved(self, reason, detail=""):
		if (reason, detail) not in self.unresolved:
			self.unresolved.append((reason, detail))


class Result:
	def __init__(self):
		self.entries = []
		self.gitlink_entries = []
		self.history_gitlink_entries = []
		self.row_entries = []
		self.gitlinks = []
		self.history_gitlinks = []
		self.base = self.candidate = ""
		self.commits = 0
		self.notices = None
		self.notices_blob = None
		self.rows = []
		self.deny = []
		self.game = []

	def blocking(self, scope):
		if scope == "candidate":
			return [e for e in self.entries if e.scope == "candidate" and e.unresolved] \
				+ self.gitlink_entries + self.row_entries
		return [e for e in self.entries if e.history_unresolved] + self.history_gitlink_entries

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


def redact(text):
	"""Removes e-mail addresses and user directories from text that is going to be written."""
	text = EMAIL_TEXT.sub("[email]", text)
	return USER_DIR_TEXT.sub("[user-dir]", text)


def safe(text):
	text = redact(text)
	return "".join(c if c.isprintable() and c != "|" else f"\\x{ord(c):02x}" if ord(c) < 256 else "?" for c in text)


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
	try:
		return run_git(repo, "rev-parse", "--verify", "--quiet", rev + "^{commit}").decode().strip()
	except InputError:
		raise InputError(f"revision not found: {rev}")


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
			"name": redact(cells[0])[:80],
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
	"""Every (blob or commit, mode, path) that any commit of the history introduced."""
	out = run_git(repo, "log", "--no-renames", "-m", "--raw", "--no-abbrev", "--root", "--format=", "-z", *revs)
	tokens = out.decode("utf-8", "surrogateescape").split("\0")
	pairs = set()
	i = 0
	while i < len(tokens):
		token = tokens[i]
		if token.startswith(":"):
			fields = token[1:].split()
			if len(fields) < 5 or i + 1 >= len(tokens):
				raise InputError("unexpected output of git log")
			new_mode, new_sha = fields[1], fields[3]
			if set(new_sha) != {"0"}:
				pairs.add((new_sha, new_mode, tokens[i + 1]))
			i += 2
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


def read_notices(repo, candidate, path):
	"""The notices file of the candidate tree, or an input error: it must be there and readable."""
	listed = run_git(repo, "ls-tree", "-z", candidate, "--", path).decode("utf-8", "surrogateescape")
	records = [r for r in listed.split("\0") if r]
	if not records:
		raise InputError(f"notices file not found in the candidate: {redact(path)} (use --no-notices if there is none)")
	meta, _ = records[0].split("\t", 1)
	mode, kind, sha = meta.split()[:3]
	if kind != "blob" or mode == "120000":
		raise InputError(f"notices path is not a regular file: {redact(path)}")
	data = read_blobs(repo, [sha])[sha]
	if b"\0" in data:
		raise InputError(f"notices file is binary: {redact(path)}")
	return sha, data.decode("utf-8", "replace")


def normalise(content):
	"""Comment markers removed and whitespace joined, so that prose wrapped over comment lines matches."""
	lines = []
	for line in content.replace(b"\r", b"\n").split(b"\n"):
		line = LINE_SUFFIX.sub(b"", LINE_PREFIX.sub(b"", line))
		lines.append(line)
	return re.sub(rb"\s+", b" ", b" ".join(lines))


def parse_spdx(raw):
	"""Identifiers of one SPDX expression; ValueError when it cannot be parsed."""
	raw = TERMINATOR.sub(b"", raw.strip())
	try:
		text = raw.decode("ascii")
	except UnicodeDecodeError:
		raise ValueError("not ascii")
	tokens = re.findall(r"\(|\)|[^\s()]+", text)
	pos = 0
	ids = []

	def peek():
		return tokens[pos] if pos < len(tokens) else None

	def operator(word):
		return peek() is not None and peek().upper() == word

	def term():
		nonlocal pos
		token = peek()
		if token is None:
			raise ValueError("incomplete")
		if token == "(":
			pos += 1
			expression()
			if peek() != ")":
				raise ValueError("unbalanced")
			pos += 1
			return
		if token == ")" or token.upper() in ("AND", "OR", "WITH") or not SPDX_ID.match(token):
			raise ValueError("bad identifier")
		ids.append(token)
		pos += 1
		if operator("WITH"):
			pos += 1
			exception = peek()
			if exception is None or exception == "(" or exception == ")" or not SPDX_ID.match(exception):
				raise ValueError("bad exception")
			pos += 1

	def expression():
		nonlocal pos
		term()
		while operator("AND") or operator("OR"):
			pos += 1
			term()

	expression()
	if pos != len(tokens):
		raise ValueError("trailing text")
	return ids


def licence_findings(content, text):
	"""(families, copyleft, unparseable) from licence prose and SPDX tags."""
	found = {name for name, rx in FAMILIES.items() if rx.search(text)}
	copyleft = bool(COPYLEFT.search(text))
	unparseable = False
	for match in SPDX_TAG.finditer(content):
		try:
			ids = parse_spdx(match.group(1))
		except ValueError:
			unparseable = True
			continue
		for ident in ids:
			if SPDX_COPYLEFT.match(ident):
				copyleft = True
			else:
				found.add(SPDX_FAMILY.get(ident.lower().rstrip("+"), "spdx:" + ident.lower()))
	return found, copyleft, unparseable


def path_reasons(path, mode, deny_rx):
	found = []
	if any(rx.search(path) for rx in deny_rx):
		found.append(("disallowed-path", ""))
	if unsafe_path(path):
		found.append(("unsafe-path", ""))
	if mode == "120000":
		found.append(("symlink", ""))
	if mode == "160000":
		found.append(("gitlink", "submodule entry"))
	return found


def compile_patterns(patterns):
	try:
		return [re.compile(p) for p in patterns]
	except re.error as error:
		raise InputError(f"invalid pattern: {redact(str(error))}")


def scan(repo, base, candidate, deny=None, game=None, notices=DEFAULT_NOTICES, large_bytes=DEFAULT_LARGE):
	"""`notices` is the path of the notices file in the candidate, or None for an explicit "there is none"."""
	if not pathlib.Path(repo).is_dir():
		raise InputError("repository not found")
	deny_rx = compile_patterns(DEFAULT_DENY if deny is None else deny)
	game_rx = compile_patterns(DEFAULT_GAME if game is None else game)
	result = Result()
	result.base, result.candidate = resolve(repo, base), resolve(repo, candidate)
	result.deny, result.game = [r.pattern for r in deny_rx], [r.pattern for r in game_rx]
	result.notices = notices
	revs = sorted({result.base, result.candidate})
	result.commits = int(run_git(repo, "rev-list", "--count", *revs).decode())

	pairs = read_history(repo, revs)
	tree = read_tree(repo, result.candidate)
	hist, tree_pairs, tree_links = {}, {}, set()
	history_links = {}
	for sha, mode, path in pairs:
		if mode == "160000":
			history_links.setdefault((sha, path), set()).add(mode)
		else:
			hist.setdefault(sha, set()).add((mode, path))
	for mode, kind, sha, path in tree:
		if kind == "commit":
			tree_links.add((sha, path))
			continue
		tree_pairs.setdefault(sha, set()).add((mode, path))
		hist.setdefault(sha, set()).add((mode, path))

	for sha, path in sorted(tree_links, key=lambda x: (x[1], x[0])):
		entry = Entry(sha, 0, "candidate")
		entry.paths.add(path)
		entry.tree_paths.add(path)
		entry.modes.add("160000")
		entry.status = "unresolved"
		for reason, detail in path_reasons(path, "160000", deny_rx):
			entry.add_unresolved(reason, detail)
		result.gitlink_entries.append(entry)
		result.gitlinks.append(path)
	result.gitlinks.sort()
	for sha, path in sorted(history_links, key=lambda x: (x[1], x[0])):
		if (sha, path) in tree_links:
			continue
		entry = Entry(sha, 0, "history")
		entry.paths.add(path)
		entry.modes.add("160000")
		entry.status = "history"
		for reason, detail in path_reasons(path, "160000", deny_rx):
			entry.add_unresolved(reason, detail)
		entry.history_unresolved = list(entry.unresolved)
		result.history_gitlink_entries.append(entry)
		result.history_gitlinks.append(path)
	result.history_gitlinks = sorted(set(result.history_gitlinks))

	contents = read_blobs(repo, hist)
	known = {p for pset in hist.values() for _, p in pset} | set(result.gitlinks) | set(result.history_gitlinks)
	tree_paths_all = {p for pset in tree_pairs.values() for _, p in pset} | set(result.gitlinks)
	notices_text = ""
	if notices is not None:
		result.notices_blob, notices_text = read_notices(repo, result.candidate, notices)
	result.rows = parse_notices(notices_text, known)
	for row in result.rows:
		if row["unconfirmed"] and not any(row_covers(row, p) for p in tree_paths_all):
			entry = Entry("notices-row", 0, "candidate")
			entry.paths.add("(row of the notices file)")
			entry.status = "unresolved"
			entry.add_unresolved("licence-unconfirmed-row", row["name"])
			result.row_entries.append(entry)

	lowered = {}
	for path in tree_paths_all:
		lowered.setdefault(path.lower(), set()).add(path)
	collisions = {p for group in lowered.values() if len(group) > 1 for p in group}

	for sha in sorted(hist):
		content = contents[sha]
		scope = "candidate" if sha in tree_pairs else "history"
		entry = Entry(sha, len(content), scope)
		entry.paths = {p for _, p in hist[sha]}
		entry.tree_paths = {p for _, p in tree_pairs.get(sha, ())}
		entry.modes = {m for m, _ in hist[sha]}
		result.entries.append(entry)
		classify(entry, content, result, deny_rx, game_rx, collisions, large_bytes, hist[sha], tree_pairs.get(sha, set()))
	result.entries.sort(key=lambda e: (e.scope != "candidate", sorted(e.paths)[0], e.blob))
	return result


def classify(entry, content, result, deny_rx, game_rx, collisions, large_bytes, all_pairs, tree_pairs):
	own = tree_pairs if entry.scope == "candidate" else all_pairs
	for mode, path in sorted(own, key=lambda x: (x[1], x[0])):
		for reason, detail in path_reasons(path, mode, deny_rx):
			entry.add_unresolved(reason, detail)
		if entry.scope == "candidate" and path in collisions:
			entry.add_unresolved("case-collision", "")
	if entry.scope == "candidate":
		for mode, path in sorted(all_pairs - tree_pairs, key=lambda x: (x[1], x[0])):
			for item in path_reasons(path, mode, deny_rx):
				if item not in entry.history_unresolved:
					entry.history_unresolved.append(item)
	for path in entry.paths:
		if any(p.startswith(".") for p in path.split("/")):
			entry.flags.add("hidden-path")
		if any(rx.search(path) for rx in game_rx):
			entry.flags.add("game-named-path")
		if redact(path) != path:
			entry.flags.add("redacted-path")
	if "100755" in entry.modes:
		entry.flags.add("executable")
	if entry.size > large_bytes:
		entry.flags.add("large")
	if b"\0" in content:
		entry.add_unresolved("binary-content", "")

	paths = entry.tree_paths if entry.scope == "candidate" else entry.paths
	document = all(DOCUMENT_NAME.match(p.rsplit("/", 1)[-1]) for p in paths)
	reviewed_notices = result.notices is not None and paths == {result.notices}
	covering = [r for r in result.rows if any(row_covers(r, p) for p in paths)]
	for row in covering:
		if row["unconfirmed"]:
			entry.add_unresolved("licence-unconfirmed", row["name"])
		if row["afl"]:
			entry.flags.add("afl-row")

	text = normalise(content)
	if EMAIL.search(content):
		entry.flags.add("email-text")
	if LOCAL_PATH.search(content):
		entry.flags.add("local-path")
	if SERIAL.search(content):
		entry.flags.add("serial-in-content")
	if GPL_WORD.search(text):
		entry.flags.add("gpl-word")
	if NAMES_LICENCE.search(text):
		entry.flags.add("names-a-licence")
	if PUBLIC_DOMAIN.search(text):
		entry.flags.add("public-domain-claim")
	found, copyleft, unparseable = licence_findings(content, text)
	if copyleft and not reviewed_notices:
		entry.add_unresolved("copyleft-text", "")
	if unparseable:
		entry.add_unresolved("unparseable-licence", "")
	credited = bool(covering)
	if not document and not copyleft:
		if len(found) > 1:
			entry.add_unresolved("ambiguous-licence", ", ".join(sorted(found)))
		elif found and not covering:
			entry.add_unresolved("notice-missing", next(iter(found)))
		credited = credited or bool(found)

	if entry.scope == "history":
		entry.status = "history"
		entry.history_unresolved = list(entry.unresolved)
	elif entry.unresolved:
		entry.status = "unresolved"
	elif document:
		entry.status = "licence-document"
	elif credited:
		entry.status = "third-party-credited"
	else:
		entry.status = "project"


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
		"content, no e-mail address and no machine path. E-mail addresses and user directories inside "
		"a path are replaced and the entry carries the flag `redacted-path`; the blob id finds the "
		"original in a local clone. Blob ids are shortened to a unique prefix.",
		"",
		"## Inputs",
		"",
		f"- Base commit: `{result.base}`",
		f"- Candidate commit: `{result.candidate}`",
		f"- Commits walked: {result.commits}",
	]
	if result.notices is None:
		lines.append("- Notices file: none (checked with --no-notices)")
	else:
		lines.append(
			f"- Notices file: `{safe(result.notices)}`, blob `{result.notices_blob}`, with {len(result.rows)} table rows, "
			f"{sum(1 for r in result.rows if r['tokens'])} rows that name paths and "
			f"{sum(1 for r in result.rows if r['unconfirmed'])} rows that say a licence is still to be confirmed")
	lines += [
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
		f"Submodule entries in the candidate tree: {len(result.gitlinks)}. "
		f"Submodule entries in history: {len(result.history_gitlink_entries)}.",
		"",
	]
	length = short_ids(result.entries + result.gitlink_entries + result.history_gitlink_entries)
	for scope, title, note in (
		("candidate", "Blocking items in the candidate tree",
		 "Each blocks the import by every method until it is cleared."),
		("history", "Blocking items that exist only in history",
		 "Each blocks the methods that import history (A and B), also when the blob is in the tree under another "
		 "path or mode. Method C imports no history."),
	):
		lines += [f"## {title}", "", note, ""]
		items = result.blocking(scope)
		if not items:
			lines += ["None.", ""]
			continue
		lines += ["| Reason | Detail | Blob | In tree | Paths |", "| --- | --- | --- | --- | --- |"]
		for e in sorted(items, key=lambda e: (sorted(e.paths)[0], e.blob)):
			reasons = e.unresolved if scope == "candidate" or e.scope == "history" else e.history_unresolved
			for reason, detail in reasons:
				lines.append(
					f"| {reason} | {safe(detail)} | {e.blob[:length]} | {'yes' if e.in_tree else 'no'} | "
					f"{safe(', '.join(sorted(e.paths)))} |")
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
	group = parser.add_mutually_exclusive_group()
	group.add_argument("--notices", default=DEFAULT_NOTICES)
	group.add_argument("--no-notices", action="store_true")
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
		result = scan(args.repo, args.base, args.candidate, args.deny, args.game,
			None if args.no_notices else args.notices, args.large_bytes)
		report.write_text(render(result), encoding="utf-8", newline="\n")
	except InputError as error:
		print(f"inventory: {redact(str(error))}", file=sys.stderr)
		return 2
	except OSError as error:
		print(f"inventory: the report could not be written: {redact(str(error.strerror))}", file=sys.stderr)
		return 2
	blocked = result.blocking("candidate") + (result.blocking("history") if args.history_blocks else [])
	print(f"inventory: {len(result.entries)} blobs, {len(result.blocking('candidate'))} blocking in the tree, "
		f"{len(result.blocking('history'))} with a history reason")
	return 1 if blocked else 0


if __name__ == "__main__":
	sys.exit(main())
