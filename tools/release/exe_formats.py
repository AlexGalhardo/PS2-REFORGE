"""Minimal PE and ELF header readers (EPIC-024 TASK-460).

Read the CPU, the kind of image and, for PE, the subsystem of a program held
in memory, with bounds checks. Nothing is executed. Standard library only.
Raises FormatError on anything malformed.
"""

import struct
from dataclasses import dataclass

PE_MACHINES = {0x8664: "x64", 0xAA64: "arm64", 0x14C: "x86"}
PE32_PLUS = 0x20B
ELF_MACHINES = {62: "x64", 183: "arm64", 3: "x86", 40: "arm"}
ET_EXEC = 2
ET_DYN = 3


class FormatError(Exception):
	pass


@dataclass(frozen=True)
class Image:
	kind: str
	cpu: str
	detail: str


def parse_pe(data):
	if len(data) < 0x40 or data[:2] != b"MZ":
		raise FormatError("not a PE file (no MZ header)")
	(pe_at,) = struct.unpack_from("<I", data, 0x3C)
	if pe_at < 0x40 or pe_at + 24 + 96 > len(data):
		raise FormatError("the PE header lies outside the file")
	if data[pe_at:pe_at + 4] != b"PE\0\0":
		raise FormatError("no PE signature")
	machine, _sections, _stamp, _symbols, _nsym, opt_size, characteristics = struct.unpack_from(
		"<HHIIIHH", data, pe_at + 4
	)
	if opt_size < 70 or pe_at + 24 + opt_size > len(data):
		raise FormatError("the PE optional header is malformed")
	(magic,) = struct.unpack_from("<H", data, pe_at + 24)
	if magic != PE32_PLUS:
		raise FormatError("not a 64-bit (PE32+) image")
	(subsystem,) = struct.unpack_from("<H", data, pe_at + 24 + 68)
	if machine not in PE_MACHINES:
		raise FormatError(f"unknown PE machine 0x{machine:04x}")
	if not characteristics & 0x0002:
		raise FormatError("the PE file is not an executable image")
	if characteristics & 0x2000:
		raise FormatError("the PE file is a DLL")
	return Image("pe", PE_MACHINES[machine], {2: "gui", 3: "console"}.get(subsystem, f"subsystem {subsystem}"))


def parse_elf(data):
	if len(data) < 64 or data[:4] != b"\x7fELF":
		raise FormatError("not an ELF file")
	if data[4] != 2:
		raise FormatError("not a 64-bit ELF file")
	if data[5] != 1:
		raise FormatError("not a little-endian ELF file")
	if data[6] != 1:
		raise FormatError("unknown ELF version")
	e_type, machine = struct.unpack_from("<HH", data, 16)
	if e_type not in (ET_EXEC, ET_DYN):
		raise FormatError("the ELF file is not an executable")
	if machine not in ELF_MACHINES:
		raise FormatError(f"unknown ELF machine {machine}")
	return Image("elf", ELF_MACHINES[machine], "pie" if e_type == ET_DYN else "exec")
