"""Tests of the import tool for method C (EPIC-026 TASK-494).

Every repository here is built by the tests from made-up data, in one folder that the tests create and
remove. Nothing uses the network, the real fork or a name of a real person."""

import io
import os
import pathlib
import re
import shutil
import sys
import tempfile
import unittest
import unittest.mock
from contextlib import redirect_stderr, redirect_stdout

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import helpers  # noqa: E402

imp = helpers.load("import_engine")

AUTHORS_TEXT = "# Authors\n\n- Alice Example\n- Bob Example\n- Carol Example\n- exoteric33\n- Samir Example (copyright holder)\n"
NOTICES = "# Third-party notices\n\n| Component | Licence | Holder | What | Where |\n| --- | --- | --- | --- | --- |\n"
BSD = "// Redistribution and use in source and binary forms, with or without\n"
SOURCE_COMMITS = 6
SOURCE_AUTHORS = 4  # Alice, Bob and exoteric33 wrote commits, Carol is named in a trailer
WORDS_THAT_DECIDE = ("approv", "safe", "clear", "legal", "allowed", "passed", "ok to")

ROOT = None
SOURCE = FORK = FORK_HEAD = ROOT_COMMIT = None


def remove(path):
	"""Removes a folder that these tests made, and nothing else."""
	path = pathlib.Path(path)
	if not path.exists():
		return
	assert path.resolve().is_relative_to(ROOT.resolve()), "a test tried to remove something it did not make"

	def retry(function, target, error):
		os.chmod(target, 0o700)
		function(target)

	shutil.rmtree(path, onexc=retry)


def setUpModule():
	global ROOT, SOURCE, FORK, FORK_HEAD, ROOT_COMMIT
	ROOT = pathlib.Path(tempfile.mkdtemp(prefix="imp-"))
	SOURCE = helpers.Repo(ROOT)
	SOURCE.write("THIRD_PARTY_NOTICES.md", NOTICES)
	SOURCE.write("src/a.cpp", "int a;\n")
	SOURCE.write("old/game.pnach", "patch\n")
	SOURCE.commit("root", author="Alice Example", date="2020-01-01T10:00:00+0530")
	SOURCE.write("tool.sh", "#!/bin/sh\n", mode="+x")
	os.chmod(SOURCE.path / "tool.sh", 0o755)  # where the file system has modes, git add -A takes the mode from the file
	SOURCE.commit("tool\n\nCo-authored-by: Carol Example <carol@example.invalid>", author="Alice Example",
		date="2020-01-02T10:00:00-0800")
	SOURCE.branch("side")
	SOURCE.write("side.txt", "side\n")
	SOURCE.commit("side", author="Bob Example", date="2020-01-03T10:00:00+1400")
	SOURCE.checkout("main")
	SOURCE.remove("old/game.pnach")
	SOURCE.write("src/b.cpp", "int b;\n")
	SOURCE.commit("drop", author="Alice Example")
	SOURCE.commit("empty", author="exoteric33", date="2020-01-04T10:00:00-1200")
	SOURCE.git("merge", "-q", "--no-ff", "-m", "merge", "side",
		env=dict(os.environ, GIT_AUTHOR_NAME="Alice Example", GIT_COMMITTER_NAME="Alice Example"))
	FORK = ROOT / "fork.git"
	helpers.git(ROOT, "clone", "-q", "--bare", str(SOURCE.path), str(FORK))
	helpers.git(FORK, "config", "remote.origin.pushurl", "no-push://disabled.invalid/none")
	FORK_HEAD = SOURCE.git("rev-parse", "HEAD")
	ROOT_COMMIT = SOURCE.git("rev-list", "--max-parents=0", "HEAD")


def tearDownModule():
	remove(ROOT)


def link_file(target, link):
	"""A link to a file, where the system lets a program make one; None where it does not (a right is needed)."""
	try:
		os.symlink(target, link)
	except OSError:
		return False
	return True


def run_cli(*args):
	out, err = io.StringIO(), io.StringIO()
	with redirect_stdout(out), redirect_stderr(err):
		try:
			code = imp.main(list(args))
		except SystemExit as stop:
			code = stop.code
	return code, out.getvalue(), err.getvalue()


class Base(unittest.TestCase):
	def setUp(self):
		self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="case-", dir=ROOT))
		self.addCleanup(remove, self.tmp)
		self.counter = 0

	def fresh(self, name):
		self.counter += 1
		return self.tmp / f"{name}{self.counter}"

	def copy_fork(self):
		path = self.fresh("fork")
		shutil.copytree(FORK, path)
		return path

	def check(self, fork=None, source=None, *extra):
		return run_cli("check-source", "--source-repo", str(fork or FORK), "--source", FORK_HEAD if source is None else source,
			"--method", "C", *extra)

	def marker_program(self):
		marker = self.tmp / "ran"
		program = self.tmp / "program.sh"
		program.write_text(f"#!/bin/sh\necho ran > '{marker.as_posix()}'\n", encoding="utf-8", newline="\n")
		program.chmod(0o755)
		return marker, program.as_posix()

	def assertProblem(self, err, code):
		self.assertRegex(err, rf"(?m)^problem {re.escape(code)}: ", err)

	def assertNoProblem(self, err):
		self.assertNotIn("problem ", err)

	def assertDecidesNothing(self, text):
		low = text.lower()
		for word in WORDS_THAT_DECIDE:
			self.assertNotIn(word, low)

	def source_variant(self, build, name="variant"):
		"""A new bare clone, with a push address that cannot work, of a copy of the source history plus `build`."""
		work = helpers.Repo(self.tmp)
		helpers.git(work.path, "fetch", "-q", str(SOURCE.path), "main")
		helpers.git(work.path, "reset", "-q", "--hard", "FETCH_HEAD")
		build(work)
		fork = self.fresh(name)
		helpers.git(self.tmp, "clone", "-q", "--bare", str(work.path), str(fork))
		helpers.git(fork, "config", "remote.origin.pushurl", "no-push://disabled.invalid/none")
		return fork, work.git("rev-parse", "HEAD")


class SourceClone(Base):
	"""Acceptance 2: what the tool refuses before it reads the history."""

	def test_a_fresh_bare_clone_with_a_dead_push_address_passes_and_decides_nothing(self):
		code, out, err = self.check(None, None, "--require-ancestor", ROOT_COMMIT)
		self.assertEqual((code, err), (0, ""), out)
		self.assertIn(f"commits in the source history: {SOURCE_COMMITS}", out)
		self.assertIn(f"authors that the list must credit: {SOURCE_AUTHORS}", out)
		self.assertIn("History items that method C does not import: 1", out)
		self.assertDecidesNothing(out + err)
		self.assertIn("decides nothing", out)

	def test_only_method_c_is_handled(self):
		for method in ("A", "B", "X", "c", ""):
			code, out, err = run_cli("check-source", "--source-repo", str(FORK), "--source", FORK_HEAD, "--method", method)
			self.assertEqual(code, 2, method)
			self.assertIn("method C", err)
			self.assertEqual(out, "")
		self.assertEqual(run_cli("check-source", "--source-repo", str(FORK), "--source", FORK_HEAD)[0], 2)

	def test_a_clone_with_a_working_tree_is_refused(self):
		path = self.fresh("work")
		helpers.git(self.tmp, "clone", "-q", str(SOURCE.path), str(path))
		helpers.git(path, "remote", "set-url", "--push", "origin", "no-push://disabled.invalid/none")
		code, _, err = self.check(path, helpers.git(path, "rev-parse", "HEAD"))
		self.assertEqual(code, 1)
		self.assertProblem(err, "working-clone")

	def test_the_git_directory_of_a_working_clone_is_refused_too(self):
		path = self.fresh("work")
		helpers.git(self.tmp, "clone", "-q", str(SOURCE.path), str(path))
		helpers.git(path, "remote", "set-url", "--push", "origin", "no-push://disabled.invalid/none")
		code, _, err = self.check(path / ".git", helpers.git(path, "rev-parse", "HEAD"))
		self.assertEqual(code, 1)
		self.assertProblem(err, "working-clone")

	def test_a_bare_clone_with_a_linked_worktree_is_refused(self):
		fork = self.copy_fork()
		helpers.git(fork, "worktree", "add", "-q", "--detach", str(self.fresh("linked")), FORK_HEAD)
		code, _, err = self.check(fork)
		self.assertEqual(code, 1)
		self.assertProblem(err, "linked-worktree")

	def test_shared_clones_are_refused(self):
		for flag in ("--shared", "--reference"):
			fork = self.fresh("shared")
			args = ["--shared"] if flag == "--shared" else ["--reference", str(SOURCE.path)]
			helpers.git(self.tmp, "clone", "-q", "--bare", *args, str(SOURCE.path), str(fork))
			helpers.git(fork, "config", "remote.origin.pushurl", "no-push://disabled.invalid/none")
			code, _, err = self.check(fork)
			self.assertEqual(code, 1, flag)
			self.assertProblem(err, "shared-clone")

	def test_shallow_clones_are_refused(self):
		fork = self.fresh("shallow")
		helpers.git(self.tmp, "clone", "-q", "--bare", "--depth", "1", "--no-local", str(SOURCE.path), str(fork))
		helpers.git(fork, "config", "remote.origin.pushurl", "no-push://disabled.invalid/none")
		code, _, err = self.check(fork)
		self.assertEqual(code, 1)
		self.assertProblem(err, "shallow-clone")

	def test_partial_clones_are_refused(self):
		fork = self.copy_fork()
		(fork / "objects" / "pack").mkdir(exist_ok=True)
		(fork / "objects" / "pack" / "pack-x.promisor").write_bytes(b"")
		self.assertProblem(self.check(fork)[2], "partial-clone")
		fork = self.copy_fork()
		helpers.git(fork, "config", "remote.origin.promisor", "true")
		self.assertProblem(self.check(fork)[2], "config-not-understood")

	def test_a_clone_that_can_push_is_refused(self):
		for pushurl in (None, "https://example.com/x.git", "ssh://host.invalid.example.com/x", "/some/local/path",
			"no-push://disabled.invalid.example.org/none"):
			fork = self.copy_fork()
			helpers.git(fork, "config", "--unset-all", "remote.origin.pushurl")
			if pushurl:
				helpers.git(fork, "config", "remote.origin.pushurl", pushurl)
			code, _, err = self.check(fork)
			self.assertEqual(code, 1, pushurl)
			self.assertProblem(err, "push-address")

	def test_a_second_push_address_that_works_is_refused(self):
		fork = self.copy_fork()
		helpers.git(fork, "config", "--add", "remote.origin.pushurl", "https://example.com/x.git")
		self.assertProblem(self.check(fork)[2], "push-address")

	def test_a_clone_without_any_remote_is_allowed(self):
		fork = self.copy_fork()
		helpers.git(fork, "remote", "remove", "origin")
		code, out, err = self.check(fork)
		self.assertEqual((code, err), (0, ""), out)

	def test_a_repository_that_is_not_a_directory_or_has_no_objects_is_an_input_error(self):
		self.assertEqual(self.check(self.tmp / "none")[0], 2)
		(self.tmp / "file").write_text("x", encoding="utf-8")
		self.assertEqual(self.check(self.tmp / "file")[0], 2)
		(self.tmp / "empty").mkdir()
		self.assertEqual(self.check(self.tmp / "empty")[0], 2)

	def test_the_source_must_be_a_full_lowercase_commit_id_that_exists(self):
		for bad in (FORK_HEAD[:7], FORK_HEAD[:39], FORK_HEAD + "0", FORK_HEAD.upper(), "main", "HEAD", "refs/heads/main",
			"", "0" * 40, FORK_HEAD + "^{tree}"):
			code, out, err = self.check(None, bad)
			self.assertEqual(code, 2, bad)
			self.assertEqual(out, "")

	def test_a_tree_or_blob_id_is_not_a_commit(self):
		tree = SOURCE.git("rev-parse", "HEAD^{tree}")
		self.assertEqual(self.check(None, tree)[0], 2)

	def test_a_required_ancestor_that_is_missing_is_a_problem(self):
		other = helpers.Repo(self.tmp)
		other.write("x.txt", "x\n")
		stranger = other.commit("x")
		fork = self.copy_fork()
		helpers.git(fork, "fetch", "-q", str(other.path), "HEAD")
		code, _, err = self.check(fork, None, "--require-ancestor", stranger)
		self.assertEqual(code, 1)
		self.assertProblem(err, "required-ancestor-missing")
		self.assertEqual(self.check(fork, None, "--require-ancestor", stranger[:12])[0], 2)

	def test_a_link_inside_the_objects_directory_is_an_input_error(self):
		fork = self.copy_fork()
		objects = fork / "objects"
		moved = self.fresh("moved")
		objects.rename(moved)
		self.assertTrue(helpers.link_directory(moved, objects))
		try:
			code, _, _ = self.check(fork)
		finally:
			helpers.unlink_directory(objects)
		self.assertEqual(code, 2)
		self.assertTrue(moved.is_dir(), "only the link was removed")

	def test_a_configuration_file_that_is_a_link_is_refused(self):
		fork = self.copy_fork()
		good = self.fresh("config")
		shutil.copyfile(fork / "config", good)
		(fork / "config").unlink()
		if not link_file(good, fork / "config"):
			self.skipTest("a link to a file needs a right that this system does not give; it runs on Linux")
		code, _, err = self.check(fork)
		self.assertEqual(code, 1)
		self.assertProblem(err, "config-not-understood")

	def test_the_repository_directory_itself_may_not_be_a_link(self):
		link = self.fresh("link")
		self.assertTrue(helpers.link_directory(FORK, link))
		try:
			code, _, err = self.check(link)
		finally:
			helpers.unlink_directory(link)
		self.assertEqual(code, 2)
		self.assertTrue(FORK.is_dir())

	def test_an_object_that_does_not_match_its_id_is_an_error(self):
		fork = self.fresh("loose")
		helpers.git(self.tmp, "clone", "-q", "--bare", str(SOURCE.path), str(fork))
		helpers.git(fork, "config", "remote.origin.pushurl", "no-push://disabled.invalid/none")
		loose = sorted(p for p in (fork / "objects").glob("??/*") if p.is_file())
		self.assertGreaterEqual(len(loose), 2)
		blob = helpers.git(fork, "rev-parse", "HEAD:src/a.cpp")
		other = helpers.git(fork, "rev-parse", "HEAD:src/b.cpp")
		target, good = (fork / "objects" / blob[:2] / blob[2:]), (fork / "objects" / other[:2] / other[2:])
		data = good.read_bytes()
		target.chmod(0o644)
		target.unlink()
		target.write_bytes(data)
		code, _, err = self.check(fork)
		self.assertEqual(code, 2)
		self.assertIn("does not match", err)

	def test_an_incomplete_history_is_an_error_not_a_pass(self):
		fork = self.fresh("loose")
		helpers.git(self.tmp, "clone", "-q", "--bare", str(SOURCE.path), str(fork))
		helpers.git(fork, "config", "remote.origin.pushurl", "no-push://disabled.invalid/none")
		root = helpers.git(fork, "rev-list", "--max-parents=0", "HEAD")
		path = fork / "objects" / root[:2] / root[2:]
		path.chmod(0o644)
		path.unlink()
		code, _, err = self.check(fork)
		self.assertEqual(code, 2)
		self.assertIn("not complete", err)


class SourceConfiguration(Base):
	"""Acceptance 2 and the last point of section 4: the configuration of the scanned clone is data."""

	def test_settings_that_start_programs_are_refused_and_never_run(self):
		marker, program = self.marker_program()
		for key, value in (
			("core.fsmonitor", program), ("core.hooksPath", self.tmp.as_posix()), ("core.sshCommand", program),
			("core.pager", program), ("core.editor", program), ("diff.external", program), ("gpg.program", program),
			("filter.lfs.clean", program), ("filter.lfs.process", program), ("log.showSignature", "true"),
			("uploadpack.packObjectsHook", program), ("include.path", program), ("url.x.insteadOf", "y"),
			("diff.ignoreSubmodules", "all"), ("core.attributesFile", program), ("extensions.partialClone", "x"),
			("core.worktree", self.tmp.as_posix()), ("core.repositoryformatversion", "1"), ("core.bare", "false"),
			("receive.denyCurrentBranch", "ignore"), ("alias.cat-file", "!" + program),
		):
			fork = self.copy_fork()
			helpers.git(fork, "config", key, value)
			code, _, err = self.check(fork)
			self.assertEqual(code, 1, key)
			self.assertRegex(err, r"(?m)^problem (working-clone|config-not-understood): ")
			self.assertFalse(marker.exists(), f"{key} started a program")

	def test_a_configuration_that_cannot_be_read_is_refused(self):
		for text in ("[core\nbare = true\n", "bare = true\n", "[core]\n\tbare\n", "[core]\nbare = tr\\\nue\n", "\x00\n",
			"[core]\n" + "x = 1\n" * 50000, "[core]\n\trepositoryformatversion = 0\n\tbare = true\n[remote \"o\"]\n\turl = \"unclosed\n"):
			fork = self.copy_fork()
			(fork / "config").write_bytes(text.encode("utf-8"))
			code, _, err = self.check(fork)
			self.assertEqual(code, 1, repr(text[:20]))
			self.assertRegex(err, r"problem (config-not-understood|working-clone):")

	def test_a_setting_after_the_size_limit_is_not_hidden_by_a_cut_read(self):
		fork = self.copy_fork()
		good = (fork / "config").read_text(encoding="utf-8")
		padding = "# " + "x" * 70 + "\n"
		(fork / "config").write_text(good + padding * (imp.MAX_CONFIG // len(padding) + 2) + "[core]\n\tfsmonitor = x\n",
			encoding="utf-8", newline="\n")
		code, _, err = self.check(fork)
		self.assertEqual(code, 1)
		self.assertProblem(err, "config-not-understood")

	def test_the_files_that_git_reads_for_itself_change_nothing_and_run_nothing(self):
		marker, program = self.marker_program()
		fork = self.copy_fork()
		for name, text in (("hooks/pre-commit", f"#!/bin/sh\n{program}\n"), ("hooks/post-checkout", f"#!/bin/sh\n{program}\n"),
			("info/attributes", "* filter=x diff=x\n"), ("info/exclude", "*\n"),
			("info/grafts", f"{FORK_HEAD}\n"), ("shallow.lock", "x"), ("config.worktree", "[core]\n\tfsmonitor = x\n")):
			target = fork / name
			target.parent.mkdir(exist_ok=True)
			target.write_text(text, encoding="utf-8", newline="\n")
		code, out, err = self.check(fork)
		self.assertEqual((code, err), (0, ""), out)
		self.assertIn(f"commits in the source history: {SOURCE_COMMITS}", out)
		self.assertFalse(marker.exists())

	def test_a_replacement_ref_does_not_change_what_is_read(self):
		def build(work):
			work.write("lib/t.cpp", BSD)
			work.commit("licence")

		fork, head = self.source_variant(build)
		harmless = helpers.git(fork, "hash-object", "-w", "--stdin", input="int a;\n")
		helpers.git(fork, "replace", helpers.git(fork, "rev-parse", "HEAD:lib/t.cpp"), harmless)
		code, _, err = self.check(fork, head)
		self.assertEqual(code, 1)
		self.assertProblem(err, "content:notice-missing")

	def test_signed_commits_and_odd_headers_change_no_parent_or_author(self):
		fork = self.copy_fork()
		raw = helpers.git(fork, "cat-file", "commit", FORK_HEAD) + "\n"
		head, _, message = raw.partition("\n\n")
		signed = head + (f"\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n parent {'7' * 40}\n tree {'8' * 40}\n"
			" author Mallory <m@example.invalid> 1 +0000\n -----END PGP SIGNATURE-----\n\n") + message
		sha = helpers.git(fork, "hash-object", "-w", "-t", "commit", "--stdin", input=signed.encode("utf-8"), text=False).decode().strip()
		self.assertNotEqual(sha, FORK_HEAD)
		code, out, err = self.check(fork, sha)
		self.assertEqual((code, err), (0, ""), out)
		self.assertIn(f"commits in the source history: {SOURCE_COMMITS}", out)
		self.assertIn(f"authors that the list must credit: {SOURCE_AUTHORS}", out)

	def test_a_commit_with_two_author_lines_or_a_bad_author_line_is_a_problem(self):
		for name, edit in (
			("two authors", lambda h: h.replace("\ncommitter", "\nauthor Eve <e@example.invalid> 1 +0000\ncommitter", 1)),
			("no author", lambda h: re.sub(r"\nauthor [^\n]*", "", h, count=1)),
			("bad time zone", lambda h: re.sub(r"(\nauthor [^\n]* \d+) [+-]\d{4}", r"\1 +99", h, count=1)),
			("no address", lambda h: re.sub(r"\nauthor ([^\n<]*) <[^\n]*>", r"\nauthor \1", h, count=1)),
			("empty name", lambda h: re.sub(r"\nauthor [^\n<]*<", "\nauthor <", h, count=1)),
		):
			with self.subTest(name):
				fork = self.copy_fork()
				raw = helpers.git(fork, "cat-file", "commit", FORK_HEAD) + "\n"
				head, _, message = raw.partition("\n\n")
				sha = helpers.git(fork, "hash-object", "-w", "--literally", "-t", "commit", "--stdin",
					input=(edit(head) + "\n\n" + message).encode("utf-8"), text=False).decode().strip()
				code, _, err = self.check(fork, sha)
				self.assertEqual(code, 1)
				self.assertProblem(err, "author-unreadable")

	def test_the_environment_of_the_caller_does_not_choose_what_is_read(self):
		other = helpers.Repo(self.tmp)
		other.write("b.txt", "b\n")
		other.commit("b")
		hostile = {
			"GIT_DIR": str(other.path / ".git"), "GIT_OBJECT_DIRECTORY": str(other.path / ".git" / "objects"),
			"GIT_ALTERNATE_OBJECT_DIRECTORIES": str(other.path / ".git" / "objects"), "GIT_CONFIG_COUNT": "1",
			"GIT_CONFIG_KEY_0": "diff.ignoreSubmodules", "GIT_CONFIG_VALUE_0": "all", "GIT_EXEC_PATH": str(self.tmp),
			"GIT_EXTERNAL_DIFF": str(self.tmp / "none"), "GIT_SSH_COMMAND": str(self.tmp / "none"),
			"GIT_NO_REPLACE_OBJECTS": "0", "GIT_REPLACE_REF_BASE": "refs/x/", "GIT_GRAFT_FILE": str(self.tmp / "none"),
			"GIT_INDEX_FILE": str(self.tmp / "none"), "GIT_WORK_TREE": str(self.tmp),
		}
		plain = self.check()
		with unittest.mock.patch.dict(os.environ, hostile):
			hostile_run = self.check()
		self.assertEqual(plain, hostile_run)

	def test_git_is_never_taken_from_the_repository_or_the_current_directory(self):
		fork = self.copy_fork()
		name = "git.exe" if os.name == "nt" else "git"
		fake = fork / name
		marker, _ = self.marker_program()
		if os.name == "nt":
			fake.write_bytes(b"not a program")  # a script cannot be a git.exe; any start of it is an error
		else:
			fake.write_text(f"#!/bin/sh\necho ran > '{marker.as_posix()}'\n", encoding="utf-8", newline="\n")
		fake.chmod(0o755)
		previous = os.getcwd()
		os.chdir(fork)
		self.addCleanup(os.chdir, previous)
		path = os.pathsep.join([".", "", str(fork), os.environ["PATH"]])
		with unittest.mock.patch.dict(os.environ, {"PATH": path}):
			code, out, err = self.check(fork)
		self.assertEqual((code, err), (0, ""), out)
		self.assertFalse(marker.exists(), "a program of the repository was started")


class SourceContent(Base):
	"""Acceptance 2, unexpected content: the inventory decides what blocks, and the tool refuses to go on."""

	def blocked(self, build, code):
		fork, head = self.source_variant(build)
		status, _, err = self.check(fork, head)
		self.assertEqual(status, 1, code)
		self.assertProblem(err, code)

	def test_a_link(self):
		def build(work):
			target = work.git("hash-object", "-w", "--stdin", input="t")
			work.git("update-index", "--add", "--cacheinfo", f"120000,{target},link")
			work.git("commit", "-q", "-m", "link")
		self.blocked(build, "content:symlink")

	def test_a_submodule(self):
		def build(work):
			work.git("update-index", "--add", "--cacheinfo", "160000," + "5" * 40 + ",sub")
			work.git("commit", "-q", "-m", "sub")
		self.blocked(build, "content:gitlink")

	def test_a_binary_file(self):
		def build(work):
			work.write("bin.dat", b"MZ\x00\x01")
			work.commit("bin")
		self.blocked(build, "content:binary-content")

	def test_the_forbidden_patch_in_the_tree(self):
		def build(work):
			work.write("docs/urban-reign/AE4BEBD3.pnach", "p\n")
			work.write("docs/urban-reign/README.md", "r\n")
			work.commit("denied")
		self.blocked(build, "content:disallowed-path")

	def test_two_names_that_differ_only_by_case(self):
		def build(work):
			one = work.git("hash-object", "-w", "--stdin", input="one\n")
			two = work.git("hash-object", "-w", "--stdin", input="two\n")
			work.git("update-index", "--add", "--cacheinfo", f"100644,{one},Case/A.txt")
			work.git("update-index", "--add", "--cacheinfo", f"100644,{two},case/a.txt")
			work.git("commit", "-q", "-m", "case")
		self.blocked(build, "content:case-collision")

	def test_a_hostile_path(self):
		def build(work):
			one = work.git("hash-object", "-w", "--stdin", input="one\n")
			work.git("-c", "core.protectNTFS=false", "-c", "core.protectHFS=false", "update-index", "--add", "--cacheinfo",
				f"100644,{one},sub/GIT~1/config")
			work.git("-c", "core.protectNTFS=false", "update-index", "--add", "--cacheinfo", f"100644,{one},con/x")
			work.git("commit", "-q", "-m", "hostile")
		self.blocked(build, "content:unsafe-path")

	def test_licence_text_without_a_notice(self):
		def build(work):
			work.write("lib/t.cpp", BSD)
			work.commit("licence")
		self.blocked(build, "content:notice-missing")

	def test_a_missing_notices_file_is_an_input_error_unless_it_is_left_out_on_purpose(self):
		def build(work):
			work.remove("THIRD_PARTY_NOTICES.md")
			work.commit("no notices")
		fork, head = self.source_variant(build)
		self.assertEqual(self.check(fork, head)[0], 2)
		code, out, err = self.check(fork, head, "--no-notices")
		self.assertEqual((code, err), (0, ""), out)
		self.assertIn("notices file: none", out)

	def test_problems_in_old_commits_do_not_block_method_c_but_are_counted(self):
		code, out, err = self.check()
		self.assertEqual((code, err), (0, ""), out)
		self.assertIn("History items that method C does not import: 1", out)

	def test_every_problem_is_listed_and_long_lists_are_cut(self):
		def build(work):
			for n in range(60):
				work.write(f"lib/t{n}.cpp", BSD + f"// {n}\n")
			work.commit("many")
		fork, head = self.source_variant(build)
		code, _, err = self.check(fork, head)
		self.assertEqual(code, 1)
		self.assertLessEqual(err.count("\n"), 40)
		self.assertRegex(err, r"and \d+ more")


class SourceLimits(Base):
	def test_a_limit_that_is_passed_stops_the_run(self):
		with unittest.mock.patch.object(imp.inv, "MAX_COMMITS", 3):
			code, _, err = self.check()
		self.assertEqual(code, 2)
		self.assertIn("more commits than the limit", err)

	def test_a_configuration_larger_than_the_limit_is_refused(self):
		with unittest.mock.patch.object(imp, "MAX_CONFIG", 10):
			code, _, err = self.check()
		self.assertEqual(code, 1)
		self.assertProblem(err, "config-not-understood")


class Output(Base):
	def test_existing_output_is_never_replaced(self):
		out = self.tmp / "facts.txt"
		out.write_text("keep", encoding="utf-8")
		self.assertEqual(self.check(None, None, "--output", str(out))[0], 2)
		self.assertEqual(out.read_text(encoding="utf-8"), "keep")

	def test_output_is_written_once_and_holds_what_the_screen_holds(self):
		out = self.tmp / "facts.txt"
		code, screen, _ = self.check(None, None, "--output", str(out))
		self.assertEqual(code, 0)
		text = out.read_text(encoding="utf-8")
		self.assertEqual(text, screen)
		self.assertIn(f"source: {FORK_HEAD}", text)
		self.assertNotIn("Alice", text)
		self.assertEqual([p.name for p in self.tmp.iterdir() if p.name.startswith("facts")], ["facts.txt"])

	def test_output_inside_the_source_or_through_a_missing_folder_is_refused(self):
		fork = self.copy_fork()
		for target in (fork / "r.txt", fork / "objects" / "r.txt", self.tmp / "missing" / "r.txt"):
			code, _, _ = self.check(fork, None, "--output", str(target))
			self.assertEqual(code, 2)
			self.assertFalse(target.exists())

	def test_output_is_written_when_problems_were_found(self):
		fork = self.copy_fork()
		helpers.git(fork, "config", "--unset-all", "remote.origin.pushurl")
		out = self.tmp / "facts.txt"
		code, _, err = self.check(fork, None, "--output", str(out))
		self.assertEqual(code, 1)
		self.assertIn("problem push-address", out.read_text(encoding="utf-8"))

	def test_no_local_path_address_or_name_with_an_address_is_printed(self):
		def build(work):
			work.write("who@mailbox.example/t.cpp", BSD)
			work.commit("both", author="Eve Mailbox <eve@mailbox.example>")
		fork, head = self.source_variant(build)
		code, out, err = self.check(fork, head)
		self.assertEqual(code, 1)
		for private in (str(self.tmp), self.tmp.as_posix(), "mailbox", "example.invalid", "who@"):
			self.assertNotIn(private, out + err)

	def test_unexpected_errors_show_only_their_type(self):
		with unittest.mock.patch.object(imp, "check_source", side_effect=RuntimeError("C:\\Users\\private\\x a@b.example")):
			code, out, err = self.check()
		self.assertEqual(code, 2)
		self.assertIn("RuntimeError", err)
		self.assertNotIn("private", out + err)


class TargetCase(Base):
	"""Helpers to build a target repository with an import commit."""

	def import_into(self, target, source=None, mutate=None, message=None, extra=None, remove=()):
		"""Writes the source tree under engine/ in the index of `target`, as the owner would, and commits it."""
		source = source or FORK_HEAD
		listing = helpers.git(FORK, "ls-tree", "-r", "-z", "--full-tree", source, text=False).decode().split("\0")
		for record in listing:
			if not record:
				continue
			meta, path = record.split("\t", 1)
			mode, _, sha = meta.split()
			data = helpers.git(FORK, "cat-file", "blob", sha, text=False)
			if mutate:
				mode, data = mutate(path, mode, data)
				if data is None:
					continue
			new = target.git("hash-object", "-w", "--stdin", input=data, text=False).decode().strip()
			target.git("update-index", "--add", "--cacheinfo", f"{mode},{new},engine/{path}")
		for path, data in (extra or {}).items():
			data = data if isinstance(data, bytes) else data.encode("utf-8")
			new = target.git("hash-object", "-w", "--stdin", input=data, text=False).decode().strip()
			target.git("update-index", "--add", "--cacheinfo", f"100644,{new},{path}")
		for path in remove:
			target.git("update-index", "--force-remove", path)
		target.git("commit", "-q", "-m", message or f"feat(engine): import the engine source {source}")
		return target.git("rev-parse", "HEAD")

	def make_target(self, authors=AUTHORS_TEXT, base=None, **kw):
		target = helpers.Repo(self.tmp)
		target.write("README.md", "readme\n")
		target.write("docs/other.md", "other\n")
		for path, data in (base or {}).items():
			target.write(path, data)
		if authors is not None:
			target.write("docs/engine/AUTHORS.md", authors)
		target.commit("base")
		return target, self.import_into(target, **kw)

	def verify(self, target, source=None, *extra, rev="HEAD"):
		return run_cli("verify", "--source-repo", str(FORK), "--source", source or FORK_HEAD, "--target-repo", str(target.path),
			"--target", rev, "--method", "C", *extra)

	def passes(self, target, *extra, **kw):
		code, out, err = self.verify(target, None, *extra, **kw)
		self.assertEqual((code, err), (0, ""), out)
		return out

	def fails(self, target, problem, *extra, **kw):
		code, out, err = self.verify(target, None, *extra, **kw)
		self.assertEqual(code, 1, out + err)
		self.assertProblem(err, problem)
		return err



class Target(TargetCase):
	"""Acceptance 4: the import commit and what it adds."""

	def test_a_correct_import_passes_and_says_that_it_decides_nothing(self):
		target, commit = self.make_target()
		out = self.passes(target)
		self.assertIn(f"import commit: {commit}", out)
		self.assertIn("decides nothing", out)
		self.assertDecidesNothing(out)

	def test_the_result_names_the_target_commit_that_was_read(self):
		# `--target HEAD` is a name that changes: the evidence must say which commit it was.
		target, commit = self.make_target()
		target.write("docs/other.md", "later\n")
		later = target.commit("later")
		self.assertNotEqual(later, commit)
		out = self.passes(target)
		self.assertIn(f"target: {later}\n", out)
		self.assertIn(f"target: {commit}\n", self.passes(target, rev=commit))

	def test_the_result_says_what_the_run_did_not_look_at(self):
		target, _ = self.make_target()
		for out in (self.passes(target), self.check()[1]):
			for phrase in ("other branches and tags of the repositories", "objects that Git cannot read"):
				self.assertIn(phrase, out)
		out = self.passes(target)
		self.assertIn("changes after the import commit", out)
		self.assertDecidesNothing(out)

	def test_later_changes_in_engine_and_elsewhere_do_not_matter(self):
		target, commit = self.make_target()
		target.write("engine/src/a.cpp", "changed later\n")
		target.write("engine/new.txt", "new\n")
		target.write("docs/other.md", "x\n")
		target.commit("later")
		self.assertIn(f"import commit: {commit}", self.passes(target))

	def test_the_import_record_may_come_in_the_same_commit(self):
		target, _ = self.make_target(extra={"docs/engine/import-record.md": "The record.\n"})
		self.passes(target)

	def test_the_target_can_be_a_full_id_or_head_after_the_refs_were_packed(self):
		target, commit = self.make_target()
		self.passes(target, rev=commit)
		target.git("pack-refs", "--all")
		self.passes(target)
		target.git("checkout", "-q", "--detach")
		self.passes(target)

	def test_a_target_that_cannot_be_resolved_is_an_input_error(self):
		target, commit = self.make_target()
		for rev in (commit[:7], "main", "nosuch", "refs/heads/main", "", "0" * 40, "HEAD^"):
			code, out, _ = self.verify(target, None, rev=rev)
			self.assertEqual(code, 2, rev)
			self.assertEqual(out, "")

	def test_a_head_that_points_outside_the_branches_is_an_input_error(self):
		target, _ = self.make_target()
		for text in ("ref: refs/heads/../../x\n", "ref: refs/tags/x\n", "ref: HEAD\n", "garbage\n", "ref: refs/heads/nosuch\n"):
			(target.path / ".git" / "HEAD").write_text(text, encoding="utf-8")
			self.assertEqual(self.verify(target)[0], 2, text)

	def test_a_branch_file_that_is_a_link_is_an_input_error(self):
		target, commit = self.make_target()
		branch = target.path / ".git" / "refs" / "heads" / "main"
		real = self.fresh("ref")
		real.write_text(commit + "\n", encoding="utf-8")
		branch.unlink()
		if not link_file(real, branch):
			self.skipTest("a link to a file needs a right that this system does not give; it runs on Linux")
		self.assertEqual(self.verify(target)[0], 2)
		self.passes(target, rev=commit)

	def test_a_linked_worktree_as_target_repo_is_an_input_error(self):
		target, commit = self.make_target()
		linked = self.fresh("linked")
		target.git("worktree", "add", "-q", "--detach", str(linked), commit)
		code, _, _ = run_cli("verify", "--source-repo", str(FORK), "--source", FORK_HEAD, "--target-repo", str(linked),
			"--target", commit, "--method", "C")
		self.assertEqual(code, 2)

	def test_a_changed_file(self):
		target, _ = self.make_target(mutate=lambda p, m, d: (m, d + b"x" if p == "src/a.cpp" else d))
		err = self.fails(target, "tree-differs")
		self.assertIn("src/a.cpp", err)

	def test_a_changed_mode(self):
		for path, new_mode in (("tool.sh", "100644"), ("src/a.cpp", "100755")):
			target, _ = self.make_target(mutate=lambda p, m, d: (new_mode if p == path else m, d))
			self.assertIn(path, self.fails(target, "tree-differs"))

	def test_a_missing_and_an_extra_file(self):
		target, _ = self.make_target(mutate=lambda p, m, d: (m, None if p == "src/b.cpp" else d))
		self.assertIn("src/b.cpp", self.fails(target, "tree-differs"))
		target, _ = self.make_target(extra={"engine/extra.txt": "x\n"})
		self.assertIn("extra.txt", self.fails(target, "tree-differs"))

	def test_a_link_and_a_submodule_in_the_engine_directory(self):
		target, _ = self.make_target()
		link = target.git("hash-object", "-w", "--stdin", input="t")
		target.git("update-index", "--add", "--cacheinfo", f"120000,{link},engine/link")
		target.git("commit", "-q", "--amend", "-m", f"import {FORK_HEAD}")
		err = self.fails(target, "tree-differs")
		self.assertProblem(err, "added-unsafe:symlink")
		target, _ = self.make_target()
		target.git("update-index", "--add", "--cacheinfo", "160000," + "6" * 40 + ",engine/sub")
		target.git("commit", "-q", "--amend", "-m", f"import {FORK_HEAD}")
		err = self.fails(target, "tree-differs")
		self.assertProblem(err, "added-unsafe:gitlink")

	def test_two_names_that_differ_only_by_case_in_the_engine_directory(self):
		target, _ = self.make_target()
		one = target.git("hash-object", "-w", "--stdin", input="one\n")
		target.git("update-index", "--add", "--cacheinfo", f"100644,{one},engine/Case.txt")
		target.git("update-index", "--add", "--cacheinfo", f"100644,{one},engine/case.txt")
		target.git("commit", "-q", "--amend", "-m", f"import {FORK_HEAD}")
		err = self.fails(target, "tree-differs")
		self.assertProblem(err, "added-unsafe:case-collision")

	def test_a_hostile_path_in_the_engine_directory(self):
		target, _ = self.make_target()
		one = target.git("hash-object", "-w", "--stdin", input="one\n")
		target.git("-c", "core.protectNTFS=false", "-c", "core.protectHFS=false", "update-index", "--add", "--cacheinfo",
			f"100644,{one},engine/sub/GIT~1/config")
		target.git("commit", "-q", "--amend", "-m", f"import {FORK_HEAD}")
		self.assertProblem(self.fails(target, "tree-differs"), "added-unsafe:unsafe-path")

	def test_the_forbidden_patch_in_the_engine_directory(self):
		target, _ = self.make_target(extra={"engine/docs/urban-reign/AE4BEBD3.pnach": "p\n"})
		self.assertProblem(self.fails(target, "tree-differs"), "added-unsafe:disallowed-path")

	def test_a_binary_file_in_the_engine_directory(self):
		target, _ = self.make_target(extra={"engine/x.bin": b"MZ\x00\x01"})
		self.assertProblem(self.fails(target, "tree-differs"), "added-content:binary-content")

	def test_a_copied_link_to_the_source_does_not_make_a_different_tree_pass(self):
		target, _ = self.make_target(mutate=lambda p, m, d: (m, d + b"x" if p == "src/a.cpp" else d),
			message=f"feat(engine): import the engine source {FORK_HEAD}\n\nEngine-Source: {FORK_HEAD}")
		self.fails(target, "tree-differs")

	def test_the_message_must_link_the_source(self):
		target, _ = self.make_target(message="feat(engine): import the engine")
		self.fails(target, "message-link")
		target, _ = self.make_target(message=f"feat(engine): import the engine source {FORK_HEAD[:12]}")
		self.fails(target, "message-link")
		target, _ = self.make_target(message=f"feat(engine): import {FORK_HEAD}0")
		self.fails(target, "message-link")

	def test_a_target_without_an_import_commit(self):
		target = helpers.Repo(self.tmp)
		target.write("README.md", "x\n")
		target.commit("base")
		self.fails(target, "no-import-commit")

	def test_a_second_import_commit(self):
		target, _ = self.make_target()
		target.git("rm", "-r", "-q", "--cached", "engine")
		target.git("commit", "-q", "-m", "remove the engine")
		self.import_into(target)
		self.fails(target, "several-import-commits")

	def test_two_branches_that_both_import_the_engine(self):
		target = helpers.Repo(self.tmp)
		target.write("README.md", "x\n")
		target.write("docs/engine/AUTHORS.md", AUTHORS_TEXT)
		target.commit("base")
		target.branch("one")
		self.import_into(target)
		target.checkout("main")
		target.branch("two")
		self.import_into(target, message=f"feat(engine): import the engine source {FORK_HEAD} again")
		target.checkout("one")
		target.git("merge", "-q", "--no-edit", "two")
		self.fails(target, "several-import-commits", rev=target.git("rev-parse", "HEAD"))

	def test_a_merge_as_the_import_commit(self):
		target = helpers.Repo(self.tmp)
		target.write("README.md", "x\n")
		target.write("docs/engine/AUTHORS.md", AUTHORS_TEXT)
		target.commit("base")
		target.branch("side")
		target.write("side.txt", "s\n")
		target.commit("side")
		target.checkout("main")
		target.write("main.txt", "m\n")
		target.commit("main")
		target.git("merge", "-q", "--no-commit", "--no-ff", "side")
		self.import_into(target)
		self.fails(target, "import-parents")

	def test_a_root_commit_as_the_import_commit(self):
		target = helpers.Repo(self.tmp)
		target.write("docs/engine/AUTHORS.md", AUTHORS_TEXT)
		target.git("add", "-A")
		self.import_into(target)
		self.fails(target, "import-parents")

	def test_a_merge_between_the_import_and_the_target(self):
		target, commit = self.make_target()
		target.branch("side")
		target.write("side.txt", "s\n")
		target.commit("side")
		target.checkout("main")
		target.write("main.txt", "m\n")
		target.commit("main")
		target.git("merge", "-q", "--no-ff", "-m", "merge", "side")
		self.fails(target, "not-linear")

	def test_the_import_commit_must_only_add_files(self):
		target = helpers.Repo(self.tmp)
		target.write("README.md", "x\n")
		target.write("keep.txt", "keep\n")
		target.write("docs/engine/AUTHORS.md", AUTHORS_TEXT)
		target.commit("base")
		self.import_into(target, extra={"README.md": "changed\n"}, remove=("keep.txt",))
		self.assertProblem(self.fails(target, "import-changes-existing"), "import-deletes")

	def test_other_paths_in_the_import_commit_are_refused_except_the_record(self):
		target, _ = self.make_target(extra={"docs/engine/import-record.md": "record\n", "src/x.rs": "x\n", ".github/workflows/x.yml": "on: push\n"})
		err = self.fails(target, "outside-engine")
		self.assertIn("src/x.rs", err)
		self.assertIn(".github/workflows/x.yml", err)
		self.assertNotIn("import-record", err)

	def test_a_record_with_an_address_or_a_binary_is_refused(self):
		target, _ = self.make_target(extra={"docs/engine/import-record.md": "mail someone@mailbox.example\n"})
		err = self.fails(target, "extra-private-data")
		self.assertNotIn("mailbox", err)
		target, _ = self.make_target(extra={"docs/engine/import-record.md": b"\x00\x01"})
		self.fails(target, "added-content:binary-content")

	def test_the_record_may_not_be_a_link(self):
		target, _ = self.make_target()
		link = target.git("hash-object", "-w", "--stdin", input="t")
		target.git("update-index", "--add", "--cacheinfo", f"120000,{link},docs/engine/import-record.md")
		target.git("commit", "-q", "--amend", "-m", f"import {FORK_HEAD}")
		self.fails(target, "added-unsafe:symlink")

	def test_source_history_inside_the_target_is_refused(self):
		target, _ = self.make_target()
		target.git("fetch", "-q", str(FORK), "HEAD")
		self.fails(target, "source-history-present")

	def test_a_deleted_file_of_the_source_history_inside_the_target_is_refused(self):
		target, _ = self.make_target()
		old = helpers.git(FORK, "rev-parse", f"{ROOT_COMMIT}:old/game.pnach")
		target.git("hash-object", "-w", "--stdin", input=b"patch\n", text=False)
		self.assertEqual(target.git("cat-file", "-t", old), "blob")
		self.fails(target, "source-history-present")

	def test_an_object_of_the_target_that_does_not_match_its_id_is_an_error(self):
		target, _ = self.make_target()
		blob = target.git("rev-parse", "HEAD:engine/src/a.cpp")
		other = target.git("rev-parse", "HEAD:engine/src/b.cpp")
		objects = target.path / ".git" / "objects"
		path, good = objects / blob[:2] / blob[2:], objects / other[:2] / other[2:]
		data = good.read_bytes()
		path.chmod(0o644)
		path.unlink()
		path.write_bytes(data)
		code, _, err = self.verify(target)
		self.assertEqual(code, 2)
		self.assertIn("does not match", err)

	def test_an_object_of_the_target_that_is_missing_is_an_error(self):
		target, _ = self.make_target()
		blob = target.git("rev-parse", "HEAD:engine/src/a.cpp")
		path = target.path / ".git" / "objects" / blob[:2] / blob[2:]
		path.chmod(0o644)
		path.unlink()
		code, _, _ = self.verify(target)
		self.assertEqual(code, 2)

	def test_the_target_may_not_borrow_objects(self):
		target, _ = self.make_target()
		info = target.path / ".git" / "objects" / "info"
		info.mkdir(exist_ok=True)
		(info / "alternates").write_text("/elsewhere\n", encoding="utf-8")
		self.assertEqual(self.verify(target)[0], 2)

	def test_the_configuration_hooks_and_replacement_refs_of_the_target_change_nothing(self):
		marker, program = self.marker_program()
		target, _ = self.make_target(mutate=lambda p, m, d: (m, d + b"x" if p == "src/a.cpp" else d))
		bad_tree = target.git("rev-parse", "HEAD:engine")
		target.branch("good", "HEAD~1")
		self.import_into(target)
		good_tree = target.git("rev-parse", "HEAD:engine")
		target.checkout("main")
		self.assertNotEqual(target.git("ls-tree", "-r", "HEAD:engine"), target.git("ls-tree", "-r", good_tree))
		target.git("replace", bad_tree, good_tree)
		self.assertEqual(target.git("ls-tree", "-r", "HEAD:engine"), target.git("ls-tree", "-r", good_tree),
			"the replacement works for Git itself")
		for key, value in (("core.fsmonitor", program), ("core.hooksPath", self.tmp.as_posix()), ("core.sshCommand", program),
			("diff.external", program), ("filter.x.process", program), ("log.showSignature", "true")):
			target.git("config", key, value)
		hook = target.path / ".git" / "hooks" / "post-checkout"
		hook.parent.mkdir(exist_ok=True)
		hook.write_text(f"#!/bin/sh\n{program}\n", encoding="utf-8", newline="\n")
		self.fails(target, "tree-differs")
		self.assertFalse(marker.exists(), "a program that the repository chose was started")

	def test_the_environment_of_the_caller_does_not_choose_the_target(self):
		target, commit = self.make_target()
		other, _ = self.make_target(mutate=lambda p, m, d: (m, d + b"x" if p == "src/a.cpp" else d))
		hostile = {"GIT_DIR": str(other.path / ".git"), "GIT_OBJECT_DIRECTORY": str(other.path / ".git" / "objects"),
			"GIT_ALTERNATE_OBJECT_DIRECTORIES": str(other.path / ".git" / "objects"), "GIT_WORK_TREE": str(other.path)}
		with unittest.mock.patch.dict(os.environ, hostile):
			self.passes(target)

	def test_a_shallow_file_of_the_target_does_not_hide_a_second_import(self):
		target, _ = self.make_target()
		target.git("rm", "-r", "-q", "--cached", "engine")
		target.git("commit", "-q", "-m", "remove the engine")
		head = self.import_into(target)
		(target.path / ".git" / "shallow").write_text(head + "\n", encoding="utf-8")
		self.fails(target, "several-import-commits")

	def test_the_git_directory_of_the_main_checkout_works_for_a_linked_worktree(self):
		target, commit = self.make_target()
		code, out, err = run_cli("verify", "--source-repo", str(FORK), "--source", FORK_HEAD, "--target-repo",
			str(target.path / ".git"), "--target", commit, "--method", "C")
		self.assertEqual((code, err), (0, ""), out)
		self.assertEqual(run_cli("verify", "--source-repo", str(FORK), "--source", FORK_HEAD, "--target-repo",
			str(target.path / ".git"), "--target", "HEAD", "--method", "C")[0], 2)

	def test_an_engine_that_is_a_file_or_a_submodule_is_refused(self):
		for mode, sha in (("100644", None), ("160000", "7" * 40), ("120000", None)):
			target = helpers.Repo(self.tmp)
			target.write("README.md", "x\n")
			target.write("docs/engine/AUTHORS.md", AUTHORS_TEXT)
			target.commit("base")
			target.git("update-index", "--add", "--cacheinfo", f"{mode},{sha or target.git('hash-object', '-w', '--stdin', input='x')},engine")
			target.git("commit", "-q", "-m", f"import {FORK_HEAD}")
			self.fails(target, "engine-not-directory")

	def test_a_target_with_an_unusual_root_name_for_the_engine_is_refused(self):
		target, _ = self.make_target()
		one = target.git("hash-object", "-w", "--stdin", input="x\n")
		target.git("update-index", "--add", "--cacheinfo", f"100644,{one},Engine/readme.txt")
		target.git("commit", "-q", "--amend", "-m", f"import {FORK_HEAD}")
		self.fails(target, "engine-not-directory")

	def test_source_problems_are_reported_by_verify_too(self):
		def build(work):
			work.write("lib/t.cpp", BSD)
			work.commit("licence")

		fork, head = self.source_variant(build)
		target = helpers.Repo(self.tmp)
		target.write("docs/engine/AUTHORS.md", AUTHORS_TEXT)
		target.write("README.md", "x\n")
		target.commit("base")
		listing = helpers.git(fork, "ls-tree", "-r", "-z", "--full-tree", head, text=False).decode().split("\0")
		for record in listing:
			if record:
				meta, path = record.split("\t", 1)
				mode, _, sha = meta.split()
				new = target.git("hash-object", "-w", "--stdin", input=helpers.git(fork, "cat-file", "blob", sha, text=False), text=False).decode().strip()
				target.git("update-index", "--add", "--cacheinfo", f"{mode},{new},engine/{path}")
		target.git("commit", "-q", "-m", f"import {head}")
		code, _, err = run_cli("verify", "--source-repo", str(fork), "--source", head, "--target-repo", str(target.path),
			"--target", "HEAD", "--method", "C")
		self.assertEqual(code, 1)
		self.assertProblem(err, "content:notice-missing")
		self.assertNotIn("tree-differs", err)


class Authors(TargetCase):
	"""Acceptance 5: the list of authors must match the source, and no address is printed."""

	def test_every_name_of_the_source_must_be_in_the_list(self):
		for name, text, missing in (
			("an author", "- Alice Example\n- Carol Example\n- exoteric33\n", "Bob Example"),
			("a name that is only in a trailer", "- Alice Example\n- Bob Example\n- exoteric33\n", "Carol Example"),
			("a different case", "- alice example\n- Bob Example\n- Carol Example\n- exoteric33\n", "Alice Example"),
			("only a longer name", "- Alice Example\n- Bob Example\n- Carol Example\n- exoteric3333\n", "exoteric33"),
			("only inside a sentence", "Alice Example and Bob Example wrote it with Carol Example and exoteric33.\n", "Alice Example"),
			("a heading is not an entry", "# Alice Example\n- Bob Example\n- Carol Example\n- exoteric33\n", "Alice Example"),
		):
			with self.subTest(name):
				target, _ = self.make_target(authors=text)
				err = self.fails(target, "authors-missing")
				self.assertIn(missing, err)

	def test_the_accepted_forms_of_an_entry(self):
		for text in (
			AUTHORS_TEXT,
			"| Name |\n| --- |\n| Alice Example |\n| Bob Example |\n| Carol Example |\n| exoteric33 |\n",
			"* Alice Example\n+ Bob Example\n1. Carol Example\n- exoteric33 (22 commits)\n",
			"- Alice Example | 3\n- Bob Example | 1\n- Carol Example | 1\n- exoteric33 | 1\n",
			"- Alice Example\r\n- Bob Example\r\n- Carol Example\r\n- exoteric33\r\n",
		):
			target, _ = self.make_target(authors=text)
			self.passes(target)

	def test_the_list_of_the_import_commit_and_the_list_of_the_target_must_both_credit_every_name(self):
		target, _ = self.make_target()
		target.write("docs/engine/AUTHORS.md", AUTHORS_TEXT + "- Dora Example\n")
		target.commit("one more name")
		self.passes(target)
		target.write("docs/engine/AUTHORS.md", "- nobody\n")
		target.commit("the names are removed later")
		self.fails(target, "authors-missing")
		target, _ = self.make_target(authors="- nobody\n")
		target.write("docs/engine/AUTHORS.md", AUTHORS_TEXT)
		target.commit("the names are added too late")
		self.fails(target, "authors-missing")

	def test_another_path_for_the_list(self):
		target, _ = self.make_target(authors=None, base={"docs/people.md": AUTHORS_TEXT})
		self.passes(target, "--authors", "docs/people.md")
		self.fails(target, "authors-file")

	def test_the_path_of_the_list_must_be_a_plain_relative_path(self):
		target, _ = self.make_target()
		for bad in ("../AUTHORS.md", "/AUTHORS.md", "docs//AUTHORS.md", "docs/./AUTHORS.md", "docs\\AUTHORS.md", ""):
			self.assertEqual(self.verify(target, None, "--authors", bad)[0], 2, bad)

	def test_the_list_must_exist_and_be_a_text_file(self):
		target, _ = self.make_target(authors=None)
		self.fails(target, "authors-file")
		target, _ = self.make_target(authors=b"\x00" + AUTHORS_TEXT.encode())
		self.fails(target, "authors-file")
		target, _ = self.make_target(authors=b"\xff\xfe" + AUTHORS_TEXT.encode())
		self.fails(target, "authors-file")
		target, _ = self.make_target(authors="x" * (1 << 21))
		self.fails(target, "authors-file")

	def test_the_list_may_not_be_a_link_or_a_directory(self):
		target = helpers.Repo(self.tmp)
		target.write("README.md", "x\n")
		link = target.git("hash-object", "-w", "--stdin", input=AUTHORS_TEXT)
		target.git("update-index", "--add", "--cacheinfo", f"120000,{link},docs/engine/AUTHORS.md")
		target.git("commit", "-q", "-m", "base")
		self.import_into(target)
		self.fails(target, "authors-file")
		target = helpers.Repo(self.tmp)
		target.write("docs/engine/AUTHORS.md/inner.md", AUTHORS_TEXT)
		target.commit("base")
		self.import_into(target)
		self.fails(target, "authors-file")

	def test_an_address_in_the_list_is_refused_and_never_printed(self):
		target, _ = self.make_target(authors=AUTHORS_TEXT + "- Someone <someone@mailbox.example>\n")
		code, out, err = self.verify(target)
		self.assertEqual(code, 1)
		self.assertProblem(err, "authors-email")
		self.assertNotIn("mailbox", out + err)
		self.assertNotIn("someone", (out + err).lower())

	def test_names_with_an_address_or_odd_characters_are_shown_cleaned(self):
		def build(work):
			work.commit("by a name with an address", author="Mallory@mailbox.example")
			work.commit("by a name with markup", author="[x](y) <b>")

		fork, head = self.source_variant(build)
		code, out, err = run_cli("check-source", "--source-repo", str(fork), "--source", head, "--method", "C")
		self.assertEqual(code, 0, err)
		self.assertNotIn("mailbox", out + err)
		self.assertNotIn("<b>", out + err)
		target = helpers.Repo(self.tmp)
		target.write("docs/engine/AUTHORS.md", AUTHORS_TEXT)
		target.commit("base")
		listing = helpers.git(fork, "ls-tree", "-r", "-z", "--full-tree", head, text=False).decode().split("\0")
		for record in listing:
			if record:
				meta, path = record.split("\t", 1)
				mode, _, sha = meta.split()
				new = target.git("hash-object", "-w", "--stdin", input=helpers.git(fork, "cat-file", "blob", sha, text=False), text=False).decode().strip()
				target.git("update-index", "--add", "--cacheinfo", f"{mode},{new},engine/{path}")
		target.git("commit", "-q", "-m", f"import {head}")
		code, out, err = run_cli("verify", "--source-repo", str(fork), "--source", head, "--target-repo", str(target.path),
			"--target", "HEAD", "--method", "C")
		self.assertEqual(code, 1)
		self.assertProblem(err, "authors-missing")
		self.assertNotIn("mailbox", out + err)
		self.assertNotIn("<b>", out + err)
		self.assertIn("REDACTED", err)
		self.assertIn("\\u{5b}", err)

	def test_committer_names_need_no_credit(self):
		def build(work):
			work.git("-c", "user.name=Service Bot", "commit", "-q", "--allow-empty", "-m", "by the service",
				env=dict(os.environ, GIT_AUTHOR_NAME="Alice Example"))

		fork, head = self.source_variant(build)
		code, out, err = run_cli("check-source", "--source-repo", str(fork), "--source", head, "--method", "C")
		self.assertEqual((code, err), (0, ""), out)
		self.assertIn(f"authors that the list must credit: {SOURCE_AUTHORS}", out)


class VerifyOutput(TargetCase):
	def test_output_is_refused_when_it_exists_or_lies_inside_a_repository(self):
		target, _ = self.make_target()
		out = self.tmp / "record.txt"
		out.write_text("keep", encoding="utf-8")
		self.assertEqual(self.verify(target, None, "--output", str(out))[0], 2)
		self.assertEqual(out.read_text(encoding="utf-8"), "keep")
		for inside in (target.path / "record.txt", target.path / ".git" / "record.txt", FORK / "record.txt"):
			self.assertEqual(self.verify(target, None, "--output", str(inside))[0], 2)
			self.assertFalse(inside.exists())

	def test_output_holds_ids_and_counts_and_no_names(self):
		target, commit = self.make_target()
		out = self.tmp / "record.txt"
		code, screen, _ = self.verify(target, None, "--output", str(out))
		self.assertEqual(code, 0)
		text = out.read_text(encoding="utf-8")
		self.assertEqual(text, screen)
		self.assertIn(f"import commit: {commit}", text)
		self.assertIn(f"source tree: {helpers.git(FORK, 'rev-parse', FORK_HEAD + '^{tree}')}", text)
		self.assertNotIn("Alice", text)
		self.assertNotIn(str(self.tmp), text)

	def test_only_method_c_is_handled(self):
		target, _ = self.make_target()
		for method in ("A", "B"):
			code, out, err = run_cli("verify", "--source-repo", str(FORK), "--source", FORK_HEAD, "--target-repo",
				str(target.path), "--target", "HEAD", "--method", method)
			self.assertEqual(code, 2)
			self.assertIn("method C", err)

	def test_a_wrong_source_for_this_target_fails(self):
		target, _ = self.make_target()
		code, _, err = run_cli("verify", "--source-repo", str(FORK), "--source", helpers.git(FORK, "rev-parse", FORK_HEAD + "^"),
			"--target-repo", str(target.path), "--target", "HEAD", "--method", "C")
		self.assertEqual(code, 1)
		self.assertProblem(err, "tree-differs")



def raw_tree(repo, entries):
	"""Writes a tree object exactly as given: (mode, name, id) in this order."""
	content = b"".join(f"{mode} {name}".encode() + b"\0" + bytes.fromhex(sha) for mode, name, sha in entries)
	return helpers.git(repo, "hash-object", "-w", "--literally", "-t", "tree", "--stdin", input=content, text=False).decode().strip()


def raw_commit(repo, content):
	return helpers.git(repo, "hash-object", "-w", "--literally", "-t", "commit", "--stdin", input=content.encode("utf-8"),
		text=False).decode().strip()


def entries_of(repo, tree):
	"""(mode, name, id) of a tree, as `raw_tree` takes them."""
	found = []
	for line in helpers.git(repo, "ls-tree", tree).splitlines():
		meta, name = line.split("\t")
		mode, _, sha = meta.split()
		found.append((mode.lstrip("0"), name, sha))
	return found


class ReviewSource(Base):
	"""Review of TASK-494: the source clone."""

	def test_a_push_address_that_only_looks_dead_is_refused(self):
		accepted = []
		for address in (
			"https://example.com?x.invalid/none", "https://example.com#x.invalid/none", "https://example.com\\x.invalid/none",
			"https://example.com:x.invalid/none", "file://x.invalid/none", "FILE://x.invalid/none", "ssh://-x.invalid/none",
			"https://.invalid/none",
		):
			fork = self.copy_fork()
			helpers.git(fork, "config", "remote.origin.pushurl", address)
			if "problem push-address" not in self.check(fork)[2]:
				accepted.append(address)
		self.assertEqual(accepted, [])

	def test_a_push_address_outside_the_remote_sections_is_refused(self):
		accepted = []
		fork = self.copy_fork()
		helpers.git(fork, "config", "branch.main.remote", "https://example.com/x.git")
		if self.check(fork)[0] != 1:
			accepted.append("branch.main.remote")
		for folder, text in (("remotes", "URL: https://example.com/x.git\n"), ("branches", "https://example.com/x.git\n")):
			fork = self.copy_fork()
			(fork / folder).mkdir(exist_ok=True)
			self.assertEqual(self.check(fork)[0], 0, "an empty folder, which Git itself makes, is fine")
			(fork / folder / "other").write_text(text, encoding="utf-8", newline="\n")
			if "problem push-address" not in self.check(fork)[2]:
				accepted.append(folder)
		self.assertEqual(accepted, [])

	def test_a_link_anywhere_at_the_top_of_the_clone_is_an_input_error(self):
		fork = self.copy_fork()
		moved = self.fresh("moved")
		(fork / "refs").rename(moved)
		helpers.link_directory(moved, fork / "refs")
		try:
			code = self.check(fork)[0]
		finally:
			helpers.unlink_directory(fork / "refs")
		self.assertEqual(code, 2)

	def test_a_parent_line_that_git_does_not_read_is_an_error(self):
		fork = self.copy_fork()
		head, _, message = (helpers.git(fork, "cat-file", "commit", FORK_HEAD) + "\n").partition("\n\n")
		parents = re.findall(r"(?m)^parent .*\n", head)
		moved = "".join(line for line in head.splitlines(True) if line not in parents) + "\n" + "".join(parents).rstrip("\n")
		sha = raw_commit(fork, moved + "\n\n" + message)
		self.assertEqual(helpers.git(fork, "rev-list", "--count", sha), "1", "Git itself sees a root commit")
		self.assertEqual(self.check(fork, sha)[0], 2)

	def test_an_empty_directory_in_the_source_is_an_error(self):
		fork = self.copy_fork()
		empty = raw_tree(fork, [])
		tree = raw_tree(fork, [("40000", ".git", empty)] + entries_of(fork, FORK_HEAD + "^{tree}"))
		raw = helpers.git(fork, "cat-file", "commit", FORK_HEAD) + "\n"
		sha = raw_commit(fork, re.sub(r"^tree .*", "tree " + tree, raw, count=1))
		self.assertEqual(self.check(fork, sha)[0], 2)

	def test_every_form_of_the_trailer_is_a_credit(self):
		def build(work):
			work.commit("x\n\nCo-Authored-By : Dora Example <d@example.invalid>", author="Alice Example")

		fork, head = self.source_variant(build)
		self.assertIn(f"authors that the list must credit: {SOURCE_AUTHORS + 1}", self.check(fork, head)[1])

	def test_a_commit_that_is_not_in_utf_8_has_no_readable_author(self):
		fork = self.copy_fork()
		raw = helpers.git(fork, "cat-file", "commit", FORK_HEAD) + "\n"
		sha = raw_commit(fork, raw.replace("\n\n", "\nencoding ISO-8859-1\n\n", 1))
		self.assertProblem(self.check(fork, sha)[2], "author-unreadable")

	def test_the_result_says_which_ancestors_were_required(self):
		self.assertIn("required ancestors: none was given", self.check()[1])
		self.assertIn(f"required ancestors: {ROOT_COMMIT}", self.check(None, None, "--require-ancestor", ROOT_COMMIT)[1])


class ReviewOutput(TargetCase):
	"""Review of TASK-494: the output file."""

	def test_a_file_with_the_name_of_the_staged_file_is_kept(self):
		out = self.tmp / "facts.txt"
		other = self.tmp / f"facts.txt.{os.getpid()}.tmp"
		other.write_text("mine", encoding="utf-8")
		self.check(None, None, "--output", str(out))
		self.assertTrue(other.exists(), "a file that the tool did not make was removed")
		self.assertEqual(other.read_text(encoding="utf-8"), "mine")

	def test_a_file_that_appears_during_the_run_is_kept(self):
		out = self.tmp / "facts.txt"
		with unittest.mock.patch.object(imp, "check_source", side_effect=lambda *_: out.write_text("mine", encoding="utf-8")):
			code = self.check(None, None, "--output", str(out))[0]
		self.assertEqual((code, out.read_text(encoding="utf-8")), (2, "mine"))
		self.assertEqual([p.name for p in self.tmp.iterdir()], ["facts.txt"])

	def test_a_name_that_is_a_stream_or_a_device_is_refused(self):
		for name in ("facts.txt:more", "NUL", "com1.txt", "facts.txt."):
			code = self.check(None, None, "--output", str(self.tmp / name))[0]
			self.assertEqual((code, [p.name for p in self.tmp.iterdir()]), (2, []), name)

	def test_output_inside_any_repository_is_refused(self):
		target, commit = self.make_target()
		other = helpers.Repo(self.tmp)
		(other.path / "deep").mkdir()
		written = []
		for out in (other.path / "r.txt", other.path / "deep" / "r.txt", other.path / ".git" / "r.txt"):
			if self.check(None, None, "--output", str(out))[0] != 2 or out.exists():
				written.append(str(out.relative_to(self.tmp)))
		bare = self.copy_fork()
		if self.check(None, None, "--output", str(bare / "r.txt"))[0] != 2:
			written.append("another bare repository")
		run_cli("verify", "--source-repo", str(FORK), "--source", FORK_HEAD, "--target-repo", str(target.path / ".git"),
			"--target", commit, "--method", "C", "--output", str(target.path / "r.txt"))
		if (target.path / "r.txt").exists():
			written.append("the working tree of the target")
		self.assertEqual(written, [])


class ReviewTarget(TargetCase):
	"""Review of TASK-494: the import commit and its repository."""

	def amended(self, target, tree):
		"""The import commit of `target` with another root tree."""
		raw = target.git("cat-file", "commit", "HEAD") + "\n"
		return raw_commit(target.path, re.sub(r"^tree .*", "tree " + tree, raw, count=1))

	def test_git_is_not_taken_from_the_other_repository(self):
		for inside_git_dir in (False, True):
			target, commit = self.make_target()
			fake = target.path / ("git.exe" if os.name == "nt" else "git")
			marker = self.tmp / "ran"
			if os.name == "nt":
				fake.write_bytes(b"not a program")
			else:
				fake.write_text(f"#!/bin/sh\necho ran > '{marker.as_posix()}'\n", encoding="utf-8", newline="\n")
				fake.chmod(0o755)
			repo = target.path / ".git" if inside_git_dir else target.path
			with unittest.mock.patch.dict(os.environ, {"PATH": str(target.path) + os.pathsep + os.environ["PATH"]}):
				code, _, err = run_cli("verify", "--source-repo", str(FORK), "--source", FORK_HEAD, "--target-repo", str(repo),
					"--target", commit, "--method", "C")
			self.assertEqual(code, 2)
			self.assertIn("the first git of PATH is inside a repository that is read", err)
			self.assertFalse(marker.exists(), "a program of the target was started")

	def test_one_commit_of_the_source_history_without_its_files_is_refused(self):
		target, _ = self.make_target()
		content = helpers.git(FORK, "cat-file", "commit", ROOT_COMMIT, text=False)
		sha = target.git("hash-object", "-w", "--literally", "-t", "commit", "--stdin", input=content, text=False).decode().strip()
		self.assertEqual(sha, ROOT_COMMIT)
		self.fails(target, "source-history-present")

	def test_a_parent_line_that_git_does_not_read_cannot_hide_a_root_commit(self):
		target, _ = self.make_target()
		head, _, message = (target.git("cat-file", "commit", "HEAD") + "\n").partition("\n\n")
		parent = re.search(r"(?m)^parent .*\n", head)[0]
		sha = raw_commit(target.path, head.replace(parent, "", 1) + "\n" + parent + "\n" + message)
		self.assertEqual(target.git("rev-list", "--count", sha), "1", "Git itself sees a root commit")
		self.assertEqual(self.verify(target, None, rev=sha)[0], 2)

	def test_a_path_twice_in_a_tree_cannot_hide_content(self):
		target, _ = self.make_target()
		entries = entries_of(target.path, "HEAD^{tree}")
		accepted = 0
		for n in range(12):
			extra = target.git("hash-object", "-w", "--stdin", input=f"hidden {n}\n")
			doubled = [e for entry in entries for e in ([entry, ("100644", "README.md", extra)] if entry[1] == "README.md" else [entry])]
			accepted += self.verify(target, None, rev=self.amended(target, raw_tree(target.path, doubled)))[0] != 2
		self.assertEqual(accepted, 0)

	def test_a_tree_in_another_form_than_git_writes_is_an_error(self):
		target, _ = self.make_target()
		entries = entries_of(target.path, "HEAD^{tree}")
		empty = raw_tree(target.path, [])
		accepted = []
		for name, changed in (
			("an empty directory", entries + [("40000", "zzz", empty)]),
			("another order", list(reversed(entries))),
			("a mode with a zero in front", [("0" + m if n == "docs" else m, n, s) for m, n, s in entries]),
		):
			if self.verify(target, None, rev=self.amended(target, raw_tree(target.path, changed)))[0] != 2:
				accepted.append(name)
		self.assertEqual(accepted, [])

	def test_another_spelling_of_engine_in_any_commit_is_a_problem(self):
		for when in ("before", "after"):
			with self.subTest(when):
				target = helpers.Repo(self.tmp)
				target.write("docs/engine/AUTHORS.md", AUTHORS_TEXT)
				target.commit("base")
				blob = target.git("hash-object", "-w", "--stdin", input="x\n")
				if when == "after":
					self.import_into(target)
				target.git("update-index", "--add", "--cacheinfo", f"100644,{blob},Engine/x.txt")
				target.git("commit", "-q", "-m", "another spelling")
				target.git("update-index", "--force-remove", "Engine/x.txt")
				target.git("commit", "-q", "-m", "removed again")
				if when == "before":
					self.import_into(target)
				self.fails(target, "engine-name")

	def test_the_result_says_what_engine_is_now(self):
		target, _ = self.make_target()
		self.assertIn("engine/ in the target now: as imported", self.passes(target))
		target.write("engine/new.txt", "new\n")
		target.commit("later")
		self.assertIn("engine/ in the target now: changed after the import", self.passes(target))
		target.git("rm", "-r", "-q", "--cached", "engine")
		target.git("commit", "-q", "-m", "revert")
		self.assertIn("engine/ in the target now: not there", self.passes(target))

	def test_a_result_that_is_about_the_import_commit_only_says_so_when_engine_is_not_as_imported(self):
		# A later change or a revert does not fail the check (the plan: later changes do not matter),
		# but the result must not read as a statement about the engine/ that is in the target now.
		target, _ = self.make_target()
		self.assertNotIn("the import commit only", self.passes(target))
		target.write("engine/new.txt", "new\n")
		target.commit("later")
		self.assertIn("this result is about the import commit only", self.passes(target))
		target.git("rm", "-r", "-q", "--cached", "engine")
		target.git("commit", "-q", "-m", "revert")
		self.assertIn("this result is about the import commit only", self.passes(target))

	def test_a_record_that_comes_later_is_checked_for_its_content_too(self):
		target, _ = self.make_target()
		target.write("docs/engine/import-record.md", b"\x00\x01")
		target.commit("binary record")
		self.fails(target, "record-content:binary-content")

	def test_a_record_that_comes_later_is_checked_too(self):
		target, _ = self.make_target()
		self.assertIn("import record in the target: none", self.passes(target))
		target.write("docs/engine/import-record.md", "The record.\n")
		target.commit("record")
		self.assertIn("import record in the target: blob ", self.passes(target))
		target.write("docs/engine/import-record.md", "mail someone@mailbox.example\n")
		target.commit("address")
		self.assertNotIn("mailbox", self.fails(target, "extra-private-data"))

	def test_a_branch_folder_that_is_a_link_is_an_input_error(self):
		target, commit = self.make_target()
		heads, moved = target.path / ".git" / "refs" / "heads", self.fresh("heads")
		heads.rename(moved)
		helpers.link_directory(moved, heads)
		try:
			code = self.verify(target)[0]
		finally:
			helpers.unlink_directory(heads)
		self.assertEqual(code, 2)

	def test_a_git_directory_that_sends_git_elsewhere_is_an_input_error(self):
		target, _ = self.make_target()
		other, _ = self.make_target()
		(target.path / ".git" / "commondir").write_text(str(other.path / ".git") + "\n", encoding="utf-8")
		self.assertEqual(self.verify(target)[0], 2)


class ReviewAuthors(TargetCase):
	"""Review of TASK-494: the list of authors."""

	def test_credits_that_a_reader_does_not_see_do_not_count(self):
		for text in (f"<!--\n{AUTHORS_TEXT}-->\n", f"<div hidden>\n\n{AUTHORS_TEXT}\n</div>\n"):
			target, _ = self.make_target(authors=text)
			self.fails(target, "authors-file")

	def test_a_name_with_parentheses_can_be_credited(self):
		names = imp.author_entries("- Dora (d) Example (DE)\n- Alice Example (3 commits)\n")
		self.assertLessEqual({"Dora (d) Example (DE)", "Alice Example"}, names)

	def test_the_result_says_which_list_was_read(self):
		target, _ = self.make_target()
		blob = target.git("rev-parse", "HEAD:docs/engine/AUTHORS.md")
		self.assertIn(f"list of authors: docs/engine/AUTHORS.md, blob {blob}", self.passes(target))


if __name__ == "__main__":
	unittest.main()
