import contextlib
import io
import pathlib
import struct
import tempfile
import unittest

from helpers import load
from macos_fixtures import ARM64, X86_64, make_macho

macho = load("macho")
check = load("check_macho")


class ReaderCase(unittest.TestCase):
	def test_an_arm64_executable_with_a_linker_signature_is_accepted(self):
		info = macho.parse(make_macho())
		self.assertTrue(info.is_arm64)
		self.assertEqual(info.minos, (11, 0, 0))
		self.assertEqual(info.platform, 1)
		self.assertTrue(info.has_signature and info.adhoc and info.linker_signed)
		self.assertFalse(info.has_certificate)
		self.assertEqual(macho.problems(info, (11, 0, 0)), [])

	def test_a_plain_adhoc_signature_is_accepted_too(self):
		info = macho.parse(make_macho(signature="adhoc"))
		self.assertTrue(info.adhoc and not info.linker_signed)
		self.assertEqual(macho.problems(info, (11, 0, 0)), [])

	def test_the_legacy_version_command_counts_as_macos(self):
		info = macho.parse(make_macho(legacy=True))
		self.assertEqual((info.platform, info.minos), (1, (11, 0, 0)))

	def test_wrong_cpu_is_reported(self):
		info = macho.parse(make_macho(cpu=X86_64))
		self.assertIn("the CPU type is not arm64", macho.problems(info, (11, 0, 0)))

	def test_wrong_minimum_version_is_reported_both_ways(self):
		for minos in ((10, 15, 0), (12, 0, 0), (11, 0, 1)):
			info = macho.parse(make_macho(minos=minos))
			text = " ".join(macho.problems(info, (11, 0, 0)))
			self.assertIn("the minimum macOS is", text, minos)

	def test_a_library_is_not_an_executable(self):
		info = macho.parse(make_macho(filetype=6))
		self.assertIn("the file type is not an executable", macho.problems(info, (11, 0, 0)))

	def test_another_platform_is_reported(self):
		info = macho.parse(make_macho(platform=2))
		self.assertIn("the platform is not macOS", macho.problems(info, (11, 0, 0)))

	def test_a_missing_signature_is_reported(self):
		info = macho.parse(make_macho(signature=None))
		self.assertFalse(info.has_signature)
		self.assertIn("there is no code signature", macho.problems(info, (11, 0, 0)))

	def test_a_signature_without_the_adhoc_flag_is_reported(self):
		info = macho.parse(make_macho(signature="identity"))
		self.assertIn("the code signature is not ad hoc", macho.problems(info, (11, 0, 0)))

	def test_a_certificate_is_reported(self):
		info = macho.parse(make_macho(signature="certificate"))
		self.assertTrue(info.has_certificate)
		self.assertTrue(any("certificate" in p for p in macho.problems(info, (11, 0, 0))))

	def test_malformed_input_is_refused(self):
		good = make_macho()
		cases = {
			"short": b"\xcf\xfa\xed\xfe",
			"elf": b"\x7fELF" + b"\x00" * 60,
			"pe": b"MZ" + b"\x00" * 60,
			"fat": b"\xca\xfe\xba\xbe" + b"\x00" * 60,
			"fat little": b"\xbe\xba\xfe\xca" + b"\x00" * 60,
			"too many commands": good[:16] + struct.pack("<I", 100000) + good[20:],
			"commands past the end": good[:20] + struct.pack("<I", 10**8) + good[24:],
		}
		for label, data in cases.items():
			with self.assertRaises(macho.MachOError, msg=label):
				macho.parse(data)

	def test_a_signature_outside_the_file_is_refused(self):
		good = bytearray(make_macho())
		cmd_at = 32 + 24
		struct.pack_into("<II", good, cmd_at + 8, len(good) + 100, 500)
		with self.assertRaises(macho.MachOError):
			macho.parse(bytes(good))

	def test_a_bad_command_size_is_refused(self):
		good = bytearray(make_macho())
		struct.pack_into("<II", good, 32, 0x32, 7)
		with self.assertRaises(macho.MachOError):
			macho.parse(bytes(good))

	def test_version_text_is_strict(self):
		self.assertEqual(macho.parse_version_text("11.0"), (11, 0, 0))
		self.assertEqual(macho.parse_version_text("12.3.1"), (12, 3, 1))
		for bad in ("", "11", "11.", "eleven", "11.0-beta", "11.0.0.1", "-1.0"):
			with self.assertRaises(macho.MachOError, msg=bad):
				macho.parse_version_text(bad)

	def test_the_deployment_target_file_holds_one_valid_line(self):
		text, version = macho.deployment_target()
		self.assertEqual((text, version), ("11.0", (11, 0, 0)))
		with tempfile.TemporaryDirectory() as tmp:
			bad = pathlib.Path(tmp) / "t.txt"
			bad.write_text("11.0\n12.0\n", encoding="utf-8")
			with self.assertRaises(macho.MachOError):
				macho.deployment_target(bad)
			bad.write_text("\n", encoding="utf-8")
			with self.assertRaises(macho.MachOError):
				macho.deployment_target(bad)
			with self.assertRaises(macho.MachOError):
				macho.deployment_target(pathlib.Path(tmp) / "missing.txt")


class CliCase(unittest.TestCase):
	def run_main(self, args):
		out, err = io.StringIO(), io.StringIO()
		with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
			code = check.main(args)
		return code, out.getvalue(), err.getvalue()

	def test_exit_codes_and_messages(self):
		with tempfile.TemporaryDirectory() as tmp:
			tmp = pathlib.Path(tmp)
			good = tmp / "reforgeon"
			good.write_bytes(make_macho())
			bad_cpu = tmp / "wrong"
			bad_cpu.write_bytes(make_macho(cpu=X86_64))
			unsigned = tmp / "unsigned"
			unsigned.write_bytes(make_macho(signature=None))
			junk = tmp / "junk"
			junk.write_bytes(b"MZ" + b"\x00" * 100)
			code, out, err = self.run_main([str(good)])
			self.assertEqual((code, err), (0, ""))
			self.assertIn("arm64=True minos=11.0.0 signature=ad hoc", out)
			code, _, err = self.run_main([str(good), str(bad_cpu)])
			self.assertEqual(code, 1)
			self.assertIn("wrong: the CPU type is not arm64", err)
			code, _, err = self.run_main([str(unsigned)])
			self.assertEqual(code, 1)
			self.assertIn("no code signature", err)
			self.assertEqual(self.run_main(["--no-signature-required", str(unsigned)])[0], 0)
			code, _, err = self.run_main([str(junk)])
			self.assertEqual(code, 1)
			self.assertIn("junk:", err)
			code, _, err = self.run_main([str(tmp / "missing")])
			self.assertEqual(code, 1)
			self.assertIn("cannot read", err)
			self.assertEqual(self.run_main(["--min-os", "12.0", str(good)])[0], 1)
			self.assertEqual(self.run_main(["--min-os", "banana", str(good)])[0], 2)
			self.assertEqual(self.run_main([])[0], 2)


if __name__ == "__main__":
	unittest.main()
