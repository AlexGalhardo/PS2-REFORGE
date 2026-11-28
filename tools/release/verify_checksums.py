"""Verify a SHA256SUMS file (EPIC-017 D-8), for machines without `sha256sum`.

verify_checksums.py dist/SHA256SUMS

Strict: every line is `<64 lowercase hex>  <base name>`; names with a path are
refused; files are looked up next to the checksum file. Exit 0 when every file
matches, 1 on a mismatch or malformed input, 2 on a usage error.
"""

import argparse
import hashlib
import pathlib
import re
import sys

LINE_RE = re.compile(r"^([0-9a-f]{64})  ([^/\\\x00-\x1f]+)$")
CHUNK = 1 << 20


def sha256_file(path):
	digest = hashlib.sha256()
	with open(path, "rb") as fh:
		while chunk := fh.read(CHUNK):
			digest.update(chunk)
	return digest.hexdigest()


def verify(sums_path):
	sums_path = pathlib.Path(sums_path)
	try:
		raw = sums_path.read_bytes()
	except OSError as err:
		return [f"cannot read {sums_path.name}: {err}"], 0
	findings = []
	if b"\r" in raw:
		findings.append("CR found: the file must use LF line ends")
	try:
		text = raw.decode("utf-8")
	except UnicodeDecodeError:
		return findings + ["not valid UTF-8"], 0
	if not text:
		return findings + ["empty checksum file"], 0
	if not text.endswith("\n"):
		findings.append("last line has no line end")
	seen = set()
	count = 0
	for no, line in enumerate(text.split("\n")[:-1] if text.endswith("\n") else text.split("\n"), 1):
		m = LINE_RE.match(line.rstrip("\r"))
		if not m:
			findings.append(f"line {no}: malformed (expected '<sha256>  <name>', no path)")
			continue
		digest, name = m.groups()
		if name in (".", "..") or name in seen:
			findings.append(f"line {no}: {name!r} is invalid or listed twice")
			continue
		seen.add(name)
		target = sums_path.parent / name
		if target.is_symlink() or not target.is_file():
			findings.append(f"{name}: missing or not a regular file")
			continue
		if sha256_file(target) != digest:
			findings.append(f"{name}: FAILED checksum mismatch")
			continue
		count += 1
	return findings, count


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("sums", type=pathlib.Path)
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	findings, count = verify(args.sums)
	for f in findings:
		print(f, file=sys.stderr)
	if not findings:
		print(f"verify_checksums: {count} files OK")
	return 1 if findings else 0


if __name__ == "__main__":
	sys.exit(main())
