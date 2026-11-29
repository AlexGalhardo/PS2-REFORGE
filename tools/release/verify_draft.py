"""Check the result of `gh release view --json tagName,isDraft,assets` (EPIC-017 D-13).

verify_draft.py <view.json> --tag vX.Y.Z --asset NAME [--asset NAME ...] [--version X.Y.Z]
verify_draft.py stage --version X.Y.Z --incoming DIR --out DIR --expect TARGET=SHA256 ... [--expect-file TARGET/NAME=SHA256 ...] [--subjects-out FILE]

The release must exist as a draft for exactly this tag with exactly the
expected assets, all uploaded. With --version the expected list itself is
checked too (EPIC-024 TASK-465): it must be the six archives of
tools/release/targets.toml for that version plus SBOM.cdx.json,
RELEASE_NOTES.md and SHA256SUMS, each once. Exit 0 on pass, 1 on findings,
2 on a usage error.

`stage` (EPIC-024 TASK-465): DIR/<target> holds the artefact of one build job. Each folder
must hold exactly the files that job uploads, all regular files (no link, no subfolder),
and its checksum file must list exactly the expected names, once each, and match. The
archive and every other copied file (the SBOM of Windows x64) must also match the SHA-256
that its build job gave as an output (--expect, --expect-file), which is not read from the
artefact. Only when every folder passed, the files are copied by the names of targets.toml
into a new or empty --out folder, never over an existing file, and each copy is checked
against the same digest again; on any difference the copied files are removed and the
command fails.
"""

import argparse
import hashlib
import json
import os
import pathlib
import re
import stat
import sys
import tomllib

HERE = pathlib.Path(__file__).resolve().parent
FIXED_ASSETS = ("SBOM.cdx.json", "RELEASE_NOTES.md", "SHA256SUMS")
VERSION_RE = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+\Z")


def required_assets(version):
	spec = tomllib.loads((HERE / "targets.toml").read_text(encoding="utf-8"))["targets"]
	return [t["asset"].format(version=version) for t in spec.values()] + list(FIXED_ASSETS)


def check_expected(expected, version):
	"""Findings on the expected list itself, against the six archives of `version`."""
	findings = []
	for name in sorted({n for n in expected if expected.count(n) > 1}):
		findings.append(f"the expected list names {name} twice")
	required = required_assets(version)
	for name in required:
		if name not in expected:
			findings.append(f"the expected list lacks {name}")
	for name in expected:
		if name not in required:
			findings.append(f"the expected list has {name}, which is not an asset of version {version}")
	return findings


def verify(view, tag, expected, version=None):
	findings = []
	if version is not None:
		if tag != f"v{version}":
			findings.append(f"the version {version} is not the tag {tag!r}")
		findings += check_expected(list(expected), version)
	if not isinstance(view, dict):
		return ["release view is not a JSON object"]
	if view.get("isDraft") is not True:
		findings.append("the release is not a draft")
	if view.get("tagName") != tag:
		findings.append(f"the release tag is {view.get('tagName')!r}, expected {tag!r}")
	assets = view.get("assets")
	if not isinstance(assets, list):
		return findings + ["the release view lists no assets array"]
	names = [a.get("name") for a in assets if isinstance(a, dict)]
	if len(names) != len(set(names)):
		findings.append("an asset name is listed twice")
	for missing in sorted(set(expected) - set(names)):
		findings.append(f"asset {missing} is missing")
	for extra in sorted(set(names) - set(expected)):
		findings.append(f"unexpected asset {extra}")
	for a in assets:
		if isinstance(a, dict) and a.get("state") not in (None, "uploaded"):
			findings.append(f"asset {a.get('name')} is in state {a.get('state')!r}")
		if isinstance(a, dict) and a.get("size") == 0:
			findings.append(f"asset {a.get('name')} is empty")
	return findings


CHECKSUM_LINE_RE = re.compile(r"^([0-9a-f]{64})  ([A-Za-z0-9._-]+)\Z")
SHA_RE = re.compile(r"^[0-9a-f]{64}\Z")
# What each build job really uploads besides its archive and its checksum file (release.yml): the
# Windows x64 job uploads its whole dist/, with the SBOM and the licence texts.
UPLOADED_EXTRA = {"windows-x64": ("SBOM.cdx.json", "THIRD_PARTY_LICENSES.txt")}
# What is listed in its checksum file, and copied into the release folder, besides the archive.
COPIED_EXTRA = {"windows-x64": ("SBOM.cdx.json",)}
CHUNK = 1 << 20


def entry_kind(entry):
	"""`file`, `link`, `folder` or `special`, without following a link."""
	if entry.is_symlink():
		return "link"
	try:
		info = entry.stat(follow_symlinks=False)
	except OSError:
		return "special"
	if getattr(info, "st_file_attributes", 0) & 0x400:  # a Windows reparse point (a junction, for one)
		return "link"
	if stat.S_ISDIR(info.st_mode):
		return "folder"
	return "file" if stat.S_ISREG(info.st_mode) else "special"


def sha256_file(path):
	digest = hashlib.sha256()
	with open(path, "rb") as fh:
		while chunk := fh.read(CHUNK):
			digest.update(chunk)
	return digest.hexdigest()


def target_layout(target, spec, version):
	archive = spec["asset"].format(version=version)
	sums = "build.sha256" if target == "windows-x64" else f"build-{target}.sha256"
	copied = [archive, *COPIED_EXTRA.get(target, ())]
	uploaded = {archive, sums, *UPLOADED_EXTRA.get(target, ())}
	return archive, sums, copied, uploaded


def check_folder(folder, target, sums, copied, uploaded):
	findings = []
	present = {}
	with os.scandir(folder) as it:
		for entry in it:
			present[entry.name] = entry_kind(entry)
	for name, kind in sorted(present.items()):
		if kind == "link":
			findings.append(f"{target}: {name} is a link")
		elif kind == "folder":
			findings.append(f"{target}: {name} is a folder")
		elif kind != "file":
			findings.append(f"{target}: {name} is not a regular file")
		if name not in uploaded:
			findings.append(f"{target}: unexpected file {name}")
	for name in sorted(uploaded - set(present)):
		findings.append(f"{target}: {name} is missing")
	if findings:
		return findings
	try:
		text = (pathlib.Path(folder) / sums).read_bytes().decode("utf-8")
	except (OSError, UnicodeDecodeError) as err:
		return [f"{target}: cannot read {sums}: {err}"]
	listed = {}
	lines = text.split("\n")
	if lines and lines[-1] == "":
		lines.pop()
	for no, line in enumerate(lines, 1):
		m = CHECKSUM_LINE_RE.match(line)
		if not m:
			findings.append(f"{target}: {sums} line {no} is not '<sha256>  <name>' with a plain name")
		elif m.group(2) in listed:
			findings.append(f"{target}: {sums} names {m.group(2)} twice")
		else:
			listed[m.group(2)] = m.group(1)
	if findings:
		return findings
	for name in sorted(set(copied) - set(listed)):
		findings.append(f"{target}: {sums} does not list {name}")
	for name in sorted(set(listed) - set(copied)):
		findings.append(f"{target}: {sums} lists {name}, which is not an expected file")
	if findings:
		return findings
	for name, digest in listed.items():
		if sha256_file(pathlib.Path(folder) / name) != digest:
			findings.append(f"{target}: {name} does not match its checksum file")
	return findings


def check_destination(out):
	out = pathlib.Path(out)
	if not out.exists() and not out.is_symlink():
		return []
	if out.is_symlink() or not out.is_dir():
		return [f"the release folder {out} is not a folder"]
	with os.scandir(out) as it:
		if any(True for _ in it):
			return [f"the release folder {out} is not empty"]
	return []


def load_targets():
	return tomllib.loads((HERE / "targets.toml").read_text(encoding="utf-8"))["targets"]


def required_file_digests(target, copied, archive):
	"""The copied files whose digest must be given as --expect-file: every one but the archive."""
	return [name for name in copied if name != archive]


def copy_file(src, dst):
	"""Copy by exact name, never over an existing file (a test seam: tests change the file here)."""
	with open(src, "rb") as fh, open(dst, "xb") as out:
		while chunk := fh.read(CHUNK):
			out.write(chunk)


def stage(incoming, out, version, expected, expected_files):
	"""Check the six artefact folders, then copy the files by exact name into a new folder.

	`expected` is TARGET -> the SHA-256 of its archive and `expected_files` is "TARGET/NAME" -> the
	SHA-256 of every other copied file; both come from the job outputs, never from an artefact.
	Returns (findings, subjects). Nothing is copied unless every check passed, a name that comes
	from an artefact is never used (the names come from targets.toml), and each copy is checked
	again against the same digest, so a file that changed in between fails the stage and the files
	already copied are removed.
	"""
	if not VERSION_RE.match(version):
		return ["the version is not X.Y.Z"], []
	spec = load_targets()
	incoming, out = pathlib.Path(incoming), pathlib.Path(out)
	findings = []
	for target in sorted(set(expected) - set(spec)):
		findings.append(f"unknown target {target} in the job outputs")
	layouts = {t: target_layout(t, s, version) for t, s in spec.items()}
	known = {f"{t}/{n}" for t, (archive, _, copied, _) in layouts.items() for n in required_file_digests(t, copied, archive)}
	for key in sorted(set(expected_files) - known):
		findings.append(f"unknown file {key} in the job outputs")
	if not incoming.is_dir() or incoming.is_symlink():
		return findings + [f"the incoming folder {incoming} is missing or is a link"], []
	with os.scandir(incoming) as it:
		entries = {e.name: entry_kind(e) for e in it}
	for name in sorted(set(entries) - set(spec)):
		findings.append(f"unexpected entry {name} in the incoming folder")
	plan = []
	for target in spec:
		archive, sums, copied, uploaded = layouts[target]
		kind = entries.get(target)
		if kind is None:
			findings.append(f"the folder {target} is missing")
			continue
		if kind != "folder":
			findings.append(f"{target} is a {kind}, not a folder")
			continue
		folder_findings = check_folder(incoming / target, target, sums, copied, uploaded)
		findings += folder_findings
		files = []
		for name in copied:
			digest = expected.get(target) if name == archive else expected_files.get(f"{target}/{name}")
			if digest is None:
				findings.append(f"{target}: no SHA-256 from the job" + ("" if name == archive else f" for {name}"))
			elif not SHA_RE.match(digest):
				findings.append(f"{target}: the job output" + ("" if name == archive else f" for {name}") + " is not a SHA-256")
			elif not folder_findings and sha256_file(incoming / target / name) != digest:
				findings.append(f"{target}: {name} is not the SHA-256 that the job gave")
			files.append((name, digest))
		plan.append((target, archive, files))
	findings += check_destination(out)
	if findings:
		return findings, []
	out.mkdir(parents=True, exist_ok=True)
	made = []

	def undo(finding):
		for path in made:
			path.unlink(missing_ok=True)
		return [finding], []

	for target, archive, files in plan:
		for name, digest in files:
			made.append(out / name)
			try:
				copy_file(incoming / target / name, out / name)
			except FileExistsError:
				made.pop()  # the file that was already there is not ours to remove
				return undo(f"{name} already exists in the release folder")
			except OSError as err:
				return undo(f"{name} could not be copied: {err}")
			if sha256_file(out / name) != digest:
				return undo(f"{target}: {name} changed between the check and the copy")
	return [], [str(out / archive) for _, archive, _ in plan]


def stage_main(argv):
	parser = argparse.ArgumentParser(prog="verify_draft.py stage", description="Check the artefact folders of the six build jobs and copy their files by exact name")
	parser.add_argument("--version", required=True)
	parser.add_argument("--incoming", required=True, type=pathlib.Path)
	parser.add_argument("--out", required=True, type=pathlib.Path)
	parser.add_argument("--subjects-out", type=pathlib.Path, help="write the exact paths of the six archives, one per line")
	parser.add_argument("--expect", action="append", required=True, metavar="TARGET=SHA256", help="the SHA-256 that the build job of TARGET gave for its archive")
	parser.add_argument("--expect-file", action="append", default=[], metavar="TARGET/NAME=SHA256", help="the SHA-256 that the build job gave for another copied file (the SBOM of Windows x64)")
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	expected, expected_files = {}, {}
	for item in args.expect:
		target, sep, digest = item.partition("=")
		if not sep or not target or target in expected:
			print(f"verify_draft: bad or repeated --expect {item[:40]!r}", file=sys.stderr)
			return 2
		expected[target] = digest
	for item in args.expect_file:
		key, sep, digest = item.partition("=")
		if not sep or "/" not in key or key in expected_files:
			print(f"verify_draft: bad or repeated --expect-file {item[:60]!r}", file=sys.stderr)
			return 2
		expected_files[key] = digest
	findings, subjects = stage(args.incoming, args.out, args.version, expected, expected_files)
	for f in findings:
		print(f, file=sys.stderr)
	if findings:
		return 1
	if args.subjects_out:
		args.subjects_out.write_text("\n".join(subjects) + "\n", encoding="utf-8", newline="\n")
	print(f"verify_draft: staged {len(subjects)} archives into {args.out}")
	return 0


def main(argv=None):
	if argv is None:
		argv = sys.argv[1:]
	if argv and argv[0] == "stage":
		return stage_main(argv[1:])
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("view", type=pathlib.Path)
	parser.add_argument("--tag", required=True)
	parser.add_argument("--asset", action="append", required=True, dest="assets")
	parser.add_argument("--version", help="check the expected list against the six archives of this version")
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	if args.version is not None and not VERSION_RE.match(args.version):
		print("verify_draft: --version is not X.Y.Z", file=sys.stderr)
		return 2
	try:
		view = json.loads(args.view.read_text(encoding="utf-8"))
	except (OSError, json.JSONDecodeError) as err:
		print(f"verify_draft: cannot read the release view: {err}", file=sys.stderr)
		return 1
	findings = verify(view, args.tag, args.assets, args.version)
	for f in findings:
		print(f, file=sys.stderr)
	if not findings:
		print(f"verify_draft: {args.tag} is a draft with {len(args.assets)} assets")
	return 1 if findings else 0


if __name__ == "__main__":
	sys.exit(main())
