//! Script-driven `prepare`: nine archives are verified, then seeded for the engine's scripts.
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use reforgeon_engine::test_support::DirExtractor;
use reforgeon_engine::{
	ArtifactSource, CurlSource, EngineError, EngineEvent, EngineState, FileSource,
	NativeRecompEngine, PinSet, PinnedArchive, PortScriptLauncher, SetupScripts,
};

#[path = "support/script_world.rs"]
#[allow(dead_code, reason = "shared by the script-driven prepare tests")]
mod script_world;
use script_world::{
	COMMIT, CountingExtractor, NAMES, World, archive_bytes, file_of, prepare, world,
};

struct NetworkLike(FileSource, Arc<AtomicUsize>);

impl ArtifactSource for NetworkLike {
	fn needs_network(&self) -> bool {
		true
	}
	fn fetch(
		&self,
		item: &PinnedArchive,
		dest: &Path,
		cancel: &AtomicBool,
		progress: &mut dyn FnMut(u64, u64),
	) -> Result<(), EngineError> {
		self.1.fetch_add(1, Ordering::SeqCst);
		self.0.fetch(item, dest, cancel, progress)
	}
}

fn network_engine(w: &World, fetches: &Arc<AtomicUsize>) -> NativeRecompEngine {
	let pin = w.pins.lookup("native-recomp", COMMIT).unwrap().clone();
	let program = script_world::fake_program();
	NativeRecompEngine::with_parts(
		pin,
		Box::new(PortScriptLauncher::in_toolchain()),
		Box::new(NetworkLike(
			FileSource::new(w.artifacts.clone()),
			fetches.clone(),
		)),
		Box::new(CountingExtractor(DirExtractor, w.extracts.clone())),
	)
	.unwrap()
	.with_scripts(SetupScripts::new(program.clone(), Some(program)))
}

#[test]
fn nine_verified_archives_are_seeded_for_the_scripts() {
	let w = world("");
	let e = script_world::engine(&w);
	let (result, events) = prepare(&e, &w, false);
	assert_eq!(result.unwrap().state, EngineState::Prepared);
	let seed = w.dirs.engine_root.join("downloads");
	for name in NAMES {
		let seeded = fs::read(seed.join(file_of(name))).unwrap();
		assert_eq!(seeded, archive_bytes(name), "{name}");
	}
	assert!(!seed.join("snapshot.tar").exists());
	assert!(w.dirs.engine_root.join("scripts").join("port.sh").is_file());
	assert!(w.dirs.engine_root.join("README.md").is_file());
	let verified = events
		.iter()
		.filter(|e| matches!(e, EngineEvent::VerifyResult { ok: true, .. }))
		.count();
	assert_eq!(verified, 10, "snapshot and nine archives");
}

#[test]
fn a_corrupted_archive_is_refused_before_anything_is_unpacked_for_each_of_the_nine() {
	for name in NAMES {
		let w = world("");
		let path = w.artifacts.join(file_of(name));
		let mut bytes = fs::read(&path).unwrap();
		bytes[0] ^= 0xff;
		fs::write(&path, &bytes).unwrap();
		let e = script_world::engine(&w);
		let (result, events) = prepare(&e, &w, false);
		let err = result.unwrap_err();
		assert_eq!(err.code(), Some("RF-ENGINE-002"), "{name}");
		assert!(
			events.iter().any(
				|e| matches!(e, EngineEvent::VerifyResult { ok: false, item, .. } if item == name)
			),
			"{name}"
		);
		let downloads = w.dirs.cache_root.join("downloads");
		assert!(!downloads.join(file_of(name)).exists(), "{name}");
		assert!(!downloads.join(format!("{}.part", file_of(name))).exists());
		assert!(!w.dirs.engine_root.exists(), "{name}");
		assert_eq!(w.extracts.load(Ordering::SeqCst), 0, "{name}");
	}
}

#[test]
fn a_truncated_archive_is_refused_by_size() {
	let w = world("");
	let path = w.artifacts.join(file_of("dxc"));
	let bytes = fs::read(&path).unwrap();
	fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
	let e = script_world::engine(&w);
	let (result, _) = prepare(&e, &w, false);
	assert_eq!(result.unwrap_err().code(), Some("RF-ENGINE-002"));
	assert!(!w.dirs.engine_root.exists());
}

#[test]
fn offline_with_an_empty_cache_fails_with_rf_net_001() {
	let w = world("");
	let fetches = Arc::new(AtomicUsize::new(0));
	let e = network_engine(&w, &fetches);
	let (result, events) = prepare(&e, &w, true);
	assert_eq!(result.unwrap_err().code(), Some("RF-NET-001"));
	assert_eq!(fetches.load(Ordering::SeqCst), 0);
	assert_eq!(events.len(), 0);
	assert!(!w.dirs.engine_root.exists());
}

fn archive_with_url(url: &str) -> PinnedArchive {
	let text = format!(
		r#"
schema_version = 1

[[pins]]
kind = "native-recomp"
commit = "{COMMIT}"

[pins.snapshot]
name = "snap"
file = "snap.tar"
sha256 = "{h}"
size_bytes = 1

[[pins.toolchain.windows]]
name = "cmake"
file = "cmake.zip"
url = "{url}"
sha256 = "{h}"
size_bytes = 54400562
"#,
		h = "a".repeat(64)
	);
	let set = PinSet::from_toml(&text).unwrap();
	set.lookup("native-recomp", COMMIT).unwrap().toolchain["windows"][0].clone()
}

#[test]
fn only_https_is_downloaded_and_redirects_stay_on_https_with_a_size_bound() {
	let dest = Path::new("scratch").join("cmake.zip.part");
	let http = archive_with_url("http://example.invalid/cmake.zip");
	assert!(CurlSource::command_args(&http, &dest).is_err());
	let https = archive_with_url("https://example.invalid/cmake.zip");
	let args: Vec<String> = CurlSource::command_args(&https, &dest)
		.unwrap()
		.iter()
		.map(|a| a.to_string_lossy().into_owned())
		.collect();
	let next = |flag: &str| {
		let at = args.iter().position(|a| a == flag).unwrap();
		args[at + 1].clone()
	};
	assert_eq!(next("--proto"), "=https");
	assert_eq!(next("--proto-redir"), "=https");
	assert_eq!(next("--max-filesize"), "54400562");
	assert_eq!(next("--max-redirs"), "5");
	assert_eq!(args[0], "-q");
}
