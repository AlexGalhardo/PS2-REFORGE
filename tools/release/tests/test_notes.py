import contextlib
import hashlib
import io
import json
import pathlib
import sys
import tempfile
import unittest
import zipfile
from unittest import mock

from exe_fixtures import make_pe
from helpers import REPO_ROOT, RELEASE_DIR, load

nt = load("notes")

LINK = "([abc1234](https://github.com/o/r/commit/abc1234abc1234abc1234abc1234abc1234abc1))"
CHANGELOG = f"""# Changelog

## [Unreleased]

## [1.2.3] - 2026-01-02

### Added

- **core:** Thing one {LINK}
- **cli:** Thing two {LINK}

### Fixed

- Thing three {LINK}

## [1.2.2] - 2026-01-01

### Added

- Old thing {LINK}
"""
SECTION = CHANGELOG[CHANGELOG.index("## [1.2.3]"):CHANGELOG.index("## [1.2.2]")].rstrip("\n")
COMMIT = "0123456789abcdef0123456789abcdef01234567"
MANIFEST = "b" * 64
ROOT = "reforgeon-1.2.3"
PE = b"MZ" + b"\x90\x00" * 20


class NotesCase(unittest.TestCase):
	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.dir = pathlib.Path(self.tmp.name)
		self.dist = self.dir / "dist"
		self.dist.mkdir()
		self.make_zip()
		(self.dist / "SBOM.cdx.json").write_text("{}\n", encoding="utf-8")

	def tearDown(self):
		self.tmp.cleanup()

	def make_zip(self, name="reforgeon-1.2.3-windows-x64-portable.zip"):
		with zipfile.ZipFile(self.dist / name, "w", zipfile.ZIP_DEFLATED) as zf:
			zf.writestr(ROOT + "/", b"")
			for n, data in (("reforgeon.exe", make_pe(gui=False)), ("LICENSE.md", b"text\n"), ("MANIFEST.json", b"{}")):
				zf.writestr(f"{ROOT}/{n}", data)

	def notes(self, **kw):
		args = dict(version="1.2.3", changelog_text=CHANGELOG, dist=self.dist, records=self.dir / "records")
		args.update(kw)
		return nt.build_notes(**args)

	def status(self, payload):
		path = self.dir / "status.json"
		path.write_text(json.dumps(payload), encoding="utf-8")
		return path


class Changelog(NotesCase):
	def test_section_is_copied_verbatim_and_only_that_section(self):
		out = self.notes()
		self.assertTrue(out.startswith(SECTION + "\n"))
		self.assertNotIn("Old thing", out)
		self.assertNotIn("[Unreleased]", out)
		self.assertEqual(out.count("Thing one"), 1)

	def test_missing_section(self):
		with self.assertRaises(nt.NotesError) as cm:
			self.notes(version="9.9.9")
		self.assertIn("9.9.9", str(cm.exception))

	def test_prose_in_the_section_is_refused(self):
		bad = CHANGELOG.replace("### Fixed\n", "### Fixed\n\nThis release is amazing and fast.\n")
		with self.assertRaises(nt.NotesError) as cm:
			self.notes(changelog_text=bad)
		self.assertIn("not a linked-commit bullet", str(cm.exception))

	def test_bullet_without_commit_link_is_refused(self):
		with self.assertRaises(nt.NotesError):
			self.notes(changelog_text=CHANGELOG.replace(f"- Thing three {LINK}", "- Thing three"))

	def test_section_without_bullets(self):
		with self.assertRaises(nt.NotesError):
			self.notes(changelog_text="## [1.2.3] - 2026-01-02\n\n### Added\n\n## [1.2.2] - 2026-01-01\n")

	def test_bad_version(self):
		with self.assertRaises(nt.NotesError):
			self.notes(version="1.2")

	def test_real_changelog_section_is_accepted(self):
		text = (REPO_ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
		section = nt.changelog_section(text, "0.4.0")
		nt.check_section_shape(section)
		self.assertTrue(section.startswith("## [0.4.0] - "))


class Engine(NotesCase):
	def test_without_status_file(self):
		self.assertIn("engine reference not recorded in these notes", self.notes())

	def test_with_status_file(self):
		path = self.status({"state": "prepared", "engine": {"kind": "fork", "commit": COMMIT, "toolchain_manifest_sha256": MANIFEST}})
		out = self.notes(engine_status=path)
		for needle in ("| Kind | `fork` |", f"| Commit | `{COMMIT}` |", f"| Toolchain manifest SHA-256 | `{MANIFEST}` |"):
			self.assertIn(needle, out)
		self.assertNotIn("not pinned", out)

	def test_status_wrapped_in_data(self):
		path = self.status({"ok": True, "data": {"engine": {"kind": "fork", "commit": COMMIT, "toolchain_manifest_sha256": MANIFEST}}})
		self.assertIn(COMMIT, self.notes(engine_status=path))

	def test_unpinned_error_means_not_pinned(self):
		path = self.status({"ok": False, "error": {"code": "RF-ENGINE-008"}})
		self.assertIn("engine not pinned in this release", self.notes(engine_status=path))

	def test_other_error_and_bad_values_fail(self):
		good = {"kind": "fork", "commit": COMMIT, "toolchain_manifest_sha256": MANIFEST}
		cases = [
			{"ok": False, "error": {"code": "RF-ENGINE-001"}},
			[],
			{"state": "x"},
			{"engine": dict(good, commit="abc")},
			{"engine": dict(good, toolchain_manifest_sha256="zz")},
			{"engine": dict(good, kind="")},
			{"engine": dict(good, commit=COMMIT.upper())},
		]
		for case in cases:
			with self.assertRaises(nt.NotesError, msg=str(case)):
				self.notes(engine_status=self.status(case))
		bad = self.dir / "bad.json"
		bad.write_text("{not json", encoding="utf-8")
		with self.assertRaises(nt.NotesError):
			self.notes(engine_status=bad)
		with self.assertRaises(nt.NotesError):
			self.notes(engine_status=self.dir / "none.json")


class Tables(NotesCase):
	def test_every_artefact_is_unsigned_by_default(self):
		out = self.notes()
		rows = [ln for ln in out.splitlines() if ln.startswith("| `")]
		self.assertEqual(len(rows), 2)
		for row in rows:
			self.assertTrue(row.endswith("| unsigned |"), row)
		self.assertIn("SmartScreen", out)

	def test_sizes_and_hashes_are_of_the_files(self):
		out = self.notes()
		z = self.dist / "reforgeon-1.2.3-windows-x64-portable.zip"
		self.assertIn(f"| `{z.name}` | {z.stat().st_size} | `{hashlib.sha256(z.read_bytes()).hexdigest()}` | unsigned |", out)

	def test_signing_words(self):
		self.assertEqual(nt.signing_word("a", None), "unsigned")
		self.assertEqual(nt.signing_word("a", {"a": {"verified": True, "scheme": "authenticode"}}), "signed (authenticode)")
		self.assertEqual(nt.signing_word("a", {"a": {"verified": False, "scheme": "authenticode"}}), "unsigned")
		self.assertEqual(nt.signing_word("a", {"a": {"verified": True}}), "unsigned")
		self.assertEqual(nt.signing_word("a", {"a": "checksummed only"}), "checksummed only")
		self.assertEqual(nt.signing_word("a", {"a": "signed"}), "unsigned")
		out = self.notes(signing={"SBOM.cdx.json": "checksummed only"})
		self.assertIn("| checksummed only |", out)

	def test_platform_table_untested_and_with_record(self):
		out = self.notes()
		self.assertIn("| windows-x64 (portable) | untested |", out)
		self.assertIn("| linux-x64 | untested |", out)
		self.assertIn("| macos | untested |", out)
		records = self.dir / "records"
		records.mkdir()
		(records / "1.2.3-windows-x64-portable.md").write_text("record", encoding="utf-8")
		out = self.notes()
		self.assertIn("[test record](https://github.com/AlexGalhardo/reforgeon/blob/v1.2.3/docs/release/test-records/1.2.3-windows-x64-portable.md)", out)
		self.assertIn("| linux-x64 | untested |", out)

	def test_provenance_defaults_to_none(self):
		self.assertIn("| none |", self.notes())
		out = self.notes(provenance="verified")
		self.assertIn("| verified with `gh attestation verify` (build provenance, not a signature) |", out)
		self.assertNotIn("| none |", out)
		for bad in ("signed", "VERIFIED", ""):
			with self.assertRaises(nt.NotesError):
				self.notes(provenance=bad)
		for row in [ln for ln in out.splitlines() if ln.startswith("| `")]:
			self.assertTrue(row.endswith("| unsigned |"), row)

	def test_content_check_line_and_no_game_data_statement(self):
		out = self.notes()
		allow = hashlib.sha256((RELEASE_DIR / "allowlist.toml").read_bytes()).hexdigest()
		self.assertIn(f"Passed. Allow-list SHA-256 `{allow}`. {nt.NO_GAME_DATA}", out)

	def test_forbidden_content_stops_the_notes(self):
		with zipfile.ZipFile(self.dist / "reforgeon-1.2.3-windows-x64-portable.zip", "a") as zf:
			zf.writestr(f"{ROOT}/game.iso", b"x")
		with self.assertRaises(nt.NotesError) as cm:
			self.notes()
		self.assertIn("content check failed", str(cm.exception))

	def test_zip_count(self):
		(self.dist / "reforgeon-1.2.3-windows-x64-portable.zip").unlink()
		with self.assertRaises(nt.NotesError):
			self.notes()
		self.make_zip()
		self.make_zip("reforgeon-1.2.4-windows-x64-portable.zip")
		with self.assertRaises(nt.NotesError):
			self.notes()

	def test_nothing_but_the_section_and_fixed_text(self):
		allowed_prefixes = ("## ", "| ", "### ", "- ")
		fixed = {"", nt.UNSIGNED_NOTE}
		out = self.notes()
		after = out[len(SECTION):].splitlines()
		for line in after:
			if line in fixed or line.startswith(allowed_prefixes) or line.startswith("Passed. Allow-list"):
				continue
			self.fail(f"unexpected prose: {line!r}")
		headings = [ln for ln in after if ln.startswith("## ")]
		self.assertEqual(headings, ["## Engine", "## Artefacts", "## Provenance", "## Platforms", "## Content check"])


SIX = {
	"windows-x64": "reforgeon-1.2.3-windows-x64-portable.zip",
	"windows-arm64": "reforgeon-1.2.3-windows-arm64-portable.zip",
	"linux-x64": "reforgeon-1.2.3-linux-x64-portable.tar.gz",
	"linux-arm64": "reforgeon-1.2.3-linux-arm64-portable.tar.gz",
	"macos-arm64": "reforgeon-1.2.3-macos-arm64-portable.zip",
	"macos-x64": "reforgeon-1.2.3-macos-x64-portable.zip",
}
EXPERIMENTAL = "experimental, untested on real hardware"


class AllTargets(NotesCase):
	"""EPIC-024 TASK-465: the notes of a release with the six archives (section 9, step 6)."""

	def setUp(self):
		super().setUp()
		(self.dist / SIX["windows-x64"]).unlink()
		for target, asset in SIX.items():
			(self.dist / asset).write_bytes(("archive of " + target).encode())

	def all_notes(self, **kw):
		kw.setdefault("targets", "all")
		kw.setdefault("run_check", False)
		return self.notes(**kw)

	def rows(self, out):
		return [ln for ln in out.splitlines() if ln.startswith("| `")]

	def test_six_archives_and_the_sbom_are_listed_with_their_real_hashes(self):
		out = self.all_notes()
		rows = self.rows(out[out.index("## Artefacts"):out.index("## Experimental downloads")])
		for target, asset in SIX.items():
			f = self.dist / asset
			digest = hashlib.sha256(f.read_bytes()).hexdigest()
			self.assertTrue(any(r.startswith(f"| `{asset}` | {f.stat().st_size} | `{digest}` | ") for r in rows), target)
		self.assertTrue(any("SBOM.cdx.json" in r for r in rows))
		self.assertEqual(len(rows), 7)

	def test_a_changed_file_changes_its_listed_hash(self):
		before = self.all_notes()
		(self.dist / SIX["linux-x64"]).write_bytes(b"other bytes")
		after = self.all_notes()
		self.assertNotEqual(before, after)
		self.assertIn(hashlib.sha256(b"other bytes").hexdigest(), after)

	def test_windows_x64_row_keeps_its_words_and_has_no_experimental_word(self):
		out = self.all_notes()
		row = next(r for r in self.rows(out[out.index("## Artefacts"):]) if SIX["windows-x64"] in r)
		self.assertTrue(row.endswith("| unsigned |"), row)
		self.assertNotIn("experimental", row)
		self.assertIn("SmartScreen", out)

	def test_the_five_new_archives_say_experimental_untested_on_real_hardware(self):
		out = self.all_notes()
		table = out[out.index("## Experimental downloads"):out.index("## Provenance")]
		for target, asset in SIX.items():
			row = next((r for r in table.splitlines() if f"`{asset}`" in r), None)
			if target == "windows-x64":
				self.assertIsNone(row)
			else:
				self.assertIsNotNone(row, target)
				self.assertIn(EXPERIMENTAL, row)

	def test_signing_words_by_system(self):
		out = self.all_notes()
		for target, asset in SIX.items():
			row = next(r for r in self.rows(out[out.index("## Artefacts"):]) if r.startswith(f"| `{asset}`"))
			if target.startswith("macos"):
				self.assertTrue(row.endswith("| ad hoc signed, not notarised |"), row)
			elif target != "windows-x64":
				self.assertTrue(row.endswith("| not signed |"), row)
		table = out[out.index("## Experimental downloads"):out.index("## Provenance")]
		self.assertEqual(table.count("ad hoc signed, not notarised"), 2)
		self.assertEqual(table.count("not signed"), 3)

	def test_the_word_supported_never_appears(self):
		low = self.all_notes().lower()
		for word in ("supported", "unsupported", "playable"):
			self.assertNotRegex(low, rf"\b{word}\b")

	def test_platform_table_lists_six_untested_platforms(self):
		out = self.all_notes()
		table = out[out.index("## Platforms"):out.index("## Content check")]
		for name in ("windows-x64 (portable)", "windows-arm64", "linux-x64", "linux-arm64", "macos-arm64", "macos-x64"):
			self.assertIn(f"| {name} | untested |", table)

	def test_a_test_record_for_a_new_platform_is_not_linked(self):
		records = self.dir / "records"
		records.mkdir()
		(records / "1.2.3-linux-x64-portable.md").write_text("record", encoding="utf-8")
		self.assertIn("| linux-x64 | untested |", self.all_notes())

	def test_headings(self):
		after = self.all_notes()[len(SECTION):].splitlines()
		self.assertEqual(
			[ln for ln in after if ln.startswith("## ")],
			["## Engine", "## Artefacts", "## Experimental downloads", "## Provenance", "## Platforms", "## Content check"],
		)

	def test_no_prose_besides_fixed_text(self):
		for line in self.all_notes()[len(SECTION):].splitlines():
			if not line or line == nt.UNSIGNED_NOTE or line.startswith(("## ", "| ", "### ", "- ", "Passed. Allow-list")):
				continue
			self.fail(f"unexpected prose: {line!r}")

	def test_a_missing_archive_stops_the_notes(self):
		for target, asset in SIX.items():
			(self.dist / asset).rename(self.dir / "moved")
			with self.assertRaises(nt.NotesError, msg=target) as cm:
				self.all_notes()
			self.assertIn(asset, str(cm.exception))
			(self.dir / "moved").rename(self.dist / asset)
		self.all_notes()

	def test_an_extra_archive_stops_the_notes(self):
		(self.dist / "reforgeon-1.2.3-freebsd-x64-portable.tar.gz").write_bytes(b"x")
		with self.assertRaises(nt.NotesError) as cm:
			self.all_notes()
		self.assertIn("unexpected archive", str(cm.exception))

	def test_a_renamed_archive_stops_the_notes(self):
		(self.dist / SIX["linux-x64"]).rename(self.dist / "reforgeon-1.2.3-linux-x64-portable.tgz")
		with self.assertRaises(nt.NotesError):
			self.all_notes()
		(self.dist / "reforgeon-1.2.3-linux-x64-portable.tgz").rename(self.dist / "reforgeon-1.2.3-linux-amd64-portable.tar.gz")
		with self.assertRaises(nt.NotesError):
			self.all_notes()

	def test_an_archive_of_another_version_stops_the_notes(self):
		(self.dist / SIX["macos-x64"]).rename(self.dist / "reforgeon-1.2.4-macos-x64-portable.zip")
		with self.assertRaises(nt.NotesError) as cm:
			self.all_notes()
		self.assertIn("1.2.4", str(cm.exception))
		(self.dist / "reforgeon-1.2.4-macos-x64-portable.zip").rename(self.dist / SIX["macos-x64"])
		(self.dist / "reforgeon-1.2.2-macos-x64-portable.zip").write_bytes(b"x")
		with self.assertRaises(nt.NotesError):
			self.all_notes()

	def test_a_repeated_target_stops_the_notes(self):
		with self.assertRaises(nt.NotesError) as cm:
			self.all_notes(targets="windows-x64,windows-x64")
		self.assertIn("twice", str(cm.exception))

	def test_unknown_target_stops_the_notes(self):
		with self.assertRaises(nt.NotesError):
			self.all_notes(targets="windows-x64,beos-x64")

	def test_default_mode_wants_exactly_the_windows_zip(self):
		with self.assertRaises(nt.NotesError) as cm:
			self.notes(run_check=False)
		self.assertIn("unexpected archive", str(cm.exception))

	def test_default_mode_refuses_a_zip_of_another_version(self):
		for f in self.dist.glob("reforgeon-*"):
			f.unlink()
		self.make_zip("reforgeon-1.2.4-windows-x64-portable.zip")
		with self.assertRaises(nt.NotesError):
			self.notes()

	def test_every_archive_is_content_checked_by_its_own_checker(self):
		seen = []
		with mock.patch.object(nt, "content_check", side_effect=lambda target, path: seen.append((target, path.name))):
			self.all_notes(run_check=True)
		self.assertEqual(sorted(seen), sorted(SIX.items()))

	def test_a_failed_check_of_one_archive_stops_the_notes(self):
		def fail(target, path):
			if target == "macos-x64":
				raise nt.NotesError("content check failed on " + path.name)
		with mock.patch.object(nt, "content_check", side_effect=fail):
			with self.assertRaises(nt.NotesError):
				self.all_notes(run_check=True)

	def test_checker_command_lines(self):
		d = pathlib.Path("d")
		py = [sys.executable, "-I"]
		cmd = lambda t: nt.check_command(t, d / "a")  # noqa: E731
		self.assertEqual(cmd("windows-x64"), py + [str(RELEASE_DIR / "check_content.py"), str(d / "a")])
		for t in ("windows-arm64", "linux-x64", "linux-arm64"):
			self.assertEqual(cmd(t), py + [str(RELEASE_DIR / "check_content_portable.py"), str(d / "a"), "--target", t])
		self.assertEqual(cmd("macos-arm64"), py + [str(RELEASE_DIR / "check_content_macos.py"), str(d / "a"), "--require-seal"])
		self.assertEqual(cmd("macos-x64"), py + [str(RELEASE_DIR / "check_content_macos.py"), str(d / "a"), "--arch", "x86_64", "--require-seal"])

	def test_content_check_lines_name_each_allow_list(self):
		out = self.all_notes()
		for name in ("allowlist.toml", "targets.toml", "allowlist_macos.toml"):
			digest = hashlib.sha256((RELEASE_DIR / name).read_bytes()).hexdigest()
			self.assertIn(f"Passed. Allow-list SHA-256 `{digest}`", out)

	def test_cli_targets_option(self):
		(self.dir / "CHANGELOG.md").write_text(CHANGELOG, encoding="utf-8")
		out = self.dir / "o" / "RELEASE_NOTES.md"
		args = ["--version", "1.2.3", "--dist", str(self.dist), "--changelog", str(self.dir / "CHANGELOG.md"), "--records", str(self.dir / "r"), "--out", str(out)]
		with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
			self.assertEqual(nt.main(args), 1)  # default mode: the five other archives are unexpected
			with mock.patch.object(nt, "content_check"):
				self.assertEqual(nt.main(args + ["--targets", "all"]), 0)
			self.assertIn(EXPERIMENTAL, out.read_text(encoding="utf-8"))
			self.assertEqual(nt.main(args + ["--targets", "bogus"]), 1)


class Cli(NotesCase):
	def test_cli(self):
		(self.dir / "CHANGELOG.md").write_text(CHANGELOG, encoding="utf-8")
		out = self.dir / "o" / "RELEASE_NOTES.md"
		args = ["--version", "1.2.3", "--dist", str(self.dist), "--changelog", str(self.dir / "CHANGELOG.md"), "--records", str(self.dir / "r"), "--out", str(out)]
		with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
			self.assertEqual(nt.main(args), 0)
			self.assertTrue(out.read_text(encoding="utf-8").startswith("## [1.2.3] - 2026-01-02"))
			self.assertNotIn(b"\r", out.read_bytes())
			self.assertEqual(nt.main(args[:1] + ["9.9.9"] + args[2:]), 1)
			self.assertEqual(nt.main([]), 2)


if __name__ == "__main__":
	unittest.main()
