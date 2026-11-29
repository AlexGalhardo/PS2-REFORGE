import contextlib
import io
import pathlib
import tempfile
import unittest

from helpers import REPO_ROOT, git, load

cv = load("check_version")

LINK = "([abc1234](https://github.com/o/r/commit/abc1234abc1234abc1234abc1234abc1234abc1))"


def write_tree(root, version="1.2.3", unreleased=True, section=True, linked=True, date="2026-01-02"):
	(root / "Cargo.toml").write_text(f'[workspace.package]\nversion = "{version}"\n', encoding="utf-8")
	text = "# Changelog\n\n"
	if unreleased:
		text += "## [Unreleased]\n\n"
	if section:
		body = f"- **core:** Thing {LINK}\n" if linked else "- prose only\n"
		text += f"## [1.2.3] - {date}\n\n### Added\n\n{body}\n"
	text += "## [1.2.2] - 2026-01-01\n\n- old\n"
	(root / "CHANGELOG.md").write_text(text, encoding="utf-8")


class VersionTable(unittest.TestCase):
	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.root = pathlib.Path(self.tmp.name)

	def tearDown(self):
		self.tmp.cleanup()

	def findings(self, tag, **kw):
		return cv.run_checks(self.root, tag, **kw)

	def test_good_tag(self):
		write_tree(self.root)
		self.assertEqual(self.findings("v1.2.3"), [])

	def test_bad_shape(self):
		write_tree(self.root)
		for tag in ["1.2.3", "v1.2", "v1.2.3.4", "vx.y.z", "v1.2.3\n", " v1.2.3", "v1.2.3-rc.1", "v1.2.3;id"]:
			f = self.findings(tag)
			self.assertEqual(len(f), 1, repr(tag))
			self.assertIn("does not match", f[0])

	def test_version_mismatch_names_both(self):
		write_tree(self.root, version="1.2.2")
		f = self.findings("v1.2.3")
		self.assertTrue(any("mismatch" in x and "1.2.2" in x and "1.2.3" in x for x in f))

	def test_missing_section(self):
		write_tree(self.root, section=False)
		self.assertTrue(any("no '## [1.2.3]" in x for x in self.findings("v1.2.3")))

	def test_section_without_linked_commit(self):
		write_tree(self.root, linked=False)
		self.assertTrue(any("no linked commit" in x for x in self.findings("v1.2.3")))

	def test_missing_date(self):
		write_tree(self.root, date="soon")
		self.assertTrue(any("no '## [1.2.3]" in x for x in self.findings("v1.2.3")))

	def test_missing_unreleased(self):
		write_tree(self.root, unreleased=False)
		self.assertTrue(any("[Unreleased]" in x for x in self.findings("v1.2.3")))

	def test_link_in_other_section_does_not_count(self):
		write_tree(self.root, linked=False)
		path = self.root / "CHANGELOG.md"
		path.write_text(path.read_text(encoding="utf-8") + f"- {LINK}\n", encoding="utf-8")
		self.assertTrue(any("no linked commit" in x for x in self.findings("v1.2.3")))

	def test_missing_files(self):
		self.assertEqual(len(self.findings("v1.2.3")), 2)

	def test_binary_version_matching(self):
		orig = cv.binary_version
		try:
			cv.binary_version = lambda p: ("reforgeon 1.2.3", None)
			self.assertEqual(cv.check_binary("reforgeon", "x", "1.2.3"), [])
			cv.binary_version = lambda p: ("reforgeon 1.2.30", None)
			self.assertEqual(len(cv.check_binary("reforgeon", "x", "1.2.3")), 1)
			cv.binary_version = lambda p: ("reforgeon 11.2.3", None)
			self.assertEqual(len(cv.check_binary("reforgeon", "x", "1.2.3")), 1)
			cv.binary_version = lambda p: (None, "cannot run")
			self.assertEqual(cv.check_binary("reforgeon", "x", "1.2.3"), ["cannot run"])
		finally:
			cv.binary_version = orig

	def test_missing_binary_is_a_finding(self):
		write_tree(self.root)
		self.assertEqual(len(self.findings("v1.2.3", binary=self.root / "nope.exe")), 1)


class GitChecks(unittest.TestCase):
	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.root = pathlib.Path(self.tmp.name)
		git(self.root, "init", "-q", "-b", "main")
		(self.root / "a").write_text("1", encoding="utf-8")
		git(self.root, "add", "a")
		git(self.root, "commit", "-q", "-m", "one")

	def tearDown(self):
		self.tmp.cleanup()

	def test_annotated_tag_on_main(self):
		git(self.root, "tag", "-a", "v1.0.0", "-m", "x")
		self.assertEqual(cv.check_git(self.root, "v1.0.0", "main"), [])

	def test_lightweight_tag_fails(self):
		git(self.root, "tag", "v1.0.0")
		f = cv.check_git(self.root, "v1.0.0", "main")
		self.assertEqual(len(f), 1)
		self.assertIn("not annotated", f[0])

	def test_tag_not_on_main_line(self):
		git(self.root, "checkout", "-q", "-b", "side")
		(self.root / "b").write_text("2", encoding="utf-8")
		git(self.root, "add", "b")
		git(self.root, "commit", "-q", "-m", "two")
		git(self.root, "tag", "-a", "v1.0.0", "-m", "x")
		f = cv.check_git(self.root, "v1.0.0", "main")
		self.assertEqual(len(f), 1)
		self.assertIn("not an ancestor", f[0])

	def test_missing_tag(self):
		self.assertIn("not found", cv.check_git(self.root, "v9.9.9", "main")[0])

	def test_unknown_main_ref(self):
		git(self.root, "tag", "-a", "v1.0.0", "-m", "x")
		self.assertIn("cannot check ancestry", cv.check_git(self.root, "v1.0.0", "origin/nope")[0])


class Cli(unittest.TestCase):
	def test_usage_error_exits_2(self):
		with contextlib.redirect_stderr(io.StringIO()):
			self.assertEqual(cv.main([]), 2)

	def test_current_tree(self):
		ws = cv.workspace_version(REPO_ROOT)
		major, minor, patch = ws.split(".")
		with contextlib.redirect_stderr(io.StringIO()), contextlib.redirect_stdout(io.StringIO()):
			self.assertEqual(cv.main(["--tag", f"v{ws}"]), 0)
			self.assertEqual(cv.main(["--tag", f"v{major}.{minor}.{int(patch) + 1}"]), 1)


if __name__ == "__main__":
	unittest.main()
