"""Checks for the import of the engine, method C (EPIC-026 TASK-494, ADR-0014).

import_engine.py check-source --source-repo DIR --source COMMIT --method C
                  [--require-ancestor COMMIT]... [--notices PATH | --no-notices]
                  [--checked-notices BLOB] [--output FILE]

The tool imports nothing. It never changes, tags, commits to or pushes either repository, and it
writes only the one new file of --output. It says what was checked and what was not, and it decides
nothing: a result without problems still needs the decisions of the owner and the reviews.

Method C is the only one handled (decision 2 of 026-decisions.md: one import commit that credits
every author and links to the source). Methods A and B are refused. Of the checks of section 6.5
that are written for them, none is needed for C: the commit map, the comparison of mapped commits
(parents, names, dates, time zones, messages, counts of commits and merges), signatures lost by a
rewrite, and the unrelated-history merge. For C they are replaced by checks of the source history
(authors, parents, objects that must not enter) and, in the next change, of the one import commit.

Rule of the tool: an object is cleared only for the exact (object, path, mode, scope) that was
checked, and anything unknown, skipped, unparsable or set by the scanned repository blocks.

Scanned repositories are untrusted data. Neither of them is ever given to a Git command by name:
the objects directory is read through the private empty repository of inventory.py, with a fixed
environment, so no configuration, hook, filter, attribute, replacement, graft, reference or
environment variable of the scanned repository or of the caller is read, and nothing it names can
run. Every object is checked against its id. The configuration file of the source is read as text
by the small parser below, and only a short list of plain settings is understood. Every size and
count has a limit that stops the run. Output holds fixed words, ids, counts and cleaned names.

check-source (before anything is imported; section 6.5 "Required checks", AC-2):
  - SOURCE is a full lowercase 40-digit commit id that exists and is a commit.
  - The clone is a fresh bare clone, taken to mean the strictest reading of "fresh clone ... never a
    working clone": no working tree (a path with a .git entry, a git directory of a clone that has
    one, an index file), no linked worktree, no borrowed objects (alternates), not shallow, not
    partial (a promisor file or setting), and no link in its git directory or as its path.
  - "No push address" is taken to mean that every remote has a push address that cannot work: a
    pushurl whose host ends in .invalid. A remote with no pushurl is refused. A fresh clone that
    passes: git clone --bare URL DIR && git -C DIR remote set-url --push origin no-push://x.invalid/none
    (a clone that has a working tree, such as an ordinary clone, is refused).
  - The configuration holds only core, remote and branch settings from a short list.
  - Required ancestors (--require-ancestor, full ids) are in the history.
  - Every blob of the source tree goes through the inventory (path rules, file types, licence
    text, notices rows): any blocking item is a problem. Old commits only count: method C does not
    import them.
  - Every commit has one readable author line; the names of the authors and of the Co-authored-by
    trailers are the names that the list of authors must credit.

Not checked: where the content of any file comes from, licence terms beyond the text patterns of
the inventory, the README contact and the other open decisions, the independent reviews, and any
Git object format but SHA-1.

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

MAX_CONFIG = 64 << 10
SHOWN = 10  # problems of one kind that are written out
FULL_ID = re.compile(r"^[0-9a-f]{40}$")
DEAD_PUSH = re.compile(r"^[A-Za-z][A-Za-z0-9+.\-]*://[^/\s@]*\.invalid(?::[0-9]+)?(?:/\S*)?$")
AUTHOR_LINE = re.compile(rb"^author (.*) <([^<>]*)> ([0-9]{1,12}) ([+-][0-9]{4})$")
TRAILER = re.compile(rb"^co-authored-by:(.*)$", re.I)
SECTION = re.compile(r'^\[([A-Za-z][A-Za-z0-9\-]*)(?:[ \t]+"((?:[^"\\]|\\["\\])*)")?\][ \t]*$')
KEY = re.compile(r"^([A-Za-z][A-Za-z0-9\-]*)[ \t]*=[ \t]*(.*)$")
CORE_KEYS = {"repositoryformatversion", "filemode", "bare", "logallrefupdates", "symlinks", "ignorecase", "precomposeunicode"}
ALLOWED = {"core": CORE_KEYS, "remote": {"url", "fetch", "pushurl"}, "branch": {"remote", "merge"}}
NOT_CHECKED = (
	"not checked by this tool: where the content of any file comes from; licence terms beyond the text patterns "
	"of the inventory; the README contact and the other open decisions; the independent reviews"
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
	if is_link(repo / "objects"):
		raise InputError("the objects directory is a link")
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
		if not pushes or not all(DEAD_PUSH.match(p) for p in pushes):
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
		content = objects.read(sha, "commit")[1]
		tree, parents = inv.parse_commit(content)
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
	source = Source(start, commits, commits[start].tree)
	for ancestor in options.require_ancestor or []:
		if ancestor not in commits:
			findings.add("required-ancestor-missing", f"commit {ancestor[:12]} is not in the history of the source")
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


# ---- the command line ----

def make_parser():
	parser = inv.Parser(description="Checks for the import of the engine, method C.")
	commands = parser.add_subparsers(dest="command", required=True)
	for name in ("check-source",):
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
	return parser


def output_path(options):
	"""The new file for the record: it must not exist, must be in an existing folder, and outside both repositories."""
	if not options.output:
		return None
	path = pathlib.Path(options.output)
	if os.path.lexists(path):
		raise InputError("the output file exists; it is never replaced")
	if not path.parent.is_dir():
		raise InputError("the folder of the output file does not exist")
	place = path.parent.resolve() / path.name
	for repo in (options.source_repo,):
		if repo and place.is_relative_to(pathlib.Path(repo).resolve()):
			raise InputError("the output file must be outside the repositories that are read")
	return path


def write_new(path, text):
	"""Writes the whole file in one step, and never over a file that appeared meanwhile."""
	staged = path.with_name(path.name + f".{os.getpid()}.tmp")
	try:
		with open(staged, "x", encoding="utf-8", newline="\n") as file:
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
		findings.fact(f"{options.command}: method C")
		check_source(findings, options)
		findings.fact(NOT_CHECKED)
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
