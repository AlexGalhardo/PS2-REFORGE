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


if __name__ == "__main__":
	unittest.main()
