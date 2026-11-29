//! The pin compiled into the program, checked against docs/engine/pin-record.md.

#![expect(clippy::unwrap_used, reason = "test helpers fail loudly by design")]

use std::collections::BTreeSet;
use std::fmt::Write as _;

use reforgeon_engine::test_support::sha256_hex;
use reforgeon_engine::{ArchiveStage, EnginePin, PinSet, PinnedArchive};

const COMMIT: &str = "955a125621343c5dfbb08d3e9724fea4d6bfb299";
/// The nine-archive value recorded in `docs/engine/pin-record.md` section 5.
const RECORDED_MANIFEST: &str = "7b39ec1dc6b19b1d6b1ac801cfbe5e20ac26232bcafa91b84b055855c5161f8e";
const NAMES: [&str; 9] = [
	"llvm-mingw",
	"cmake",
	"ninja",
	"python",
	"mingit",
	"busybox",
	"wgpu-native",
	"sdl2",
	"dxc",
];

fn pin() -> EnginePin {
	PinSet::builtin()
		.lookup("native-recomp", COMMIT)
		.unwrap()
		.clone()
}

fn windows(pin: &EnginePin) -> &[PinnedArchive] {
	&pin.toolchain["windows"]
}

/// Own canonical writer: `{"windows":[{"file":..,"name":..,"sha256":..,"size_bytes":N},..]}`.
fn independent_manifest(list: &[PinnedArchive]) -> String {
	let mut text = String::from("{\"windows\":[");
	for (i, a) in list.iter().enumerate() {
		if i > 0 {
			text.push(',');
		}
		write!(
			text,
			"{{\"file\":\"{}\",\"name\":\"{}\",\"sha256\":\"{}\",\"size_bytes\":{}}}",
			a.file, a.name, a.sha256, a.size_bytes
		)
		.unwrap();
	}
	text.push_str("]}");
	sha256_hex(text.as_bytes())
}

#[test]
fn the_builtin_set_has_exactly_the_pinned_commit() {
	let set = PinSet::builtin();
	assert_eq!(set.lookup("native-recomp", COMMIT).unwrap().commit, COMMIT);
	let other = "f".repeat(40);
	assert!(set.lookup("native-recomp", &other).is_err());
}

#[test]
fn the_manifest_hash_is_recomputed_independently_and_matches_the_record() {
	let pin = pin();
	let list = windows(&pin);
	assert_eq!(independent_manifest(list), RECORDED_MANIFEST);
	assert_eq!(pin.toolchain_manifest_sha256(), RECORDED_MANIFEST);
	assert_eq!(
		pin.engine_ref().unwrap().toolchain_manifest_sha256,
		RECORDED_MANIFEST
	);
}

#[test]
fn removing_an_archive_changes_the_identity() {
	let mut pin = pin();
	pin.toolchain.get_mut("windows").unwrap().pop();
	assert_ne!(pin.toolchain_manifest_sha256(), RECORDED_MANIFEST);
	assert_ne!(
		independent_manifest(windows(&pin)),
		RECORDED_MANIFEST,
		"the independent writer must notice it too"
	);
}

#[test]
fn nine_archives_in_the_recorded_order_with_unique_names() {
	let pin = pin();
	let names: Vec<&str> = windows(&pin).iter().map(|a| a.name.as_str()).collect();
	assert_eq!(names, NAMES);
	assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), NAMES.len());
	let stages: Vec<ArchiveStage> = windows(&pin).iter().map(|a| a.stage).collect();
	assert_eq!(&stages[..6], [ArchiveStage::Portable; 6]);
	assert_eq!(&stages[6..], [ArchiveStage::Setup; 3]);
}

#[test]
fn every_archive_has_an_https_url_a_size_and_a_real_hash() {
	let pin = pin();
	let all = std::iter::once(&pin.snapshot).chain(windows(&pin));
	for a in all {
		let url = a.url.as_deref().unwrap();
		assert!(url.starts_with("https://"), "{}", a.name);
		assert!(url.ends_with(&a.file), "{}: url names another file", a.name);
		assert!(a.size_bytes > 0, "{}", a.name);
		assert_eq!(a.sha256.len(), 64, "{}", a.name);
		let distinct: BTreeSet<char> = a.sha256.chars().collect();
		assert!(distinct.len() > 4, "{} looks like a placeholder", a.name);
	}
}

#[test]
fn the_snapshot_is_the_published_asset() {
	let pin = pin();
	assert_eq!(pin.snapshot.file, "ps2-reforge-engine-955a12562134.tar.gz");
	assert_eq!(pin.snapshot.size_bytes, 1_576_484);
	assert_eq!(
		pin.snapshot.sha256,
		"09c55b930f2e4913d13588c30be1201c35857322e62d5c12b618a30e1c99caa6"
	);
	assert_eq!(pin.short_commit(), "955a12562134");
}
