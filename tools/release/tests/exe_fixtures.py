"""Synthetic PE and ELF headers for the packaging tests. No real program is read."""

import struct


def make_pe(machine=0x8664, gui=False, dll=False, size=1024, magic=0x20B):
	pe_at = 0x80
	data = bytearray(max(size, pe_at + 24 + 240))
	data[:2] = b"MZ"
	struct.pack_into("<I", data, 0x3C, pe_at)
	data[pe_at:pe_at + 4] = b"PE\0\0"
	characteristics = 0x0022 | (0x2000 if dll else 0)
	struct.pack_into("<HHIIIHH", data, pe_at + 4, machine, 1, 0, 0, 0, 240, characteristics)
	struct.pack_into("<H", data, pe_at + 24, magic)
	struct.pack_into("<H", data, pe_at + 24 + 68, 2 if gui else 3)
	return bytes(data)


def make_elf(machine=62, etype=3, size=1024, cls=2, data_enc=1):
	data = bytearray(max(size, 64))
	data[:4] = b"\x7fELF"
	data[4] = cls
	data[5] = data_enc
	data[6] = 1
	struct.pack_into("<HH", data, 16, etype, machine)
	return bytes(data)
