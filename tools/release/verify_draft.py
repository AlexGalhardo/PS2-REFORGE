"""Check the result of `gh release view --json tagName,isDraft,assets` (EPIC-017 D-13).

verify_draft.py <view.json> --tag vX.Y.Z --asset NAME [--asset NAME ...] [--version X.Y.Z]

The release must exist as a draft for exactly this tag with exactly the
expected assets, all uploaded. With --version the expected list itself is
checked too (EPIC-024 TASK-465): it must be the six archives of
tools/release/targets.toml for that version plus SBOM.cdx.json,
RELEASE_NOTES.md and SHA256SUMS, each once. Exit 0 on pass, 1 on findings,
2 on a usage error.
"""

import argparse
import json
import pathlib
import re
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


def main(argv=None):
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
