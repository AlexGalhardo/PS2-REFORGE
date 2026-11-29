import contextlib
import copy
import io
import json
import os
import pathlib
import tempfile
import unittest
from unittest import mock

from helpers import REPO_ROOT, load

gs = load("gen_sbom")
cn = load("check_notices")

COMMIT = "0123456789abcdef0123456789abcdef01234567"
EPOCH = "1795887025"
HASH_A = "a" * 64
REG = "registry+https://github.com/rust-lang/crates.io-index"


def pkg(name, version, lic="MIT", source=REG):
	return {"id": f"{name} {version}", "name": name, "version": version, "license": lic, "source": source}


def meta():
	packages = [
		pkg("reforgeon-cli", "1.0.0", "MIT OR Apache-2.0", source=None),
		pkg("reforgeon-core", "1.0.0", "MIT OR Apache-2.0", source=None),
		pkg("alpha", "2.0.0"),
		pkg("beta", "3.0.0", None),
		pkg("devonly", "9.9.9"),
	]
	edge = lambda d, k=None: {"pkg": d, "dep_kinds": [{"kind": k, "target": None}]}  # noqa: E731
	nodes = [
		{"id": "reforgeon-cli 1.0.0", "deps": [edge("reforgeon-core 1.0.0"), edge("devonly 9.9.9", "dev")]},
		{"id": "reforgeon-core 1.0.0", "deps": [edge("alpha 2.0.0"), edge("beta 3.0.0")]},
		{"id": "alpha 2.0.0", "deps": [edge("beta 3.0.0")]},
		{"id": "beta 3.0.0", "deps": []},
		{"id": "devonly 9.9.9", "deps": []},
	]
	return {"packages": packages, "workspace_members": ["reforgeon-cli 1.0.0", "reforgeon-core 1.0.0"], "resolve": {"nodes": nodes}}


CHECKSUMS = {("alpha", "2.0.0"): HASH_A}


class SbomShape(unittest.TestCase):
	def setUp(self):
		self.bom = gs.build_bom(meta(), CHECKSUMS, COMMIT, EPOCH)

	def test_valid_structure(self):
		self.assertEqual(gs.validate_structure(self.bom), [])

	def test_required_fields_and_formats(self):
		self.assertEqual(self.bom["bomFormat"], "CycloneDX")
		self.assertEqual(self.bom["specVersion"], "1.5")
		self.assertEqual(self.bom["serialNumber"], "urn:uuid:01234567-89ab-cdef-0123-456789abcdef")
		self.assertEqual(self.bom["metadata"]["timestamp"], "2026-11-28T17:30:25Z")
		self.assertEqual(self.bom["metadata"]["component"]["version"], "1.0.0")

	def test_components_cover_the_release_graph_only(self):
		refs = [c["bom-ref"] for c in self.bom["components"]]
		self.assertEqual(refs, sorted(refs))
		self.assertEqual(refs, ["pkg:cargo/alpha@2.0.0", "pkg:cargo/beta@3.0.0", "pkg:cargo/reforgeon-cli@1.0.0", "pkg:cargo/reforgeon-core@1.0.0"])
		self.assertEqual(len(refs), len(set(refs)))

	def test_licence_hash_purl_and_source(self):
		by = {c["name"]: c for c in self.bom["components"]}
		self.assertEqual(by["alpha"]["licenses"], [{"expression": "MIT"}])
		self.assertEqual(by["alpha"]["hashes"], [{"alg": "SHA-256", "content": HASH_A}])
		self.assertEqual(by["alpha"]["purl"], "pkg:cargo/alpha@2.0.0")
		self.assertNotIn("licenses", by["beta"])
		self.assertNotIn("hashes", by["beta"])
		self.assertEqual(by["reforgeon-core"]["properties"], [{"name": "cargo:source", "value": "workspace"}])
		self.assertEqual(by["alpha"]["properties"], [{"name": "cargo:source", "value": "registry"}])

	def test_dependencies_follow_normal_edges(self):
		deps = {d["ref"]: d["dependsOn"] for d in self.bom["dependencies"]}
		self.assertEqual(deps["pkg:cargo/reforgeon-cli@1.0.0"], ["pkg:cargo/reforgeon-core@1.0.0"])
		self.assertEqual(deps["pkg:cargo/alpha@2.0.0"], ["pkg:cargo/beta@3.0.0"])

	def test_every_crate_of_the_notices_graph_is_present(self):
		sbom_refs = {c["bom-ref"] for c in self.bom["components"]}
		for name, version, _ in cn.release_graph(meta(), {"reforgeon-cli"}):
			self.assertIn(f"pkg:cargo/{name}@{version}", sbom_refs)

	def test_stable_between_runs(self):
		again = gs.build_bom(copy.deepcopy(meta()), CHECKSUMS, COMMIT, EPOCH)
		self.assertEqual(gs.serialise(self.bom), gs.serialise(again))
		self.assertTrue(gs.serialise(self.bom).endswith("}\n"))

	def test_commit_changes_serial_number(self):
		other = gs.build_bom(meta(), CHECKSUMS, "f" * 40, EPOCH)
		self.assertNotEqual(other["serialNumber"], self.bom["serialNumber"])


class SbomRejects(unittest.TestCase):
	def test_validator_catches_problems(self):
		bom = gs.build_bom(meta(), CHECKSUMS, COMMIT, EPOCH)
		broken = copy.deepcopy(bom)
		del broken["components"][0]["purl"]
		self.assertTrue(any("lacks purl" in p for p in gs.validate_structure(broken)))
		broken = copy.deepcopy(bom)
		broken["components"][1]["bom-ref"] = broken["components"][0]["bom-ref"]
		self.assertIn("bom-ref values are not unique", gs.validate_structure(broken))
		broken = copy.deepcopy(bom)
		broken["dependencies"][0]["dependsOn"].append("pkg:cargo/ghost@0")
		self.assertTrue(any("unknown ref" in p for p in gs.validate_structure(broken)))
		broken = copy.deepcopy(bom)
		broken["serialNumber"] = "x"
		broken["specVersion"] = "1.4"
		del broken["metadata"]["component"]["version"]
		self.assertEqual(len(gs.validate_structure(broken)), 3)
		broken = copy.deepcopy(bom)
		broken["components"][0]["hashes"] = [{"alg": "MD5", "content": "zz"}]
		self.assertTrue(any("malformed hash" in p for p in gs.validate_structure(broken)))

	def test_bad_lock_checksum_and_duplicates_and_roots(self):
		with self.assertRaises(RuntimeError):
			gs.build_bom(meta(), {("alpha", "2.0.0"): "nothex"}, COMMIT, EPOCH)
		dup = meta()
		dup["packages"].append(pkg("alpha", "2.0.0", source="git+https://example.invalid/x"))
		dup["packages"][-1]["id"] = "alpha-git 2.0.0"
		dup["resolve"]["nodes"][1]["deps"].append({"pkg": "alpha-git 2.0.0", "dep_kinds": [{"kind": None}]})
		dup["resolve"]["nodes"].append({"id": "alpha-git 2.0.0", "deps": []})
		with self.assertRaises(RuntimeError):
			gs.build_bom(dup, CHECKSUMS, COMMIT, EPOCH)
		with self.assertRaises(RuntimeError):
			gs.build_bom(meta(), CHECKSUMS, COMMIT, EPOCH, roots=("nothing",))


class Cli(unittest.TestCase):
	def setUp(self):
		patcher = mock.patch.dict(os.environ, {"SOURCE_DATE_EPOCH": EPOCH})
		patcher.start()
		self.addCleanup(patcher.stop)

	def test_cli_writes_deterministic_file(self):
		with tempfile.TemporaryDirectory() as d:
			d = pathlib.Path(d)
			(d / "m.json").write_text(json.dumps(meta()), encoding="utf-8")
			(d / "Cargo.lock").write_text(f'[[package]]\nname = "alpha"\nversion = "2.0.0"\nsource = "{REG}"\nchecksum = "{HASH_A}"\n', encoding="utf-8")
			base = ["--metadata", str(d / "m.json"), "--lock", str(d / "Cargo.lock"), "--commit", COMMIT]
			with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
				self.assertEqual(gs.main(base + ["--out", str(d / "o" / "1.json")]), 0)
				self.assertEqual(gs.main(base + ["--out", str(d / "2.json")]), 0)
				self.assertEqual((d / "o" / "1.json").read_bytes(), (d / "2.json").read_bytes())
				self.assertEqual(gs.main(base[:-2] + ["--commit", "nothex", "--out", str(d / "3.json")]), 1)
				self.assertEqual(gs.main([]), 2)
			self.assertFalse((d / "3.json").exists())

	def test_real_tree_sbom_validates(self):
		with tempfile.TemporaryDirectory() as d:
			out = pathlib.Path(d) / "s.json"
			with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
				self.assertEqual(gs.main(["--out", str(out), "--commit", COMMIT]), 0)
			bom = json.loads(out.read_text(encoding="utf-8"))
			self.assertEqual(gs.validate_structure(bom), [])
			names = {c["name"] for c in bom["components"]}
			self.assertIn("reforgeon-cli", names)
			self.assertTrue(REPO_ROOT.joinpath("Cargo.lock").is_file())


if __name__ == "__main__":
	unittest.main()
