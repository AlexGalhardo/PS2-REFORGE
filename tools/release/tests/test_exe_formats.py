import unittest

from exe_fixtures import make_elf, make_pe
from helpers import load

ef = load("exe_formats")


class PeCase(unittest.TestCase):
	def test_x64_and_arm64_are_told_apart(self):
		self.assertEqual(ef.parse_pe(make_pe()).cpu, "x64")
		self.assertEqual(ef.parse_pe(make_pe(machine=0xAA64)).cpu, "arm64")
		self.assertEqual(ef.parse_pe(make_pe(gui=True)).detail, "gui")
		self.assertEqual(ef.parse_pe(make_pe()).detail, "console")

	def test_malformed_input_is_refused(self):
		bad = {
			"short": b"MZ",
			"elf": make_elf(),
			"dll": make_pe(dll=True),
			"pe32": make_pe(magic=0x10B),
			"unknown machine": make_pe(machine=0x1234),
			"no signature": make_pe()[:0x80] + b"XX\0\0" + make_pe()[0x84:],
			"header outside": make_pe()[:0x3C] + (10**6).to_bytes(4, "little") + make_pe()[0x40:],
		}
		for label, data in bad.items():
			with self.assertRaises(ef.FormatError, msg=label):
				ef.parse_pe(data)


class ElfCase(unittest.TestCase):
	def test_x64_and_arm64_are_told_apart(self):
		self.assertEqual(ef.parse_elf(make_elf()).cpu, "x64")
		self.assertEqual(ef.parse_elf(make_elf(machine=183)).cpu, "arm64")
		self.assertEqual(ef.parse_elf(make_elf(etype=2)).detail, "exec")
		self.assertEqual(ef.parse_elf(make_elf()).detail, "pie")

	def test_malformed_input_is_refused(self):
		bad = {
			"short": b"\x7fELF",
			"pe": make_pe(),
			"32 bit": make_elf(cls=1),
			"big endian": make_elf(data_enc=2),
			"object file": make_elf(etype=1),
			"unknown machine": make_elf(machine=9999),
		}
		for label, data in bad.items():
			with self.assertRaises(ef.FormatError, msg=label):
				ef.parse_elf(data)


if __name__ == "__main__":
	unittest.main()
