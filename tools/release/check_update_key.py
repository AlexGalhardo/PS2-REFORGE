"""Check the committed update public key file (EPIC-023 TASK-447, D-8, D-18).

check_update_key.py --primary-id ID --recovery-id ID
                    [--keyfile crates/reforgeon-core/keys/update-public.pub]
                    [--fixture-id ID ...] [--fixtures-dir DIR] [--scan-secrets]

The key file holds exactly two lines, LF-terminated, no BOM: the primary and
the recovery minisign public key, each as the bare base64 string of a public
key (the second line of a minisign `.pub` file: algorithm `Ed`, 8 key-id
bytes, 32 key bytes). The ids derived from the file must equal the documented
ids, the two keys must differ, and the id of the throwaway fixture key of the
Rust tests must not be among them. Fails closed: a missing file, a placeholder,
a missing fixture key id (nothing to compare with) or an unreadable input is a
failure with a clear message. No key is created, read from a secret store or
printed beyond its public id. `--scan-secrets` also fails if any file tracked
by git holds a minisign secret-key header. Exit 0 on pass, 1 on findings, 2 on
a usage error.
"""

import argparse
import base64
import binascii
import pathlib
import re
import subprocess
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent.parent
DEFAULT_KEYFILE = REPO / "crates" / "reforgeon-core" / "keys" / "update-public.pub"
DEFAULT_FIXTURES = REPO / "crates" / "reforgeon-core" / "tests" / "fixtures" / "update"
KEY_ID_RE = re.compile(r"^[0-9A-F]{16}\Z")
KEY_LINE_RE = re.compile(r"^RW[A-Za-z0-9+/]{54}$")
# Built at run time so this file never contains the header it searches for.
# Index 0 and 1: the header comment and the base64 prefix of a password-protected key
# (algorithm "Ed", scrypt "Sc", BLAKE2b "B2"). Index 2 and 3: the same for a key made
# with `minisign -W` (no password: the KDF bytes are zero).
SECRET_MARKERS = (
	"minisign encrypted " + "secret key",
	"RWRT" + "Y0Iy",
	"untrusted comment: minisign " + "secret key",
	"RWQA" + "AEIy",
)
SCAN_CHUNK = 1 << 20


class KeyError_(Exception):
	pass


def parse_key(line):
	"""(key_id, key_bytes) of a bare base64 minisign public key line."""
	if not KEY_LINE_RE.match(line):
		raise KeyError_("is not a bare base64 minisign public key (56 characters starting with RW)")
	try:
		raw = base64.b64decode(line, validate=True)
	except binascii.Error as err:
		raise KeyError_(f"is not valid base64: {err}") from err
	if len(raw) != 42 or raw[:2] != b"Ed":
		raise KeyError_("is not an Ed25519 minisign public key (42 bytes starting with 'Ed')")
	key = raw[10:]
	if key == bytes(32):
		raise KeyError_("holds an all-zero key")
	return raw[2:10][::-1].hex().upper(), key


def read_keyfile(path):
	try:
		raw = pathlib.Path(path).read_bytes()
	except OSError as err:
		raise KeyError_(f"cannot read the key file {pathlib.Path(path).name}: {err.strerror or err}. Not created yet: the real keys are the owner's task TASK-449") from err
	if raw.startswith(b"\xef\xbb\xbf"):
		raise KeyError_("the key file starts with a byte order mark")
	if b"\r" in raw:
		raise KeyError_("the key file must use LF line ends")
	try:
		text = raw.decode("ascii")
	except UnicodeDecodeError as err:
		raise KeyError_("the key file is not ASCII") from err
	if not text.endswith("\n"):
		raise KeyError_("the key file must end with a line end")
	lines = text[:-1].split("\n")
	if len(lines) != 2:
		raise KeyError_(f"the key file has {len(lines)} lines, expected exactly 2 (primary, recovery): a placeholder is not a key")
	return lines


def fixture_ids(fixtures_dir, explicit):
	ids = set(explicit)
	found = 0
	directory = pathlib.Path(fixtures_dir)
	if directory.is_dir():
		for p in sorted(directory.glob("*.pub")):
			try:
				text = p.read_text(encoding="ascii")
			except (OSError, UnicodeDecodeError):
				continue
			for line in text.splitlines():
				if KEY_LINE_RE.match(line.strip()):
					try:
						ids.add(parse_key(line.strip())[0])
						found += 1
					except KeyError_:
						pass
	return ids, found


def scan_file(path):
	"""Markers found anywhere in the whole file (read in chunks, with an overlap between them)."""
	encoded = {m: m.encode() for m in SECRET_MARKERS}
	overlap = max(len(v) for v in encoded.values()) - 1
	hits = set()
	tail = b""
	with open(path, "rb") as fh:
		while chunk := fh.read(SCAN_CHUNK):
			data = tail + chunk
			hits.update(m for m, raw in encoded.items() if raw in data)
			tail = data[-overlap:]
	return [m for m in SECRET_MARKERS if m in hits]


def scan_secrets(repo):
	res = subprocess.run(["git", "ls-files", "-z"], cwd=repo, capture_output=True, check=False)
	if res.returncode != 0:
		return [f"git ls-files failed: {res.stderr.decode('utf-8', 'replace').strip()}"]
	findings = []
	for raw in res.stdout.split(b"\0"):
		if not raw:
			continue
		rel = raw.decode("utf-8", "surrogateescape")
		path = pathlib.Path(repo) / rel
		try:
			if not path.is_file() or path.is_symlink():
				continue
			hits = scan_file(path)
		except OSError as err:
			findings.append(f"{rel}: cannot be scanned: {err}")
			continue
		for marker in hits:
			findings.append(f"{rel}: holds the minisign secret-key marker {marker!r}")
	return findings


def check(keyfile, primary_id, recovery_id, fixtures, explicit_fixture_ids):
	findings = []
	for label, value in (("primary", primary_id), ("recovery", recovery_id)):
		if not KEY_ID_RE.match(value):
			findings.append(f"the documented {label} id {value!r} is not 16 upper-case hex digits")
	for value in explicit_fixture_ids:
		if not KEY_ID_RE.match(value):
			findings.append(f"the fixture id {value!r} is not 16 upper-case hex digits")
	if findings:
		return findings
	try:
		lines = read_keyfile(keyfile)
	except KeyError_ as err:
		return [str(err)]
	parsed = []
	for label, line in zip(("primary", "recovery"), lines):
		try:
			parsed.append(parse_key(line))
		except KeyError_ as err:
			findings.append(f"the {label} line {err}")
	if findings:
		return findings
	(pid, pkey), (rid, rkey) = parsed
	if pkey == rkey or pid == rid:
		findings.append("the primary and the recovery key are the same key")
	if pid != primary_id:
		findings.append(f"the primary key id is {pid}, the documented id is {primary_id}")
	if rid != recovery_id:
		findings.append(f"the recovery key id is {rid}, the documented id is {recovery_id}")
	ids, found = fixture_ids(fixtures, explicit_fixture_ids)
	if not ids:
		findings.append("cannot check the fixture key id: no fixture public key was found and no --fixture-id was given (the Rust fixtures of TASK-436 are not integrated)")
	for fid in sorted(ids):
		if fid in (pid, rid):
			findings.append(f"the fixture (throwaway) key id {fid} is among the production keys")
	return findings


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("--keyfile", type=pathlib.Path, default=DEFAULT_KEYFILE)
	parser.add_argument("--primary-id", required=True)
	parser.add_argument("--recovery-id", required=True)
	parser.add_argument("--fixture-id", action="append", default=[], dest="fixture_ids")
	parser.add_argument("--fixtures-dir", type=pathlib.Path, default=DEFAULT_FIXTURES)
	parser.add_argument("--scan-secrets", action="store_true")
	parser.add_argument("--repo", type=pathlib.Path, default=REPO)
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	findings = check(args.keyfile, args.primary_id, args.recovery_id, args.fixtures_dir, args.fixture_ids)
	if args.scan_secrets:
		findings += scan_secrets(args.repo)
	for f in findings:
		print(f, file=sys.stderr)
	if not findings:
		print(f"check_update_key: primary {args.primary_id} and recovery {args.recovery_id} match the key file")
	return 1 if findings else 0


if __name__ == "__main__":
	sys.exit(main())
