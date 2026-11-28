"""macOS release content check (EPIC-024 D-9, TASK-457).

check_content_macos.py <zip-or-staged-folder> [--arch arm64|x86_64]
                       [--require-seal] [--allowlist FILE] [--target-file FILE]

Allow-list first and fail closed, like check_content.py, whose name, deny and
magic-number functions and whose limits it reuses. Nothing is extracted or
run. Beyond the Windows check it verifies: exact paths, kinds and Unix modes
(on a zip; a staged folder on Windows has no Unix modes and skips only that),
the two Mach-O executables (CPU, minimum macOS, ad-hoc signature without a
certificate), Info.plist (exact keys and values), the icon container, the
MANIFEST.json hashes and modes, and the words of the README. It never says
anything is "supported": the README must say experimental, untested on real
hardware, ad hoc, not notarised. Exit 0 on pass, 1 on findings (one line each
on stderr), 2 on a usage error.
"""

import argparse
import copy
import hashlib
import importlib.util
import json
import os
import pathlib
import plistlib
import re
import stat
import struct
import sys
import tomllib
import xml.parsers.expat
import zipfile
import zlib

HERE = pathlib.Path(__file__).resolve().parent
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
PLIST_ERRORS = (plistlib.InvalidFileException, xml.parsers.expat.ExpatError, ValueError, TypeError, OverflowError)
EXEC_MAGICS = [
	(b"MZ", "PE content"),
	(b"\xcf\xfa\xed\xfe", "Mach-O content"),
	(b"\xce\xfa\xed\xfe", "Mach-O content"),
	(b"\xca\xfe\xba\xbe", "Mach-O universal content"),
	(b"\xbe\xba\xfe\xca", "Mach-O universal content"),
]


def _load(name):
	spec = importlib.util.spec_from_file_location(f"release_{name}", HERE / f"{name}.py")
	module = importlib.util.module_from_spec(spec)
	sys.modules[spec.name] = module
	spec.loader.exec_module(module)
	return module


cc = _load("check_content")
macho = _load("macho")
statements = _load("check_statements")


class Item:
	"""One archive member or staged file."""

	def __init__(self, name, is_dir=False, is_link=False, encrypted=False, mode=None, size=0, csize=0, read=None, measure=None):
		self.name = name
		self.is_dir = is_dir
		self.is_link = is_link
		self.encrypted = encrypted
		self.mode = mode
		self.size = size
		self.csize = csize
		self.read = read
		self.measure = measure


def zip_items(path):
	zf = zipfile.ZipFile(path)
	items = []
	for info in zf.infolist():
		def read(info=info):
			with zf.open(info) as fh:
				return fh.read()

		def measure(limit, info=info):
			probe = copy.copy(info)
			probe.file_size = 1 << 62
			count = 0
			with zf.open(probe) as fh:
				while count <= limit:
					chunk = fh.read(cc.CHUNK)
					if not chunk:
						break
					count += len(chunk)
			return count

		unix = (info.external_attr >> 16) & 0xFFFF
		items.append(Item(
			info.orig_filename,
			is_dir=info.is_dir(),
			is_link=stat.S_ISLNK(unix),
			encrypted=bool(info.flag_bits & 0x1),
			mode=stat.S_IMODE(unix) if info.create_system == 3 else -1,
			size=info.file_size,
			csize=info.compress_size,
			read=None if info.is_dir() else read,
			measure=None if info.is_dir() else measure,
		))
	return zf, items


def dir_items(root):
	root = pathlib.Path(root)
	posix = os.name == "posix"
	items = [Item(root.name + "/", is_dir=True, mode=stat.S_IMODE(root.stat().st_mode) if posix else None)]
	stack = [(root, root.name + "/")]
	while stack:
		base, prefix = stack.pop()
		with os.scandir(base) as it:
			for de in sorted(it, key=lambda d: d.name):
				rel = prefix + de.name
				st = de.stat(follow_symlinks=False)
				mode = stat.S_IMODE(st.st_mode) if posix else None
				if stat.S_ISLNK(st.st_mode) or bool(getattr(st, "st_file_attributes", 0) & cc.FILE_ATTRIBUTE_REPARSE_POINT):
					items.append(Item(rel, is_link=True))
				elif stat.S_ISDIR(st.st_mode):
					items.append(Item(rel + "/", is_dir=True, mode=mode))
					stack.append((de.path, rel + "/"))
				elif stat.S_ISREG(st.st_mode):
					def read(p=de.path):
						with open(p, "rb") as fh:
							return fh.read()

					items.append(Item(rel, mode=mode, size=st.st_size, csize=st.st_size, read=read))
				else:
					items.append(Item(rel, is_link=True))
	return items


def icns_problems(data):
	found = []
	if len(data) < 16 or data[:4] != b"icns":
		return ["not an icns container"]
	(total,) = struct.unpack(">I", data[4:8])
	if total != len(data):
		found.append("the icns length field does not match the file")
	offset = 8
	seen = []
	while offset + 8 <= len(data):
		kind = data[offset:offset + 4]
		(length,) = struct.unpack(">I", data[offset + 4:offset + 8])
		if length < 8 or offset + length > len(data):
			found.append("an icns chunk overruns the file")
			break
		body = data[offset + 8:offset + length]
		seen.append(kind)
		if kind == b"ic09":
			if not body.startswith(PNG_SIGNATURE) or len(body) < 24:
				found.append("the ic09 chunk is not a PNG")
			elif struct.unpack(">II", body[16:24]) != (512, 512):
				found.append("the ic09 chunk is not 512 by 512 pixels")
		else:
			found.append(f"unexpected icns chunk {kind!r}")
		offset += length
	if offset != len(data):
		found.append("trailing bytes after the last icns chunk")
	if seen != [b"ic09"]:
		found.append("the icns container must hold exactly one ic09 chunk")
	return found


def plist_problems(data, macos, version, min_os):
	try:
		parsed = plistlib.loads(data)
	except PLIST_ERRORS as err:
		return [f"Info.plist does not parse: {err}"]
	if not isinstance(parsed, dict):
		return ["Info.plist is not a dictionary"]
	found = []
	for key in sorted(set(parsed) - set(macos["plist_keys"])):
		found.append(f"Info.plist holds a key that is not allowed: {key}")
	want = {
		"CFBundleExecutable": "reforge-app",
		"CFBundleIconFile": "AppIcon",
		"CFBundleIdentifier": macos["bundle_id"],
		"CFBundlePackageType": "APPL",
		"CFBundleShortVersionString": version,
		"CFBundleVersion": version,
		"LSMinimumSystemVersion": min_os,
		"NSHighResolutionCapable": True,
		"CFBundleSupportedPlatforms": ["MacOSX"],
		"NSPrincipalClass": "NSApplication",
	}
	for key, value in want.items():
		if parsed.get(key) != value:
			found.append(f"Info.plist {key} is {parsed.get(key)!r}, expected {value!r}")
	return found


def check_items(items, allow, macos, min_os_text, cpu, require_seal, arch):
	limits = allow["limits"]
	deny = allow["deny"]
	findings = []
	measured = {}
	running = 0
	for it in items:
		if it.measure is None or it.is_link or it.encrypted:
			continue
		try:
			actual = it.measure(min(limits["max_file_bytes"], limits["max_total_bytes"] - running))
		except (OSError, zipfile.BadZipFile, RuntimeError, NotImplementedError, EOFError, zlib.error) as err:
			findings.append(f"{it.name!r}: cannot decompress the entry: {err}")
			continue
		measured[id(it)] = actual
		running += actual
		if actual != it.size:
			findings.append(f"{it.name!r}: declared size {it.size} but decompresses to {actual} bytes or more")
	if len(items) > limits["max_entries"]:
		findings.append(f"<archive>: {len(items)} entries exceed the cap of {limits['max_entries']}")
	total = sum(max(it.size, measured.get(id(it), 0)) for it in items)
	if total > limits["max_total_bytes"]:
		findings.append(f"<archive>: {total} uncompressed bytes exceed the cap of {limits['max_total_bytes']}")

	root_re = re.compile(macos["root_pattern"])
	spec_by_path = {e["path"].lower(): e for e in macos["entries"]}
	seen = {}
	roots = set()
	present = {}
	version = None
	for it in items:
		name = it.name
		problems = cc.name_problems(name)
		for p in problems:
			findings.append(f"{name!r}: {p}")
		key = cc.canonical(name)
		if key in seen:
			findings.append(f"{name!r}: duplicate of {seen[key]!r} (case or Unicode normalisation)")
		seen[key] = name
		if it.is_link:
			findings.append(f"{name!r}: symbolic link or reparse point")
		if it.encrypted:
			findings.append(f"{name!r}: encrypted entry")
		size = max(it.size, measured.get(id(it), 0))
		if size > limits["max_file_bytes"]:
			findings.append(f"{name!r}: {size} bytes exceed the per-file cap")
		if size >= limits["ratio_min_bytes"] and (it.csize == 0 or size / it.csize > limits["max_ratio"]):
			findings.append(f"{name!r}: compression ratio above {limits['max_ratio']}")
		reason = cc.deny_reason(name, deny)
		if reason:
			findings.append(f"{name!r}: {reason}")
		if problems:
			continue
		parts = name.rstrip("/").split("/")
		roots.add(parts[0].lower())
		if not root_re.match(parts[0]):
			findings.append(f"{name!r}: top-level folder is not ps2-reforge-X.Y.Z")
			continue
		version = parts[0][len("ps2-reforge-"):]
		if len(parts) == 1:
			if not it.is_dir:
				findings.append(f"{name!r}: the top level must be a folder")
			elif it.mode is not None and it.mode != 0o755:
				findings.append(f"{name!r}: mode {oct(it.mode)}, expected 0o755")
			continue
		rel = "/".join(parts[1:])
		spec = spec_by_path.get(rel.lower())
		if spec is None:
			findings.append(f"{name!r}: not on the allow-list")
			continue
		if rel != spec["path"]:
			findings.append(f"{name!r}: the name differs in case from {spec['path']!r}")
			continue
		if (spec["kind"] == "dir") != it.is_dir:
			findings.append(f"{name!r}: expected a {spec['kind']}")
			continue
		if it.mode is not None and it.mode != spec["mode"]:
			findings.append(f"{name!r}: mode {oct(it.mode)}, expected {oct(spec['mode'])}")
		present[spec["path"]] = (spec, it)
	if len(roots) > 1:
		findings.append(f"<archive>: more than one top-level folder {sorted(roots)}")
	if version is None:
		findings.append("<archive>: no ps2-reforge-X.Y.Z folder")
		return findings

	seal_present = [p for p, (spec, _) in present.items() if spec.get("role") == "seal"]
	for spec in macos["entries"]:
		if spec["path"] in present:
			continue
		if spec.get("role") == "seal":
			if require_seal or seal_present:
				findings.append(f"{spec['path']!r}: the bundle seal is incomplete or missing")
			continue
		findings.append(f"{spec['path']!r}: required entry is missing")

	statement = statements.canonical_statement()
	min_os_tuple = macho.parse_version_text(min_os_text)
	file_bytes = {}
	for path, (spec, it) in sorted(present.items()):
		if it.is_dir or it.read is None:
			continue
		role = spec.get("role", "text")
		try:
			data = it.read()
		except (OSError, zipfile.BadZipFile, RuntimeError, NotImplementedError, EOFError, zlib.error) as err:
			findings.append(f"{path!r}: cannot read the entry: {err}")
			continue
		file_bytes[path] = data
		if role == "macho":
			try:
				info = macho.parse(data)
			except macho.MachOError as err:
				findings.append(f"{path!r}: {err}")
				continue
			for why in macho.problems(info, min_os_tuple, cpu=cpu):
				findings.append(f"{path!r}: {why}")
			continue
		for magic, label in EXEC_MAGICS:
			if data.startswith(magic):
				findings.append(f"{path!r}: {label} in a file that is not a listed executable")
		why = cc.magic_reason(data[:cc.HEAD_BYTES])
		if why:
			findings.append(f"{path!r}: {why} content")
		if role == "plist":
			findings.extend(f"{path!r}: {p}" for p in plist_problems(data, macos, version, min_os_text))
		elif role == "icns":
			findings.extend(f"{path!r}: {p}" for p in icns_problems(data))
		elif role == "seal":
			try:
				plistlib.loads(data)
			except PLIST_ERRORS as err:
				findings.append(f"{path!r}: the seal does not parse: {err}")
		elif role == "json":
			try:
				doc = json.loads(data.decode("utf-8"))
			except (UnicodeDecodeError, ValueError) as err:
				findings.append(f"{path!r}: not valid JSON: {err}")
			else:
				if not isinstance(doc, dict) or doc.get("bomFormat") != "CycloneDX":
					findings.append(f"{path!r}: not a CycloneDX document")
		elif role == "readme":
			findings.extend(f"{path!r}: {p}" for p in readme_problems(data, macos, statement, version))
	if "MANIFEST.json" in file_bytes:
		findings.extend(manifest_problems(file_bytes, present, version, min_os_text, arch))
	return findings


def readme_problems(data, macos, statement, version):
	try:
		text = data.decode("utf-8")
	except UnicodeDecodeError:
		return ["not UTF-8 text"]
	lower = text.lower()
	found = []
	for word in macos["readme_required"]:
		if word.lower() not in lower:
			found.append(f"README does not say {word!r}")
	for word in macos["readme_forbidden"]:
		if word.lower() in lower:
			found.append(f"README must not contain {word!r}")
	if not statements.contains_statement(text, statement):
		found.append("README does not hold the non-affiliation statement")
	if f"v{version}" not in text:
		found.append("README does not name the tag of this version")
	return found


def manifest_problems(file_bytes, present, version, min_os_text, arch):
	try:
		doc = json.loads(file_bytes["MANIFEST.json"].decode("utf-8"))
	except (UnicodeDecodeError, ValueError) as err:
		return [f"'MANIFEST.json': not valid JSON: {err}"]
	found = []
	want = {
		"schema_version": 1,
		"version": version,
		"minimum_macos": min_os_text,
		"signing": "ad hoc, not notarised",
		"target": f"{arch}-apple-darwin",
	}
	for key, value in want.items():
		if doc.get(key) != value:
			found.append(f"'MANIFEST.json': {key} is {doc.get(key)!r}, expected {value!r}")
	listed = doc.get("files")
	if not isinstance(listed, list):
		return found + ["'MANIFEST.json': no file list"]
	by_path = {}
	for entry in listed:
		if not isinstance(entry, dict) or not isinstance(entry.get("path"), str):
			found.append("'MANIFEST.json': a file entry is malformed")
			continue
		by_path[entry["path"]] = entry
	actual = {path for path, (spec, it) in present.items() if not it.is_dir and path != "MANIFEST.json"}
	for path in sorted(actual - set(by_path)):
		found.append(f"'MANIFEST.json': {path!r} is not listed")
	for path in sorted(set(by_path) - actual):
		found.append(f"'MANIFEST.json': lists {path!r}, which is not in the archive")
	for path in sorted(actual & set(by_path)):
		data = file_bytes.get(path)
		entry = by_path[path]
		if data is None:
			continue
		if entry.get("sha256") != hashlib.sha256(data).hexdigest() or entry.get("size") != len(data):
			found.append(f"'MANIFEST.json': the hash or size of {path!r} does not match")
		spec_mode = present[path][0]["mode"]
		if entry.get("mode") != oct(spec_mode):
			found.append(f"'MANIFEST.json': the mode of {path!r} is {entry.get('mode')!r}, expected {oct(spec_mode)}")
	return found


def check_target(target, allow, macos, min_os_text, cpu, require_seal, arch):
	target = pathlib.Path(target)
	if target.is_dir():
		return check_items(dir_items(target), allow, macos, min_os_text, cpu, require_seal, arch)
	if not target.is_file():
		return [f"{target}: not found"]
	try:
		zf, items = zip_items(target)
	except (zipfile.BadZipFile, OSError) as err:
		return [f"{target.name}: not a readable zip: {err}"]
	try:
		return check_items(items, allow, macos, min_os_text, cpu, require_seal, arch)
	finally:
		zf.close()


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("target")
	parser.add_argument("--arch", choices=["arm64", "x86_64"], default="arm64")
	parser.add_argument("--require-seal", action="store_true")
	parser.add_argument("--allowlist", type=pathlib.Path, default=HERE / "allowlist_macos.toml")
	parser.add_argument("--base-allowlist", type=pathlib.Path, default=HERE / "allowlist.toml")
	parser.add_argument("--target-file", type=pathlib.Path, default=macho.TARGET_FILE)
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	try:
		allow = cc.load_allowlist(args.base_allowlist)
		macos = cc.load_allowlist(args.allowlist)["macos"]
		min_os_text, _ = macho.deployment_target(args.target_file)
	except (OSError, tomllib.TOMLDecodeError, KeyError, macho.MachOError) as err:
		print(f"cannot read the allow-lists or the deployment target: {err}", file=sys.stderr)
		return 2
	cpu = macho.CPU_TYPE_ARM64 if args.arch == "arm64" else macho.CPU_TYPE_X86_64
	findings = check_target(args.target, allow, macos, min_os_text, cpu, args.require_seal, args.arch)
	for f in findings:
		print(f, file=sys.stderr)
	if not findings:
		print("check_content_macos: macOS archive check passed")
	return 1 if findings else 0


if __name__ == "__main__":
	sys.exit(main())
