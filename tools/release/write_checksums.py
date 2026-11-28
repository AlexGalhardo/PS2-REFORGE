"""Write a SHA256SUMS file (EPIC-017 D-8).

write_checksums.py <file>... --out dist/SHA256SUMS

The output is in the `sha256sum` text format: `<hex>  <name>`, LF line ends,
names sorted, base names only (no path). Exit 0 on success, 1 on a refused
input, 2 on a usage error.
"""

import argparse
import hashlib
import pathlib
import sys

CHUNK = 1 << 20


def sha256_file(path):
	digest = hashlib.sha256()
	with open(path, "rb") as fh:
		while chunk := fh.read(CHUNK):
			digest.update(chunk)
	return digest.hexdigest()


def bad_name(name):
	if not name or name in (".", ".."):
		return "empty or dot name"
	if any(c in name for c in "/\\\n\r\0") or any(ord(c) < 0x20 for c in name):
		return "name holds a separator or a control character"
	if name.startswith("*") or name.startswith(" ") or name.endswith(" "):
		return "name would be ambiguous in the sha256sum format"
	return None


def build(files):
	"""Return (text, findings) for the given paths."""
	findings = []
	lines = {}
	for f in files:
		path = pathlib.Path(f)
		name = path.name
		problem = bad_name(name)
		if problem:
			findings.append(f"{name!r}: {problem}")
			continue
		if not path.is_file() or path.is_symlink():
			findings.append(f"{name}: not a regular file")
			continue
		if name in lines:
			findings.append(f"{name}: listed twice")
			continue
		lines[name] = sha256_file(path)
	if not files:
		findings.append("no input files")
	text = "".join(f"{lines[n]}  {n}\n" for n in sorted(lines))
	return text, findings


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("files", nargs="+", type=pathlib.Path)
	parser.add_argument("--out", required=True, type=pathlib.Path)
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	text, findings = build(args.files)
	if args.out.name in {p.name for p in args.files}:
		findings.append(f"{args.out.name}: the checksum file cannot list itself")
	for f in findings:
		print(f, file=sys.stderr)
	if findings:
		return 1
	args.out.parent.mkdir(parents=True, exist_ok=True)
	with open(args.out, "w", encoding="utf-8", newline="\n") as fh:
		fh.write(text)
	print(f"write_checksums: {len(text.splitlines())} entries written to {args.out.name}")
	return 0


if __name__ == "__main__":
	sys.exit(main())
