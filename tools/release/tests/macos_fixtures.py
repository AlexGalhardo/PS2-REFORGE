"""Synthetic Mach-O images for the macOS tests. No real binary is read."""

import struct

ARM64 = 0x0100000C
X86_64 = 0x01000007
FLAGS_ADHOC = 0x2
FLAGS_ADHOC_LINKER = 0x20002


def _blob(magic, payload):
	return struct.pack(">II", magic, 8 + len(payload)) + payload


def signature_blob(kind):
	"""kind: adhoc, linker, identity (no ad hoc flag) or certificate (ad hoc flag plus a CMS blob)."""
	flags = {"adhoc": FLAGS_ADHOC, "linker": FLAGS_ADHOC_LINKER, "identity": 0, "certificate": FLAGS_ADHOC}[kind]
	directory = _blob(0xFADE0C02, struct.pack(">III", 0x20400, flags, 0) + b"\x00" * 32)
	slots = [(0, directory)]
	if kind == "certificate":
		slots.append((0x10000, _blob(0xFADE0B01, b"\x30\x80\x00\x00\x00\x00\x00\x00")))
	index_size = 12 + 8 * len(slots)
	body = b""
	index = b""
	for slot, blob in slots:
		index += struct.pack(">II", slot, index_size + len(body))
		body += blob
	return struct.pack(">III", 0xFADE0CC0, index_size + len(body), len(slots)) + index + body


def make_macho(cpu=ARM64, filetype=2, minos=(11, 0, 0), signature="linker", platform=1, legacy=False, size=4096):
	"""A thin 64-bit Mach-O image with the load commands the checks read."""
	encoded = (minos[0] << 16) | (minos[1] << 8) | minos[2]
	commands = b""
	count = 0
	if legacy:
		commands += struct.pack("<IIII", 0x24, 16, encoded, 0)
	else:
		commands += struct.pack("<IIIIII", 0x32, 24, platform, encoded, 0, 0)
	count += 1
	sig = signature_blob(signature) if signature else b""
	sig_off = 32 + len(commands) + 16 if signature else 0
	if signature:
		sig_off = (sig_off + 15) // 16 * 16 + 256
		commands += struct.pack("<IIII", 0x1D, 16, sig_off, len(sig))
		count += 1
	header = struct.pack("<IiiIIIII", 0xFEEDFACF, cpu, 0, filetype, count, len(commands), 0, 0)
	image = bytearray(header + commands)
	image.extend(b"\x00" * max(0, size - len(image)))
	if signature:
		end = sig_off + len(sig)
		if len(image) < end:
			image.extend(b"\x00" * (end - len(image)))
		image[sig_off:end] = sig
	return bytes(image)
