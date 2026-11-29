"""Content check of the flat portable archives (EPIC-024 TASK-462).

check_content_portable.py <archive-or-staged-folder> --target windows-arm64|linux-x64|linux-arm64

Allow-list first and fail closed, like check_content.py (whose name, deny and
magic-number functions and limits it reuses) and check_content_macos.py (whose
readers it reuses). The file list, the programs and the modes of each target
come from tools/release/targets.toml. Nothing is extracted or run. On top of
the Windows check it verifies: the CPU and kind of both programs (PE for
Windows, ELF for Linux), exact modes and a plain owner in a tar, no link of
any kind, MANIFEST.json hashes and modes, and the words of the README
(experimental, untested on real hardware, and what the engine does). Exit 0
on pass, 1 on findings (one line each on stderr), 2 on a usage error.
"""

import argparse
import gzip
import hashlib
import importlib.util
import json
import pathlib
import re
import stat
import sys
import tarfile
import tomllib
import zipfile
import zlib

HERE = pathlib.Path(__file__).resolve().parent
CHUNK = 1 << 16


def _load(name):
	spec = importlib.util.spec_from_file_location(f"release_{name}", HERE / f"{name}.py")
	module = importlib.util.module_from_spec(spec)
	sys.modules[spec.name] = module
	spec.loader.exec_module(module)
	return module


cc = _load("check_content")
ccm = _load("check_content_macos")
ef = _load("exe_formats")
statements = _load("check_statements")


def tar_items(path, max_total):
	"""Items of a tar.gz; the decompressed stream is counted and capped first."""
	total = 0
	try:
		with gzip.open(path, "rb") as fh:
			while True:
				chunk = fh.read(CHUNK)
				if not chunk:
					break
				total += len(chunk)
				if total > max_total + (1 << 20):
					return None, [], ["<archive>: the decompressed stream exceeds the total cap"], total
	except (OSError, EOFError, zlib.error) as err:
		return None, [], [f"{pathlib.Path(path).name}: not a readable gzip file: {err}"], 0
	try:
		tf = tarfile.open(path, mode="r:gz")
		members = tf.getmembers()
	except (tarfile.TarError, OSError, EOFError, zlib.error) as err:
		return None, [], [f"{pathlib.Path(path).name}: not a readable tar: {err}"], total
	items = []
	for m in members:
		def read(m=m):
			fh = tf.extractfile(m)
			return fh.read() if fh is not None else b""

		item = ccm.Item(
			m.name + ("/" if m.isdir() and not m.name.endswith("/") else ""),
			is_dir=m.isdir(),
			is_link=not (m.isdir() or m.isreg()),
			mode=stat.S_IMODE(m.mode),
			size=m.size,
			csize=m.size,
			read=read if m.isreg() else None,
		)
		item.owner = (m.uid, m.gid, m.uname, m.gname)
		items.append(item)
	return tf, items, [], total


def readme_problems(data, words, forbidden, statement, version):
	try:
		text = data.decode("utf-8")
	except UnicodeDecodeError:
		return ["not UTF-8 text"]
	lower = text.lower()
	found = [f"README does not say {w!r}" for w in words if w.lower() not in lower]
	found += [f"README must not contain {w!r}" for w in forbidden if w.lower() in lower]
	if not statements.contains_statement(text, statement):
		found.append("README does not hold the non-affiliation statement")
	if f"v{version}" not in text:
		found.append("README does not name the tag of this version")
	return found


def check_items(items, allow, spec, target, name, extra_findings=()):
	limits = allow["limits"]
	deny = allow["deny"]
	findings = list(extra_findings)
	portable = spec["portable"]
	root_re = re.compile(portable["root_pattern"])
	executables = list(target["executables"])
	files = set(executables) | {target["readme"]} | set(portable["common_files"])
	lower_files = {f.lower(): f for f in files}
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

	seen = {}
	roots = set()
	present = {}
	version = None
	for it in items:
		label = it.name
		problems = cc.name_problems(label)
		findings.extend(f"{label!r}: {p}" for p in problems)
		key = cc.canonical(label)
		if key in seen:
			findings.append(f"{label!r}: duplicate of {seen[key]!r} (case or Unicode normalisation)")
		seen[key] = label
		if it.is_link:
			findings.append(f"{label!r}: symbolic link, hard link or special file")
		if it.encrypted:
			findings.append(f"{label!r}: encrypted entry")
		owner = getattr(it, "owner", None)
		if owner is not None and owner != (0, 0, "", ""):
			findings.append(f"{label!r}: owner {owner!r}, expected 0, 0 and no names")
		size = max(it.size, measured.get(id(it), 0))
		if size > limits["max_file_bytes"]:
			findings.append(f"{label!r}: {size} bytes exceed the per-file cap")
		if size >= limits["ratio_min_bytes"] and (it.csize == 0 or size / it.csize > limits["max_ratio"]):
			findings.append(f"{label!r}: compression ratio above {limits['max_ratio']}")
		reason = cc.deny_reason(label, deny)
		if reason:
			findings.append(f"{label!r}: {reason}")
		if problems:
			continue
		parts = label.rstrip("/").split("/")
		roots.add(parts[0].lower())
		if not root_re.match(parts[0]):
			findings.append(f"{label!r}: top-level folder is not reforgeon-X.Y.Z")
			continue
		version = parts[0][len("reforgeon-"):]
		if len(parts) == 1:
			if not it.is_dir:
				findings.append(f"{label!r}: the top level must be a folder")
			elif it.mode is not None and it.mode != 0o755:
				findings.append(f"{label!r}: mode {oct(it.mode)}, expected 0o755")
			continue
		if len(parts) != 2 or it.is_dir:
			findings.append(f"{label!r}: not on the allow-list")
			continue
		wanted = lower_files.get(parts[1].lower())
		if wanted is None:
			findings.append(f"{label!r}: not on the allow-list")
			continue
		if parts[1] != wanted:
			findings.append(f"{label!r}: the name differs in case from {wanted!r}")
			continue
		want_mode = 0o755 if (target["os"] == "linux" and wanted in executables) else 0o644
		if it.mode is not None and it.mode != want_mode:
			findings.append(f"{label!r}: mode {oct(it.mode)}, expected {oct(want_mode)}")
		present[wanted] = it
	if len(roots) > 1:
		findings.append(f"<archive>: more than one top-level folder {sorted(roots)}")
	if version is None:
		findings.append("<archive>: no reforgeon-X.Y.Z folder")
		return findings
	for f in sorted(files - set(present)):
		findings.append(f"{f!r}: required entry is missing")

	statement = statements.canonical_statement()
	contents = {}
	for fname, it in sorted(present.items()):
		if it.read is None:
			continue
		try:
			data = it.read()
		except (OSError, zipfile.BadZipFile, RuntimeError, NotImplementedError, EOFError, zlib.error, tarfile.TarError) as err:
			findings.append(f"{fname!r}: cannot read the entry: {err}")
			continue
		contents[fname] = data
		if fname in executables:
			try:
				image = ef.parse_pe(data) if target["exe_kind"] == "pe" else ef.parse_elf(data)
			except ef.FormatError as err:
				findings.append(f"{fname!r}: {err}")
				continue
			if image.cpu != target["cpu"]:
				findings.append(f"{fname!r}: built for {image.cpu}, the target is {target['cpu']}")
			if target["exe_kind"] == "pe":
				want = "gui" if fname in cc.GUI_PROGRAMS else "console"
				if image.detail != want:
					findings.append(f"{fname!r}: subsystem is {image.detail}, expected {want}")
			continue
		for magic, label in ccm.EXEC_MAGICS:
			if data.startswith(magic):
				findings.append(f"{fname!r}: {label} in a file that is not a listed executable")
		why = cc.magic_reason(data[:cc.HEAD_BYTES])
		if why:
			findings.append(f"{fname!r}: {why} content")
		if fname == target["readme"]:
			findings.extend(
				f"{fname!r}: {p}"
				for p in readme_problems(data, portable["readme_required"], portable["readme_forbidden"], statement, version)
			)
		elif fname == "SBOM.cdx.json":
			try:
				doc = json.loads(data.decode("utf-8"))
			except (UnicodeDecodeError, ValueError) as err:
				findings.append(f"{fname!r}: not valid JSON: {err}")
			else:
				if not isinstance(doc, dict) or doc.get("bomFormat") != "CycloneDX":
					findings.append(f"{fname!r}: not a CycloneDX document")
	if "MANIFEST.json" in contents:
		findings.extend(manifest_problems(contents, present, target, executables, version))
	return findings


def manifest_problems(contents, present, target, executables, version):
	try:
		doc = json.loads(contents["MANIFEST.json"].decode("utf-8"))
	except (UnicodeDecodeError, ValueError) as err:
		return [f"'MANIFEST.json': not valid JSON: {err}"]
	found = []
	for key, value in {"schema_version": 1, "version": version, "target": target["triple"], "signing": "unsigned"}.items():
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
	actual = {f for f in present if f != "MANIFEST.json"}
	for path in sorted(actual - set(by_path)):
		found.append(f"'MANIFEST.json': {path!r} is not listed")
	for path in sorted(set(by_path) - actual):
		found.append(f"'MANIFEST.json': lists {path!r}, which is not in the archive")
	for path in sorted(actual & set(by_path)):
		data = contents.get(path)
		entry = by_path[path]
		if data is None:
			continue
		if entry.get("sha256") != hashlib.sha256(data).hexdigest() or entry.get("size") != len(data):
			found.append(f"'MANIFEST.json': the hash or size of {path!r} does not match")
		want = 0o755 if (target["os"] == "linux" and path in executables) else 0o644
		if entry.get("mode") != oct(want):
			found.append(f"'MANIFEST.json': the mode of {path!r} is {entry.get('mode')!r}, expected {oct(want)}")
	return found


def check_target(path, allow, spec, target, name):
	path = pathlib.Path(path)
	if path.is_dir():
		return ccm_check(ccm.dir_items(path), allow, spec, target, name)
	if not path.is_file():
		return [f"{path}: not found"]
	if target["format"] == "zip":
		try:
			zf, items = ccm.zip_items(path)
		except (zipfile.BadZipFile, OSError) as err:
			return [f"{path.name}: not a readable zip: {err}"]
		try:
			return ccm_check(items, allow, spec, target, name)
		finally:
			zf.close()
	tf, items, early, total = tar_items(path, allow["limits"]["max_total_bytes"])
	if tf is None:
		return early
	try:
		extra = []
		size = path.stat().st_size
		if total >= allow["limits"]["ratio_min_bytes"] and (size == 0 or total / size > allow["limits"]["max_ratio"]):
			extra.append(f"<archive>: compression ratio above {allow['limits']['max_ratio']}")
		return check_items(items, allow, spec, target, name, extra)
	finally:
		tf.close()


def ccm_check(items, allow, spec, target, name):
	return check_items(items, allow, spec, target, name)


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("target_path")
	parser.add_argument("--target", required=True)
	parser.add_argument("--targets", type=pathlib.Path, default=HERE / "targets.toml")
	parser.add_argument("--base-allowlist", type=pathlib.Path, default=HERE / "allowlist.toml")
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	try:
		allow = cc.load_allowlist(args.base_allowlist)
		spec = cc.load_allowlist(args.targets)
		target = spec["targets"][args.target]
		if target.get("packager") != "package_portable.py":
			raise KeyError(f"{args.target} is not a package_portable.py target")
	except (OSError, tomllib.TOMLDecodeError, KeyError) as err:
		print(f"cannot read the allow-lists or the target: {err}", file=sys.stderr)
		return 2
	findings = check_target(args.target_path, allow, spec, target, args.target)
	for f in findings:
		print(f, file=sys.stderr)
	if not findings:
		print(f"check_content_portable: {args.target} archive check passed")
	return 1 if findings else 0


if __name__ == "__main__":
	sys.exit(main())
