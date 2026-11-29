import contextlib
import io
import pathlib
import shutil
import subprocess
import tempfile
import unittest
from unittest import mock

from helpers import load

vi = load("verify_installer")
GITHUB = {"GITHUB_ACTIONS": "true"}
APP_ID = "3AF4C536-AEEC-4132-9540-818975A2C133"
PAYLOAD = {"reforgeon.exe": b"MZcli", "reforgeon-app.exe": b"MZapp", "LICENSE.md": b"text\n", "MANIFEST.json": b"{}"}


class FakeMachine:
	"""Stands in for the installer, the uninstaller and the registry; nothing real runs."""

	def __init__(self, payload_dir, data_dir, **faults):
		self.payload_dir = pathlib.Path(payload_dir)
		self.data_dir = pathlib.Path(data_dir)
		self.faults = faults
		self.per_user = False
		self.machine = False
		self.calls = []

	def run(self, cmd, **kw):
		self.calls.append(cmd)
		exe = pathlib.Path(cmd[0]).name
		if exe.startswith("unins"):
			if "stay" not in self.faults:
				install = pathlib.Path(cmd[0]).parent
				for p in list(install.iterdir()):
					if p.name not in self.faults.get("keep", ()):
						p.unlink()
			if "data_on_uninstall" in self.faults:
				(self.data_dir / "settings.toml").write_text("changed", encoding="utf-8")
			self.per_user = "entry_stays" in self.faults
			return subprocess.CompletedProcess(cmd, self.faults.get("unins_code", 0))
		dest = pathlib.Path(next(a for a in cmd if a.startswith("/DIR=")).split("=", 1)[1])
		dest.mkdir(parents=True, exist_ok=True)
		skip = self.faults.get("skip")
		for p in self.payload_dir.iterdir():
			if p.name != skip:
				shutil.copyfile(p, dest / p.name)
		if "tamper" in self.faults:
			(dest / "reforgeon.exe").write_bytes(b"MZevil")
		if "extra" in self.faults:
			(dest / "extra.dll").write_bytes(b"x")
		if "no_uninstaller" not in self.faults:
			(dest / "unins000.exe").write_bytes(b"u")
			(dest / "unins000.dat").write_bytes(b"d")
		if "data_on_install" in self.faults:
			(self.data_dir / "settings.toml").write_text("changed", encoding="utf-8")
		self.per_user = "no_entry" not in self.faults
		self.machine = "machine_entry" in self.faults
		return subprocess.CompletedProcess(cmd, self.faults.get("code", 0))

	def registry(self, app_id):
		return self.per_user, self.machine


class Compare(unittest.TestCase):
	def test_equal_tree_with_uninstaller_passes(self):
		expected = {"a": (1, "h1"), "b": (2, "h2")}
		installed = dict(expected, **{"unins000.exe": (9, "x"), "unins000.dat": (3, "y"), "unins000.msg": (1, "z")})
		self.assertEqual(vi.compare_installed(installed, expected), [])

	def test_findings(self):
		expected = {"a": (1, "h1"), "b": (2, "h2")}
		out = vi.compare_installed({"a": (1, "OTHER"), "c": (1, "h"), "unins000.exe": (1, "u")}, expected)
		self.assertIn("a: differs from the payload", out)
		self.assertIn("b: not installed", out)
		self.assertIn("c: installed but not in the payload", out)
		self.assertIn("no uninstaller was written", vi.compare_installed(dict(expected), expected))
		self.assertTrue(vi.compare_installed(dict(expected, **{"unins999.exe": (1, "u"), "unins1.exe": (1, "u")}), expected))

	def test_registry_state_uses_the_per_user_and_machine_hives(self):
		seen = []

		def opener(hive, key):
			seen.append((hive, key))
			return hive == "HKCU"

		self.assertEqual(vi.registry_state(APP_ID, opener), (True, False))
		self.assertEqual({h for h, _ in seen}, {"HKCU", "HKLM"})
		self.assertTrue(all(k.endswith("{" + APP_ID + "}_is1") for _, k in seen))


class Verify(unittest.TestCase):
	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.dir = pathlib.Path(self.tmp.name)
		self.payload = self.dir / "payload"
		self.payload.mkdir()
		for n, d in PAYLOAD.items():
			(self.payload / n).write_bytes(d)
		self.data = self.dir / "data"
		self.work = self.dir / "work"
		self.work.mkdir()

	def tearDown(self):
		self.tmp.cleanup()

	def go(self, **faults):
		shutil.rmtree(self.data, ignore_errors=True)
		self.data.mkdir()
		(self.data / "library.db").write_text("user data", encoding="utf-8")
		machine = FakeMachine(self.payload, self.data, **faults)
		findings = vi.verify(self.dir / "setup.exe", self.payload, self.work, self.data, APP_ID, run=machine.run, registry=machine.registry, sleep=lambda s: None, env=GITHUB, wait_seconds=0)
		return findings, machine

	def test_clean_cycle_passes_and_runs_per_user_flags(self):
		findings, machine = self.go()
		self.assertEqual(findings, [])
		install_cmd = machine.calls[0]
		self.assertIn("/CURRENTUSER", install_cmd)
		self.assertNotIn("/ALLUSERS", install_cmd)
		self.assertEqual(machine.calls[1][1:], ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
		self.assertEqual((self.data / "library.db").read_text(encoding="utf-8"), "user data")
		self.assertFalse((self.data / "installer-test-sentinel.txt").exists())

	def test_waits_for_the_uninstaller_to_delete_itself(self):
		self.data.mkdir()
		machine = FakeMachine(self.payload, self.data)
		late = self.work / "installed" / "unins000.exe"
		sleeps = []

		def run(cmd, **kw):
			res = machine.run(cmd, **kw)
			if len(machine.calls) == 2:
				late.parent.mkdir(exist_ok=True)
				late.write_bytes(b"late")
			return res

		def sleep(seconds):
			sleeps.append(seconds)
			late.unlink(missing_ok=True)

		findings = vi.verify(self.dir / "setup.exe", self.payload, self.work, self.data, APP_ID, run=run, registry=machine.registry, sleep=sleep, env=GITHUB, wait_seconds=30)
		self.assertEqual(findings, [])
		self.assertEqual(sleeps, [1])

	def test_each_fault_is_reported(self):
		cases = {
			"tamper": "reforgeon.exe: differs from the payload",
			"extra": "extra.dll: installed but not in the payload",
			"skip": None,
			"no_uninstaller": "no uninstaller",
			"no_entry": "no per-user uninstall entry",
			"machine_entry": "machine-wide uninstall entry",
			"data_on_install": "data directory changed during install",
			"data_on_uninstall": "data directory changed during uninstall",
			"stay": "still present after uninstall",
			"entry_stays": "still present after uninstall",
		}
		for fault, needle in cases.items():
			shutil.rmtree(self.work / "installed", ignore_errors=True)
			value = "LICENSE.md" if fault == "skip" else True
			findings, _ = self.go(**{fault: value})
			self.assertTrue(findings, fault)
			if needle:
				self.assertTrue(any(needle in f for f in findings), f"{fault}: {findings}")
			if fault == "skip":
				self.assertTrue(any("LICENSE.md: not installed" in f for f in findings))

	def test_installer_failure_codes(self):
		findings, _ = self.go(code=3)
		self.assertEqual(findings, ["the installer exited with code 3"])
		shutil.rmtree(self.work / "installed", ignore_errors=True)
		findings, _ = self.go(unins_code=1)
		self.assertTrue(any("the uninstaller exited with code 1" in f for f in findings))

	def test_sentinel_is_cleaned_and_a_created_data_directory_is_removed(self):
		fresh = self.dir / "fresh-data"
		machine = FakeMachine(self.payload, fresh)
		findings = vi.verify(self.dir / "s.exe", self.payload, self.work, fresh, APP_ID, run=machine.run, registry=machine.registry, sleep=lambda s: None, env=GITHUB, wait_seconds=0)
		self.assertEqual(findings, [])
		self.assertFalse(fresh.exists())

	def test_refuses_outside_the_runner(self):
		machine = FakeMachine(self.payload, self.data)
		for env in ({}, {"GITHUB_ACTIONS": "no"}):
			with self.assertRaises(RuntimeError):
				vi.verify(self.dir / "s.exe", self.payload, self.work, self.data, APP_ID, run=machine.run, registry=machine.registry, env=env)
		self.assertEqual(machine.calls, [])

	def test_tree_refuses_links_and_junctions(self):
		target = self.dir / "target-dir"
		target.mkdir()
		(target / "f.txt").write_text("x", encoding="utf-8")
		d = self.dir / "linked"
		d.mkdir()
		link = d / "l"
		try:
			link.symlink_to(target, target_is_directory=True)
		except OSError:
			# no symlink privilege on Windows: a junction needs none
			subprocess.run(["cmd", "/c", "mklink", "/J", str(link), str(target)], check=True, capture_output=True)
		with self.assertRaises(ValueError):
			vi.tree(d)

	def test_main_exit_codes(self):
		with mock.patch.dict("os.environ", {"GITHUB_ACTIONS": ""}), contextlib.redirect_stderr(io.StringIO()):
			self.assertEqual(vi.main(["--setup", "s.exe", "--payload", str(self.payload), "--work", str(self.work), "--data-dir", str(self.data)]), 1)
		with contextlib.redirect_stderr(io.StringIO()):
			self.assertEqual(vi.main([]), 2)


if __name__ == "__main__":
	unittest.main()
