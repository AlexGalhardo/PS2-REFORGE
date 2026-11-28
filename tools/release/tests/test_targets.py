import re
import tomllib
import unittest

from helpers import REPO_ROOT, RELEASE_DIR

SPEC = tomllib.loads((RELEASE_DIR / "targets.toml").read_text(encoding="utf-8"))
TARGETS = SPEC["targets"]
CI = (REPO_ROOT / ".github" / "workflows" / "ci.yml").read_text(encoding="utf-8")
EXPECTED = {"windows-x64", "windows-arm64", "linux-x64", "linux-arm64", "macos-arm64", "macos-x64"}


class TargetsCase(unittest.TestCase):
	def test_exactly_the_six_targets(self):
		self.assertEqual(set(TARGETS), EXPECTED)

	def test_asset_names_follow_the_existing_pattern(self):
		for name, t in TARGETS.items():
			ext = "tar.gz" if t["format"] == "tar.gz" else "zip"
			self.assertEqual(t["asset"], f"ps2-reforge-{{version}}-{name}-portable.{ext}", name)
		self.assertEqual(TARGETS["windows-x64"]["asset"], "ps2-reforge-{version}-windows-x64-portable.zip")

	def test_every_runner_is_a_fixed_label_that_ci_uses(self):
		for name, t in TARGETS.items():
			label = t["runner"]
			self.assertNotIn("latest", label, name)
			if name == "windows-x64":
				continue  # built by the existing jobs (release.yml: windows-2025)
			self.assertTrue(
				re.search(rf"^\s+(runs-on|runner): {re.escape(label)}\s*$", CI, re.M), f"{name}: {label} is not used in ci.yml"
			)

	def test_the_new_jobs_are_real_jobs(self):
		self.assertNotIn("continue-on-error", CI)
		self.assertNotRegex(CI, r"runs-on:s*macos-latest")
		for job in ("linux:", "windows-arm64:", "macos-intel:", "macos:"):
			self.assertRegex(CI, re.compile(rf"^  {re.escape(job)}\s*$", re.M), job)
		for job in ("linux", "windows-arm64", "macos-intel", "macos"):
			block = re.search(rf"^  {job}:\n(.*?)(?=^  [a-z][a-z0-9-]*:\n|\Z)", CI, re.M | re.S).group(1)
			self.assertIn("cargo test --workspace --locked", block, job)
			self.assertIn("cargo clippy --workspace --all-targets --locked -- -D warnings", block, job)
			self.assertIn("cargo build --release --locked", block, job)
			self.assertIn("timeout-minutes:", block, job)
			self.assertNotRegex(block, r"(?m)^\s+if:", job)

	def test_packaged_targets_name_their_executables_and_readme(self):
		for name, t in TARGETS.items():
			if t["packager"] == "package_portable.py":
				self.assertIn(t["exe_kind"], ("pe", "elf"), name)
				self.assertEqual(len(t["executables"]), 2, name)
				self.assertTrue((RELEASE_DIR / "portable" / f"{t['readme']}.template").is_file(), name)

	def test_the_glibc_floor_is_the_one_of_the_linux_image(self):
		text = (RELEASE_DIR / "linux-glibc-minimum.txt").read_text(encoding="utf-8").strip()
		self.assertEqual(text, "2.35")
		self.assertEqual(TARGETS["linux-x64"]["runner"], "ubuntu-22.04")
		self.assertEqual(TARGETS["linux-arm64"]["runner"], "ubuntu-22.04-arm")


if __name__ == "__main__":
	unittest.main()
