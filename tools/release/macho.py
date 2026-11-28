"""Minimal Mach-O reader (EPIC-024 TASK-453).

Reads only what the macOS checks need from a thin 64-bit Mach-O image held in
memory: the CPU type, the file type, the platform and minimum operating system
version, and whether an embedded code signature is ad hoc or carries a
certificate. It never executes anything and never trusts a length without a
bound check. Standard library only. Raises MachOError on anything malformed.

This is an independent second reader: the macOS job also asks Apple's own
tools (`file`, `otool`, `codesign`) the same questions.
"""

import pathlib
import re
import struct
from dataclasses import dataclass

HERE = pathlib.Path(__file__).resolve().parent
TARGET_FILE = HERE / "macos-deployment-target.txt"

MH_MAGIC_64 = 0xFEEDFACF
FAT_MAGICS = {0xCAFEBABE, 0xBEBAFECA, 0xCAFEBABF, 0xBFBAFECA}
CPU_TYPE_ARM64 = 0x0100000C
CPU_TYPE_X86_64 = 0x01000007
MH_EXECUTE = 2
LC_CODE_SIGNATURE = 0x1D
LC_BUILD_VERSION = 0x32
LC_VERSION_MIN_MACOSX = 0x24
PLATFORM_MACOS = 1
CSMAGIC_EMBEDDED_SIGNATURE = 0xFADE0CC0
CSMAGIC_CODEDIRECTORY = 0xFADE0C02
CSSLOT_CODEDIRECTORY = 0
CSSLOT_SIGNATURESLOT = 0x10000
CS_ADHOC = 0x2
CS_LINKER_SIGNED = 0x20000
MAX_COMMANDS = 4096
MAX_BLOBS = 64
VERSION_RE = re.compile(r"^[0-9]{1,3}\.[0-9]{1,3}(\.[0-9]{1,3})?\Z")


class MachOError(Exception):
	pass


@dataclass(frozen=True)
class MachO:
	cpu_type: int
	file_type: int
	platform: int | None
	minos: tuple | None
	has_signature: bool
	adhoc: bool
	linker_signed: bool
	has_certificate: bool

	@property
	def is_arm64(self):
		return self.cpu_type == CPU_TYPE_ARM64

	@property
	def minos_text(self):
		return "none" if self.minos is None else ".".join(str(p) for p in self.minos)


def parse_version_text(text):
	"""'11.0' or '11.0.1' to a tuple of three integers; strict."""
	text = text.strip()
	if not VERSION_RE.match(text):
		raise MachOError(f"{text!r} is not a macOS version like 11.0")
	parts = [int(p) for p in text.split(".")]
	while len(parts) < 3:
		parts.append(0)
	return tuple(parts)


def deployment_target(path=TARGET_FILE):
	"""The one place the deployment target is written."""
	try:
		text = pathlib.Path(path).read_text(encoding="utf-8")
	except OSError as err:
		raise MachOError(f"cannot read the deployment target file: {err}") from err
	lines = [ln for ln in text.splitlines() if ln.strip()]
	if len(lines) != 1:
		raise MachOError("the deployment target file must hold exactly one line")
	return lines[0].strip(), parse_version_text(lines[0])


def _decode_version(value):
	return ((value >> 16) & 0xFFFF, (value >> 8) & 0xFF, value & 0xFF)


def _read(data, offset, fmt, what):
	size = struct.calcsize(fmt)
	if offset < 0 or offset + size > len(data):
		raise MachOError(f"{what} lies outside the file")
	return struct.unpack_from(fmt, data, offset)


def _parse_signature(data, offset, size):
	if size < 12 or offset < 0 or offset + size > len(data):
		raise MachOError("the code signature lies outside the file")
	magic, length, count = struct.unpack_from(">III", data, offset)
	if magic != CSMAGIC_EMBEDDED_SIGNATURE:
		raise MachOError("the code signature is not an embedded signature blob")
	if length > size or count > MAX_BLOBS or 12 + 8 * count > length:
		raise MachOError("the code signature blob is malformed")
	flags = None
	certificate = False
	for i in range(count):
		slot, blob_off = struct.unpack_from(">II", data, offset + 12 + 8 * i)
		if blob_off + 8 > length:
			raise MachOError("a signature blob lies outside the signature")
		blob_magic, blob_len = struct.unpack_from(">II", data, offset + blob_off)
		if blob_off + blob_len > length:
			raise MachOError("a signature blob overruns the signature")
		if slot == CSSLOT_CODEDIRECTORY:
			if blob_magic != CSMAGIC_CODEDIRECTORY or blob_len < 16:
				raise MachOError("the code directory is malformed")
			(flags,) = struct.unpack_from(">I", data, offset + blob_off + 12)
		elif slot == CSSLOT_SIGNATURESLOT and blob_len > 8:
			certificate = True
	if flags is None:
		raise MachOError("the code signature has no code directory")
	return flags, certificate


def parse(data):
	"""Parse a thin 64-bit little-endian Mach-O image."""
	if len(data) < 32:
		raise MachOError("too short for a Mach-O header")
	(magic,) = struct.unpack_from("<I", data, 0)
	if magic in FAT_MAGICS or struct.unpack_from(">I", data, 0)[0] in FAT_MAGICS:
		raise MachOError("a universal (fat) binary, not a thin one")
	if magic != MH_MAGIC_64:
		raise MachOError("not a 64-bit little-endian Mach-O file")
	_, cpu, _sub, filetype, ncmds, sizeofcmds, _flags, _res = _read(data, 0, "<IiiIIIII", "the header")
	cpu &= 0xFFFFFFFF
	if ncmds > MAX_COMMANDS or 32 + sizeofcmds > len(data):
		raise MachOError("the load commands are malformed")
	offset = 32
	end = 32 + sizeofcmds
	platform = None
	minos = None
	legacy_minos = None
	signature = None
	for _ in range(ncmds):
		if offset + 8 > end:
			raise MachOError("a load command overruns the command area")
		cmd, cmdsize = struct.unpack_from("<II", data, offset)
		if cmdsize < 8 or cmdsize % 8 or offset + cmdsize > end:
			raise MachOError("a load command has a bad size")
		if cmd == LC_BUILD_VERSION:
			if cmdsize < 24:
				raise MachOError("LC_BUILD_VERSION is too short")
			plat, mver, _sdk, _ntools = struct.unpack_from("<IIII", data, offset + 8)
			if platform is not None:
				raise MachOError("more than one LC_BUILD_VERSION")
			platform, minos = plat, _decode_version(mver)
		elif cmd == LC_VERSION_MIN_MACOSX:
			if cmdsize < 16:
				raise MachOError("LC_VERSION_MIN_MACOSX is too short")
			(mver, _sdk) = struct.unpack_from("<II", data, offset + 8)
			legacy_minos = _decode_version(mver)
		elif cmd == LC_CODE_SIGNATURE:
			if cmdsize < 16 or signature is not None:
				raise MachOError("LC_CODE_SIGNATURE is malformed or repeated")
			signature = struct.unpack_from("<II", data, offset + 8)
		offset += cmdsize
	if minos is None and legacy_minos is not None:
		platform, minos = PLATFORM_MACOS, legacy_minos
	has_signature = signature is not None
	adhoc = linker = certificate = False
	if signature is not None:
		flags, certificate = _parse_signature(data, signature[0], signature[1])
		adhoc = bool(flags & CS_ADHOC)
		linker = bool(flags & CS_LINKER_SIGNED)
	return MachO(cpu, filetype, platform, minos, has_signature, adhoc, linker, certificate)


def problems(info, want_minos, require_executable=True, cpu=CPU_TYPE_ARM64):
	"""Reasons why `info` is not what a macOS release binary for `cpu` must be."""
	found = []
	if info.cpu_type != cpu:
		found.append(f"the CPU type is not {'arm64' if cpu == CPU_TYPE_ARM64 else 'x86_64'}")
	if require_executable and info.file_type != MH_EXECUTE:
		found.append("the file type is not an executable")
	if info.platform != PLATFORM_MACOS:
		found.append("the platform is not macOS")
	if info.minos != want_minos:
		found.append(f"the minimum macOS is {info.minos_text}, expected {'.'.join(str(p) for p in want_minos)}")
	if not info.has_signature:
		found.append("there is no code signature")
	else:
		if not info.adhoc:
			found.append("the code signature is not ad hoc")
		if info.has_certificate:
			found.append("the code signature carries a certificate (this project claims ad hoc only)")
	return found
