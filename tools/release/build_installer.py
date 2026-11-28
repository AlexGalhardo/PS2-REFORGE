"""Per-user installer build (EPIC-017 TASK-324, ADR-0011, D-15).

build_installer.py plan  --zip dist/ps2-reforge-X.Y.Z-windows-x64-portable.zip --work DIR
                         [--inno-installer FILE]
build_installer.py build --zip ... --work DIR --out dist-installer/ [--inno-installer FILE]

`plan` is safe anywhere and executes nothing: it checks the portable zip
(check_content.py), writes the payload into DIR, checks the payload tree again,
verifies a given Inno Setup download against the pinned size and SHA-256 and
prints the commands that `build` would run. `build` additionally downloads the
pinned Inno Setup installer (verified before use, never a floating URL),
installs the compiler per user into DIR and compiles
installer/ps2-reforge.iss. Because it runs a downloaded installer and a
compiler, `build` refuses to run unless GITHUB_ACTIONS=true (the disposable
GitHub runner); it has never been run by the author of this file.

An installer built here is NOT a release asset: nothing in release.yml uses it
(a workflow lint rule enforces that) until the manual test of TASK-326 and an
owner decision. Exit 0 on success, 1 on a refused input or failed step, 2 on a
usage error.
"""

import argparse
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tomllib
import urllib.parse
import urllib.request
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
INSTALLER_DIR = HERE / "installer"
SCRIPT = INSTALLER_DIR / "ps2-reforge.iss"
PIN_FILE = INSTALLER_DIR / "inno-pin.toml"
ZIP_RE = re.compile(r"^ps2-reforge-([0-9]+\.[0-9]+\.[0-9]+)-windows-x64-portable\.zip\Z")
CHUNK = 1 << 16
MAX_FILE_BYTES = 536870912
# Flags for an unattended per-user install, also used by the manual test (TASK-326).
SILENT_FLAGS = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER", "/SP-"]


class InstallerError(Exception):
	pass


def load_pin(path=PIN_FILE):
	data = tomllib.loads(pathlib.Path(path).read_text(encoding="utf-8"))
	pin = data["inno_setup"]
	for key in ("version", "file", "url", "size", "sha256", "allowed_hosts"):
		if key not in pin:
			raise InstallerError(f"the pin file lacks {key}")
	if not re.fullmatch(r"[0-9a-f]{64}", pin["sha256"]) or not isinstance(pin["size"], int) or pin["size"] <= 0:
		raise InstallerError("the pin file holds a malformed size or SHA-256")
	parsed = urllib.parse.urlsplit(pin["url"])
	if parsed.scheme != "https" or parsed.hostname not in pin["allowed_hosts"] or parsed.query or parsed.fragment:
		raise InstallerError("the pinned URL is not a plain https URL on an allowed host")
	if pathlib.PurePosixPath(parsed.path).name != pin["file"] or pin["version"] not in pin["file"]:
		raise InstallerError("the pinned URL, file name and version disagree")
	return pin, data["app"]["app_id"]


def sha256_file(path):
	digest = hashlib.sha256()
	with open(path, "rb") as fh:
		while chunk := fh.read(CHUNK):
			digest.update(chunk)
	return digest.hexdigest()


def verify_inno_file(path, pin):
	"""The downloaded compiler installer must match the pinned size and SHA-256 exactly."""
	path = pathlib.Path(path)
	if not path.is_file() or path.is_symlink():
		raise InstallerError(f"{path.name} is not a regular file")
	size = path.stat().st_size
	if size != pin["size"]:
		raise InstallerError(f"{path.name} is {size} bytes, the pin says {pin['size']}")
	if sha256_file(path) != pin["sha256"]:
		raise InstallerError(f"{path.name} does not match the pinned SHA-256")


def default_opener(url):
	"""Streams the response of an https URL; the redirect target host is checked by the caller."""
	req = urllib.request.Request(url, headers={"User-Agent": "ps2-reforge-release-tools"})
	resp = urllib.request.urlopen(req, timeout=120)  # noqa: S310 - https only, host checked below
	return resp.geturl(), resp


def fetch_inno(dest_dir, pin, opener=default_opener):
	"""Download the pinned installer; the file exists afterwards only if it verified."""
	dest_dir = pathlib.Path(dest_dir)
	dest_dir.mkdir(parents=True, exist_ok=True)
	final = dest_dir / pin["file"]
	part = dest_dir / (pin["file"] + ".part")
	for p in (final, part):
		if p.exists():
			p.unlink()
	final_url, stream = opener(pin["url"])
	parsed = urllib.parse.urlsplit(final_url)
	if parsed.scheme != "https" or parsed.hostname not in pin["allowed_hosts"]:
		raise InstallerError("the download was redirected to a host that is not allowed")
	total = 0
	digest = hashlib.sha256()
	try:
		with open(part, "wb") as out, stream:
			while True:
				chunk = stream.read(CHUNK)
				if not chunk:
					break
				total += len(chunk)
				if total > pin["size"]:
					raise InstallerError("the download is larger than the pinned size")
				digest.update(chunk)
				out.write(chunk)
		if total != pin["size"]:
			raise InstallerError(f"the download is {total} bytes, the pin says {pin['size']}")
		if digest.hexdigest() != pin["sha256"]:
			raise InstallerError("the download does not match the pinned SHA-256")
	except BaseException:
		if part.exists():
			part.unlink()
		raise
	os.replace(part, final)
	return final


def run_check_content(target):
	res = subprocess.run(
		[sys.executable, "-I", str(HERE / "check_content.py"), str(target)],
		capture_output=True, text=True, encoding="utf-8", check=False,
	)
	if res.returncode != 0:
		raise InstallerError("content check failed:\n" + res.stderr.strip())


def portable_files():
	data = tomllib.loads((HERE / "allowlist.toml").read_text(encoding="utf-8"))
	return list(data["portable"]["files"])


def extract_payload(zip_path, work):
	"""Check the portable zip, then write exactly its layout to work/payload/ps2-reforge-X.Y.Z/.

	Members are validated names written one by one; nothing is extracted by name from the zip
	beyond the fixed allow-list, and the payload tree is checked again afterwards.
	"""
	zip_path = pathlib.Path(zip_path)
	m = ZIP_RE.match(zip_path.name)
	if not m:
		raise InstallerError(f"{zip_path.name} is not ps2-reforge-X.Y.Z-windows-x64-portable.zip")
	version = m.group(1)
	run_check_content(zip_path)
	root = f"ps2-reforge-{version}"
	wanted = set(portable_files())
	payload_parent = pathlib.Path(work) / "payload"
	if payload_parent.exists():
		shutil.rmtree(payload_parent)
	top = payload_parent / root
	top.mkdir(parents=True)
	seen = set()
	with zipfile.ZipFile(zip_path) as zf:
		for info in zf.infolist():
			if info.is_dir():
				continue
			prefix = root + "/"
			name = info.filename[len(prefix):] if info.filename.startswith(prefix) else None
			if name not in wanted or name in seen:
				raise InstallerError(f"unexpected or repeated entry {info.filename!r}")
			seen.add(name)
			written = 0
			with zf.open(info) as src, open(top / name, "xb") as dst:
				while chunk := src.read(CHUNK):
					written += len(chunk)
					if written > MAX_FILE_BYTES:
						raise InstallerError(f"{name} expands beyond the cap")
					dst.write(chunk)
	if seen != wanted:
		raise InstallerError(f"the archive lacks {sorted(wanted - seen)}: the installer payload equals the full portable layout")
	check_manifest(top, version)
	run_check_content(payload_parent)
	return top, version


def check_manifest(top, version):
	manifest = json.loads((top / "MANIFEST.json").read_text(encoding="utf-8"))
	if manifest.get("version") != version:
		raise InstallerError("MANIFEST.json names another version than the archive")
	listed = {e["path"]: e for e in manifest.get("files", [])}
	for name in portable_files():
		if name == "MANIFEST.json":
			continue
		entry = listed.get(name)
		if not entry or entry["sha256"] != sha256_file(top / name) or entry["size"] != (top / name).stat().st_size:
			raise InstallerError(f"{name} does not match MANIFEST.json")


def iscc_command(iscc, version, payload_dir, out_dir, script=SCRIPT):
	"""The compiler command as a list; nothing goes through a shell."""
	if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
		raise InstallerError("bad version")
	return [
		str(iscc), "/Q",
		f"/DAppVersion={version}",
		f"/DPayloadDir={payload_dir}",
		f"/DOutputDir={out_dir}",
		str(script),
	]


def inno_install_command(installer, dest, log):
	"""Per-user silent install of the compiler (runner only)."""
	return [str(installer), *SILENT_FLAGS, f"/DIR={dest}", f"/LOG={log}"]


def setup_install_command(setup, dest, log):
	"""Silent per-user install of the built PS2-REFORGE installer, for tests."""
	return [str(setup), *SILENT_FLAGS, f"/DIR={dest}", f"/LOG={log}"]


def require_runner(env=None):
	env = os.environ if env is None else env
	if env.get("GITHUB_ACTIONS") != "true":
		raise InstallerError("refusing to run a downloaded installer or compiler outside the GitHub runner (GITHUB_ACTIONS is not true)")


def plan(zip_path, work, inno_installer=None, pin_file=PIN_FILE):
	pin, _ = load_pin(pin_file)
	top, version = extract_payload(zip_path, work)
	if inno_installer is not None:
		verify_inno_file(inno_installer, pin)
	work = pathlib.Path(work)
	inno_dir = work / "inno"
	return {
		"version": version,
		"payload": top,
		"pin": pin,
		"inno_install": inno_install_command(inno_installer or work / pin["file"], inno_dir, work / "inno-install.log"),
		"compile": iscc_command(inno_dir / "ISCC.exe", version, top, work / "out"),
	}


def build(zip_path, work, out_dir, inno_installer=None, run=subprocess.run, opener=default_opener, env=None, pin_file=PIN_FILE):
	require_runner(env)
	# ISCC resolves relative paths against the script's folder, not the current one.
	work = pathlib.Path(work).resolve()
	out_dir = pathlib.Path(out_dir).resolve()
	pin, _ = load_pin(pin_file)
	if inno_installer is None:
		inno_installer = fetch_inno(work / "download", pin, opener)
	verify_inno_file(inno_installer, pin)
	top, version = extract_payload(zip_path, work)
	# the downloaded file was verified; the hash is checked once more right before it runs
	verify_inno_file(inno_installer, pin)
	inno_dir = work / "inno"
	res = run(inno_install_command(inno_installer, inno_dir, work / "inno-install.log"), check=False, timeout=600)
	if res.returncode != 0:
		raise InstallerError(f"installing the compiler failed with exit code {res.returncode}")
	iscc = inno_dir / "ISCC.exe"
	if not iscc.is_file():
		raise InstallerError("ISCC.exe was not found after installing the compiler")
	out_dir.mkdir(parents=True, exist_ok=True)
	res = run(iscc_command(iscc, version, top, out_dir), check=False, timeout=900)
	if res.returncode != 0:
		raise InstallerError(f"the compiler failed with exit code {res.returncode}")
	setup = out_dir / f"ps2-reforge-{version}-windows-x64-setup.exe"
	if not setup.is_file() or setup.stat().st_size == 0:
		raise InstallerError("the compiler did not produce the installer")
	return setup, version


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	sub = parser.add_subparsers(dest="cmd", required=True)
	for name in ("plan", "build"):
		p = sub.add_parser(name)
		p.add_argument("--zip", required=True, type=pathlib.Path)
		p.add_argument("--work", required=True, type=pathlib.Path)
		p.add_argument("--inno-installer", type=pathlib.Path)
		if name == "build":
			p.add_argument("--out", required=True, type=pathlib.Path)
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	try:
		if args.cmd == "plan":
			info = plan(args.zip, args.work, args.inno_installer)
			print(f"build_installer: payload for {info['version']} checked in {info['payload'].name}; nothing was executed")
			print("compiler installer:", " ".join(info["inno_install"]))
			print("compile:", " ".join(info["compile"]))
			return 0
		setup, version = build(args.zip, args.work, args.out, args.inno_installer)
	except (InstallerError, OSError, zipfile.BadZipFile, KeyError, json.JSONDecodeError, subprocess.SubprocessError) as err:
		print(f"build_installer: {err}", file=sys.stderr)
		return 1
	print(f"build_installer: built {setup.name} ({setup.stat().st_size} bytes, sha256 {sha256_file(setup)}), unsigned, not a release asset")
	return 0


if __name__ == "__main__":
	sys.exit(main())
