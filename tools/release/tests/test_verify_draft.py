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


if __name__ == "__main__":
	unittest.main()
