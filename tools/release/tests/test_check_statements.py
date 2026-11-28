import contextlib
import io
import pathlib
import tempfile
import unittest

from helpers import RELEASE_DIR, REPO_ROOT, load

cs = load("check_statements")
STATEMENT = cs.canonical_statement()


class Statements(unittest.TestCase):
	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.dir = pathlib.Path(self.tmp.name)

	def tearDown(self):
		self.tmp.cleanup()

	def write(self, name, text):
		path = self.dir / name
		path.write_text(text, encoding="utf-8")
		return path

	def run_main(self, *args):
		out, err = io.StringIO(), io.StringIO()
		with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
			code = cs.main(list(args))
		return code, out.getvalue(), err.getvalue()

	def test_statement_is_not_empty_and_names_the_owners(self):
		self.assertIn("not affiliated", STATEMENT)
		self.assertIn("console, game or emulator", STATEMENT)

	def test_present_in_plain_and_markdown_forms(self):
		wrapped = STATEMENT.replace(", ", ",\n").replace(" or ", "\n  or ")
		self.assertTrue(cs.contains_statement("> [!IMPORTANT]\n> **No data.** " + STATEMENT.upper(), STATEMENT))
		self.assertTrue(cs.contains_statement("intro\n" + wrapped + "\nmore", STATEMENT))

	def test_removed_or_weakened_sentence_fails(self):
		readme = self.write("README.md", "Intro.\n\n" + STATEMENT + "\n")
		portable = self.write("README-PORTABLE.txt", "Intro without it.\n")
		code, _, err = self.run_main("--readme", str(readme), "--portable", str(portable))
		self.assertEqual(code, 1)
		self.assertIn("README-PORTABLE: the non-affiliation statement is missing", err)
		weak = self.write("weak.md", STATEMENT.replace("any game publisher, or the owner of any console, game or emulator, and it uses no product name or mark as its own", "Sony"))
		code, _, err = self.run_main("--readme", str(weak))
		self.assertEqual(code, 1)

	def test_about_skipped_visibly_then_checked(self):
		readme = self.write("README.md", STATEMENT)
		code, out, _ = self.run_main("--readme", str(readme))
		self.assertEqual(code, 0)
		self.assertIn("SKIPPED the About text check", out)
		about = self.write("about.txt", "No statement here")
		code, out, err = self.run_main("--readme", str(readme), "--about", str(about))
		self.assertEqual(code, 1)
		self.assertNotIn("SKIPPED", out)
		self.assertIn("About text", err)

	def test_missing_file_and_empty_statement(self):
		code, _, err = self.run_main("--readme", str(self.dir / "none.md"))
		self.assertEqual(code, 1)
		self.assertIn("cannot read", err)
		empty = self.write("empty.txt", "\n")
		code, _, _ = self.run_main("--statement", str(empty))
		self.assertEqual(code, 2)

	def test_repository_readme_has_the_statement(self):
		code, _, err = self.run_main("--readme", str(REPO_ROOT / "README.md"))
		self.assertEqual(code, 0, err)
		self.assertTrue((RELEASE_DIR / "non_affiliation.txt").is_file())


if __name__ == "__main__":
	unittest.main()
