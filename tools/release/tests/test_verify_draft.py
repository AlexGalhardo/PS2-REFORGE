import contextlib
import hashlib
import io
import json
import os
import pathlib
import tempfile
import unittest
from unittest import mock

from helpers import load

vd = load("verify_draft")
ASSETS = ["a.zip", "SBOM.cdx.json", "RELEASE_NOTES.md", "SHA256SUMS"]


def view(**kw):
	base = {"tagName": "v1.2.3", "isDraft": True, "assets": [{"name": n, "size": 10, "state": "uploaded"} for n in ASSETS]}
	base.update(kw)
	return base


class Draft(unittest.TestCase):
	def test_good(self):
		self.assertEqual(vd.verify(view(), "v1.2.3", ASSETS), [])

	def test_published_release_fails(self):
		self.assertIn("not a draft", vd.verify(view(isDraft=False), "v1.2.3", ASSETS)[0])
		self.assertTrue(vd.verify({"tagName": "v1.2.3", "assets": view()["assets"]}, "v1.2.3", ASSETS))

	def test_wrong_tag(self):
		self.assertIn("expected 'v1.2.3'", vd.verify(view(tagName="v9"), "v1.2.3", ASSETS)[0])

	def test_missing_extra_duplicate_empty_and_pending_assets(self):
		short = view(assets=view()["assets"][:-1])
		self.assertIn("asset SHA256SUMS is missing", vd.verify(short, "v1.2.3", ASSETS))
		more = view(assets=view()["assets"] + [{"name": "x.exe", "size": 1, "state": "uploaded"}])
		self.assertIn("unexpected asset x.exe", vd.verify(more, "v1.2.3", ASSETS))
		dup = view(assets=view()["assets"] + [view()["assets"][0]])
		self.assertTrue(any("twice" in f for f in vd.verify(dup, "v1.2.3", ASSETS)))
		empty = view(assets=[dict(a, size=0) for a in view()["assets"]])
		self.assertTrue(any("empty" in f for f in vd.verify(empty, "v1.2.3", ASSETS)))
		pending = view(assets=[dict(a, state="starter") for a in view()["assets"]])
		self.assertTrue(any("state" in f for f in vd.verify(pending, "v1.2.3", ASSETS)))

	def test_bad_shapes(self):
		self.assertTrue(vd.verify([], "v1", ASSETS))
		self.assertTrue(vd.verify({"isDraft": True, "tagName": "v1", "assets": None}, "v1", ASSETS))

	def test_cli(self):
		with tempfile.TemporaryDirectory() as d:
			p = pathlib.Path(d) / "v.json"
			p.write_text(json.dumps(view()), encoding="utf-8")
			args = [str(p), "--tag", "v1.2.3"] + [x for n in ASSETS for x in ("--asset", n)]
			with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
				self.assertEqual(vd.main(args), 0)
				p.write_text("{", encoding="utf-8")
				self.assertEqual(vd.main(args), 1)
				self.assertEqual(vd.main([]), 2)


SIX = [
	"reforgeon-1.2.3-windows-x64-portable.zip",
	"reforgeon-1.2.3-windows-arm64-portable.zip",
	"reforgeon-1.2.3-linux-x64-portable.tar.gz",
	"reforgeon-1.2.3-linux-arm64-portable.tar.gz",
	"reforgeon-1.2.3-macos-arm64-portable.zip",
	"reforgeon-1.2.3-macos-x64-portable.zip",
]
NINE = SIX + ["SBOM.cdx.json", "RELEASE_NOTES.md", "SHA256SUMS"]


def view9(names=NINE, **kw):
	base = {"tagName": "v1.2.3", "isDraft": True, "assets": [{"name": n, "size": 10, "state": "uploaded"} for n in names]}
	base.update(kw)
	return base


class SixArchives(unittest.TestCase):
	"""EPIC-024 TASK-465: the draft of a release with six archives (section 9, steps 4 and 6)."""

	def check(self, names=NINE, expected=NINE, version="1.2.3"):
		return vd.verify(view9(names), "v1.2.3", expected, version=version)

	def test_the_nine_expected_files_pass(self):
		self.assertEqual(self.check(), [])

	def test_a_missing_archive_in_the_draft(self):
		for name in SIX:
			findings = self.check(names=[n for n in NINE if n != name])
			self.assertIn(f"asset {name} is missing", findings, name)

	def test_a_missing_archive_in_the_expected_list(self):
		for name in SIX:
			findings = self.check(expected=[n for n in NINE if n != name])
			self.assertTrue(any(name in f and "expected list" in f for f in findings), name)

	def test_the_fixed_files_are_required_in_the_expected_list(self):
		for name in ("SBOM.cdx.json", "RELEASE_NOTES.md", "SHA256SUMS"):
			findings = self.check(expected=[n for n in NINE if n != name])
			self.assertTrue(any(name in f and "expected list" in f for f in findings), name)

	def test_an_extra_archive(self):
		extra = "reforgeon-1.2.3-freebsd-x64-portable.tar.gz"
		self.assertIn(f"unexpected asset {extra}", self.check(names=NINE + [extra]))
		self.assertTrue(any(extra in f and "expected list" in f for f in self.check(expected=NINE + [extra])))

	def test_a_renamed_archive(self):
		renamed = "reforgeon-1.2.3-linux-x64-portable.tgz"
		names = [renamed if n.endswith("linux-x64-portable.tar.gz") else n for n in NINE]
		findings = self.check(names=names)
		self.assertIn(f"unexpected asset {renamed}", findings)
		self.assertIn("asset reforgeon-1.2.3-linux-x64-portable.tar.gz is missing", findings)
		findings = self.check(expected=names)
		self.assertTrue(any(renamed in f and "expected list" in f for f in findings))

	def test_a_repeated_archive(self):
		findings = self.check(names=NINE + [SIX[2]])
		self.assertTrue(any("twice" in f for f in findings))
		findings = self.check(expected=NINE + [SIX[2]])
		self.assertTrue(any(SIX[2] in f and "twice" in f for f in findings))

	def test_a_wrong_version(self):
		old = [n.replace("1.2.3", "1.2.2") if "macos-x64" in n else n for n in NINE]
		findings = self.check(names=old)
		self.assertIn("unexpected asset reforgeon-1.2.2-macos-x64-portable.zip", findings)
		self.assertIn("asset reforgeon-1.2.3-macos-x64-portable.zip is missing", findings)
		self.assertTrue(self.check(expected=old))
		self.assertTrue(self.check(version="1.2.4"))

	def test_the_draft_rules_still_apply(self):
		self.assertTrue(vd.verify(view9(isDraft=False), "v1.2.3", NINE, version="1.2.3"))
		self.assertTrue(vd.verify(view9(tagName="v9"), "v1.2.3", NINE, version="1.2.3"))
		empty = view9()
		empty["assets"][4]["size"] = 0
		self.assertTrue(any("empty" in f for f in vd.verify(empty, "v1.2.3", NINE, version="1.2.3")))

	def test_a_version_that_is_not_the_tag_is_refused(self):
		self.assertTrue(any("tag" in f for f in vd.verify(view9(), "v1.2.3", NINE, version="1.2.4")))

	def test_cli_with_version(self):
		with tempfile.TemporaryDirectory() as d:
			p = pathlib.Path(d) / "v.json"
			p.write_text(json.dumps(view9()), encoding="utf-8")
			args = [str(p), "--tag", "v1.2.3", "--version", "1.2.3"] + [x for n in NINE for x in ("--asset", n)]
			with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
				self.assertEqual(vd.main(args), 0)
				self.assertEqual(vd.main(args[:-2]), 1)  # SHA256SUMS dropped from the expected list
				self.assertEqual(vd.main(args + ["--version", "x"]), 2)


TARGETS = ["windows-x64", "windows-arm64", "linux-x64", "linux-arm64", "macos-arm64", "macos-x64"]
ARCHIVE = dict(zip(TARGETS, SIX))


def sha(data):
	return hashlib.sha256(data).hexdigest()


class Stage(unittest.TestCase):
	"""The artefact folders of the six build jobs are checked, then copied by exact name (EPIC-024 TASK-465)."""

	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.dir = pathlib.Path(self.tmp.name)
		self.incoming = self.dir / "incoming"
		self.out = self.dir / "dist"
		self.data = {}
		for target in TARGETS:
			folder = self.incoming / target
			folder.mkdir(parents=True)
			archive = ARCHIVE[target]
			self.data[target] = ("archive of " + target).encode()
			(folder / archive).write_bytes(self.data[target])
			lines = [f"{sha(self.data[target])}  {archive}"]
			if target == "windows-x64":
				(folder / "SBOM.cdx.json").write_bytes(b"{}\n")
				(folder / "THIRD_PARTY_LICENSES.txt").write_bytes(b"licences\n")
				lines.append(f"{sha(b'{}' + bytes([10]))}  SBOM.cdx.json")
				sums = "build.sha256"
			else:
				sums = f"build-{target}.sha256"
			(folder / sums).write_text("\n".join(sorted(lines)) + "\n", encoding="utf-8", newline="\n")

	def tearDown(self):
		self.tmp.cleanup()

	SBOM_KEY = "windows-x64/SBOM.cdx.json"

	def run_stage(self, expect=True, out=None, files=True):
		expected = {t: sha(self.data[t]) for t in TARGETS} if expect is True else expect
		expected_files = {self.SBOM_KEY: sha(b"{}" + bytes([10]))} if files is True else files
		return vd.stage(self.incoming, out or self.out, "1.2.3", expected, expected_files)

	def sums_path(self, target):
		return self.incoming / target / ("build.sha256" if target == "windows-x64" else f"build-{target}.sha256")

	def assertRefused(self, needle, **kw):
		findings, subjects = self.run_stage(**kw)
		self.assertTrue(any(needle in f for f in findings), f"{needle!r} not in {findings}")
		self.assertEqual(subjects, [])
		self.assertFalse(self.out.exists() and any(self.out.iterdir()), "something was copied")

	def test_good_folders_are_copied_by_exact_name(self):
		findings, subjects = self.run_stage()
		self.assertEqual(findings, [])
		self.assertEqual(sorted(p.name for p in self.out.iterdir()), sorted(SIX + ["SBOM.cdx.json"]))
		self.assertEqual(subjects, [str(self.out / n) for n in SIX])
		self.assertEqual((self.out / SIX[2]).read_bytes(), self.data["linux-x64"])
		for name in SIX:
			self.assertNotIn("*", str(self.out / name))

	def test_the_licence_file_and_the_checksum_files_are_not_copied(self):
		self.run_stage()
		names = {p.name for p in self.out.iterdir()}
		self.assertNotIn("THIRD_PARTY_LICENSES.txt", names)
		self.assertFalse(any(n.endswith(".sha256") for n in names))

	def test_an_archive_of_another_target_is_refused(self):
		(self.incoming / "linux-x64" / SIX[4]).write_bytes(b"x")
		self.assertRefused("unexpected file " + SIX[4])
		(self.incoming / "linux-x64" / SIX[4]).unlink()
		(self.incoming / "linux-x64" / SIX[2]).unlink()
		(self.incoming / "linux-x64" / SIX[4]).write_bytes(self.data["linux-x64"])
		self.assertRefused("is missing")

	def test_an_extra_file_is_refused(self):
		(self.incoming / "macos-x64" / "notes.txt").write_bytes(b"x")
		self.assertRefused("unexpected file notes.txt")

	def test_the_windows_job_may_hold_only_what_it_uploads(self):
		(self.incoming / "windows-x64" / "THIRD_PARTY_LICENSES.txt").unlink()
		self.assertRefused("THIRD_PARTY_LICENSES.txt is missing")
		(self.incoming / "windows-x64" / "THIRD_PARTY_LICENSES.txt").write_bytes(b"x")
		(self.incoming / "windows-x64" / "update-manifest-windows-x64.json").write_bytes(b"x")
		self.assertRefused("unexpected file update-manifest-windows-x64.json")

	def test_a_missing_file_is_refused(self):
		for target in TARGETS:
			p = self.sums_path(target)
			saved = p.read_bytes()
			p.unlink()
			self.assertRefused(f"{p.name} is missing")
			p.write_bytes(saved)
		self.run_stage()

	def test_a_subfolder_is_refused(self):
		(self.incoming / "linux-arm64" / "sub").mkdir()
		self.assertRefused("is a folder")

	def test_a_link_is_refused(self):
		target = self.dir / "elsewhere"
		target.write_bytes(b"x")
		link = self.incoming / "macos-arm64" / "link.txt"
		try:
			os.symlink(target, link)
		except (OSError, NotImplementedError) as err:
			self.skipTest(f"this computer cannot make a symbolic link: {err}")
		self.assertRefused("is a link")

	def test_a_link_is_refused_even_where_this_computer_cannot_make_one(self):
		real = vd.entry_kind
		with mock.patch.object(vd, "entry_kind", side_effect=lambda e: "link" if e.name == SIX[2] else real(e)):
			self.assertRefused("is a link")
		with mock.patch.object(vd, "entry_kind", side_effect=lambda e: "link" if e.name == "linux-x64" else real(e)):
			self.assertRefused("linux-x64 is a link, not a folder")

	def test_kinds_of_real_entries(self):
		(self.dir / "d").mkdir()
		(self.dir / "f").write_bytes(b"x")
		with os.scandir(self.dir) as it:
			kinds = {e.name: vd.entry_kind(e) for e in it}
		self.assertEqual((kinds["d"], kinds["f"]), ("folder", "file"))

	def test_an_archive_that_is_a_link_is_refused(self):
		archive = self.incoming / "macos-arm64" / SIX[4]
		real = self.dir / "real"
		real.write_bytes(self.data["macos-arm64"])
		archive.unlink()
		try:
			os.symlink(real, archive)
		except (OSError, NotImplementedError) as err:
			self.skipTest(f"this computer cannot make a symbolic link: {err}")
		self.assertRefused("is a link")

	def test_the_checksum_file_must_list_exactly_the_expected_names(self):
		for target in TARGETS:
			p = self.sums_path(target)
			saved = p.read_text(encoding="utf-8")
			good = f"{sha(self.data[target])}  {ARCHIVE[target]}"
			cases = {
				"repeats": good + "\n" + good + "\n" + (saved.split("\n")[1] + "\n" if target == "windows-x64" else ""),
				"another name": saved.replace(ARCHIVE[target], "reforgeon-1.2.3-freebsd-x64-portable.zip"),
				"a path": saved.replace(f"  {ARCHIVE[target]}", f"  ../{ARCHIVE[target]}"),
				"a sub path": saved.replace(f"  {ARCHIVE[target]}", f"  d/{ARCHIVE[target]}"),
				"an extra name": saved + f"{'0' * 64}  other.bin\n",
				"empty": "",
				"no hash": f"  {ARCHIVE[target]}\n",
				"upper case hash": saved.replace(sha(self.data[target]), sha(self.data[target]).upper()),
			}
			for label, text in cases.items():
				p.write_text(text, encoding="utf-8", newline="\n")
				findings, subjects = self.run_stage()
				self.assertTrue(findings, f"{target}: {label}")
				self.assertEqual(subjects, [])
				self.assertFalse(self.out.exists())
			p.write_text(saved, encoding="utf-8", newline="\n")
		self.assertEqual(self.run_stage()[0], [])

	def test_a_wrong_checksum_is_refused(self):
		p = self.sums_path("linux-x64")
		p.write_text(f"{'0' * 64}  {SIX[2]}\n", encoding="utf-8", newline="\n")
		self.assertRefused("does not match its checksum file")

	def test_an_archive_changed_after_its_job_is_refused_by_the_job_output(self):
		expected = {t: sha(self.data[t]) for t in TARGETS}
		expected["linux-arm64"] = sha(b"what the job said")
		self.assertRefused("is not the SHA-256 that the job gave", expect=expected)

	def test_every_job_output_is_required(self):
		expected = {t: sha(self.data[t]) for t in TARGETS if t != "macos-x64"}
		self.assertRefused("no SHA-256 from the job", expect=expected)
		self.assertRefused("not a SHA-256", expect=dict({t: sha(self.data[t]) for t in TARGETS}, **{"macos-x64": "xyz"}))
		self.assertRefused("unknown target", expect=dict({t: sha(self.data[t]) for t in TARGETS}, **{"beos-x64": "0" * 64}))

	def test_a_missing_or_extra_folder_is_refused(self):
		for target in TARGETS:
			folder = self.incoming / target
			moved = self.dir / "moved"
			folder.rename(moved)
			self.assertRefused(f"the folder {target} is missing")
			moved.rename(folder)
		(self.incoming / "freebsd-x64").mkdir()
		self.assertRefused("unexpected entry freebsd-x64")

	def test_a_file_in_the_incoming_root_is_refused(self):
		(self.incoming / "stray.txt").write_bytes(b"x")
		self.assertRefused("unexpected entry stray.txt")

	def test_an_existing_destination_is_refused(self):
		self.out.mkdir()
		(self.out / "other").write_bytes(b"x")
		findings, subjects = self.run_stage()
		self.assertTrue(any("is not empty" in f for f in findings), findings)
		self.assertEqual((self.out / "other").read_bytes(), b"x")
		self.assertEqual([p.name for p in self.out.iterdir()], ["other"])

	def test_a_destination_that_is_a_file_is_refused(self):
		self.out.write_bytes(b"x")
		findings, _ = self.run_stage()
		self.assertTrue(any("is not a folder" in f for f in findings), findings)

	def test_an_empty_destination_is_accepted(self):
		self.out.mkdir()
		self.assertEqual(self.run_stage()[0], [])

	def test_the_copy_never_overwrites(self):
		self.out.mkdir()
		with mock.patch.object(vd, "check_destination", return_value=[]):
			(self.out / SIX[0]).write_bytes(b"planted")
			findings, _ = self.run_stage()
		self.assertTrue(any("already exists" in f for f in findings), findings)
		self.assertEqual((self.out / SIX[0]).read_bytes(), b"planted")

	def test_nothing_is_copied_before_every_folder_passed(self):
		(self.incoming / "macos-x64" / "extra").write_bytes(b"x")
		self.assertRefused("unexpected file extra")

	def test_a_bad_version_is_refused(self):
		findings, _ = vd.stage(self.incoming, self.out, "1.2", {}, {})
		self.assertTrue(any("not X.Y.Z" in f for f in findings))

	def test_a_changed_sbom_with_a_matching_checksum_line_is_refused(self):
		evil = b"changed sbom" + bytes([10])
		(self.incoming / "windows-x64" / "SBOM.cdx.json").write_bytes(evil)
		sums = self.sums_path("windows-x64")
		lines = [f"{sha(self.data['windows-x64'])}  {SIX[0]}", f"{sha(evil)}  SBOM.cdx.json"]
		sums.write_text("\n".join(sorted(lines)) + "\n", encoding="utf-8", newline="\n")
		self.assertRefused("windows-x64: SBOM.cdx.json is not the SHA-256 that the job gave")

	def test_every_copied_file_needs_a_digest_that_does_not_come_from_the_artefact(self):
		self.assertRefused("windows-x64: no SHA-256 from the job for SBOM.cdx.json", files={})
		self.assertRefused("is not the SHA-256 that the job gave", files={self.SBOM_KEY: sha(b"other")})
		self.assertRefused("the job output for SBOM.cdx.json is not a SHA-256", files={self.SBOM_KEY: "xyz"})
		self.assertRefused("the job output for SBOM.cdx.json is not a SHA-256", files={self.SBOM_KEY: sha(b"{}" + bytes([10])).upper()})
		good = {self.SBOM_KEY: sha(b"{}" + bytes([10]))}
		self.assertRefused("unknown file linux-x64/evil.txt in the job outputs", files=dict(good, **{"linux-x64/evil.txt": "0" * 64}))
		self.assertRefused("unknown file windows-x64/THIRD_PARTY_LICENSES.txt", files=dict(good, **{"windows-x64/THIRD_PARTY_LICENSES.txt": "0" * 64}))
		self.assertRefused("unknown file windows-x64/" + SIX[0], files=dict(good, **{"windows-x64/" + SIX[0]: sha(self.data["windows-x64"])}))
		self.assertRefused("unknown file windows-arm64/SBOM.cdx.json", files=dict(good, **{"windows-arm64/SBOM.cdx.json": "0" * 64}))

	def test_the_files_to_check_come_from_the_same_table_as_the_files_to_copy(self):
		spec = vd.load_targets()
		for target, tspec in spec.items():
			archive, sums, copied, uploaded = vd.target_layout(target, tspec, "1.2.3")
			self.assertEqual(copied[0], archive)
			self.assertTrue(set(copied) <= uploaded)
			self.assertEqual(vd.required_file_digests(target, copied, archive), [n for n in copied if n != archive])
		with mock.patch.dict(vd.COPIED_EXTRA, {"linux-x64": ("new-file.txt",)}):
			(self.incoming / "linux-x64" / "new-file.txt").write_bytes(b"x")
			findings, subjects = self.run_stage()
		self.assertTrue(any("linux-x64: no SHA-256 from the job for new-file.txt" in f for f in findings), findings)
		self.assertEqual(subjects, [])

	def test_the_artefacts_never_bring_the_notes_or_the_sums(self):
		for target in TARGETS:
			for name in ("RELEASE_NOTES.md", "SHA256SUMS"):
				p = self.incoming / target / name
				p.write_bytes(b"x")
				self.assertRefused(f"{target}: unexpected file {name}")
				p.unlink()
		self.assertEqual(self.run_stage()[0], [])
		self.assertNotIn("RELEASE_NOTES.md", {p.name for p in self.out.iterdir()})

	def test_a_file_that_changes_between_the_check_and_the_copy_is_refused(self):
		real = vd.copy_file

		def changing(src, dst):
			real(src, dst)
			if dst.name == "SBOM.cdx.json":
				with open(dst, "ab") as fh:
					fh.write(b"x")

		with mock.patch.object(vd, "copy_file", side_effect=changing):
			findings, subjects = self.run_stage()
		self.assertTrue(any("SBOM.cdx.json changed between the check and the copy" in f for f in findings), findings)
		self.assertEqual(subjects, [])
		self.assertEqual(list(self.out.iterdir()), [], "a failed stage leaves no file behind")

	def test_a_source_that_changes_after_the_check_is_refused(self):
		real = vd.copy_file

		def swapped(src, dst):
			if src.name == SIX[3]:
				src.write_bytes(b"replaced after the check")
			real(src, dst)

		with mock.patch.object(vd, "copy_file", side_effect=swapped):
			findings, subjects = self.run_stage()
		self.assertTrue(any(f"{SIX[3]} changed between the check and the copy" in f for f in findings), findings)
		self.assertEqual(subjects, [])
		self.assertEqual(list(self.out.iterdir()), [])

	def test_a_failure_after_a_copy_fails_the_command_and_leaves_nothing_to_use(self):
		real = vd.copy_file

		def changing(src, dst):
			real(src, dst)
			if dst.name == SIX[5]:
				dst.write_bytes(b"bad")

		args = ["stage", "--version", "1.2.3", "--incoming", str(self.incoming), "--out", str(self.out), "--subjects-out", str(self.dir / "s.txt")]
		args += [x for t in TARGETS for x in ("--expect", f"{t}={sha(self.data[t])}")]
		args += ["--expect-file", f"windows-x64/SBOM.cdx.json={sha(b'{}' + bytes([10]))}"]
		with mock.patch.object(vd, "copy_file", side_effect=changing), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
			self.assertEqual(vd.main(args), 1)
		self.assertEqual(list(self.out.iterdir()), [])
		self.assertFalse((self.dir / "s.txt").exists(), "no subject list is written after a failure")

	def test_cli(self):
		subjects = self.dir / "subjects.txt"
		args = ["stage", "--version", "1.2.3", "--incoming", str(self.incoming), "--out", str(self.out), "--subjects-out", str(subjects)]
		args += [x for t in TARGETS for x in ("--expect", f"{t}={sha(self.data[t])}")]
		args += ["--expect-file", f"windows-x64/SBOM.cdx.json={sha(b'{}' + bytes([10]))}"]
		with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
			self.assertEqual(vd.main(args), 0)
			self.assertEqual(subjects.read_text(encoding="utf-8").splitlines(), [str(self.out / n) for n in SIX])
			self.assertEqual(vd.main(args), 1)  # the destination now exists and is not empty
			self.assertEqual(vd.main(["stage", "--version", "1.2.3"]), 2)
			self.assertEqual(vd.main(args[:-1] + ["bad"]), 2)
			self.assertEqual(vd.main(args + args[-2:]), 2)  # the same --expect-file twice


if __name__ == "__main__":
	unittest.main()
