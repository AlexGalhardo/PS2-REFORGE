//! The optional `stage` field of a pinned archive.

#![expect(clippy::unwrap_used, reason = "test helpers fail loudly by design")]

use reforgeon_engine::{ArchiveStage, PinSet};

const COMMIT: &str = "955a125621343c5dfbb08d3e9724fea4d6bfb299";
const SHA_A: &str = "1bcf74d06b724aeecaa6412ca85f5b26fb1da770e7cdcefa9263c9c5c3ad34b6";
const SHA_B: &str = "d471e3614733c1d4ddd61bfd19868356477d0d37bf531bf8c6cb64a7f579bd2a";
const SHA_SNAP: &str = "09c55b930f2e4913d13588c30be1201c35857322e62d5c12b618a30e1c99caa6";

fn doc(first_stage: &str, second_stage: &str) -> String {
	format!(
		r#"
schema_version = 1

[[pins]]
kind = "native-recomp"
commit = "{COMMIT}"

[pins.snapshot]
name = "ps2-reforge-engine"
file = "ps2-reforge-engine-955a12562134.tar.gz"
url = "https://example.invalid/ps2-reforge-engine-955a12562134.tar.gz"
sha256 = "{SHA_SNAP}"
size_bytes = 1576484

[[pins.toolchain.windows]]
name = "llvm-mingw"
file = "llvm-mingw-20260908-ucrt-x86_64.zip"
url = "https://example.invalid/llvm-mingw.zip"
sha256 = "{SHA_A}"
size_bytes = 190677197
{first_stage}

[[pins.toolchain.windows]]
name = "wgpu-native"
file = "wgpu-windows-x86_64-gnu-release.zip"
url = "https://example.invalid/wgpu.zip"
sha256 = "{SHA_B}"
size_bytes = 15532029
{second_stage}
"#
	)
}

fn stages(text: &str) -> Vec<ArchiveStage> {
	let set = PinSet::from_toml(text).unwrap();
	let pin = set.lookup("native-recomp", COMMIT).unwrap();
	pin.toolchain["windows"].iter().map(|a| a.stage).collect()
}

fn manifest(text: &str) -> String {
	let set = PinSet::from_toml(text).unwrap();
	set.lookup("native-recomp", COMMIT)
		.unwrap()
		.toolchain_manifest_sha256()
}

#[test]
fn the_documented_example_parses_with_explicit_stages() {
	let text = doc("stage = \"portable\"", "stage = \"setup\"");
	assert_eq!(stages(&text), [ArchiveStage::Portable, ArchiveStage::Setup]);
}

#[test]
fn an_absent_stage_is_portable() {
	assert_eq!(stages(&doc("", "")), [ArchiveStage::Portable; 2]);
}

#[test]
fn an_unknown_stage_is_refused_with_rf_engine_008() {
	let err = PinSet::from_toml(&doc("stage = \"other\"", "")).unwrap_err();
	assert_eq!(err.code(), Some("RF-ENGINE-008"));
}

#[test]
fn the_stage_is_not_part_of_the_canonical_bytes() {
	let without = manifest(&doc("", ""));
	let explicit = manifest(&doc("stage = \"portable\"", "stage = \"setup\""));
	let swapped = manifest(&doc("stage = \"setup\"", "stage = \"portable\""));
	assert_eq!(without, explicit);
	assert_eq!(without, swapped);
}

#[test]
fn the_short_commit_has_twelve_digits() {
	let set = PinSet::from_toml(&doc("", "")).unwrap();
	let pin = set.lookup("native-recomp", COMMIT).unwrap();
	assert_eq!(pin.short_commit(), "955a12562134");
}
