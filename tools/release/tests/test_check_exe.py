import contextlib
import io
import pathlib
import tempfile
import unittest

from exe_fixtures import make_elf, make_pe
from helpers import load

ce = load("check_exe")


class CheckExeCase(unittest.TestCase):
	def run_main(self, args):
		out, err = io.StringIO(), io.StringIO()
		with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
			code = ce.main(args)
		return code, out.getvalue(), err.getvalue()

	def test_exit_codes(self):
		with tempfile.TemporaryDirectory() as tmp:
			tmp = pathlib.Path(tmp)
			files = {
				"arm.exe": make_pe(machine=0xAA64),
				"x64.exe": make_pe(),
				"arm": make_elf(machine=183),
				"x64": make_elf(),
				"junk": b"#!/bin/sh\n",
			}
			for name, data in files.items():
				(tmp / name).write_bytes(data)
			code, out, err = self.run_main(["--kind", "pe", "--cpu", "arm64", str(tmp / "arm.exe")])
			self.assertEqual((code, err), (0, ""))
			self.assertIn("pe arm64", out)
			self.assertEqual(self.run_main(["--kind", "elf", "--cpu", "x64", str(tmp / "x64")])[0], 0)
			code, _, err = self.run_main(["--kind", "pe", "--cpu", "arm64", str(tmp / "x64.exe")])
			self.assertEqual(code, 1)
			self.assertIn("built for x64, expected arm64", err)
			self.assertEqual(self.run_main(["--kind", "elf", "--cpu", "x64", str(tmp / "arm")])[0], 1)
			self.assertEqual(self.run_main(["--kind", "elf", "--cpu", "x64", str(tmp / "arm.exe")])[0], 1)
			self.assertEqual(self.run_main(["--kind", "elf", "--cpu", "x64", str(tmp / "junk")])[0], 1)
			self.assertEqual(self.run_main(["--kind", "elf", "--cpu", "x64", str(tmp / "missing")])[0], 1)
			self.assertEqual(self.run_main(["--kind", "pe"])[0], 2)
			self.assertEqual(self.run_main(["--kind", "exe", "--cpu", "x64", "f"])[0], 2)


if __name__ == "__main__":
	unittest.main()
