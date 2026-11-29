import contextlib
import io
import json
import pathlib
import tempfile
import unittest

from helpers import load

vd = load("verify_draft")
ASSETS = ["a.zip", "SBOM.cdx.json", "RELEASE_NOTES.md", "SHA256SUMS"]


def view(**kw):
	base = {"tagName": "v1.2.3", "isDraft": True, "assets": [{"name": n, "size": 10, "state": "uploaded"} for n in ASSETS]}
	base.update(kw)
	return base


class Draft(unittest.TestCase):
	def test_good(self):
		self.assertEqual(vd.verify(view(), "v1.2.3", ASSETS), [])

	def test_published_release_fails(self):
		self.assertIn("not a draft", vd.verify(view(isDraft=False), "v1.2.3", ASSETS)[0])
		self.assertTrue(vd.verify({"tagName": "v1.2.3", "assets": view()["assets"]}, "v1.2.3", ASSETS))

	def test_wrong_tag(self):
		self.assertIn("expected 'v1.2.3'", vd.verify(view(tagName="v9"), "v1.2.3", ASSETS)[0])

	def test_missing_extra_duplicate_empty_and_pending_assets(self):
		short = view(assets=view()["assets"][:-1])
		self.assertIn("asset SHA256SUMS is missing", vd.verify(short, "v1.2.3", ASSETS))
		more = view(assets=view()["assets"] + [{"name": "x.exe", "size": 1, "state": "uploaded"}])
		self.assertIn("unexpected asset x.exe", vd.verify(more, "v1.2.3", ASSETS))
		dup = view(assets=view()["assets"] + [view()["assets"][0]])
		self.assertTrue(any("twice" in f for f in vd.verify(dup, "v1.2.3", ASSETS)))
		empty = view(assets=[dict(a, size=0) for a in view()["assets"]])
		self.assertTrue(any("empty" in f for f in vd.verify(empty, "v1.2.3", ASSETS)))
		pending = view(assets=[dict(a, state="starter") for a in view()["assets"]])
		self.assertTrue(any("state" in f for f in vd.verify(pending, "v1.2.3", ASSETS)))

	def test_bad_shapes(self):
		self.assertTrue(vd.verify([], "v1", ASSETS))
		self.assertTrue(vd.verify({"isDraft": True, "tagName": "v1", "assets": None}, "v1", ASSETS))

	def test_cli(self):
		with tempfile.TemporaryDirectory() as d:
			p = pathlib.Path(d) / "v.json"
			p.write_text(json.dumps(view()), encoding="utf-8")
			args = [str(p), "--tag", "v1.2.3"] + [x for n in ASSETS for x in ("--asset", n)]
			with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
				self.assertEqual(vd.main(args), 0)
				p.write_text("{", encoding="utf-8")
				self.assertEqual(vd.main(args), 1)
				self.assertEqual(vd.main([]), 2)


SIX = [
	"reforgeon-1.2.3-windows-x64-portable.zip",
	"reforgeon-1.2.3-windows-arm64-portable.zip",
	"reforgeon-1.2.3-linux-x64-portable.tar.gz",
	"reforgeon-1.2.3-linux-arm64-portable.tar.gz",
	"reforgeon-1.2.3-macos-arm64-portable.zip",
	"reforgeon-1.2.3-macos-x64-portable.zip",
]
NINE = SIX + ["SBOM.cdx.json", "RELEASE_NOTES.md", "SHA256SUMS"]


def view9(names=NINE, **kw):
	base = {"tagName": "v1.2.3", "isDraft": True, "assets": [{"name": n, "size": 10, "state": "uploaded"} for n in names]}
	base.update(kw)
	return base


class SixArchives(unittest.TestCase):
	"""EPIC-024 TASK-465: the draft of a release with six archives (section 9, steps 4 and 6)."""

	def check(self, names=NINE, expected=NINE, version="1.2.3"):
		return vd.verify(view9(names), "v1.2.3", expected, version=version)

	def test_the_nine_expected_files_pass(self):
		self.assertEqual(self.check(), [])

	def test_a_missing_archive_in_the_draft(self):
		for name in SIX:
			findings = self.check(names=[n for n in NINE if n != name])
			self.assertIn(f"asset {name} is missing", findings, name)

	def test_a_missing_archive_in_the_expected_list(self):
		for name in SIX:
			findings = self.check(expected=[n for n in NINE if n != name])
			self.assertTrue(any(name in f and "expected list" in f for f in findings), name)

	def test_the_fixed_files_are_required_in_the_expected_list(self):
		for name in ("SBOM.cdx.json", "RELEASE_NOTES.md", "SHA256SUMS"):
			findings = self.check(expected=[n for n in NINE if n != name])
			self.assertTrue(any(name in f and "expected list" in f for f in findings), name)

	def test_an_extra_archive(self):
		extra = "reforgeon-1.2.3-freebsd-x64-portable.tar.gz"
		self.assertIn(f"unexpected asset {extra}", self.check(names=NINE + [extra]))
		self.assertTrue(any(extra in f and "expected list" in f for f in self.check(expected=NINE + [extra])))

	def test_a_renamed_archive(self):
		renamed = "reforgeon-1.2.3-linux-x64-portable.tgz"
		names = [renamed if n.endswith("linux-x64-portable.tar.gz") else n for n in NINE]
		findings = self.check(names=names)
		self.assertIn(f"unexpected asset {renamed}", findings)
		self.assertIn("asset reforgeon-1.2.3-linux-x64-portable.tar.gz is missing", findings)
		findings = self.check(expected=names)
		self.assertTrue(any(renamed in f and "expected list" in f for f in findings))

	def test_a_repeated_archive(self):
		findings = self.check(names=NINE + [SIX[2]])
		self.assertTrue(any("twice" in f for f in findings))
		findings = self.check(expected=NINE + [SIX[2]])
		self.assertTrue(any(SIX[2] in f and "twice" in f for f in findings))

	def test_a_wrong_version(self):
		old = [n.replace("1.2.3", "1.2.2") if "macos-x64" in n else n for n in NINE]
		findings = self.check(names=old)
		self.assertIn("unexpected asset reforgeon-1.2.2-macos-x64-portable.zip", findings)
		self.assertIn("asset reforgeon-1.2.3-macos-x64-portable.zip is missing", findings)
		self.assertTrue(self.check(expected=old))
		self.assertTrue(self.check(version="1.2.4"))

	def test_the_draft_rules_still_apply(self):
		self.assertTrue(vd.verify(view9(isDraft=False), "v1.2.3", NINE, version="1.2.3"))
		self.assertTrue(vd.verify(view9(tagName="v9"), "v1.2.3", NINE, version="1.2.3"))
		empty = view9()
		empty["assets"][4]["size"] = 0
		self.assertTrue(any("empty" in f for f in vd.verify(empty, "v1.2.3", NINE, version="1.2.3")))

	def test_a_version_that_is_not_the_tag_is_refused(self):
		self.assertTrue(any("tag" in f for f in vd.verify(view9(), "v1.2.3", NINE, version="1.2.4")))

	def test_cli_with_version(self):
		with tempfile.TemporaryDirectory() as d:
			p = pathlib.Path(d) / "v.json"
			p.write_text(json.dumps(view9()), encoding="utf-8")
			args = [str(p), "--tag", "v1.2.3", "--version", "1.2.3"] + [x for n in NINE for x in ("--asset", n)]
			with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
				self.assertEqual(vd.main(args), 0)
				self.assertEqual(vd.main(args[:-2]), 1)  # SHA256SUMS dropped from the expected list
				self.assertEqual(vd.main(args + ["--version", "x"]), 2)


if __name__ == "__main__":
	unittest.main()
