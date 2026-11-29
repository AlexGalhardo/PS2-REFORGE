import contextlib
import hashlib
import io
import json
import os
import pathlib
import plistlib
import shutil
import stat
import tempfile
import unittest
import zipfile

from helpers import REPO_ROOT, load
from macos_fixtures import X86_64, make_macho

pm = load("package_macos")
ccm = load("check_content_macos")

VERSION = pm.workspace_version()
ROOT = f"reforgeon-{VERSION}"
APP = f"{ROOT}/REFORGEON.app/Contents"
COMMIT = "0123456789abcdef0123456789abcdef01234567"
ICON = REPO_ROOT / "docs" / "assets" / "brand" / "icon-512.png"
DATE = (2026, 11, 28, 0, 0, 0)


def read_all(path):
	with zipfile.ZipFile(path) as zf:
		return [
			{"name": i.filename, "data": b"" if i.is_dir() else zf.read(i), "mode": (i.external_attr >> 16) & 0xFFFF,
			 "flags": i.flag_bits}
			for i in zf.infolist()
		]


def write_all(path, entries):
	with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as zf:
		for e in entries:
			info = zipfile.ZipInfo(e["name"], DATE)
			info.create_system = 3
			info.external_attr = e["mode"] << 16
			info.flag_bits |= e.get("flags", 0)
			zf.writestr(info, e["data"], compress_type=zipfile.ZIP_DEFLATED)


def find(entries, suffix):
	return next(e for e in entries if e["name"].endswith(suffix))


def rebuild_manifest(entries):
	"""Make MANIFEST.json agree with the files again, so a test isolates one rule."""
	manifest = find(entries, "/MANIFEST.json")
	doc = json.loads(manifest["data"])
	listed = []
	for e in entries:
		rel = e["name"][len(ROOT) + 1:]
		if e["name"].endswith("/") or not rel or rel == "MANIFEST.json":
			continue
		listed.append({"path": rel, "size": len(e["data"]), "sha256": hashlib.sha256(e["data"]).hexdigest(),
					   "mode": oct(stat.S_IMODE(e["mode"]))})
	doc["files"] = sorted(listed, key=lambda f: f["path"])
	manifest["data"] = (json.dumps(doc, indent=2, sort_keys=True) + "\n").encode("utf-8")


class Case(unittest.TestCase):
	@classmethod
	def setUpClass(cls):
		cls.tmp = tempfile.TemporaryDirectory()
		base = pathlib.Path(cls.tmp.name)
		target = base / "release"
		target.mkdir()
		(target / "reforgeon").write_bytes(make_macho())
		(target / "reforgeon-app").write_bytes(make_macho(size=8192))
		sbom = base / "SBOM.cdx.json"
		sbom.write_text(json.dumps({"bomFormat": "CycloneDX"}), encoding="utf-8")
		lic = base / "THIRD_PARTY_LICENSES.txt"
		lic.write_text("texts", encoding="utf-8")
		cls.good = pm.package(VERSION, target, base / "dist", sbom, lic, COMMIT, "1795887025", "rustc", ICON)
		cls.entries = read_all(cls.good)

	@classmethod
	def tearDownClass(cls):
		cls.tmp.cleanup()

	def setUp(self):
		self.work = tempfile.TemporaryDirectory()
		self.dir = pathlib.Path(self.work.name)

	def tearDown(self):
		self.work.cleanup()

	def check(self, mutate, manifest=True, extra=()):
		entries = [dict(e) for e in self.entries]
		result = mutate(entries)
		entries = result if result is not None else entries
		if manifest:
			rebuild_manifest(entries)
		path = self.dir / "t.zip"
		write_all(path, entries)
		err = io.StringIO()
		with contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
			code = ccm.main([str(path), *extra])
		return code, err.getvalue()

	def assertFinding(self, mutate, text, **kw):
		code, err = self.check(mutate, **kw)
		self.assertEqual(code, 1, err)
		self.assertIn(text, err)

	def test_the_good_archive_passes_as_a_zip_and_as_a_staged_folder(self):
		staged = self.dir / "staged"
		with zipfile.ZipFile(self.good) as zf:
			zf.extractall(staged)
			# extractall drops the modes, which the check reads from a folder on Linux and macOS
			for info in zf.infolist():
				os.chmod(staged / info.filename, stat.S_IMODE(info.external_attr >> 16))
		with contextlib.redirect_stdout(io.StringIO()):
			self.assertEqual(ccm.main([str(self.good)]), 0)
			self.assertEqual(ccm.main([str(staged / ROOT)]), 0)

	def test_an_untouched_rewrite_passes(self):
		self.assertEqual(self.check(lambda e: None), (0, ""))

	def test_names_and_layout(self):
		def extra(e):
			e.append({"name": f"{ROOT}/extra.txt", "data": b"x", "mode": stat.S_IFREG | 0o644})

		def missing(e):
			return [x for x in e if not x["name"].endswith("/LICENSE-MIT")]

		def two_roots(e):
			e.append({"name": "reforgeon-9.9.9/", "data": b"", "mode": stat.S_IFDIR | 0o755})

		def bad_root(e):
			for x in e:
				x["name"] = x["name"].replace(ROOT, "reforgeon", 1)

		self.assertFinding(extra, "not on the allow-list")
		self.assertFinding(missing, "required entry is missing")
		self.assertFinding(two_roots, "more than one top-level folder")
		self.assertFinding(bad_root, "top-level folder is not reforgeon-X.Y.Z", manifest=False)

		def traversal(e):
			e.append({"name": f"{ROOT}/../evil", "data": b"x", "mode": stat.S_IFREG | 0o644})

		def backslash(e):
			e.append({"name": f"{ROOT}\\evil", "data": b"x", "mode": stat.S_IFREG | 0o644})

		def duplicate(e):
			e.append({"name": f"{ROOT}/license.md", "data": b"x", "mode": stat.S_IFREG | 0o644})

		self.assertFinding(traversal, "path traversal component")
		if os.sep == "/":  # zipfile turns a backslash into a slash on Windows
			self.assertFinding(backslash, "backslash in name")
		self.assertFinding(duplicate, "duplicate of")

	def test_modes_and_links(self):
		def not_exec(e):
			find(e, "/reforgeon")["mode"] = stat.S_IFREG | 0o644

		def exec_text(e):
			find(e, "/LICENSE-MIT")["mode"] = stat.S_IFREG | 0o755

		def setuid(e):
			find(e, "/reforgeon")["mode"] = stat.S_IFREG | 0o4755

		def link(e):
			find(e, "/LICENSE-MIT")["mode"] = stat.S_IFLNK | 0o777

		def dir_mode(e):
			find(e, "/MacOS/")["mode"] = stat.S_IFDIR | 0o700

		self.assertFinding(not_exec, "mode 0o644, expected 0o755")
		self.assertFinding(exec_text, "mode 0o755, expected 0o644")
		self.assertFinding(setuid, "expected 0o755")
		self.assertFinding(link, "symbolic link")
		self.assertFinding(dir_mode, "expected 0o755")

	def test_a_name_that_differs_only_in_case_and_a_zip_without_unix_modes(self):
		def lower(e):
			find(e, "/LICENSE-MIT")["name"] = f"{ROOT}/license-mit"

		self.assertFinding(lower, "differs in case", manifest=False)
		path = self.dir / "nomode.zip"
		with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as zf:
			for e in self.entries:
				info = zipfile.ZipInfo(e["name"], DATE)
				info.create_system = 0
				zf.writestr(info, e["data"])
		err = io.StringIO()
		with contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
			self.assertEqual(ccm.main([str(path)]), 1)
		self.assertIn("expected 0o", err.getvalue())

	def test_encrypted_entries_are_refused(self):
		path = self.dir / "enc.zip"
		write_all(path, [dict(e) for e in self.entries])
		raw = bytearray(path.read_bytes())
		at = raw.index(b"PK", raw.index(b"LICENSE-MIT") - 80)
		while bytes(raw[at + 46:at + 46 + len(ROOT) + 12]) != f"{ROOT}/LICENSE-MIT".encode():
			at = raw.index(b"PK", at + 4)
		raw[at + 8] |= 1
		path.write_bytes(bytes(raw))
		err = io.StringIO()
		with contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
			self.assertEqual(ccm.main([str(path)]), 1)
		self.assertIn("encrypted entry", err.getvalue())

	def test_executables(self):
		def wrong_cpu(e):
			find(e, "/MacOS/reforgeon-app")["data"] = make_macho(cpu=X86_64, size=8192)

		def old_min(e):
			find(e, "/reforgeon")["data"] = make_macho(minos=(10, 13, 0))

		def unsigned(e):
			find(e, "/reforgeon")["data"] = make_macho(signature=None)

		def cert(e):
			find(e, "/reforgeon")["data"] = make_macho(signature="certificate")

		def elf(e):
			find(e, "/reforgeon")["data"] = b"\x7fELF" + b"\x00" * 100

		def pe(e):
			find(e, "/MacOS/reforgeon-app")["data"] = b"MZ" + b"\x00" * 100

		self.assertFinding(wrong_cpu, "the CPU type is not arm64")
		self.assertFinding(old_min, "the minimum macOS is 10.13.0")
		self.assertFinding(unsigned, "there is no code signature")
		self.assertFinding(cert, "carries a certificate")
		self.assertFinding(elf, "not a 64-bit little-endian Mach-O")
		self.assertFinding(pe, "not a 64-bit little-endian Mach-O")

	def test_the_other_cpu_passes_with_its_flag(self):
		entries = [dict(e) for e in self.entries]
		find(entries, "/reforgeon")["data"] = make_macho(cpu=X86_64)
		find(entries, "/MacOS/reforgeon-app")["data"] = make_macho(cpu=X86_64, size=8192)
		rebuild_manifest(entries)
		manifest = find(entries, "/MANIFEST.json")
		doc = json.loads(manifest["data"])
		doc["target"] = "x86_64-apple-darwin"
		manifest["data"] = json.dumps(doc).encode("utf-8")
		path = self.dir / "intel.zip"
		write_all(path, entries)
		with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
			self.assertEqual(ccm.main([str(path), "--arch", "x86_64"]), 0)
			self.assertEqual(ccm.main([str(path)]), 1)

	def test_the_information_property_list(self):
		def edit(e, **changes):
			plist = find(e, "/Info.plist")
			doc = plistlib.loads(plist["data"])
			for key, value in changes.items():
				if value is None:
					del doc[key]
				else:
					doc[key] = value
			plist["data"] = plistlib.dumps(doc)

		self.assertFinding(lambda e: edit(e, LSEnvironment={"A": "b"}), "key that is not allowed: LSEnvironment")
		self.assertFinding(lambda e: edit(e, NSAppTransportSecurity={}), "NSAppTransportSecurity")
		self.assertFinding(lambda e: edit(e, CFBundleIdentifier="com.example.other"), "CFBundleIdentifier")
		self.assertFinding(lambda e: edit(e, CFBundleShortVersionString="0.0.1"), "CFBundleShortVersionString")
		self.assertFinding(lambda e: edit(e, LSMinimumSystemVersion="10.15"), "LSMinimumSystemVersion")
		self.assertFinding(lambda e: edit(e, NSHighResolutionCapable=False), "NSHighResolutionCapable")
		self.assertFinding(lambda e: edit(e, CFBundleExecutable="other"), "CFBundleExecutable")
		self.assertFinding(lambda e: edit(e, CFBundleIconFile=None), "CFBundleIconFile")
		self.assertFinding(lambda e: find(e, "/Info.plist").update(data=b"<plist"), "does not parse")

	def test_the_icon(self):
		self.assertFinding(lambda e: find(e, ".icns").update(data=b"icns" + b"\x00" * 20), "icns")
		self.assertFinding(lambda e: find(e, ".icns").update(data=find(e, ".icns")["data"] + b"x"), "length field")

	def test_the_notice_and_the_readme(self):
		def readme(e, old, new):
			item = find(e, "/README-MACOS.txt")
			item["data"] = item["data"].decode("utf-8").replace(old, new).encode("utf-8")

		self.assertFinding(lambda e: readme(e, "EXPERIMENTAL, UNTESTED ON REAL HARDWARE", "READY"), "untested on real hardware")
		self.assertFinding(lambda e: readme(e, "NOT notarised", "notarised"), "not notarised")
		self.assertFinding(lambda e: readme(e, "Open Anyway", "Allow"), "Open Anyway")
		self.assertFinding(lambda e: readme(e, "Source and licences", "spctl --master-disable"), "master-disable")
		self.assertFinding(lambda e: readme(e, "is not affiliated with", "is partner of"), "non-affiliation")
		self.assertFinding(lambda e: readme(e, f"v{VERSION}", "v0.0.0"), "tag of this version")

	def test_content_that_is_not_what_its_name_says(self):
		self.assertFinding(lambda e: find(e, "/LICENSE-MIT").update(data=b"\x7fELF" + b"\x00" * 30), "ELF header")
		self.assertFinding(lambda e: find(e, "/LICENSE-MIT").update(data=b"MZ\x90\x00"), "PE content")
		self.assertFinding(lambda e: find(e, "/LICENSE-MIT").update(data=make_macho()), "Mach-O content")
		self.assertFinding(lambda e: find(e, "/LICENSE-MIT").update(data=b"PK\x03\x04" + b"\x00" * 30), "nested zip")
		self.assertFinding(lambda e: find(e, "/SBOM.cdx.json").update(data=b"{not json"), "not valid JSON")
		self.assertFinding(lambda e: find(e, "/SBOM.cdx.json").update(data=b"{}"), "not a CycloneDX document")

	def test_the_manifest(self):
		def edit(e, fn):
			doc = json.loads(find(e, "/MANIFEST.json")["data"])
			fn(doc)
			find(e, "/MANIFEST.json")["data"] = json.dumps(doc).encode("utf-8")

		self.assertFinding(lambda e: edit(e, lambda d: d["files"].pop()), "is not listed", manifest=False)
		self.assertFinding(lambda e: edit(e, lambda d: d["files"].append({"path": "ghost"})), "lists 'ghost'", manifest=False)
		self.assertFinding(lambda e: edit(e, lambda d: d["files"][0].update(sha256="0" * 64)), "hash or size", manifest=False)
		self.assertFinding(lambda e: edit(e, lambda d: d["files"][0].update(mode="0o777")), "mode of", manifest=False)
		self.assertFinding(lambda e: edit(e, lambda d: d.update(version="0.0.1")), "version is", manifest=False)
		self.assertFinding(lambda e: edit(e, lambda d: d.update(signing="Developer ID")), "signing is", manifest=False)
		self.assertFinding(lambda e: edit(e, lambda d: d.update(minimum_macos="10.15")), "minimum_macos", manifest=False)
		self.assertFinding(lambda e: find(e, "/MANIFEST.json").update(data=b"nope"), "not valid JSON", manifest=False)

	def test_the_bundle_seal(self):
		def seal(e, with_resources=True):
			e.append({"name": f"{APP}/_CodeSignature/", "data": b"", "mode": stat.S_IFDIR | 0o755})
			if with_resources:
				e.append({"name": f"{APP}/_CodeSignature/CodeResources", "data": plistlib.dumps({"files": {}}),
						  "mode": stat.S_IFREG | 0o644})

		self.assertEqual(self.check(seal, extra=["--require-seal"])[0], 0)
		self.assertEqual(self.check(seal)[0], 0)
		self.assertFinding(lambda e: seal(e, False), "seal is incomplete")
		self.assertFinding(lambda e: None, "seal is incomplete", extra=["--require-seal"])
		self.assertFinding(lambda e: e.append({"name": f"{APP}/_CodeSignature/CodeResources", "data": b"<x",
											   "mode": stat.S_IFREG | 0o644}) or seal(e, False), "does not parse")

	def test_usage_errors(self):
		with contextlib.redirect_stderr(io.StringIO()), contextlib.redirect_stdout(io.StringIO()):
			self.assertEqual(ccm.main([]), 2)
			self.assertEqual(ccm.main([str(self.dir / "missing.zip")]), 1)
			bad = self.dir / "bad.toml"
			bad.write_text("not toml [", encoding="utf-8")
			self.assertEqual(ccm.main([str(self.good), "--allowlist", str(bad)]), 2)
			notzip = self.dir / "x.zip"
			notzip.write_bytes(b"nope")
			self.assertEqual(ccm.main([str(notzip)]), 1)


if __name__ == "__main__":
	unittest.main()
