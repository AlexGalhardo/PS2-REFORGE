import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

from helpers import RELEASE_DIR, load

gl = load("gen_licenses")
REG = "registry+https://github.com/rust-lang/crates.io-index"


class Licenses(unittest.TestCase):
	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.dir = pathlib.Path(self.tmp.name)

	def tearDown(self):
		self.tmp.cleanup()

	def crate(self, name, files, source=REG, lic="MIT"):
		d = self.dir / f"{name}-1.0.0"
		d.mkdir()
		for fname, text in files.items():
			(d / fname).write_bytes(text)
		return {"id": name, "name": name, "version": "1.0.0", "license": lic, "source": source, "manifest_path": str(d / "Cargo.toml")}

	def meta(self, *crates):
		root = {"id": "root", "name": "reforgeon-cli", "version": "1.0.0", "license": "MIT", "source": None, "manifest_path": str(self.dir / "x")}
		edge = lambda i: {"pkg": i, "dep_kinds": [{"kind": None, "target": None}]}  # noqa: E731
		return {
			"packages": [root, *crates],
			"workspace_members": ["root"],
			"resolve": {"nodes": [{"id": "root", "deps": [edge(c["id"]) for c in crates]}] + [{"id": c["id"], "deps": []} for c in crates]},
		}

	def test_identical_texts_are_grouped_and_missing_listed(self):
		a = self.crate("alpha", {"LICENSE-MIT": b"Copyright A\r\nMIT text\r\n", "README.md": b"no"})
		b = self.crate("beta", {"LICENSE-MIT": b"Copyright A\nMIT text\n"})
		c = self.crate("gamma", {"COPYING": b"other text\n"})
		d = self.crate("delta", {}, lic="MIT OR Apache-2.0")
		groups, missing = gl.collect(self.meta(a, b, c, d), ("reforgeon-cli",), {("delta", "1.0.0")})
		self.assertEqual(len(groups), 2)
		self.assertEqual(missing, [("delta", "1.0.0", "MIT OR Apache-2.0")])
		text = gl.render(groups, missing)
		self.assertIn("Applies to: alpha 1.0.0, beta 1.0.0", text)
		self.assertIn("delta 1.0.0: MIT OR Apache-2.0", text)
		self.assertNotIn("\r", text)
		self.assertNotIn("no\n", text.replace("no licence", ""))

	def test_crate_without_a_file_and_not_a_listed_gap_fails(self):
		d = self.crate("delta", {})
		with self.assertRaises(RuntimeError) as cm:
			gl.collect(self.meta(d), ("reforgeon-cli",))
		self.assertIn("licence_gaps.toml", str(cm.exception))

	def test_listed_gaps_match_the_repository_file(self):
		self.assertIn(("chd", "0.4.0"), gl.load_gaps())

	def test_output_is_deterministic(self):
		a = self.crate("alpha", {"LICENSE": b"x\n"})
		b = self.crate("beta", {"LICENSE": b"y\n"})
		first = gl.render(*gl.collect(self.meta(a, b), ("reforgeon-cli",)))
		second = gl.render(*gl.collect(self.meta(b, a), ("reforgeon-cli",)))
		self.assertEqual(first, second)

	def test_oversized_file_fails(self):
		a = self.crate("alpha", {"LICENSE": b"x" * (gl.MAX_FILE_BYTES + 1)})
		with self.assertRaises(RuntimeError):
			gl.collect(self.meta(a), ("reforgeon-cli",))

	def test_cli_fails_when_nothing_is_found(self):
		a = self.crate("alpha", {})
		meta = self.dir / "meta.json"
		meta.write_text(json.dumps(self.meta(a)), encoding="utf-8")
		res = subprocess.run(
			[sys.executable, "-I", str(RELEASE_DIR / "gen_licenses.py"), "--out", str(self.dir / "o.txt"), "--metadata", str(meta)],
			capture_output=True, text=True, check=False,
		)
		self.assertEqual(res.returncode, 1)
		self.assertFalse((self.dir / "o.txt").exists())

	def test_cli_usage_error(self):
		res = subprocess.run([sys.executable, "-I", str(RELEASE_DIR / "gen_licenses.py")], capture_output=True, text=True, check=False)
		self.assertEqual(res.returncode, 2)


if __name__ == "__main__":
	unittest.main()
