"""Version agreement check (EPIC-017 D-5).

Exit 0 on pass, 1 on a failed check (one line per finding on stderr), 2 on a
usage error.
"""

import argparse
import pathlib
import re
import subprocess
import sys
import tomllib

TAG_RE = re.compile(r"^v(?P<version>[0-9]+\.[0-9]+\.[0-9]+)\Z")
COMMIT_LINK_RE = re.compile(r"\]\(https://github\.com/[^)\s]+/commit/[0-9a-f]{7,40}\)")


def workspace_version(root):
	data = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
	return data["workspace"]["package"]["version"]


def changelog_section(text, version):
	"""Return the body of `## [version] - date`, or None."""
	lines = text.splitlines()
	head = re.compile(r"^## \[" + re.escape(version) + r"\] - [0-9]{4}-[0-9]{2}-[0-9]{2}\s*$")
	for i, line in enumerate(lines):
		if head.match(line):
			body = []
			for rest in lines[i + 1:]:
				if rest.startswith("## "):
					break
				body.append(rest)
			return "\n".join(body)
	return None


def binary_version(path):
	try:
		out = subprocess.run([str(path), "--version"], capture_output=True, text=True, encoding="utf-8", timeout=30, check=False)
	except (OSError, subprocess.SubprocessError) as err:
		return None, f"cannot run {path}: {err}"
	return out.stdout.strip(), None


def check_binary(label, path, version):
	text, err = binary_version(path)
	if err:
		return [err]
	if not re.search(r"(?<![0-9.])" + re.escape(version) + r"(?![0-9.])", text):
		return [f"{label} --version printed {text!r}, expected {version}"]
	return []


def git_out(root, *args):
	res = subprocess.run(["git", *args], cwd=root, capture_output=True, text=True, encoding="utf-8", check=False)
	return res.returncode, res.stdout.strip(), res.stderr.strip()


def check_git(root, tag, main_ref):
	findings = []
	code, kind, err = git_out(root, "cat-file", "-t", f"refs/tags/{tag}")
	if code != 0:
		return [f"tag {tag} not found: {err}"]
	if kind != "tag":
		findings.append(f"tag {tag} is not annotated (object type is {kind})")
	code, _, err = git_out(root, "merge-base", "--is-ancestor", f"refs/tags/{tag}^{{commit}}", main_ref)
	if code == 1:
		findings.append(f"tag {tag} is not an ancestor of {main_ref}")
	elif code != 0:
		findings.append(f"cannot check ancestry against {main_ref}: {err}")
	return findings


def run_checks(root, tag, binary=None, app=None, git_checks=False, main_ref="origin/main"):
	m = TAG_RE.match(tag)
	if not m:
		return [f"tag {tag!r} does not match vX.Y.Z (no pre-release part)"]
	version = m.group("version")
	findings = []
	try:
		ws = workspace_version(root)
	except (OSError, KeyError, tomllib.TOMLDecodeError) as err:
		findings.append(f"cannot read the workspace version from Cargo.toml: {err}")
	else:
		if ws != version:
			findings.append(f"version mismatch: tag says {version}, Cargo.toml workspace version is {ws}")
	try:
		changelog = (root / "CHANGELOG.md").read_text(encoding="utf-8")
	except OSError as err:
		changelog = None
		findings.append(f"cannot read CHANGELOG.md: {err}")
	if changelog is not None:
		if not re.search(r"^## \[Unreleased\]\s*$", changelog, re.M):
			findings.append("CHANGELOG.md has no [Unreleased] section")
		body = changelog_section(changelog, version)
		if body is None:
			findings.append(f"CHANGELOG.md has no '## [{version}] - YYYY-MM-DD' section")
		elif not COMMIT_LINK_RE.search(body):
			findings.append(f"CHANGELOG.md section [{version}] lists no linked commit")
	if binary:
		findings += check_binary("reforgeon", binary, version)
	if app:
		findings += check_binary("reforgeon-app", app, version)
	if git_checks:
		findings += check_git(root, tag, main_ref)
	return findings


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("--tag", required=True)
	parser.add_argument("--bin", type=pathlib.Path)
	parser.add_argument("--app", type=pathlib.Path)
	parser.add_argument("--git-checks", action="store_true")
	parser.add_argument("--root", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parent.parent.parent)
	parser.add_argument("--main-ref", default="origin/main")
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	findings = run_checks(args.root, args.tag, args.bin, args.app, args.git_checks, args.main_ref)
	for f in findings:
		print(f, file=sys.stderr)
	if not findings:
		print(f"check_version: {args.tag} agrees")
	return 1 if findings else 0


if __name__ == "__main__":
	sys.exit(main())
