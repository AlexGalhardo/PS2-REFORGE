"""Install, compare and uninstall a built installer (EPIC-017 TASK-324, runner only).

verify_installer.py --setup ps2-reforge-X.Y.Z-windows-x64-setup.exe --payload DIR --work DIR

Runs the installer silently per user into a scratch directory, then checks
that the installed tree equals the payload (names, sizes, SHA-256) plus the
uninstaller files, that the per-user uninstall entry exists and no machine-wide
one does, that the data directory sentinel is untouched, then uninstalls and
checks that every installed file and the uninstall entry are gone and the data
directory is still untouched. It executes the installer, so it refuses to run
unless GITHUB_ACTIONS=true (the disposable GitHub runner). It has never been
run by the author. The comparison functions are unit tested without any
installer. Exit 0 on pass, 1 on findings, 2 on a usage error.
"""

import argparse
import hashlib
import os
import pathlib
import re
import subprocess
import sys
import time
import tomllib

HERE = pathlib.Path(__file__).resolve().parent
CHUNK = 1 << 16
UNINSTALLER_RE = re.compile(r"^unins[0-9]{3}\.(exe|dat|msg)\Z")
SILENT_FLAGS = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER", "/SP-"]
UNINSTALL_WAIT_SECONDS = 90


def sha256_file(path):
	digest = hashlib.sha256()
	with open(path, "rb") as fh:
		while chunk := fh.read(CHUNK):
			digest.update(chunk)
	return digest.hexdigest()


def tree(directory):
	"""{relative posix name: (size, sha256)} of every file below directory; links are refused."""
	directory = pathlib.Path(directory)
	out = {}
	for p in sorted(directory.rglob("*")):
		rel = p.relative_to(directory).as_posix()
		if p.is_symlink() or getattr(p, "is_junction", lambda: False)():
			raise ValueError(f"{rel} is a link or a junction")
		if p.is_file():
			out[rel] = (p.stat().st_size, sha256_file(p))
		elif not p.is_dir():
			raise ValueError(f"{rel} is not a plain file or directory")
	return out


def compare_installed(installed, expected):
	"""Findings for installed vs payload; only the uninstaller files may be extra."""
	findings = []
	for name, value in sorted(expected.items()):
		if name not in installed:
			findings.append(f"{name}: not installed")
		elif installed[name] != value:
			findings.append(f"{name}: differs from the payload")
	extra = [n for n in installed if n not in expected and not UNINSTALLER_RE.match(n)]
	for name in sorted(extra):
		findings.append(f"{name}: installed but not in the payload")
	if not any(UNINSTALLER_RE.match(n) and n.endswith(".exe") for n in installed):
		findings.append("no uninstaller was written")
	return findings


def remaining_after_uninstall(installed_before, directory):
	"""Findings for files that survived the uninstaller."""
	directory = pathlib.Path(directory)
	if not directory.exists():
		return []
	now = tree(directory)
	return [f"{n}: still present after uninstall" for n in sorted(now) if n in installed_before]


def uninstall_key(app_id):
	return rf"Software\Microsoft\Windows\CurrentVersion\Uninstall\{{{app_id}}}_is1"


def registry_state(app_id, opener=None):
	"""(per-user entry present, machine-wide entry present); winreg only exists on Windows."""
	if opener is None:
		import winreg

		def opener(hive, key):
			try:
				winreg.CloseKey(winreg.OpenKey(hive, key))
				return True
			except FileNotFoundError:
				return False

		hkcu, hklm = winreg.HKEY_CURRENT_USER, winreg.HKEY_LOCAL_MACHINE
	else:
		hkcu, hklm = "HKCU", "HKLM"
	key = uninstall_key(app_id)
	return opener(hkcu, key), opener(hklm, key)


def require_runner(env=None):
	env = os.environ if env is None else env
	if env.get("GITHUB_ACTIONS") != "true":
		raise RuntimeError("refusing to run an installer outside the GitHub runner (GITHUB_ACTIONS is not true)")


def verify(setup, payload, work, data_dir, app_id, run=subprocess.run, registry=registry_state, sleep=time.sleep, env=None, wait_seconds=UNINSTALL_WAIT_SECONDS):
	require_runner(env)
	findings = []
	work = pathlib.Path(work)
	work.mkdir(parents=True, exist_ok=True)
	install_dir = work / "installed"
	data_dir = pathlib.Path(data_dir)
	created_sentinel = False
	if not data_dir.exists():
		data_dir.mkdir(parents=True)
		created_sentinel = True
	sentinel = data_dir / "installer-test-sentinel.txt"
	sentinel.write_text("sentinel\n", encoding="utf-8")
	data_before = tree(data_dir)
	expected = tree(payload)
	try:
		res = run([str(setup), *SILENT_FLAGS, f"/DIR={install_dir}", f"/LOG={work / 'install.log'}"], check=False, timeout=600)
		if res.returncode != 0:
			return [f"the installer exited with code {res.returncode}"]
		installed = tree(install_dir) if install_dir.exists() else {}
		findings += compare_installed(installed, expected)
		per_user, machine = registry(app_id)
		if not per_user:
			findings.append("no per-user uninstall entry was written")
		if machine:
			findings.append("a machine-wide uninstall entry exists (the install was not per user)")
		if tree(data_dir) != data_before:
			findings.append("the data directory changed during install")
		unins = next((install_dir / n for n in sorted(installed) if UNINSTALLER_RE.match(n) and n.endswith(".exe")), None)
		if unins is None:
			return findings + ["cannot uninstall: no uninstaller"]
		res = run([str(unins), "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"], check=False, timeout=600)
		if res.returncode != 0:
			findings.append(f"the uninstaller exited with code {res.returncode}")
		deadline = time.monotonic() + wait_seconds
		# the Inno uninstaller hands over to a temporary copy, returns early and deletes its own files last
		while time.monotonic() < deadline and any((install_dir / n).exists() for n in installed):
			sleep(1)
		findings += remaining_after_uninstall(installed, install_dir)
		per_user_after, _ = registry(app_id)
		if per_user_after:
			findings.append("the per-user uninstall entry is still present after uninstall")
		if tree(data_dir) != data_before:
			findings.append("the data directory changed during uninstall")
	finally:
		if sentinel.exists():
			sentinel.unlink()
		if created_sentinel:
			try:
				data_dir.rmdir()
			except OSError:
				pass
	return findings


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("--setup", required=True, type=pathlib.Path)
	parser.add_argument("--payload", required=True, type=pathlib.Path)
	parser.add_argument("--work", required=True, type=pathlib.Path)
	parser.add_argument("--data-dir", type=pathlib.Path)
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	try:
		pin = tomllib.loads((HERE / "installer" / "inno-pin.toml").read_text(encoding="utf-8"))
		data_dir = args.data_dir or pathlib.Path(os.environ["LOCALAPPDATA"]) / "ps2-reforge"
		findings = verify(args.setup, args.payload, args.work, data_dir, pin["app"]["app_id"])
	except (OSError, RuntimeError, KeyError, ValueError, subprocess.SubprocessError) as err:
		print(f"verify_installer: {err}", file=sys.stderr)
		return 1
	for f in findings:
		print(f, file=sys.stderr)
	if not findings:
		print("verify_installer: install, compare and uninstall passed on the runner; the data directory was untouched")
	return 1 if findings else 0


if __name__ == "__main__":
	sys.exit(main())
