import base64
import contextlib
import io
import os
import pathlib
import tempfile
import unittest

from helpers import REPO_ROOT, git, load

ck = load("check_update_key")

# The public key of the upstream minisign project, used only as a known answer for the id format.
UPSTREAM_KEY = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3"
UPSTREAM_ID = "E7620F1842B4E81F"


def make_key(seed):
	"""A syntactically valid public key line made from deterministic bytes; not a real key pair."""
	key_id = bytes([seed]) * 8
	key = bytes([(seed + i) % 251 + 1 for i in range(32)])
	line = base64.b64encode(b"Ed" + key_id + key).decode()
	return line, key_id[::-1].hex().upper()


PRIMARY, PRIMARY_ID = make_key(0xAB)
RECOVERY, RECOVERY_ID = make_key(0xCD)
FIXTURE, FIXTURE_ID = make_key(0xEF)


class KeyCase(unittest.TestCase):
	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.dir = pathlib.Path(self.tmp.name)
		self.keyfile = self.dir / "update-public.pub"
		self.fixtures = self.dir / "fixtures"
		self.fixtures.mkdir()
		(self.fixtures / "fixture.pub").write_text(f"untrusted comment: fixture\n{FIXTURE}\n", encoding="ascii")

	def tearDown(self):
		self.tmp.cleanup()

	def write(self, text):
		self.keyfile.write_bytes(text.encode("ascii") if isinstance(text, str) else text)

	def run_check(self, **kw):
		args = dict(keyfile=self.keyfile, primary_id=PRIMARY_ID, recovery_id=RECOVERY_ID, fixtures=self.fixtures, explicit_fixture_ids=[])
		args.update(kw)
		return ck.check(**args)

	def assertFails(self, needle, **kw):
		findings = self.run_check(**kw)
		self.assertTrue(any(needle in f for f in findings), f"{needle!r} not in {findings}")


class Parsing(unittest.TestCase):
	def test_known_answer_key_id(self):
		self.assertEqual(ck.parse_key(UPSTREAM_KEY)[0], UPSTREAM_ID)

	def test_malformed_lines(self):
		for bad in ("", "RW", UPSTREAM_KEY[:-1], UPSTREAM_KEY + "A", "AB" + UPSTREAM_KEY[2:], "RW" + "!" * 54):
			with self.assertRaises(ck.KeyError_, msg=bad):
				ck.parse_key(bad)
		wrong_alg = base64.b64encode(b"ED" + bytes(range(1, 41))).decode()
		with self.assertRaises(ck.KeyError_):
			ck.parse_key(wrong_alg)
		zero = base64.b64encode(b"Ed" + bytes(8) + bytes(32)).decode()
		with self.assertRaises(ck.KeyError_):
			ck.parse_key(zero)


class Good(KeyCase):
	def test_passes(self):
		self.write(f"{PRIMARY}\n{RECOVERY}\n")
		self.assertEqual(self.run_check(), [])

	def test_cli(self):
		self.write(f"{PRIMARY}\n{RECOVERY}\n")
		args = ["--keyfile", str(self.keyfile), "--primary-id", PRIMARY_ID, "--recovery-id", RECOVERY_ID, "--fixtures-dir", str(self.fixtures)]
		with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
			self.assertEqual(ck.main(args), 0)
			self.assertEqual(ck.main(args[:-4] + ["--primary-id", "0" * 16, "--recovery-id", RECOVERY_ID, "--fixtures-dir", str(self.fixtures)]), 1)
			self.assertEqual(ck.main([]), 2)


class Refusals(KeyCase):
	def test_missing_file_is_a_clear_failure(self):
		self.assertFails("cannot read the key file")
		self.assertFails("TASK-449")

	def test_placeholder_and_wrong_line_counts(self):
		for text in ("", "placeholder\n", f"{PRIMARY}\n", f"{PRIMARY}\n{RECOVERY}\n{FIXTURE}\n", f"{PRIMARY}\n\n{RECOVERY}\n", "\n"):
			self.write(text)
			self.assertTrue(self.run_check(), repr(text))

	def test_line_ends_bom_and_encoding(self):
		self.write(f"{PRIMARY}\n{RECOVERY}")
		self.assertFails("end with a line end")
		self.write(f"{PRIMARY}\r\n{RECOVERY}\r\n")
		self.assertFails("LF")
		self.write(b"\xef\xbb\xbf" + f"{PRIMARY}\n{RECOVERY}\n".encode())
		self.assertFails("byte order mark")
		self.write(b"\xff\xfe" + f"{PRIMARY}\n{RECOVERY}\n".encode())
		self.assertTrue(self.run_check())

	def test_malformed_key_line_is_named(self):
		self.write(f"{PRIMARY}\nnot-a-key\n")
		self.assertFails("the recovery line")
		self.write(f"garbage\n{RECOVERY}\n")
		self.assertFails("the primary line")

	def test_id_mismatch(self):
		self.write(f"{PRIMARY}\n{RECOVERY}\n")
		self.assertFails("the primary key id is", primary_id="0" * 16)
		self.assertFails("the recovery key id is", recovery_id="F" * 16)
		self.write(f"{RECOVERY}\n{PRIMARY}\n")
		self.assertTrue(self.run_check())

	def test_same_key_twice(self):
		self.write(f"{PRIMARY}\n{PRIMARY}\n")
		self.assertFails("same key")

	def test_bad_documented_ids(self):
		self.write(f"{PRIMARY}\n{RECOVERY}\n")
		self.assertFails("is not 16 upper-case hex", primary_id=PRIMARY_ID.lower())
		self.assertFails("is not 16 upper-case hex", recovery_id="XYZ")
		self.assertFails("fixture id", explicit_fixture_ids=["nope"])

	def test_fixture_key_among_production_keys(self):
		self.write(f"{PRIMARY}\n{FIXTURE}\n")
		self.assertFails("throwaway", recovery_id=FIXTURE_ID)
		self.write(f"{FIXTURE}\n{RECOVERY}\n")
		self.assertFails("throwaway", primary_id=FIXTURE_ID)

	def test_explicit_fixture_id(self):
		self.write(f"{PRIMARY}\n{RECOVERY}\n")
		self.assertFails("throwaway", explicit_fixture_ids=[PRIMARY_ID])

	def test_no_fixture_key_known_fails_closed(self):
		self.write(f"{PRIMARY}\n{RECOVERY}\n")
		(self.fixtures / "fixture.pub").unlink()
		self.assertFails("cannot check the fixture key id")
		self.assertFails("cannot check the fixture key id", fixtures=self.dir / "missing")
		self.assertEqual(self.run_check(explicit_fixture_ids=[FIXTURE_ID]), [])


class SecretScan(KeyCase):
	def test_tracked_secret_marker_is_found_and_clean_tree_passes(self):
		git(self.dir, "init", "-q", "-b", "main")
		(self.dir / "ok.txt").write_text("nothing here\n", encoding="utf-8")
		git(self.dir, "add", "ok.txt")
		self.assertEqual(ck.scan_secrets(self.dir), [])
		marker = "untrusted comment: " + ck.SECRET_MARKERS[0]
		(self.dir / "leak.txt").write_text(marker + "\n", encoding="utf-8")
		(self.dir / "leak2.bin").write_bytes(b"x" + ck.SECRET_MARKERS[1].encode() + b"y")
		git(self.dir, "add", "leak.txt", "leak2.bin")
		findings = ck.scan_secrets(self.dir)
		self.assertEqual(len(findings), 2)
		self.assertTrue(any("leak.txt" in f for f in findings))

	def test_unencrypted_key_markers_and_markers_past_the_first_chunk_are_found(self):
		git(self.dir, "init", "-q", "-b", "main")
		(self.dir / "plain.txt").write_text(ck.SECRET_MARKERS[2] + " " + ck.SECRET_MARKERS[3] + "AAAA", encoding="utf-8")
		boundary = b"a" * (ck.SCAN_CHUNK - 3) + ck.SECRET_MARKERS[1].encode()
		(self.dir / "big.bin").write_bytes(boundary + b"b" * 10)
		git(self.dir, "add", "plain.txt", "big.bin")
		findings = ck.scan_secrets(self.dir)
		self.assertEqual(sum("plain.txt" in f for f in findings), 2)
		self.assertEqual(sum("big.bin" in f for f in findings), 1)

	def test_documentation_words_are_not_flagged(self):
		git(self.dir, "init", "-q", "-b", "main")
		(self.dir / "doc.md").write_text("The minisign secret key never enters the repository; a secret key file is private.", encoding="utf-8")
		git(self.dir, "add", "doc.md")
		self.assertEqual(ck.scan_secrets(self.dir), [])

	def test_untracked_files_are_not_scanned_and_not_a_repo_fails(self):
		(self.dir / "u.txt").write_text(ck.SECRET_MARKERS[0], encoding="utf-8")
		self.assertTrue(ck.scan_secrets(self.dir))

	def test_the_repository_holds_no_secret_marker(self):
		self.assertEqual(ck.scan_secrets(REPO_ROOT), [])

	def test_this_tool_does_not_contain_its_own_marker(self):
		text = (pathlib.Path(ck.__file__)).read_text(encoding="utf-8")
		self.assertNotIn(ck.SECRET_MARKERS[0], text)


if __name__ == "__main__":
	unittest.main()
