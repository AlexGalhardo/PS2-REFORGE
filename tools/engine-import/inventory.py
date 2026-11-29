"""Licence inventory of an engine source (EPIC-026 TASK-491, ADR-0014).

inventory.py --repo DIR --base COMMIT --candidate COMMIT --report FILE
             [--notices PATH | --no-notices] [--checked-notices BLOB]
             [--deny REGEX]... [--history-blocks] [--force]

Lists every blob that the history of BASE and CANDIDATE ever held (deleted files and old
versions included) once, with all its paths and a licence status. Both commits are given by
their id, in full or as a unique start of at least 7 digits; names are not looked up.

The scanned repository is untrusted data. Git only looks up raw objects for this tool. It runs
in an empty private repository with a fixed environment and gets only the objects directory of
the scanned one, so no configuration, hook, filter, attribute, replacement, graft or reference
of that repository is read, and nothing that it names can run. The commits and trees are read
here, and the content of every object must match its id. A missing or different object, a link
in the objects directory, objects borrowed from another place, and a limit that is passed stop
the run: a part of the history is never reported as all of it.

Output holds only cleaned paths, sizes, git ids, counts, fixed words and line numbers of the
notices file. Every value is cleaned on its own before it is joined or printed: a path part
with an address or a user name in it becomes REDACTED (flag `redacted-path`; the blob id finds
the original). File content and the output of Git are never repeated, in errors too.

Every (path, mode) of a blob is checked on its own, so one path never hides a problem on another
one. A reason of an old path or mode is a history reason: it blocks the methods that import
history (A and B) and is kept apart from the reasons of the candidate tree.

Status of a blob: `no-marker` (the patterns found nothing; where it comes from was not checked),
`licence-document`, `third-party-credited`, `unresolved` (in the candidate tree, with at least
one blocking reason) or `history` (only in older commits). Review flags never block.

The notices file is required; a repository without one needs the option --no-notices. Licence
text in it blocks like everywhere else, except in the one blob that --checked-notices names
after a person read it. A row with terms that the project rules refuse as a source of code (for
example AFL), or whose origin or licence is not confirmed, blocks every path that it covers. It
also blocks by itself when one of its names is not a path of the candidate tree. Refused or
unconfirmed terms outside the tables block too, except in the blob of --checked-notices. The
tables are read as GitHub shows them, and a table that cannot be read stops the run.

Exit 0: no blocking reason in the candidate tree (and, with --history-blocks, in history), and
everything could be read. It is not an approval. Exit 1: blocking reasons, or content that this
tool cannot read (a submodule); the report is still written. Exit 2: usage or input error, with
no new report.
"""

import argparse
import bisect
import hashlib
import html
import os
import pathlib
import re
import stat
import subprocess
import sys
import tempfile
import unicodedata

DENY = [r"(?i)^docs/urban-reign/", r"(?i)\.pnach$"]
GAME = [r"(?i)(^|[/_.\-])(gt4|gow2|gh3|urban-reign)([/_.\-]|$)", r"(?i)\.pnach$"]
DEFAULT_NOTICES = "THIRD_PARTY_NOTICES.md"
LARGE = 1 << 20
ID_MIN = 12
# Limits. Each is checked before the value is kept, and passing one stops the run.
MAX_OBJECT = 64 << 20
MAX_TREE = 16 << 20
MAX_COMMIT = 1 << 20
MAX_READ = 4 << 30  # bytes of all objects together
MAX_FILES = 1_000_000  # in the objects directory
MAX_COMMITS = 100_000
MAX_PARENTS = 400_000  # of all commits together
MAX_PATHS = 1_000_000  # names and paths that are kept, all together
MAX_CHARACTERS = 50_000_000  # of those names and paths
MAX_PATH = 4096  # one name or one path
MAX_DEPTH = 128
MAX_NOTICES = 1 << 20
MAX_ROWS = 1000
MAX_NAMES = 1000  # in the rows of the notices file
MAX_SPDX = 1000
MAX_UNKNOWN_SPDX = 8  # kept for one file; one already blocks
MAX_REPORT = 100_000_000

# Known licence documents: exact names, no extension or .txt, .md, .rst.
DOCUMENT_NAME = re.compile(r"(?i)^(licen[sc]es?|notice|copying|third_party_notices|authors)(\.(txt|md|rst))?$")
UNCONFIRMED = re.compile(
	r"(?i)\b(?:to be (?:confirmed|checked)|(?:not|could not be) (?:confirmed|recorded|checked)|not known|unknown|unclear)\b"
	r"|is not recorded")
REFUSED_TERMS = re.compile(
	r"(?i)academic free|\bafl\b|\b[al]?gpl|general public licen[sc]e|non-?commercial|^no licen[sc]e$|no derivatives")
AFL_TERMS = re.compile(r"(?i)academic free|\bafl\b")
LICENCE_HEADERS = {"licence", "license", "licence note", "license note"}
CELL_END = re.compile(r"(?<!\\)\|")
DELIMITER = re.compile(r":?-+:?")
FENCE = re.compile(r"(`{3,}|~{3,})(.*)")
HEADING = re.compile(r"#{1,6}(?:[ \t]|$)")
# What starts another block, so that GitHub shows no table row there.
OTHER_BLOCK = re.compile(r"[>#<]|[-+*](?:[ \t]|$)|[0-9]{1,9}[.)]|```|~~~")
TAG = re.compile(r"<[^<>]*>")
MARKUP = re.compile(r"\]\([^()]*\)|[\\`*_~<>\[\]]")
WORD_END = re.compile(r"[\s()\[\]<>,;\"'*]+")
PATH_WORD = re.compile(r"[/\\]|\.\w*[A-Za-z]")
ADDRESS = re.compile(rb"[A-Za-z0-9._%+\-]@[A-Za-z0-9\-]{1,63}\.[A-Za-z]")
LOCAL_PATH = re.compile(rb"[A-Za-z]:[\\/]{1,2}Users[\\/]|/home/[A-Za-z_]|/Users/[A-Za-z]")
USER_PARENTS = {"home", "users", "documents and settings"}
SERIAL = re.compile(rb"(?i)(?<![A-Za-z0-9])(?:SL[UEP]S|SCUS|SCES|SCPS|SLPM|SCAJ|PBPX)[-_ ]?\d{3}\.?\d{2}(?!\d)")
COPYLEFT = re.compile(
	rb"GNU (?:Lesser |Library |Affero )?General Public Licen[sc]e"
	rb"|\b(?:licen[sc]ed|released|distributed|covered|available) under (?:the )?(?:terms of )?(?:the )?(?:GNU )?[AL]?GPL"
	rb"|\b[AL]?GPL-\d\.\d(?:-only|-or-later|\+)", re.I)
OTHER_TERMS = re.compile(
	rb"Mozilla Public Licen[sc]e|Creative Commons|non-?commercial|European Union Public Licen[sc]e"
	rb"|Eclipse Public Licen[sc]e|Common Development and Distribution Licen[sc]e|Boost Software Licen[sc]e"
	rb"|Microsoft (?:Public|Reciprocal) Licen[sc]e|proprietary and confidential", re.I)
GPL_WORD = re.compile(rb"\b[AL]?GPL(?:v?\d[\d.+]*)?\b")
SPDX_TAG = re.compile(rb"SPDX-License-Identifier[ \t]*:([^\r\n]*)", re.I)
NAMES_LICENCE = re.compile(
	rb"Academic Free Licen[sc]e|Apache Licen[sc]e|BSD[- ]?[23]|MIT licen[sc]e|zlib licen[sc]e|ISC licen[sc]e", re.I)
PUBLIC_DOMAIN = re.compile(rb"public domain", re.I)
COPYRIGHT = re.compile(rb"\bcopyright\b|\xc2\xa9", re.I)
FAMILIES = {
	"bsd": re.compile(rb"Redistribution and use in source and binary forms", re.I),
	"mit": re.compile(rb"Permission is hereby granted, free of charge", re.I),
	"zlib": re.compile(rb"provided ['\"]as-is['\"]", re.I),
	"isc": re.compile(rb"Permission to use, copy, modify, and(?:/or)? distribute this software", re.I),
	"apache": re.compile(rb"Licensed under the Apache Licen[sc]e", re.I),
	"afl": re.compile(rb"Licensed under the Academic Free Licen[sc]e", re.I),
}
# How the licence cell of a notices row names each family.
ROW_FAMILY = {
	"bsd": re.compile(r"(?i)\bBSD\b"), "mit": re.compile(r"\bMIT\b"), "zlib": re.compile(r"(?i)\bzlib\b"),
	"isc": re.compile(r"\bISC\b"), "apache": re.compile(r"(?i)\bapache\b"), "afl": AFL_TERMS,
}
SPDX_FAMILY = {
	"mit": "mit", "zlib": "zlib", "isc": "isc", "apache-2.0": "apache", "bsd-2-clause": "bsd",
	"bsd-3-clause": "bsd", "afl-2.0": "afl", "afl-2.1": "afl", "afl-3.0": "afl",
}
SPDX_ID = re.compile(r"^[A-Za-z0-9.\-:]+\+?$")
SPDX_COPYLEFT = re.compile(r"(?i)^[al]?gpl")
LINE_PREFIX = re.compile(rb"^[ \t]*(?:(?:/\*+|\*+/?|//+|#+|;+|--+|<!--)[ \t]*)+")
LINE_ENDS = (b"*/", b"-->", b'"""', b"'''")
OBJECT_ID = re.compile(r"^[0-9a-f]{40}$")
COMMIT_PREFIX = re.compile(r"^[0-9a-f]{7,40}$")
PLAIN = re.compile(r"[A-Za-z0-9 ./+=-]")
# Markup only in some places: an underscore inside a word and any other dot are plain text.
MARKUP_UNDERSCORE = re.compile(r"(?<![A-Za-z0-9])_|_(?![A-Za-z0-9])")
MARKUP_DOT = re.compile(r"(?i)(?<=www)\.")
WINDOWS_NAME = re.compile(r"(?i)^(con|prn|aux|nul|com[0-9]|lpt[0-9])(\.|$)")
FILE_MODES = {"100644", "100755", "120000"}


class InputError(Exception):
	"""The message is fixed text or a value that went through `clean`."""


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
		self.status = "no-marker"
		self.in_tree = scope == "candidate"


class Result:
	def __init__(self):
		self.entries = []
		self.gitlink_entries = []
		self.history_gitlink_entries = []
		self.row_entries = []
		self.gitlinks = []
		self.history_gitlinks = []
		self.base = self.candidate = ""
		self.base_is_ancestor = False
		self.commits = 0
		self.notices = None
		self.notices_blob = None
		self.checked_notices = None
		self.rows = []
		self.deny = []

	def blocking(self, scope):
		if scope == "candidate":
			return [e for e in self.entries if e.scope == "candidate" and e.unresolved] \
				+ self.gitlink_entries + self.row_entries
		return [e for e in self.entries if e.history_unresolved] + self.history_gitlink_entries

	def complete(self):
		return not self.gitlink_entries and not self.history_gitlink_entries

	def game_specific(self, scope="candidate"):
		hit = set()
		for e in self.entries:
			if e.scope == scope and e.flags & {"game-named-path", "serial-in-content"}:
				hit |= e.paths if scope == "history" else e.tree_paths
		return sorted(hit)


# ---- cleaning ----

def redact(path):
	"""One value with every part that can name a person replaced. Never call it on joined values."""
	parts = re.split(r"([/\\])", path)
	previous = ""
	for i in range(0, len(parts), 2):
		part = unicodedata.normalize("NFKC", parts[i])
		folded = part.casefold()
		if "@" in part or "%40" in folded or previous in USER_PARENTS:
			parts[i] = "REDACTED" if part else ""
		if part:
			previous = folded.strip()
	return "".join(parts)


def clean(value):
	"""A value for the report or the screen: private parts removed, and no character with a meaning
	in Markdown, in HTML or on a terminal."""
	text = redact(value)
	markup = {m.start() for rx in (MARKUP_UNDERSCORE, MARKUP_DOT) for m in rx.finditer(text)}
	return "".join(
		c if n not in markup and (c == "_" or PLAIN.fullmatch(c)) else f"\\u{{{ord(c):x}}}"
		for n, c in enumerate(text))


def clean_list(values):
	return ", ".join(clean(v) for v in values)


def unsafe_path(path):
	if not path or path.startswith("/") or any(c in "\\:" or not c.isprintable() for c in path):
		return True
	for part in path.split("/"):
		folded = part.casefold()
		if part in ("", ".", "..") or folded.rstrip(". ") == ".git" or folded.startswith("git~"):
			return True
		if part.endswith((".", " ")) or WINDOWS_NAME.match(part):
			return True
	return False


# ---- raw objects ----

def is_link(path):
	return path.is_symlink() or path.is_junction()


def objects_directory(repo):
	"""The objects directory inside `repo`, which must hold everything itself, with no links."""
	repo = pathlib.Path(repo)
	git_dir = repo / ".git" if os.path.lexists(repo / ".git") else repo
	objects = git_dir / "objects"
	if not repo.is_dir() or not objects.is_dir():
		raise InputError("repository not found (a full clone with its own .git directory is needed)")
	if is_link(git_dir) or is_link(objects):
		raise InputError("the git directory of the repository is a link")
	for name in ("alternates", "http-alternates"):
		if os.path.lexists(objects / "info" / name):
			raise InputError("the repository borrows objects from another place")
	pending, count = [objects], 0
	while pending:
		for item in pending.pop().iterdir():
			count += 1
			if count > MAX_FILES:
				raise InputError("the objects directory holds more files than the limit")
			mode = item.lstat().st_mode
			if is_link(item) or not (stat.S_ISDIR(mode) or stat.S_ISREG(mode)):
				raise InputError("the objects directory holds a link or a special file")
			if stat.S_ISDIR(mode):
				pending.append(item)
	return objects.resolve()


def find_git(repo):
	"""The git program from an absolute directory of PATH that is outside `repo`. The search of the
	system could start in the current directory."""
	repo = pathlib.Path(repo).resolve()
	name = "git.exe" if os.name == "nt" else "git"
	for directory in os.environ.get("PATH", "").split(os.pathsep):
		program = pathlib.Path(directory) / name
		if directory and program.is_absolute() and program.is_file() \
				and not program.is_relative_to(repo) and not program.resolve().is_relative_to(repo):
			return program
	raise InputError("git was not found")


class Objects:
	"""Raw objects by id, each one checked against its id."""

	def __init__(self, repo):
		objects = objects_directory(repo)
		git = find_git(repo)
		self.total = 0
		self.private = tempfile.TemporaryDirectory(prefix="inventory-")
		home = pathlib.Path(self.private.name)
		try:
			(home / "refs").mkdir()
			(home / "HEAD").write_text("ref: refs/heads/none\n", encoding="ascii")
			(home / "config").write_text(
				"[core]\n\trepositoryformatversion = 0\n\tbare = true\n\tcommitGraph = false\n\tmultiPackIndex = false\n",
				encoding="ascii")
			# Everything that Git gets from outside. The rest of the environment is not passed on.
			env = {k: os.environ[k] for k in ("SYSTEMROOT",) if k in os.environ}
			env |= {
				"GIT_DIR": str(home), "GIT_OBJECT_DIRECTORY": str(objects), "GIT_CONFIG_NOSYSTEM": "1",
				"GIT_CONFIG_GLOBAL": os.devnull, "GIT_NO_REPLACE_OBJECTS": "1", "GIT_NO_LAZY_FETCH": "1",
				"GIT_OPTIONAL_LOCKS": "0", "GIT_TERMINAL_PROMPT": "0", "LC_ALL": "C",
			}
			self.process = subprocess.Popen(
				[str(git), "cat-file", "--batch"], cwd=home, env=env,
				stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
		except OSError:
			self.private.cleanup()
			raise InputError("git could not run")

	def __enter__(self):
		return self

	def __exit__(self, *exc):
		for stream in (self.process.stdin, self.process.stdout):
			try:
				stream.close()
			except OSError:
				# Git already ended. What it did not answer was an error when it was asked.
				pass
		self.process.wait()
		self.private.cleanup()

	def read(self, name, kind):
		"""(id, content) of the object `name`, which must be of type `kind`."""
		try:
			self.process.stdin.write(name.encode("ascii") + b"\n")
			self.process.stdin.flush()
			header = self.process.stdout.readline().split()
		except OSError:
			raise InputError("git stopped")
		if len(header) != 3 or not OBJECT_ID.match(header[0].decode("ascii", "replace")):
			raise InputError("an object is missing or not unique: the history is not complete")
		sha, found, size = header[0].decode("ascii"), header[1].decode("ascii"), int(header[2])
		if found != kind:
			raise InputError("an object has another type")
		self.total += size
		if size > {"commit": MAX_COMMIT, "tree": MAX_TREE}.get(kind, MAX_OBJECT) or self.total > MAX_READ:
			raise InputError("an object, or all of them together, is larger than the limit")
		content = self.process.stdout.read(size)
		if len(content) != size or self.process.stdout.read(1) != b"\n":
			raise InputError("git stopped")
		if hashlib.sha1(b"%s %d\0" % (kind.encode("ascii"), size) + content, usedforsecurity=False).hexdigest() != sha:
			raise InputError("the content of an object does not match its id")
		return sha, content

	def resolve(self, commit):
		if not COMMIT_PREFIX.match(commit):
			raise InputError(f"revision not found: {clean(commit)} (a commit id is needed)")
		try:
			return self.read(commit, "commit")[0]
		except InputError as error:
			raise InputError(f"revision not found: {clean(commit)} ({error})")


def parse_commit(content):
	"""(tree, parents) of a commit."""
	trees, parents = [], []
	for line in content.split(b"\n\n", 1)[0].split(b"\n"):
		key, _, value = line.partition(b" ")
		if key in (b"tree", b"parent"):
			if len(trees) + len(parents) > MAX_PARENTS:
				raise InputError("a commit has more parents than the limit")
			(trees if key == b"tree" else parents).append(value.decode("ascii", "replace"))
	if len(trees) != 1 or not all(OBJECT_ID.match(i) for i in trees + parents):
		raise InputError("a commit cannot be read")
	return trees[0], parents


def parse_tree(content):
	"""(mode, name, id) of every entry of a tree."""
	items = []
	pos = 0
	while pos < len(content):
		end = content.find(b"\0", pos)
		mode, space, name = content[pos:end].partition(b" ")
		sha = content[end + 1:end + 21]
		if end < 0 or not space or not name or b"/" in name or len(sha) != 20:
			raise InputError("a tree cannot be read")
		if len(items) >= MAX_PATHS or len(name) > MAX_PATH:
			raise InputError("a tree has more entries or a longer name than the limit")
		items.append((mode.decode("ascii", "replace"), name.decode("utf-8", "surrogateescape"), sha.hex()))
		pos = end + 21
	return items


def read_commits(objects, start):
	"""Root tree and parents of every commit that can be reached from `start`."""
	commits = {}
	pending, parents = list(start), 0
	while pending:
		sha = pending.pop()
		if sha in commits:
			continue
		if len(commits) >= MAX_COMMITS:
			raise InputError("there are more commits than the limit")
		commits[sha] = parse_commit(objects.read(sha, "commit")[1])
		parents += len(commits[sha][1])
		if parents > MAX_PARENTS:
			raise InputError("the commits have more parents than the limit")
		pending += commits[sha][1]
	return commits


def is_ancestor(commits, old, new):
	seen, pending = set(), [new]
	while pending:
		sha = pending.pop()
		if sha not in seen:
			seen.add(sha)
			pending += commits[sha][1]
	return old in seen


class Trees:
	"""Walks trees; each tree object is read once."""

	def __init__(self, objects):
		self.objects = objects
		self.parsed = {}
		self.seen = set()
		self.found = set()
		self.kept = self.characters = 0

	def keep(self, length):
		"""Called before one more name or path of this length is kept."""
		self.kept += 1
		self.characters += length
		if self.kept > MAX_PATHS:
			raise InputError("there are more names and paths than the limit")
		if self.characters > MAX_CHARACTERS:
			raise InputError("the names and paths have more characters than the limit")

	def tree(self, sha):
		if sha not in self.parsed:
			items = parse_tree(self.objects.read(sha, "tree")[1])
			# Names that one system tells apart and another one does not.
			names = {}
			for _, name, _ in items:
				self.keep(len(name))
				key = unicodedata.normalize("NFC", unicodedata.normalize("NFC", name).casefold())
				names[key] = names.get(key, 0) + 1
			self.parsed[sha] = [
				(mode, name, child, names[unicodedata.normalize("NFC", unicodedata.normalize("NFC", name).casefold())] > 1)
				for mode, name, child in items]
		return self.parsed[sha]

	def walk(self, root):
		"""Adds every (id, mode, path, collision) below `root` to `found`."""
		pending = [(root, "", False, 0)]
		while pending:
			sha, prefix, below, depth = pending.pop()
			if (sha, prefix, below) in self.seen:
				continue
			self.keep(len(prefix))
			self.seen.add((sha, prefix, below))
			for mode, name, child, collision in self.tree(sha):
				length, collision = len(prefix) + len(name) + 1, below or collision
				if length > MAX_PATH:
					raise InputError("a path is longer than the limit")
				if mode in ("40000", "040000"):
					if depth >= MAX_DEPTH:
						raise InputError("a path is deeper than the limit")
					step = (child, prefix + name + "/", collision)
					if step not in self.seen:
						self.keep(length)
						pending.append((*step, depth + 1))
				else:
					item = (child, mode, prefix + name, collision)
					if item not in self.found:
						self.keep(length)
						self.found.add(item)
		return self.found


# ---- the notices file ----

def split_row(line):
	"""The cells of a table line as GitHub splits it: one pipe on each side belongs to no cell, and
	a pipe after a backslash is text."""
	text = line.strip(" \t").removeprefix("|")
	cells = CELL_END.split(text)
	if len(cells) > 1 and not cells[-1]:
		cells.pop()
	return [c.strip().replace("\\|", "|") for c in cells]


def words_of(text):
	"""Forms of `text` without markup, so that markup inside a word or between two hides neither."""
	text = unicodedata.normalize("NFKC", html.unescape(text))
	text = "".join("-" if unicodedata.category(c) == "Pd" else c for c in text if unicodedata.category(c) != "Cf")
	return [
		" ".join(MARKUP.sub(mark, TAG.sub(tag, text) if tag is not None else text).split())
		for mark in ("", " ") for tag in (None, "", " ")]


def split_notices(text):
	"""([(line, cells, licence column)], [(line, text outside the tables)]). Tables are read as
	GitHub shows them. A pipe that is not in such a table, a row with another number of cells, or
	a block that could hide or cut a table is an error: no part of a table is left out."""
	rows, other = [], []
	fence = header = table = None
	free, joined = True, False

	def fail(why):
		raise InputError(f"notices line {number}: {why}")

	number = 0
	for number, line in enumerate(re.split(r"\r\n|\n|\r", text.removeprefix("\ufeff")), start=1):
		body = line.lstrip(" ")
		indented = len(line) - len(body) > 3 or body.startswith("\t")
		blank = not line.strip(" \t")
		if table and blank:
			table, free, joined = None, True, False
			continue
		if header or table:
			cells = split_row(line)
			if indented or OTHER_BLOCK.match(body) or len(cells) != len(header or table[0]):
				fail("a table row cannot be read (one blank line must follow a table)")
			if header:
				columns = [n for n, c in enumerate(header) if c.casefold() in LICENCE_HEADERS]
				if not all(DELIMITER.fullmatch(c) for c in cells) or len(columns) != 1:
					fail("a table needs a delimiter row and one licence column")
				table, header = (header, columns[0]), None
				rows.append((number - 1, *table))
			else:
				rows.append((number, cells, table[1]))
			if len(rows) > MAX_ROWS:
				fail("there are more rows than the limit")
			continue
		mark = None if indented else FENCE.fullmatch(body)
		# Indented, it could be inside a list item, which ends with the next line that is not.
		if mark and line != body:
			fail("a code block cannot be read")
		if not fence and not mark:
			if not indented and body.startswith("<"):
				fail("HTML can hide a table")
			if "|" in line and free and line == body and not indented and not OTHER_BLOCK.match(body):
				header = split_row(line)
				continue
			if not blank and ":" in line and DELIMITER.fullmatch(line.strip(" \t")):
				fail("a table cannot be read")
		if "|" in line:
			fail("a table cannot be read")
		heading = not fence and not indented and bool(HEADING.match(body))
		if not blank:
			if joined and not heading and not mark:
				other[-1][1].append(line)
			else:
				other.append((number, [line]))
		joined = not blank and not heading and not mark
		free = not fence and (blank or heading)
		if fence:
			if mark and mark[1].startswith(fence) and not mark[2].strip(" \t"):
				fence, free = None, True
		elif mark:
			if mark[1][0] == "`" and "`" in mark[2]:
				fail("a code block cannot be read")
			fence = mark[1]
	if fence or header:
		fail("a code block or a table does not end")
	return rows, [(number, " ".join(lines)) for number, lines in other]


def names_in(cell, number):
	"""(code spans, other words that look like a path or are just a name) of a cell."""
	spans, outside, end, n = [], [], 0, 0
	marks = list(re.finditer("`+", cell))
	while n < len(marks):
		start = marks[n]
		close = next((m for m in range(n + 1, len(marks)) if len(marks[m][0]) == len(start[0])), None)
		if close is None or cell[:start.start()].endswith("\\"):
			raise InputError(f"notices line {number}: a code span cannot be read")
		spans.append(cell[start.end():marks[close].start()].strip())
		outside.append(cell[end:start.start()])
		end, n = marks[close].end(), close + 1
	outside.append(cell[end:])
	text = "".join(c for c in html.unescape(" ".join(outside)) if unicodedata.category(c) != "Cf")
	return spans, [w for w in (w.rstrip(".:!?") for w in WORD_END.split(text)) if w]


def resolves(name, known):
	"""True when `name` is one of the sorted paths in `known` or a directory above one."""
	def first(start):
		n = bisect.bisect_left(known, start)
		return known[n] if n < len(known) else None

	if not name:
		return False
	if not name.endswith("/") and first(name) == name:
		return True
	prefix = name if name.endswith("/") else name + "/"
	return (first(prefix) or "").startswith(prefix)


def parse_notices(text, known, tree):
	"""The table rows, and the line numbers of other text with refused or unconfirmed terms.
	`known` (every path) and `tree` (the candidate) are sorted. A name that is no path of the
	candidate tree is counted in `missing` and never dropped."""
	raw_rows, other = split_notices(text)
	rows, count = [], 0
	for number, cells, column in raw_rows:
		words = [w for c in cells for w in words_of(c)]
		row = {
			"line": number,
			"unconfirmed": any(UNCONFIRMED.search(w) for w in words),
			"refused": any(REFUSED_TERMS.search(w) for w in words),
			"afl": any(AFL_TERMS.search(w) for w in words),
			# HTML can hide a licence or a name from the reader, so such a row credits nothing.
			"families": {name for name, rx in ROW_FAMILY.items()
				if rx.search(cells[column]) and not any("<" in c for c in cells)},
		}
		names, missing = [], 0
		for cell in cells:
			spans, others = names_in(cell, number)
			names += spans
			if row["unconfirmed"] or row["refused"]:
				names += [w for w in others if PATH_WORD.search(w)]
				# A plain word can be the name of a directory. It is too weak to cover its files,
				# so it counts as a name that a person has to look up.
				missing += sum(1 for w in others if not PATH_WORD.search(w) and resolves(w, known))
		count += len(names)
		if count > MAX_NAMES:
			raise InputError("the notices file has more names than the limit")
		row["tokens"] = [n for n in names if resolves(n, known)]
		row["missing"] = missing + sum(1 for n in names if not resolves(n, tree))
		rows.append(row)
	return rows, [
		number for number, paragraph in other
		if any(UNCONFIRMED.search(w) or REFUSED_TERMS.search(w) for w in words_of(paragraph))]


def row_covers(row, path):
	return any(path == t or path.startswith(t.rstrip("/") + "/") for t in row["tokens"])


def read_notices(path, tree_pairs, contents):
	"""(blob, text) of the notices file of the candidate tree. It must be there and readable."""
	found = [(sha, mode) for sha, pairs in tree_pairs.items() for mode, p, _ in pairs if p == path]
	if len(found) != 1:
		raise InputError("notices file not found in the candidate (use --no-notices if there is none)")
	sha, mode = found[0]
	if mode not in ("100644", "100755") or b"\0" in contents[sha] or len(contents[sha]) > MAX_NOTICES:
		raise InputError("the notices file is not a text file or is larger than the limit")
	try:
		return sha, contents[sha].decode("utf-8")
	except UnicodeDecodeError:
		raise InputError("the notices file is not valid UTF-8")


# ---- licence text ----

def normalise(content):
	"""Comment markers removed and whitespace joined, so that prose wrapped over comment lines matches."""
	content = content.replace(b"\xc2\xa0", b" ").replace(b"\xe2\x80\x8b", b"").replace(b"\r", b"\n")
	lines = []
	for line in content.split(b"\n"):
		line = line.rstrip()
		for end in LINE_ENDS[:2]:
			line = line.removesuffix(end)
		lines.append(LINE_PREFIX.sub(b"", line))
	return b" ".join(b" ".join(lines).split())


def parse_spdx(raw):
	"""Identifiers of one SPDX expression; ValueError when it cannot be parsed."""
	raw = raw.strip()
	if len(raw) > MAX_SPDX:
		raise ValueError("too long")
	for end in LINE_ENDS:
		raw = raw.removesuffix(end)
	try:
		text = raw.decode("ascii")
	except UnicodeDecodeError:
		raise ValueError("not ascii")
	tokens = re.findall(r"\(|\)|[^\s()]+", text)
	if len(tokens) > 100:
		raise ValueError("too long")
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


class Facts:
	"""What the content of a blob says, whatever its paths are."""

	def __init__(self, content):
		text = normalise(content)
		self.reasons = []
		self.flags = set()
		self.families = {name for name, rx in FAMILIES.items() if rx.search(text)}
		self.copyleft = bool(COPYLEFT.search(text))
		unparseable = False
		unknown = set()
		for match in SPDX_TAG.finditer(content):
			try:
				ids = parse_spdx(match.group(1))
			except ValueError:
				unparseable = True
				continue
			for ident in ids:
				if SPDX_COPYLEFT.match(ident):
					self.copyleft = True
				elif (known := SPDX_FAMILY.get(ident.lower().rstrip("+"))) is not None:
					self.families.add(known)
				elif len(unknown) < MAX_UNKNOWN_SPDX:
					unknown.add("spdx:" + ident.lower())
		self.families |= unknown
		if b"\0" in content:
			self.reasons.append(("binary-content", ""))
		if unparseable:
			self.reasons.append(("unparseable-licence", ""))
		for flag, rx, where in (
			("email-text", ADDRESS, content), ("local-path", LOCAL_PATH, content), ("serial-in-content", SERIAL, content),
			("gpl-word", GPL_WORD, text), ("names-a-licence", NAMES_LICENCE, text),
			("public-domain-claim", PUBLIC_DOMAIN, text), ("copyright-text", COPYRIGHT, text),
		):
			if rx.search(where):
				self.flags.add(flag)
		self.other_terms = bool(OTHER_TERMS.search(text))

	def family_names(self):
		"""Fixed words only: an unknown SPDX identifier is text from the file."""
		return ", ".join(sorted({"other SPDX identifier" if f.startswith("spdx:") else f for f in self.families}))


# ---- the checks ----

def compile_patterns(patterns):
	try:
		return [re.compile(p) for p in patterns]
	except re.error:
		raise InputError("a pattern is not valid")


def is_document(path):
	return bool(DOCUMENT_NAME.match(path.rsplit("/", 1)[-1]))


def path_reasons(path, mode, collision, deny_rx):
	found = []
	if any(rx.search(path) for rx in deny_rx):
		found.append(("disallowed-path", ""))
	if unsafe_path(path):
		found.append(("unsafe-path", ""))
	if collision:
		found.append(("case-collision", ""))
	if mode == "120000":
		found.append(("symlink", ""))
	elif mode == "160000":
		found.append(("gitlink", "submodule, its content was not read"))
	elif mode not in FILE_MODES:
		found.append(("unusual-mode", ""))
	return found


def licence_reasons(blob, path, facts, result):
	"""The reasons of one path of a blob, and whether a notices row credits that path."""
	found = []
	rows = [r for r in result.rows if row_covers(r, path)]
	for row in rows:
		if row["unconfirmed"]:
			found.append(("licence-unconfirmed", f"notices line {row['line']}"))
		if row["refused"]:
			found.append(("refused-terms-row", f"notices line {row['line']}"))
	# The one exception: this content at this path was read by a person.
	if blob == result.checked_notices and path == result.notices:
		return found, bool(rows)
	if facts.copyleft:
		found.append(("copyleft-text", ""))
	if facts.other_terms:
		found.append(("other-terms", ""))
	if "afl" in facts.families:
		found.append(("refused-terms-text", ""))
	if is_document(path):
		# A document may hold several known licences, and it is its own notice.
		if any(f.startswith("spdx:") for f in facts.families):
			found.append(("unknown-licence", "other SPDX identifier"))
	elif not facts.copyleft:
		named = set().union(*[r["families"] for r in rows])
		if len(facts.families) > 1:
			found.append(("ambiguous-licence", facts.family_names()))
		elif facts.families - named:
			found.append(("notice-missing", facts.family_names()))
	return found, bool(rows)


def add_all(target, reasons):
	for reason in reasons:
		if reason not in target:
			target.append(reason)


def notices_entry(reason, detail):
	entry = Entry("notices", 0, "candidate")
	entry.paths.add("notices file")
	entry.status = "unresolved"
	entry.unresolved = [(reason, detail)]
	return entry


def gitlink_entry(sha, path, mode_reasons, scope):
	entry = Entry(sha, 0, scope)
	entry.paths.add(path)
	entry.modes.add("160000")
	entry.status = "unresolved" if scope == "candidate" else "history"
	entry.unresolved = mode_reasons
	if scope == "candidate":
		entry.tree_paths.add(path)
	else:
		entry.history_unresolved = list(mode_reasons)
	return entry


def scan(repo, base, candidate, deny=None, notices=DEFAULT_NOTICES, checked_notices=None):
	"""`notices` is the path of the notices file in the candidate, or None for an explicit "there is
	none". `deny` adds patterns to the fixed ones."""
	deny_rx = compile_patterns(DENY + list(deny or []))
	if checked_notices is not None and not OBJECT_ID.match(checked_notices):
		raise InputError("the checked notices file needs a full blob id")
	result = Result()
	result.deny = [r.pattern for r in deny_rx]
	result.notices, result.checked_notices = notices, checked_notices

	with Objects(repo) as objects:
		result.base, result.candidate = objects.resolve(base), objects.resolve(candidate)
		commits = read_commits(objects, [result.base, result.candidate])
		result.commits = len(commits)
		result.base_is_ancestor = is_ancestor(commits, result.base, result.candidate)
		trees = Trees(objects)
		in_tree = set(trees.walk(commits[result.candidate][0]))
		for commit in sorted(commits):
			trees.walk(commits[commit][0])
		everything = trees.found
		blobs = sorted({sha for sha, mode, _, _ in everything if mode != "160000"})
		facts, sizes, notices_blobs = {}, {}, {}
		notices_ids = {sha for sha, _, path, _ in in_tree if path == notices}
		for sha in blobs:
			content = objects.read(sha, "blob")[1]
			facts[sha], sizes[sha] = Facts(content), len(content)
			if sha in notices_ids:
				notices_blobs[sha] = content

	pairs, tree_pairs = {}, {}
	for source, target in ((everything, pairs), (in_tree, tree_pairs)):
		for sha, mode, path, collision in source:
			if mode != "160000":
				target.setdefault(sha, set()).add((mode, path, collision))
	for sha, mode, path, collision in sorted(everything, key=lambda x: (x[2], x[0], x[3])):
		if mode != "160000":
			continue
		if (sha, mode, path, collision) in in_tree:
			result.gitlink_entries.append(gitlink_entry(sha, path, path_reasons(path, mode, collision, deny_rx), "candidate"))
		else:
			result.history_gitlink_entries.append(
				gitlink_entry(sha, path, path_reasons(path, mode, collision, deny_rx), "history"))
	result.gitlinks = sorted({p for e in result.gitlink_entries for p in e.paths})
	result.history_gitlinks = sorted({p for e in result.history_gitlink_entries for p in e.paths})

	tree = sorted({path for _, _, path, _ in in_tree})
	if any(path != notices and path.casefold() == DEFAULT_NOTICES.casefold() for path in tree):
		raise InputError("the candidate has another notices file, which cannot be left out")
	if notices is not None:
		result.notices_blob, text = read_notices(notices, tree_pairs, notices_blobs)
		result.rows, lines = parse_notices(text, sorted({path for _, _, path, _ in everything}), tree)
		for row in result.rows:
			detail = f"notices line {row['line']}, names that are not in the tree: {row['missing']}"
			if row["unconfirmed"] and (row["missing"] or not row["tokens"]):
				result.row_entries.append(notices_entry("licence-unconfirmed-row", detail))
			if row["refused"] and row["missing"]:
				result.row_entries.append(notices_entry("refused-terms-row-unresolved", detail))
		if result.notices_blob != checked_notices:
			for line in lines:
				result.row_entries.append(notices_entry("notices-text-unchecked", f"notices line {line}"))

	game_rx = compile_patterns(GAME)
	for sha in blobs:
		entry = Entry(sha, sizes[sha], "candidate" if sha in tree_pairs else "history")
		classify(entry, facts[sha], pairs[sha], tree_pairs.get(sha, set()), result, deny_rx, game_rx)
		result.entries.append(entry)
	result.entries.sort(key=lambda e: (e.scope != "candidate", sorted(e.paths)[0], e.blob))
	return result


def classify(entry, facts, pairs, tree_pairs, result, deny_rx, game_rx):
	entry.paths = {path for _, path, _ in pairs}
	entry.tree_paths = {path for _, path, _ in tree_pairs}
	entry.modes = {mode for mode, _, _ in pairs}
	entry.flags |= facts.flags
	for path in entry.paths:
		if any(part.startswith(".") for part in path.split("/")):
			entry.flags.add("hidden-path")
		if any(rx.search(path) for rx in game_rx) or SERIAL.search(path.encode("utf-8", "surrogateescape")):
			entry.flags.add("game-named-path")
		if redact(path) != path:
			entry.flags.add("redacted-path")
		if is_document(path) and "/" in path:
			entry.flags.add("nested-licence-file")
		if any(row["afl"] and row_covers(row, path) for row in result.rows):
			entry.flags.add("afl-row")
	if "100755" in entry.modes:
		entry.flags.add("executable")
	if entry.size > LARGE:
		entry.flags.add("large")

	current = tree_pairs if entry.scope == "candidate" else pairs
	add_all(entry.unresolved, facts.reasons)
	credited = True
	for mode, path, collision in sorted(current):
		licence, covered = licence_reasons(entry.blob, path, facts, result)
		add_all(entry.unresolved, path_reasons(path, mode, collision, deny_rx) + licence)
		credited = credited and covered
	if entry.scope == "history":
		entry.history_unresolved = list(entry.unresolved)
		entry.status = "history"
		return
	for mode, path, collision in sorted(pairs - tree_pairs):
		add_all(entry.history_unresolved, path_reasons(path, mode, collision, deny_rx))
		if path not in entry.tree_paths:
			add_all(entry.history_unresolved, licence_reasons(entry.blob, path, facts, result)[0])
	if entry.unresolved:
		entry.status = "unresolved"
	elif all(is_document(path) for path in entry.tree_paths):
		entry.status = "licence-document"
	elif credited:
		entry.status = "third-party-credited"


# ---- the report ----

def tool_digest():
	"""SHA-256 of this file with LF line ends: it names the tool and all its fixed rules."""
	return hashlib.sha256(pathlib.Path(__file__).read_bytes().replace(b"\r\n", b"\n")).hexdigest()


def short_ids(entries):
	length = ID_MIN
	blobs = [e.blob for e in entries]
	while len({b[:length] for b in blobs}) != len(set(blobs)):
		length += 1
	return length


NOT_CHECKED = (
	"where the content of any file comes from: a `no-marker` file has no text that the patterns know, and "
	"that is all it means",
	"whether the licence text or the credits of a file are complete or true",
	"whether the text of the notices file outside its tables is right; its refused or unconfirmed terms "
	"block until a person has checked the file",
	"statements in other notices files, beyond the licence texts and identifiers that the patterns know",
	"licence text in a form that the patterns do not know, in an image, in compressed data or in another language",
	"commit messages, author data, tags, and objects that neither commit can reach",
	"the content of submodules",
	"contact data that is not an e-mail address",
	"names of games that are not in the fixed list of the tool",
)


def render(result):
	lines = ["# Engine licence inventory", ""]
	lines += [
		"Generated by `tools/engine-import/inventory.py`. Do not edit it. It lists every blob of the history "
		"once, with its paths and licence status. **It does not show where the content comes from, it is not "
		"legal advice, and it allows nothing by itself.**",
		"",
		"It holds only paths, sizes, git ids, counts and line numbers of the notices file. A path part with an "
		"address or a user name in it is replaced by `REDACTED`, and the blob gets the flag `redacted-path`. "
		"Other unusual characters in a path are shown as `\\u{...}`. Blob ids are shortened to a unique prefix.",
		"",
		"## Inputs",
		"",
		f"- Base commit: `{result.base}`",
		f"- Candidate commit: `{result.candidate}`",
		f"- The base is an ancestor of the candidate: {'yes' if result.base_is_ancestor else 'no'}",
		f"- Commits read: {result.commits}",
		f"- Tool and fixed rules: SHA-256 `{tool_digest()}` of `inventory.py` with LF line ends",
	]
	if result.notices is None:
		lines.append("- Notices file: none (run with --no-notices)")
	else:
		lines.append(
			f"- Notices file: `{clean(result.notices)}`, blob `{result.notices_blob}`, with {len(result.rows)} table rows "
			f"(headings included), {sum(1 for r in result.rows if r['tokens'])} that name paths, "
			f"{sum(1 for r in result.rows if r['unconfirmed'])} whose origin or licence is not confirmed; "
			f"{sum(1 for r in result.rows if r['refused'] and r['tokens'])} that name paths have terms that the project "
			"rules refuse as a source of code (this does not say that code was copied); "
			"refused or unconfirmed rows with names that are not in the tree: "
			f"{sum(1 for r in result.rows if r['missing'] and (r['refused'] or r['unconfirmed']))}")
	lines += [
		"- Notices blob checked by a person: " + (f"`{result.checked_notices}`" if result.checked_notices else "none given"),
		f"- Denied path patterns: {len(DENY)} fixed, {len(result.deny) - len(DENY)} added",
		"- Added patterns: " + (", ".join(f"`{clean(p)}`" for p in result.deny[len(DENY):]) or "none"),
		"",
		"## Scope",
		"",
		"Scope: complete. Every commit, tree and blob was read and matched its id." if result.complete() else
		"Scope: INCOMPLETE. Every commit, tree and blob was read and matched its id, but a submodule entry names "
		"content of another repository, which was not read.",
		"",
		"Not checked:",
		"",
	]
	lines += [f"- {text}{';' if text is not NOT_CHECKED[-1] else '.'}" for text in NOT_CHECKED]
	counts = {}
	for e in result.entries:
		counts[(e.scope, e.status)] = counts.get((e.scope, e.status), 0) + 1
	lines += ["", "## Totals", "", "| Scope | Status | Blobs |", "| --- | --- | --- |"]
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
	size = 0
	length = short_ids(result.entries + result.gitlink_entries + result.history_gitlink_entries)
	for scope, title, note in (
		("candidate", "Blocking items in the candidate tree",
		 "Each blocks the import by every method until it is resolved and recorded. An empty list allows nothing."),
		("history", "Blocking items that exist only in history",
		 "Each blocks the methods that import history (A and B), also when the blob is in the tree under another "
		 "path or mode. Method C imports no history."),
	):
		lines += [f"## {title}", "", note, ""]
		items = result.blocking(scope)
		if not items:
			lines += ["None found.", ""]
			continue
		lines += ["| Reason | Detail | Blob | In tree | Paths |", "| --- | --- | --- | --- | --- |"]
		for e in sorted(items, key=lambda e: (sorted(e.paths)[0], e.blob)):
			paths = clean_list(sorted(e.paths))
			for reason, detail in (e.unresolved if scope == "candidate" else e.history_unresolved):
				size += len(paths)
				if size > MAX_REPORT:
					raise InputError("the report is larger than the limit")
				lines.append(
					f"| {reason} | {detail} | {e.blob[:length]} | {'yes' if e.in_tree else 'no'} | {paths} |")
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
			where = sorted(set().union(*[e.tree_paths for e in tree]))
			lines.append(f"| {f} | {len(tree)} | {len(flags[f]) - len(tree)} | {clean_list(where)} |")
	else:
		lines.append("None found.")
	lines += ["", "## Game-specific files", ""]
	for scope in ("candidate", "history"):
		lines.append(f"- {scope}: " + (clean_list(result.game_specific(scope)) or "none found"))
	lines += ["", "## All blobs", "",
		"| Blob | Bytes | Scope | Status | Flags | Paths |", "| --- | --- | --- | --- | --- | --- |"]
	for e in result.entries:
		lines.append(
			f"| `{e.blob[:length]}` | {e.size} | {e.scope} | {e.status} | {' '.join(sorted(e.flags))} | "
			f"{clean_list(sorted(e.paths))} |")
	return "\n".join(lines) + "\n"


def write_report(report, text):
	"""Puts the whole report in place in one step."""
	staged = report.with_name(report.name + f".{os.getpid()}.tmp")
	try:
		with open(staged, "x", encoding="utf-8", newline="\n") as file:
			file.write(text)
		os.replace(staged, report)
	except OSError:
		staged.unlink(missing_ok=True)
		raise InputError("the report could not be written")


class Parser(argparse.ArgumentParser):
	def error(self, message):
		# The message of argparse repeats the arguments.
		raise InputError("the arguments are not valid; see --help")


def main(argv=None):
	parser = Parser(description="Licence inventory of an engine source.")
	parser.add_argument("--repo", required=True)
	parser.add_argument("--base", required=True)
	parser.add_argument("--candidate", required=True)
	parser.add_argument("--report", required=True)
	group = parser.add_mutually_exclusive_group()
	group.add_argument("--notices", default=DEFAULT_NOTICES)
	group.add_argument("--no-notices", action="store_true")
	parser.add_argument("--checked-notices", metavar="BLOB")
	parser.add_argument("--deny", action="append")
	parser.add_argument("--history-blocks", action="store_true")
	parser.add_argument("--force", action="store_true")
	try:
		args = parser.parse_args(argv)
		report = pathlib.Path(args.report)
		if report.resolve().is_relative_to(pathlib.Path(args.repo).resolve()):
			raise InputError("the report must be outside the scanned repository")
		if os.path.lexists(report) and not args.force:
			raise InputError("report file exists; use --force to replace it")
		result = scan(args.repo, args.base, args.candidate, args.deny,
			None if args.no_notices else args.notices, args.checked_notices)
		write_report(report, render(result))
	except InputError as error:
		print(f"inventory: {error}", file=sys.stderr)
		return 2
	except Exception as error:
		# Its text can hold a path or file content, so only its type is shown.
		print(f"inventory: unexpected error ({type(error).__name__})", file=sys.stderr)
		return 2
	blocked = result.blocking("candidate") + (result.blocking("history") if args.history_blocks else [])
	print(f"inventory: {len(result.entries)} blobs, {len(result.blocking('candidate'))} blocking in the tree, "
		f"{len(result.blocking('history'))} with a history reason, "
		f"scope {'complete' if result.complete() else 'INCOMPLETE'}")
	return 1 if blocked or not result.complete() else 0


if __name__ == "__main__":
	sys.exit(main())
