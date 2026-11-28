import contextlib
import hashlib
import io
import pathlib
import shutil
import subprocess
import tempfile
import unittest

from helpers import load

wc = load("write_checksums")
vc = load("verify_checksums")


class Checksums(unittest.TestCase):
	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.dir = pathlib.Path(self.tmp.name)
		self.files = {}
		for name, data in (("b.zip", b"bbb"), ("a.json", b"aaa"), ("c.md", b"")):
			(self.dir / name).write_bytes(data)
			self.files[name] = data
		self.out = self.dir / "SHA256SUMS"

	def tearDown(self):
		self.tmp.cleanup()

	def quiet(self, fn, *args):
		with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
			return fn(list(args))

	def write(self, *names):
		return self.quiet(wc.main, *[str(self.dir / n) for n in names], "--out", str(self.out))

	def test_format_sorted_lf_two_spaces(self):
		self.assertEqual(self.write("b.zip", "a.json", "c.md"), 0)
		raw = self.out.read_bytes()
		self.assertNotIn(b"\r", raw)
		self.assertTrue(raw.endswith(b"\n"))
		lines = raw.decode().splitlines()
		self.assertEqual([ln.split("  ")[1] for ln in lines], ["a.json", "b.zip", "c.md"])
		for ln in lines:
			digest, name = ln.split("  ")
			self.assertEqual(digest, hashlib.sha256(self.files[name]).hexdigest())

	def test_verify_passes_and_counts(self):
		self.write("b.zip", "a.json", "c.md")
		findings, count = vc.verify(self.out)
		self.assertEqual((findings, count), ([], 3))
		self.assertEqual(self.quiet(vc.main, str(self.out)), 0)

	def test_altered_byte_fails(self):
		self.write("b.zip", "a.json")
		(self.dir / "b.zip").write_bytes(b"bbc")
		findings, _ = vc.verify(self.out)
		self.assertEqual(len(findings), 1)
		self.assertIn("b.zip", findings[0])
		self.assertEqual(self.quiet(vc.main, str(self.out)), 1)

	def test_missing_file_fails(self):
		self.write("b.zip", "a.json")
		(self.dir / "a.json").unlink()
		findings, _ = vc.verify(self.out)
		self.assertIn("a.json: missing", findings[0])

	def test_name_with_a_path_is_refused_on_both_sides(self):
		sub = self.dir / "sub"
		sub.mkdir()
		(sub / "x.txt").write_bytes(b"x")
		# write_checksums records the base name only, never the directory
		self.assertEqual(self.write("b.zip"), 0)
		(self.dir / "x.txt").write_bytes(b"x")
		self.assertEqual(self.quiet(wc.main, str(sub / "x.txt"), "--out", str(self.out)), 0)
		self.assertTrue(self.out.read_text().endswith("  x.txt\n"))
		digest = hashlib.sha256(b"x").hexdigest()
		for bad in (f"{digest}  sub/x.txt\n", f"{digest}  sub\\x.txt\n", f"{digest}  ../x.txt\n", f"{digest}  /abs\n"):
			self.out.write_text(bad, encoding="utf-8", newline="")
			findings, _ = vc.verify(self.out)
			self.assertTrue(any("malformed" in f for f in findings), bad)

	def test_write_refuses_bad_inputs(self):
		self.assertEqual(self.write("nope.bin"), 1)
		self.assertEqual(self.quiet(wc.main, str(self.dir / "a.json"), str(self.dir / "a.json"), "--out", str(self.out)), 1)
		self.assertEqual(self.write("SHA256SUMS"), 1)
		self.assertEqual(self.quiet(wc.main, "--out", str(self.out)), 2)
		self.assertEqual(self.quiet(wc.main, str(self.dir)), 2)
		text, findings = wc.build([self.dir])
		self.assertTrue(findings)

	def test_malformed_files_fail(self):
		digest = hashlib.sha256(b"aaa").hexdigest()
		cases = {
			"empty": "",
			"one space": f"{digest} a.json\n",
			"binary marker": f"{digest} *a.json\n",
			"upper hex": f"{digest.upper()}  a.json\n",
			"short hash": f"{digest[:-1]}  a.json\n",
			"no final newline": f"{digest}  a.json",
			"crlf": f"{digest}  a.json\r\n",
			"duplicate": f"{digest}  a.json\n{digest}  a.json\n",
			"blank line": f"{digest}  a.json\n\n",
		}
		for label, text in cases.items():
			self.out.write_bytes(text.encode())
			findings, _ = vc.verify(self.out)
			self.assertTrue(findings, label)

	def test_good_file_written_by_hand_passes(self):
		digest = hashlib.sha256(b"aaa").hexdigest()
		self.out.write_bytes(f"{digest}  a.json\n".encode())
		self.assertEqual(vc.verify(self.out), ([], 1))

	def test_missing_checksum_file(self):
		self.assertEqual(self.quiet(vc.main, str(self.dir / "none")), 1)

	def test_agrees_with_sha256sum(self):
		exe = shutil.which("sha256sum")
		if exe is None:
			self.skipTest("sha256sum is not installed on this machine")
		self.write("b.zip", "a.json", "c.md")
		ok = subprocess.run([exe, "--check", "SHA256SUMS"], cwd=self.dir, capture_output=True, text=True)
		self.assertEqual(ok.returncode, 0, ok.stdout + ok.stderr)
		(self.dir / "b.zip").write_bytes(b"changed")
		bad = subprocess.run([exe, "--check", "SHA256SUMS"], cwd=self.dir, capture_output=True, text=True)
		self.assertNotEqual(bad.returncode, 0)


if __name__ == "__main__":
	unittest.main()
