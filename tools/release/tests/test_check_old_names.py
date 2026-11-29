import contextlib
import io
import pathlib
import tempfile
import unittest

from helpers import RELEASE_DIR, git, load

con = load("check_old_names")

OLD = "re" + "forge"


class OldNames(unittest.TestCase):
	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.root = pathlib.Path(self.tmp.name) / "repo"
		self.root.mkdir()
		git(self.root, "init", "-q")
		self.allow = pathlib.Path(self.tmp.name) / "allow.toml"
		self.allow.write_text("", encoding="utf-8")

	def tearDown(self):
		self.tmp.cleanup()

	def add(self, name, text):
		path = self.root / name
		path.parent.mkdir(parents=True, exist_ok=True)
		path.write_bytes(text if isinstance(text, bytes) else text.encode("utf-8"))
		git(self.root, "add", name)

	def run_main(self, *extra):
		out, err = io.StringIO(), io.StringIO()
		with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
			code = con.main(["--root", str(self.root), "--allowlist", str(self.allow), *extra])
		return code, out.getvalue(), err.getvalue()

	def test_clean_tree_passes(self):
		self.add("a.md", "REFORGEON and reforgeon-core are fine\n")
		code, out, _ = self.run_main()
		self.assertEqual(code, 0, out)
		self.assertIn("0 occurrences", out)

	def test_every_old_spelling_is_found(self):
		for index, text in enumerate([
			f"ps2-{OLD}", f"{OLD}-core", f"{OLD}_core", f"{OLD.upper()}_DATA_DIR", f"PS2-{OLD.upper()}", f"Re{OLD[2:]}",
		]):
			self.add(f"f{index}.txt", text + "\n")
		code, out, _ = self.run_main()
		self.assertEqual(code, 1)
		self.assertIn("6 occurrences in 6 files", out)

	def test_doubled_rename_is_found(self):
		self.add("a.txt", "reforgeonon-core\n")
		code, out, _ = self.run_main()
		self.assertEqual(code, 1)
		self.assertIn("a.txt:1", out)

	def test_a_path_with_the_old_name_is_found(self):
		self.add(f"crates/{OLD}-core/lib.rs", "fn main() {}\n")
		code, out, _ = self.run_main()
		self.assertEqual(code, 1)
		self.assertIn("(path)", out)

	def test_binary_files_are_skipped(self):
		self.add("a.bin", b"\0\0" + OLD.encode() + b"\n")
		code, _, _ = self.run_main()
		self.assertEqual(code, 0)

	def test_whole_file_entry_allows_and_counts(self):
		self.add("CHANGELOG.md", f"- {OLD} history\n- more {OLD}\n")
		self.allow.write_text(f'[[allow]]\npath = "CHANGELOG.md"\nreason = "history"\n', encoding="utf-8")
		code, out, _ = self.run_main()
		self.assertEqual(code, 0, out)
		self.assertIn("2 allowed by 1 entries", out)

	def test_line_pattern_allows_only_matching_lines(self):
		self.add("a.toml", f"url = 'x/{OLD}-engine'\nname = '{OLD}-core'\n")
		self.allow.write_text(
			f'[[allow]]\npath = "a.toml"\nline = "{OLD}-engine"\nreason = "fork"\n', encoding="utf-8")
		code, out, _ = self.run_main()
		self.assertEqual(code, 1)
		self.assertIn("a.toml:2", out)
		self.assertNotIn("a.toml:1", out)

	def test_an_allowed_name_cannot_hide_another_one_on_the_same_line(self):
		self.add("a.toml", f"url = 'x/{OLD}-engine' and {OLD}-core\n")
		self.allow.write_text(
			f'[[allow]]\npath = "a.toml"\nline = "{OLD}-engine"\nreason = "fork"\n', encoding="utf-8")
		code, out, _ = self.run_main()
		self.assertEqual(code, 1, out)
		self.assertIn("a.toml:1", out)

	def test_two_allowed_names_on_one_line_pass_and_count_both_entries(self):
		self.add("a.toml", f"url = 'x/{OLD}-engine' and {OLD}_version\n")
		self.allow.write_text(
			f'[[allow]]\npath = "a.toml"\nline = "{OLD}-engine"\nreason = "fork"\n'
			f'[[allow]]\npath = "a.toml"\nline = "{OLD}_version"\nreason = "field"\n', encoding="utf-8")
		code, out, _ = self.run_main()
		self.assertEqual(code, 0, out)
		self.assertIn("0 unused entries", out)

	def test_a_path_name_is_covered_per_name_too(self):
		self.add(f"{OLD}-engine/{OLD}-core.txt", "clean\n")
		self.allow.write_text(
			f'[[allow]]\npath = "*"\nline = "{OLD}-engine"\nreason = "fork"\n', encoding="utf-8")
		code, out, _ = self.run_main()
		self.assertEqual(code, 1, out)
		self.assertIn("(path)", out)

	def test_unused_entry_fails(self):
		self.add("a.md", "clean\n")
		self.allow.write_text('[[allow]]\npath = "gone.md"\nreason = "stale"\n', encoding="utf-8")
		code, out, _ = self.run_main()
		self.assertEqual(code, 1)
		self.assertIn("unused allow entry: gone.md", out)

	def test_entry_without_reason_is_an_input_error(self):
		self.add("a.md", "clean\n")
		self.allow.write_text('[[allow]]\npath = "a.md"\n', encoding="utf-8")
		code, _, err = self.run_main()
		self.assertEqual(code, 2)
		self.assertIn("reason", err)

	def test_unknown_field_is_an_input_error(self):
		self.allow.write_text('[[allow]]\npath = "a"\nreason = "r"\nwhy = "x"\n', encoding="utf-8")
		code, _, err = self.run_main()
		self.assertEqual(code, 2)

	def test_not_a_git_tree_is_an_input_error(self):
		plain = pathlib.Path(self.tmp.name) / "plain"
		plain.mkdir()
		out, err = io.StringIO(), io.StringIO()
		with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
			code = con.main(["--root", str(plain), "--allowlist", str(self.allow)])
		self.assertEqual(code, 2)

	def test_the_shipped_allowlist_parses_and_every_entry_has_a_reason(self):
		entries = con.load_allowlist(RELEASE_DIR / "old_names_allowlist.toml")
		self.assertTrue(all(entry["reason"] for entry in entries))

	def test_the_base_branch_of_the_fork_is_allowed_only_where_it_is_needed(self):
		self.allow = RELEASE_DIR / "old_names_allowlist.toml"
		for name in ("docs/engine/upstream-sync.md", "docs/plans/026-native-engine.md"):
			self.add(name, f"`{OLD}/base` is never rebased\n")
		_, out, _ = self.run_main()
		self.assertIn("0 occurrences in 0 files not allowed; 2 allowed", out)
		self.add("docs/engine/upstream-sync.md", f"`{OLD}/base` and {OLD}/other\n")
		self.add("docs/plans/027-other.md", f"`{OLD}/base`\n")
		_, out, _ = self.run_main()
		self.assertIn("2 occurrences in 2 files not allowed; 1 allowed", out)

	def test_each_real_fork_branch_is_allowed_only_in_its_own_file(self):
		self.allow = RELEASE_DIR / "old_names_allowlist.toml"
		base, fix = f"{OLD}/base", f"{OLD}/fix-vuregtest"
		places = [
			("docs/engine/pin-record.md", base),
			("docs/adrs/0014-native-engine-architecture.md", base),
			("docs/adrs/0014-native-engine-architecture.md", fix),
			("docs/plans/012-mods.md", base),
			("docs/plans/015-gh3-runtime-investigation.md", base),
			("docs/plans/016-engine-fork-maintenance-and-attribution.md", base),
			("docs/plans/016-engine-fork-maintenance-and-attribution.md", fix),
			("docs/plans/024-macos-support.md", base),
			("docs/plans/025-simple-build-flow.md", base),
		]
		for name in {path for path, _ in places}:
			self.add(name, "".join(f"`{branch}` is a fork branch\n" for path, branch in places if path == name))
		_, out, _ = self.run_main()
		self.assertIn("0 occurrences in 0 files not allowed; 9 allowed", out)
		refs = "".join(f"`{prefix}{base}`\n" for prefix in ("refs/heads/", "refs/remotes/origin/", "origin/"))
		self.add("docs/engine/pin-record.md", refs)
		_, out, _ = self.run_main()
		self.assertIn("0 occurrences in 0 files not allowed; 11 allowed", out)
		self.add("docs/plans/012-mods.md", refs)
		_, out, _ = self.run_main()
		self.assertIn("3 occurrences in 1 files not allowed; 10 allowed", out)
		for name in {path for path, _ in places}:
			self.add(name, f"`{base}-old`\n`{base}/x`\n`x/{base}`\n`{fix}2`\n`{OLD}/other`\n")
		self.add("docs/plans/027-other.md", f"`{base}`\n`{fix}`\n")
		self.add("docs/plans/012-mods.md", f"`{fix}`\n")
		_, out, _ = self.run_main()
		self.assertIn("33 occurrences in 8 files not allowed; 0 allowed", out)


if __name__ == "__main__":
	unittest.main()
