"""Checks for the import of the engine, method C (EPIC-026 TASK-494, ADR-0014).

import_engine.py check-source --source-repo DIR --source COMMIT --method C
                  [--require-ancestor COMMIT]... [--notices PATH | --no-notices]
                  [--checked-notices BLOB] [--output FILE]
import_engine.py verify --source-repo DIR --source COMMIT --target REV --method C
                  [--target-repo DIR] [--authors PATH] (and the options of check-source)

The tool imports nothing. It never changes, tags, commits to or pushes either repository, and it
writes only the one new file of --output. It says what was checked and what was not, and it decides
nothing: a result without problems still needs the decisions of the owner and the reviews.

Method C is the only one handled (decision 2 of 026-decisions.md: one import commit that credits
every author and links to the source). Methods A and B are refused. Of the checks of section 6.5
that are written for them, none is needed for C: the commit map, the comparison of mapped commits
(parents, names, dates, time zones, messages, counts of commits and merges), signatures lost by a
rewrite, and the unrelated-history merge. For C they are replaced by checks of the source history
(authors, parents, objects that must not enter) and of the one import commit.

Rule of the tool: an object is cleared only for the exact (object, path, mode, scope) that was
checked, and anything unknown, skipped, unparsable or set by the scanned repository blocks.

Scanned repositories are untrusted data. Neither of them is ever given to a Git command by name:
the objects directory is read through the private empty repository of inventory.py, with a fixed
environment, so no configuration, hook, filter, attribute, replacement, graft, reference or
environment variable of the scanned repository or of the caller is read, and nothing it names can
run. The git program is the first one in an absolute directory of PATH. The run stops when that one
is inside either repository. Every object is checked against its id. A commit or a tree that this
tool and Git could read in two ways (a parent line in another place, a name twice, another order,
an empty directory) stops the run. The configuration file of the source is read as text by the
small parser below, and only a short list of plain settings is understood. Every size and count has
a limit that stops the run. Output holds fixed words, ids, counts and cleaned names. The output file
is new, and it is never written into a repository.

check-source (before anything is imported; section 6.5 "Required checks", AC-2):
  - SOURCE is a full lowercase 40-digit commit id that exists and is a commit.
  - The clone is a fresh bare clone, taken to mean the strictest reading of "fresh clone ... never a
    working clone": no working tree (a path with a .git entry, a git directory of a clone that has
    one, an index file), no linked worktree, no borrowed objects (alternates), not shallow, not
    partial (a promisor file or setting), and no link at the top of its git directory, in its
    objects directory or as its path.
  - "No push address" is taken to mean that every remote has a push address that cannot work: a
    pushurl that is a URL, not file:, whose whole host is a plain name that ends in .invalid. A
    remote with no pushurl is refused, and so are the other places where Git looks for an address
    (branch settings, and files in remotes/ and branches/). A clone without a remote is accepted.
    Settings of the person who runs Git are not read: they can change an address. A fresh clone that
    passes: git clone --bare URL DIR && git -C DIR remote set-url --push origin no-push://x.invalid/none
    (a clone that has a working tree, such as an ordinary clone, is refused).
  - The configuration holds only core and remote settings from a short list.
  - Required ancestors (--require-ancestor, full ids) are in the history.
  - Every blob of the source tree goes through the inventory (path rules, file types, licence
    text, notices rows): any blocking item is a problem. Old commits only count: method C does not
    import them.
  - Every commit has one readable author line, in UTF-8; the names of the authors and of the
    Co-authored-by trailers are the names that the list of authors must credit. Committers are not.

verify (after the import commit exists, TASK-495): check-source, and
  - The import commit is found by structure, not by a mark in its message: the one commit of the
    history of TARGET whose root tree has `engine` while no parent has it. None, or more than one,
    is refused. A copied message line cannot make a commit the import commit, and it cannot make a
    different tree pass: the tree is compared by id with the source tree. No commit of that
    history may have a root name that differs from `engine` only by case or Unicode form.
  - It has one parent, and every commit from TARGET down to it has one parent (a linear history).
  - It only adds files: under engine/, or the import record docs/engine/import-record.md. A
    changed, deleted or other added path is a problem.
  - Its engine/ tree has the id of the source commit's tree, so names, modes and contents are equal.
    When they differ the paths that differ are listed. Later changes in engine/ do not matter: the
    result only says whether engine/ is now as imported, changed or not there.
  - Every blob that it adds is opened (its hash is checked) and goes through the path and content
    rules; the record also through the private-data rules. Review flags are only counted. A record
    that comes after the import commit is read from TARGET and checked in the same way.
  - No commit that SOURCE reaches, and no blob that only its old commits held, is among the target
    objects that Git can read, also when nothing refers to it. An object that was only fetched must
    be removed first, or the check run in another clone. This also finds a tag of such a commit.
    Other branches of the source repository, trees, and objects that Git cannot read (for example a
    pack without its index) are not checked.
  - The message has the full source id. The list of authors (--authors, default
    docs/engine/AUTHORS.md) credits every name and holds no e-mail address and no HTML, which can
    hide a name. This holds for the list of the import commit and for the list of TARGET.

Not checked: where the content of any file comes from, licence terms beyond the text patterns of
the inventory, the README contact and the other open decisions, the independent reviews, who the
import commit names as its author, what comes after the import commit (but for the list and the
record), whether the source was published, and any Git object format but SHA-1.

Exit 0: no problem found. Exit 1: problems found. Exit 2: usage or input error, or content that
cannot be read (a missing object, an object that does not match its id, a limit).
"""

import argparse
import importlib.util
import os
import pathlib
import re
import sys
import unicodedata

HERE = pathlib.Path(__file__).resolve().parent


def _load_inventory():
	spec = importlib.util.spec_from_file_location("engine_import_inventory_sibling", HERE / "inventory.py")
	module = importlib.util.module_from_spec(spec)
	sys.modules[spec.name] = module
	spec.loader.exec_module(module)
	return module


inv = _load_inventory()
InputError = inv.InputError

ENGINE = "engine"
RECORD = "docs/engine/import-record.md"
EXTRA_PATHS = (RECORD,)
DEFAULT_AUTHORS = "docs/engine/AUTHORS.md"
MAX_CONFIG = 64 << 10
MAX_TEXT = 1 << 20  # the list of authors and the record
MAX_REF_FILE = 1 << 10
MAX_PACKED_REFS = 16 << 20
SHOWN = 10  # problems of one kind that are written out
FULL_ID = re.compile(r"^[0-9a-f]{40}$")
# The whole host is plain, because a "?", "#" or "\\" ends the real host. Git opens file://host/x as a path.
DEAD_PUSH = re.compile(
	r"(?!(?i:file):)[A-Za-z][A-Za-z0-9+.\-]*://(?:[A-Za-z0-9](?:[A-Za-z0-9\-]*[A-Za-z0-9])?\.)+invalid(?::[0-9]+)?(?:/[!-~]*)?")
AUTHOR_LINE = re.compile(rb"^author (.*) <([^<>]*)> ([0-9]{1,12}) ([+-][0-9]{4})$")
TRAILER = re.compile(rb"^co-authored-by[ \t]*:(.*)$", re.I)
SECTION = re.compile(r'^\[([A-Za-z][A-Za-z0-9\-]*)(?:[ \t]+"((?:[^"\\]|\\["\\])*)")?\][ \t]*$')
KEY = re.compile(r"^([A-Za-z][A-Za-z0-9\-]*)[ \t]*=[ \t]*(.*)$")
CORE_KEYS = {"repositoryformatversion", "filemode", "bare", "logallrefupdates", "symlinks", "ignorecase", "precomposeunicode"}
ALLOWED = {"core": CORE_KEYS, "remote": {"url", "fetch", "pushurl"}}
PRIVATE_FLAGS = {"email-text", "local-path", "serial-in-content"}
TREE_MODE = "40000"
FILE_MODES = ("100644", "100755")
NOT_CHECKED = (
	"not checked by this tool: where the content of any file comes from; licence terms beyond the text patterns "
	"of the inventory; the README contact and the other open decisions; the independent reviews"
)
NOT_LOOKED_AT = (
	"not looked at: other branches and tags of the repositories that were read; objects that Git cannot read "
	"(for example a pack without its index)"
)
NOT_LOOKED_AT_TARGET = (
	"; changes after the import commit (only the list of authors and the record are read from the target)"
)
DECIDES_NOTHING = (
	"This decides nothing by itself: the decisions of the owner and the independent reviews are still needed."
)


class Findings:
	def __init__(self):
		self.lines = []
		self.problems = []

	def fact(self, line):
		self.lines.append(line)

	def add(self, code, text):
		self.problems.append((code, text))

	def problem_lines(self):
		counts, out = {}, []
		for code, text in self.problems:
			counts[code] = counts.get(code, 0) + 1
			if counts[code] <= SHOWN:
				out.append(f"problem {code}: {text}")
		for code, count in counts.items():
			if count > SHOWN:
				out.append(f"problem {code}: and {count - SHOWN} more of the same kind")
		return out


class Probe(inv.Objects):
	"""Raw objects, and whether an object exists at all."""

	def exists(self, name):
		try:
			self.process.stdin.write(name.encode("ascii") + b"\n")
			self.process.stdin.flush()
			header = self.process.stdout.readline().split()
			if len(header) == 2 and header[1] == b"missing":
				return False
			if len(header) != 3:
				raise InputError("git stopped")
			size = int(header[2])
			self.total += size
			if size > inv.MAX_OBJECT or self.total > inv.MAX_READ:
				raise InputError("an object, or all of them together, is larger than the limit")
			if len(self.process.stdout.read(size + 1)) != size + 1:
				raise InputError("git stopped")
			return True
		except OSError:
			raise InputError("git stopped")


def check_git(*repos):
	"""Stops when the git that would run is inside any repository that is read. inventory.py looks
	only at the one repository that it reads at that moment."""
	roots = []
	for repo in repos:
		root = pathlib.Path(repo).resolve()
		roots.append(root.parent if root.name.casefold() == ".git" else root)
	for repo in repos:
		program = inv.find_git(repo)
		if any(p.is_relative_to(root) for p in (program, program.resolve()) for root in roots):
			raise InputError("the first git of PATH is inside a repository that is read")


def read_commit(objects, sha):
	"""(content, tree, parents). Git reads the tree from the first line and the parents from the lines
	right after it; inventory.py takes such a line from anywhere in the header."""
	content = objects.read(sha, "commit")[1]
	tree, parents = inv.parse_commit(content)
	first = content.split(b"\n", len(parents) + 1)[:len(parents) + 1]
	if first != [b"tree " + tree.encode("ascii")] + [b"parent " + p.encode("ascii") for p in parents]:
		raise InputError("a commit is not in the form that Git writes")
	return content, tree, parents


def check_form(trees, root):
	"""Stops when a tree that was walked has a name twice, another order, another way to write a
	mode, or is empty (only the root may be). Paths alone do not show any of these."""
	for sha, items in trees.parsed.items():
		keys = [name.encode("utf-8", "surrogateescape") + (b"/" if mode == TREE_MODE else b"") for mode, name, _, _ in items]
		if (keys != sorted(keys) or len({name for _, name, _, _ in items}) != len(items)
				or any(mode.startswith("0") for mode, _, _, _ in items) or (not items and sha != root)):
			raise InputError("a tree is not in the form that Git writes")


def fold(name):
	return unicodedata.normalize("NFC", unicodedata.normalize("NFC", name).casefold())


# ---- the source clone ----

def is_link(path):
	return inv.is_link(pathlib.Path(path))


def config_value(raw):
	"""The value of a configuration line as Git reads it; ValueError for anything that is not plain."""
	value, quoted, i = [], False, 0
	while i < len(raw):
		c = raw[i]
		if c == "\\":
			if i + 1 >= len(raw) or raw[i + 1] not in '\\"ntb':
				raise ValueError("escape")
			value.append({"n": "\n", "t": "\t", "b": "\b"}.get(raw[i + 1], raw[i + 1]))
			i += 2
			continue
		if c == '"':
			quoted = not quoted
		elif c in "#;" and not quoted:
			break
		else:
			value.append(c)
		i += 1
	if quoted:
		raise ValueError("quote")
	return "".join(value).strip()


def parse_config(data):
	"""{section: {key: [values]}} with the subsection in the name; ValueError if anything is not understood."""
	if len(data) > MAX_CONFIG:
		raise ValueError("size")
	text = data.decode("utf-8")
	if "\0" in text:
		raise ValueError("nul")
	found, current = {}, None
	for line in text.replace("\r\n", "\n").split("\n"):
		stripped = line.strip()
		if not stripped or stripped[0] in "#;":
			continue
		header = SECTION.match(stripped)
		if header:
			name, sub = header.group(1).lower(), header.group(2)
			if name not in ALLOWED or (name == "core") != (sub is None) or sub == "":
				raise ValueError("section")
			current = name if sub is None else f"{name} {sub}"
			found.setdefault(current, {})
			continue
		key = KEY.match(stripped)
		if not key or current is None:
			raise ValueError("line")
		name = key.group(1).lower()
		if name not in ALLOWED[current.split(" ", 1)[0]]:
			raise ValueError("key")
		found[current].setdefault(name, []).append(config_value(key.group(2)))
	return found


def inspect_clone(findings, repo):
	"""True when the clone may be read. Everything that is refused is a problem; links stop the run."""
	repo = pathlib.Path(repo)
	if not repo.is_dir():
		raise InputError("the source repository was not found")
	if is_link(repo):
		raise InputError("the source repository is a link")
	if os.path.lexists(repo / ".git"):
		findings.add("working-clone", "the path is a clone with a working tree; take a fresh bare clone (git clone --bare)")
		return False
	for name in ("objects", "HEAD"):
		if not os.path.lexists(repo / name):
			raise InputError("the source is not a bare git directory")
	if any(is_link(item) for item in repo.iterdir() if item.name != "config"):
		raise InputError("the git directory holds a link")
	if os.path.lexists(repo / "index"):
		findings.add("working-clone", "the git directory belongs to a clone with a working tree (it has an index)")
	if os.path.lexists(repo / "worktrees") or os.path.lexists(repo / "commondir") or os.path.lexists(repo / "gitdir"):
		findings.add("linked-worktree", "the clone has a linked worktree, or is the directory of one")
	if any(os.path.lexists(repo / "objects" / "info" / name) for name in ("alternates", "http-alternates")):
		findings.add("shared-clone", "the clone borrows objects from another place (alternates)")
	if os.path.lexists(repo / "shallow"):
		findings.add("shallow-clone", "the clone is shallow: its history is cut")
	pack = repo / "objects" / "pack"
	if os.path.lexists(pack):
		if is_link(pack):
			raise InputError("the pack directory is a link")
		if any(item.name.endswith(".promisor") for item in pack.iterdir()):
			findings.add("partial-clone", "the clone is partial: it can lack objects that it names")
	for name in ("remotes", "branches"):  # older places for the address of a remote, which Git still reads
		if os.path.lexists(repo / name) and (not (repo / name).is_dir() or any((repo / name).iterdir())):
			findings.add("push-address", "the clone has an address in remotes/ or branches/")
	inspect_config(findings, repo / "config")
	return not findings.problems


def inspect_config(findings, path):
	if not os.path.lexists(path) or is_link(path):
		findings.add("config-not-understood", "the configuration file is missing or a link")
		return
	with open(path, "rb") as file:
		data = file.read(MAX_CONFIG + 1)
	try:
		settings = parse_config(data)
	except (ValueError, UnicodeDecodeError):
		findings.add("config-not-understood", "the configuration has a section, a setting or a line that this tool does not understand")
		return
	core = settings.get("core", {})
	if core.get("repositoryformatversion") not in (None, ["0"]):
		findings.add("config-not-understood", "the repository format is not the plain one")
	if [v.lower() for v in core.get("bare", [])] != ["true"]:
		findings.add("working-clone", "the configuration does not say that the clone is bare")
	for name, section in sorted(settings.items()):
		if not name.startswith("remote "):
			continue
		pushes = section.get("pushurl", [])
		if not pushes or not all(DEAD_PUSH.fullmatch(p) for p in pushes):
			findings.add("push-address", "a remote has no push address that cannot work (a pushurl on a .invalid host)")


# ---- the history of the source ----

class Commit:
	def __init__(self, tree, parents, names):
		self.tree, self.parents, self.names = tree, parents, names


def commit_names(content):
	"""The name of the author and the names of the Co-authored-by trailers; ValueError if not readable."""
	head, _, message = content.partition(b"\n\n")
	lines = [line for line in head.split(b"\n") if line.startswith(b"author ")]
	if len(lines) != 1:
		raise ValueError("author lines")
	if any(line.startswith(b"encoding ") and line[9:].strip().lower() not in (b"utf-8", b"utf8") for line in head.split(b"\n")):
		raise ValueError("encoding")
	found = AUTHOR_LINE.match(lines[0])
	if not found:
		raise ValueError("author line")
	names = [found.group(1)]
	for line in message.split(b"\n"):
		trailer = TRAILER.match(line)
		if trailer:
			rest = trailer.group(1).strip()
			named = re.match(rb"^(.*?)[ \t]*<[^<>]*>$", rest)
			names.append(named.group(1) if named else rest)
	result = []
	for raw in names:
		name = unicodedata.normalize("NFC", raw.decode("utf-8")).strip()
		if not name:
			raise ValueError("empty name")
		result.append(name)
	return result


def read_source_history(findings, objects, start):
	commits, pending = {}, [start]
	while pending:
		sha = pending.pop()
		if sha in commits:
			continue
		if len(commits) >= inv.MAX_COMMITS:
			raise InputError("there are more commits than the limit")
		content, tree, parents = read_commit(objects, sha)
		try:
			names = commit_names(content)
		except (ValueError, UnicodeDecodeError):
			findings.add("author-unreadable", f"commit {sha[:12]} has no single readable author line or a name that is empty or not text")
			names = []
		commits[sha] = Commit(tree, parents, names)
		pending += parents
	return commits


class Source:
	def __init__(self, commit, commits, tree):
		self.commit, self.commits, self.tree = commit, commits, tree
		self.names = {name for c in commits.values() for name in c.names}


def need_full_id(value, what):
	if not FULL_ID.match(value):
		raise InputError(f"{what} must be a full lowercase 40-digit commit id")


def check_source(findings, options):
	"""Adds the problems and facts of the source. Returns a Source, or None when the clone was refused."""
	need_full_id(options.source, "the source")
	for ancestor in options.require_ancestor or []:
		need_full_id(ancestor, "a required ancestor")
	if not inspect_clone(findings, options.source_repo):
		findings.fact("content scan: not done, the clone was refused")
		return None
	result = inv.scan(options.source_repo, options.source, options.source, None,
		None if options.no_notices else options.notices, options.checked_notices)
	with inv.Objects(options.source_repo) as objects:
		start = objects.resolve(options.source)
		commits = read_source_history(findings, objects, start)
		path_map(objects, commits[start].tree)  # only for the form of its trees
	source = Source(start, commits, commits[start].tree)
	for ancestor in options.require_ancestor or []:
		if ancestor not in commits:
			findings.add("required-ancestor-missing", f"commit {ancestor[:12]} is not in the history of the source")
	findings.fact("required ancestors: " + (", ".join(options.require_ancestor or []) or "none was given"))
	findings.fact(f"source: {start}")
	findings.fact(f"source tree: {source.tree}")
	findings.fact(f"commits in the source history: {len(commits)}")
	findings.fact(f"authors that the list must credit: {len(source.names)}")
	findings.fact("notices file: " + (
		"none (left out on purpose)" if result.notices is None else f"{inv.clean(result.notices)}, blob {result.notices_blob}"))
	for entry in result.blocking("candidate"):
		for reason, detail in entry.unresolved:
			findings.add(f"content:{reason}", f"blob {entry.blob[:12]}, {inv.clean_list(sorted(entry.paths))}" + (f", {detail}" if detail else ""))
	findings.fact(f"History items that method C does not import: {len(result.blocking('history'))}")
	return source


# ---- the target ----

def read_small(path, limit):
	if not os.path.lexists(path) or is_link(path) or not pathlib.Path(path).is_file():
		raise InputError("a reference file is missing or a link")
	with open(path, "rb") as file:
		data = file.read(limit + 1)
	if len(data) > limit:
		raise InputError("a reference file is larger than the limit")
	return data


def resolve_target(repo, name):
	"""A full commit id from a full id or from HEAD, read as plain text. No other name is looked up."""
	if FULL_ID.match(name):
		return name
	if name != "HEAD":
		raise InputError("the target must be HEAD or a full lowercase 40-digit commit id")
	git_dir = pathlib.Path(repo) / ".git"
	if not git_dir.is_dir() or is_link(git_dir):
		raise InputError("HEAD can only be read in a repository with its own .git directory; give the commit id")
	head = read_small(git_dir / "HEAD", MAX_REF_FILE).decode("utf-8", "replace").strip()
	if FULL_ID.match(head):
		return head
	named = re.fullmatch(r"ref: (refs/heads/[A-Za-z0-9._\-]+(?:/[A-Za-z0-9._\-]+)*)", head)
	if not named or any(part in (".", "..") or part.endswith(".lock") for part in named.group(1).split("/")):
		raise InputError("HEAD does not name a branch")
	ref = named.group(1)
	if os.path.lexists(git_dir / "commondir"):
		raise InputError("the .git directory takes its branches from another place; give the commit id")
	if any(is_link(git_dir / above) for above in pathlib.PurePosixPath(ref).parents):
		raise InputError("a folder of the branches is a link")
	if os.path.lexists(git_dir / ref):
		value = read_small(git_dir / ref, MAX_REF_FILE).decode("utf-8", "replace").strip()
		if FULL_ID.match(value):
			return value
		raise InputError("a branch file does not hold a commit id")
	if os.path.lexists(git_dir / "packed-refs"):
		for line in read_small(git_dir / "packed-refs", MAX_PACKED_REFS).decode("utf-8", "replace").split("\n"):
			found = re.fullmatch(r"([0-9a-f]{40}) (\S+)", line.strip())
			if found and found.group(2) == ref:
				return found.group(1)
	raise InputError("HEAD does not point to a commit")


def read_target_history(objects, start):
	"""{commit: (tree, parents, root entries)} of everything that TARGET reaches."""
	commits, pending = {}, [start]
	while pending:
		sha = pending.pop()
		if sha in commits:
			continue
		if len(commits) >= inv.MAX_COMMITS:
			raise InputError("there are more commits than the limit")
		_, tree, parents = read_commit(objects, sha)
		commits[sha] = (tree, parents, inv.parse_tree(objects.read(tree, "tree")[1]))
		pending += parents
	return commits


def engine_entry(commit):
	return next(((mode, sha) for mode, name, sha in commit[2] if name == ENGINE), None)


def find_import_commit(findings, commits, target):
	odd = sorted(sha for sha, c in commits.items()
		if [name for _, name, _ in c[2] if fold(name) == ENGINE] not in ([], [ENGINE]))
	if odd:
		findings.add("engine-name", f"{len(odd)} commits have engine twice or in another spelling, for example {odd[0][:12]}")
	introduced = sorted(sha for sha, c in commits.items()
		if engine_entry(c) is not None and all(engine_entry(commits[p]) is None for p in c[1]))
	if not introduced:
		findings.add("no-import-commit", "no commit of the target history adds the engine/ directory")
		return None
	if len(introduced) > 1:
		findings.add("several-import-commits", f"{len(introduced)} commits add the engine/ directory; there must be exactly one")
		return None
	import_commit = introduced[0]
	sha, steps = target, 0
	while sha != import_commit:
		parents = commits[sha][1]
		steps += 1
		if len(parents) != 1 or steps > inv.MAX_COMMITS:
			findings.add("not-linear", f"commit {sha[:12]} between the target and the import commit does not have exactly one parent")
			break
		sha = parents[0]
	if len(commits[import_commit][1]) != 1:
		findings.add("import-parents", "the import commit must have exactly one parent")
	return import_commit


def path_map(objects, tree):
	trees = inv.Trees(objects)
	found = {path: (sha, mode, collision) for sha, mode, path, collision in trees.walk(tree)}
	check_form(trees, tree)
	return found


def describe(paths):
	return inv.clean_list(sorted(paths)[:SHOWN]) + (f", and {len(paths) - SHOWN} more" if len(paths) > SHOWN else "")


def check_added_objects(findings, objects, parent_tree, import_tree, deny_rx):
	"""The import commit adds only files, under engine/ or as the record, and every added blob is opened."""
	before, after = path_map(objects, parent_tree), path_map(objects, import_tree)
	changed = [p for p in after if p in before and after[p][:2] != before[p][:2]]
	removed = [p for p in before if p not in after]
	if changed:
		findings.add("import-changes-existing", "the import commit changes files that already existed: " + describe(changed))
	if removed:
		findings.add("import-deletes", "the import commit deletes files: " + describe(removed))
	outside = [p for p in after if p not in before and not p.startswith(ENGINE + "/") and p not in EXTRA_PATHS]
	if outside:
		findings.add("outside-engine", "the import commit adds files outside engine/: " + describe(outside))
	flags, count = {}, 0
	for path in sorted(p for p in after if p not in before):
		if path.startswith(ENGINE + "/"):
			relative, record = path[len(ENGINE) + 1:], False
		elif path in EXTRA_PATHS:
			relative, record = path, True
		else:
			continue
		sha, mode, collision = after[path]
		count += 1
		for reason, detail in inv.path_reasons(relative, mode, collision, deny_rx):
			findings.add(f"added-unsafe:{reason}", f"{inv.clean(path)}" + (f", {detail}" if detail else ""))
		if mode == "160000":
			continue
		facts = inv.Facts(objects.read(sha, "blob")[1])
		for reason, detail in facts.reasons:
			findings.add(f"added-content:{reason}", inv.clean(path))
		for flag in facts.flags & PRIVATE_FLAGS:
			flags[flag] = flags.get(flag, 0) + 1
			if record:
				findings.add("extra-private-data", f"{inv.clean(path)} has text of the kind {flag}")
	findings.fact(f"files added by the import commit under engine/ or as the record: {count}")
	findings.fact("review flags among them, counted and not decided here: " + (
		", ".join(f"{flag} {flags.get(flag, 0)}" for flag in sorted(PRIVATE_FLAGS))))


def compare_trees(findings, options, source, tobjects, engine_tree):
	if engine_tree == source.tree:
		findings.fact("the engine/ tree of the import commit has the id of the source tree: names, modes and contents are equal")
		return
	with inv.Objects(options.source_repo) as sobjects:
		want = {p: v[:2] for p, v in path_map(sobjects, source.tree).items()}
	have = {p: v[:2] for p, v in path_map(tobjects, engine_tree).items()}
	differences = (
		[f"missing {p}" for p in want if p not in have] + [f"extra {p}" for p in have if p not in want]
		+ [f"content {p}" for p in want if p in have and want[p][0] != have[p][0]]
		+ [f"mode {p}" for p in want if p in have and want[p][0] == have[p][0] and want[p][1] != have[p][1]])
	if not differences:
		differences = ["the tree ids differ"]
	for line in sorted(differences):
		kind, _, path = line.partition(" ")
		findings.add("tree-differs", f"{kind} {inv.clean(path)}" if path else kind)


def source_only_ids(options, source):
	"""The commits of the source history, and the blobs that only its old commits held."""
	with inv.Objects(options.source_repo) as sobjects:
		now = {sha for sha, mode, _, _ in inv.Trees(sobjects).walk(source.tree) if mode != "160000"}
		trees = inv.Trees(sobjects)
		for commit in source.commits.values():
			trees.walk(commit.tree)
		old = {sha for sha, mode, _, _ in trees.found if mode != "160000"} - now
	return set(source.commits) | old


def check_record(findings, objects, entry):
	"""The record of TARGET, which can come after the import commit."""
	if entry is None:
		findings.fact("import record in the target: none")
		return
	sha, mode, _ = entry
	findings.fact(f"import record in the target: blob {sha}")
	if mode not in FILE_MODES:
		findings.add("record-file", "the import record of the target is not a regular file")
		return
	facts = inv.Facts(objects.read(sha, "blob")[1])
	for reason, _ in facts.reasons:
		findings.add(f"record-content:{reason}", "the import record of the target")
	for flag in sorted(facts.flags & PRIVATE_FLAGS):
		findings.add("extra-private-data", f"the import record of the target has text of the kind {flag}")


def authors_file(findings, tobjects, entry, path, where):
	"""The text of one list of authors, or None."""
	if entry is None or entry[1] not in FILE_MODES:
		findings.add("authors-file", f"the list of authors is not a regular file of the {where}")
		return None
	findings.fact(f"list of authors: {inv.clean(path)}, blob {entry[0]}, in the {where}")
	content = tobjects.read(entry[0], "blob")[1]
	if len(content) > MAX_TEXT or b"\0" in content:
		findings.add("authors-file", "the list of authors is larger than the limit or not text")
		return None
	try:
		return content.decode("utf-8")
	except UnicodeDecodeError:
		findings.add("authors-file", "the list of authors is not valid UTF-8")
		return None


def author_entries(text):
	names = set()
	for line in text.splitlines():
		line = line.strip()
		if not line or line.startswith("#"):
			continue
		line = re.sub(r"^(?:[-*+]|[0-9]{1,9}[.)])[ \t]+", "", line)
		for cell in line.strip("|").split("|"):
			cell = cell.strip()
			for name in (cell, re.sub(r"[ \t]*\([^()]*\)$", "", cell)):
				if name and not re.fullmatch(r":?-+:?", name):
					names.add(unicodedata.normalize("NFC", name))
	return names


def check_authors(findings, source, text):
	if text is None:
		return
	lines = [n for n, line in enumerate(text.splitlines(), 1) if inv.ADDRESS.search(line.encode("utf-8"))]
	if lines:
		findings.add("authors-email", "the list of authors has text that looks like an e-mail address, on lines "
			+ ", ".join(map(str, lines[:SHOWN])))
	if re.search(r"<[!/?A-Za-z]", text):
		findings.add("authors-file", "the list of authors has HTML, which can hide a name")
	missing = sorted(source.names - author_entries(text))
	if missing:
		findings.add("authors-missing", f"{len(missing)} of {len(source.names)} names of the source history are not an entry of the list: "
			+ ", ".join(inv.clean(n) for n in missing[:20]) + (", and more" if len(missing) > 20 else ""))


def verify(findings, options):
	source = check_source(findings, options)
	if source is None:
		findings.fact("target: not compared, the source was refused")
		return
	deny_rx = inv.compile_patterns(inv.DENY)
	inv.objects_directory(options.target_repo)
	target = resolve_target(options.target_repo, options.target)
	authors = options.authors
	if any(p in ("", ".", "..") for p in authors.split("/")) or authors.startswith("/") or "\\" in authors:
		raise InputError("the path of the list of authors is not a plain relative path")
	with Probe(options.target_repo) as tobjects:
		target = tobjects.resolve(target)
		findings.fact(f"target: {target}")  # HEAD is a name that moves: the evidence names the commit that it was
		commits = read_target_history(tobjects, target)
		findings.fact(f"commits read in the target history: {len(commits)}")
		import_commit = find_import_commit(findings, commits, target)
		if import_commit is None:
			return
		findings.fact(f"import commit: {import_commit}")
		tree, parents, root = commits[import_commit]
		engine = engine_entry(commits[import_commit])
		if engine[0] != TREE_MODE:
			findings.add("engine-not-directory", "engine in the import commit is not a directory")
		elif len([name for _, name, _ in root if name.casefold() == ENGINE]) > 1:
			findings.add("engine-not-directory", "another name in the root of the import commit differs from engine only by case")
		else:
			compare_trees(findings, options, source, tobjects, engine[1])
		if len(parents) == 1:
			check_added_objects(findings, tobjects, commits[parents[0]][0], tree, deny_rx)
		now = engine_entry(commits[target])
		findings.fact("engine/ in the target now: " + (
			"not there" if now is None else "as imported" if now == engine else "changed after the import"))
		if now != engine:
			# Later changes do not fail the check (026-native-engine.md, TASK-495), so the result says what it covers.
			findings.fact("note: engine/ in the target is not as imported, so this result is about the import commit only")
		message = tobjects.read(import_commit, "commit")[1].partition(b"\n\n")[2]
		if not re.search(rb"(?<![0-9a-f])" + source.commit.encode("ascii") + rb"(?![0-9a-f])", message):
			findings.add("message-link", "the message of the import commit does not link the full id of the source commit")
		present = sorted(sha for sha in source_only_ids(options, source) if tobjects.exists(sha))
		if present:
			findings.add("source-history-present", f"{len(present)} commits or blobs of the source history are in the target objects, "
				"for example " + ", ".join(sha[:12] for sha in present[:5]))
		paths = path_map(tobjects, tree)
		check_authors(findings, source, authors_file(findings, tobjects, paths.get(authors), authors, "import commit"))
		if target != import_commit:
			paths = path_map(tobjects, commits[target][0])
			check_authors(findings, source, authors_file(findings, tobjects, paths.get(authors), authors, "target"))
		check_record(findings, tobjects, paths.get(RECORD))


# ---- the command line ----

def make_parser():
	parser = inv.Parser(description="Checks for the import of the engine, method C.")
	commands = parser.add_subparsers(dest="command", required=True)
	for name in ("check-source", "verify"):
		sub = commands.add_parser(name)
		sub.add_argument("--source-repo", required=True)
		sub.add_argument("--source", required=True)
		sub.add_argument("--method", required=True)
		sub.add_argument("--require-ancestor", action="append")
		group = sub.add_mutually_exclusive_group()
		group.add_argument("--notices", default=inv.DEFAULT_NOTICES)
		group.add_argument("--no-notices", action="store_true")
		sub.add_argument("--checked-notices", metavar="BLOB")
		sub.add_argument("--output")
		if name == "verify":
			sub.add_argument("--target", required=True)
			sub.add_argument("--target-repo", default=".")
			sub.add_argument("--authors", default=DEFAULT_AUTHORS)
	return parser


def output_path(options):
	"""The new file for the record: it must not exist, must be in an existing folder, and outside both repositories."""
	if not options.output:
		return None
	path = pathlib.Path(options.output)
	if inv.unsafe_path(path.name):
		raise InputError("the name of the output file is not a plain name")
	if os.path.lexists(path):
		raise InputError("the output file exists; it is never replaced")
	if not path.parent.is_dir():
		raise InputError("the folder of the output file does not exist")
	place = path.parent.resolve() / path.name
	for repo in (options.source_repo, getattr(options, "target_repo", None)):
		if repo and place.is_relative_to(pathlib.Path(repo).resolve()):
			raise InputError("the output file must be outside the repositories that are read")
	for folder in place.parents:
		if os.path.lexists(folder / ".git") or all(os.path.lexists(folder / name) for name in ("objects", "HEAD")):
			raise InputError("the output file must be outside every repository")
	return place


def write_new(path, text):
	"""Writes the whole file in one step, and never over a file that appeared meanwhile."""
	staged = path.with_name(path.name + f".{os.getpid()}.tmp")
	try:
		file = open(staged, "x", encoding="utf-8", newline="\n")
	except OSError:
		raise InputError("the output file could not be written")
	# From here on the staged file is ours, and it may be removed.
	try:
		with file:
			file.write(text)
		os.link(staged, path)
	except OSError:
		raise InputError("the output file could not be written")
	finally:
		staged.unlink(missing_ok=True)


def main(argv=None):
	findings = Findings()
	try:
		options = make_parser().parse_args(argv)
		if options.method != "C":
			raise InputError("only method C is handled by this tool; methods A and B are not handled")
		output = output_path(options)
		check_git(options.source_repo, *([options.target_repo] if options.command == "verify" else []))
		findings.fact(f"{options.command}: method C")
		if options.command == "verify":
			verify(findings, options)
		else:
			check_source(findings, options)
		findings.fact(NOT_CHECKED)
		findings.fact(NOT_LOOKED_AT + (NOT_LOOKED_AT_TARGET if options.command == "verify" else ""))
		problems = findings.problem_lines()
		findings.fact(f"result: {len(findings.problems)} problems found" if problems else "result: no problem found by the checks above")
		findings.fact(DECIDES_NOTHING)
		if output:
			write_new(output, "\n".join(findings.lines + problems) + "\n")
	except InputError as error:
		print(f"import_engine: {error}", file=sys.stderr)
		return 2
	except Exception as error:
		# Its text can hold a path or file content, so only its type is shown.
		print(f"import_engine: unexpected error ({type(error).__name__})", file=sys.stderr)
		return 2
	print("\n".join(findings.lines))
	if problems:
		print("\n".join(problems), file=sys.stderr)
	return 1 if problems else 0


if __name__ == "__main__":
	sys.exit(main())
