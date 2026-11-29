//! `prepare` from local artifacts, with counting doubles for the source and the extractor.
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use reforgeon_engine::test_support::{CollectingSink, DirExtractor, fake_archive, sha256_hex};
use reforgeon_engine::{
	ArtifactSource, EngineDirs, EngineError, EngineEvent, EngineState, Extractor, FileSource,
	NativeRecompEngine, PinSet, PinnedArchive, PortScriptLauncher, PrepareRequest, RECORD_FILE,
	RunCtx,
};

const COMMIT: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";

struct Counting<T>(T, Arc<AtomicUsize>);

impl<T: ArtifactSource> ArtifactSource for Counting<T> {
	fn needs_network(&self) -> bool {
		self.0.needs_network()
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

struct CountingExtractor(DirExtractor, Arc<AtomicUsize>);

impl Extractor for CountingExtractor {
	fn list(&self, archive: &Path, cancel: &AtomicBool) -> Result<Vec<String>, EngineError> {
		self.0.list(archive, cancel)
	}
	fn extract(&self, archive: &Path, dest: &Path, cancel: &AtomicBool) -> Result<(), EngineError> {
		self.1.fetch_add(1, Ordering::SeqCst);
		self.0.extract(archive, dest, cancel)
	}
}

struct World {
	_dir: tempfile::TempDir,
	dirs: EngineDirs,
	artifacts: PathBuf,
	pins: PinSet,
	fetches: Arc<AtomicUsize>,
	extracts: Arc<AtomicUsize>,
}

fn pin_text(snapshot_hash: &str, tool_hash: &str) -> String {
	format!(
		r#"
schema_version = 1

[[pins]]
kind = "native-recomp"
commit = "{COMMIT}"

[pins.snapshot]
name = "fork"
file = "fork.tar"
sha256 = "{snapshot_hash}"

[[pins.toolchain.{os}]]
name = "tools"
file = "tools.zip"
sha256 = "{tool_hash}"
"#,
		os = std::env::consts::OS
	)
}

fn world_with(snapshot: &[u8], tools: &[u8], pinned_snapshot: &[u8]) -> World {
	let dir = tempfile::tempdir().unwrap();
	let data = dir.path().join("data dir \u{e9}");
	let artifacts = dir.path().join("artifacts");
	fs::create_dir_all(&artifacts).unwrap();
	fs::write(artifacts.join("fork.tar"), snapshot).unwrap();
	fs::write(artifacts.join("tools.zip"), tools).unwrap();
	let pins =
		PinSet::from_toml(&pin_text(&sha256_hex(pinned_snapshot), &sha256_hex(tools))).unwrap();
	let dirs = EngineDirs {
		engine_root: data.join("engine").join("a1b2c3d4e5f6"),
		builds_root: data.join("builds").join("SCUS-97481"),
		cache_root: data.join("cache"),
		logs_root: data.join("logs"),
	};
	World {
		_dir: dir,
		dirs,
		artifacts,
		pins,
		fetches: Arc::new(AtomicUsize::new(0)),
		extracts: Arc::new(AtomicUsize::new(0)),
	}
}

fn good_snapshot() -> Vec<u8> {
	fake_archive(&[("scripts/port.sh", "# script"), ("README.md", "hello")])
}

fn good_tools() -> Vec<u8> {
	fake_archive(&[("bin/bash", "bash")])
}

fn world() -> World {
	let s = good_snapshot();
	world_with(&s, &good_tools(), &s)
}

/// Absolute `bash` location in the trusted places of the engine (never a bare name). The
/// launcher only records it; these tests never run it.
fn trusted_bash() -> PathBuf {
	if cfg!(windows) {
		PathBuf::from(r"C:\Program Files\Git\bin\bash.exe")
	} else {
		PathBuf::from("/usr/bin/bash")
	}
}

fn engine(w: &World, network: bool) -> NativeRecompEngine {
	let pin = w.pins.lookup("native-recomp", COMMIT).unwrap().clone();
	let files = FileSource::new(w.artifacts.clone());
	let source: Box<dyn ArtifactSource> = if network {
		Box::new(NetworkLike(files, w.fetches.clone()))
	} else {
		Box::new(Counting(files, w.fetches.clone()))
	};
	NativeRecompEngine::with_parts(
		pin,
		Box::new(PortScriptLauncher::new(trusted_bash())),
		source,
		Box::new(CountingExtractor(DirExtractor, w.extracts.clone())),
	)
	.unwrap()
}

fn prepare(
	engine: &NativeRecompEngine,
	w: &World,
	offline: bool,
	cancel: &AtomicBool,
) -> (
	Result<reforgeon_engine::EngineStatus, EngineError>,
	Vec<EngineEvent>,
) {
	let sink = CollectingSink::new();
	let mut ctx = RunCtx {
		sink: &sink,
		cancel,
		offline,
	};
	let result = engine.prepare(&PrepareRequest { offline }, &w.dirs, &mut ctx);
	(result, sink.events())
}

#[test]
fn matching_hashes_prepare_and_write_the_record() {
	let w = world();
	let e = engine(&w, false);
	let (result, events) = prepare(&e, &w, false, &AtomicBool::new(false));
	let status = result.unwrap();
	assert_eq!(status.state, EngineState::Prepared);
	assert!(w.dirs.engine_root.join(RECORD_FILE).is_file());
	assert!(w.dirs.engine_root.join("scripts").join("port.sh").is_file());
	assert!(
		w.dirs
			.engine_root
			.join("tools")
			.join("portable")
			.join("tools")
			.join("bin")
			.join("bash")
			.is_file()
	);
	assert!(
		!w.dirs
			.engine_root
			.with_file_name("a1b2c3d4e5f6.partial")
			.exists()
	);
	assert_eq!(w.fetches.load(Ordering::SeqCst), 2);
	assert!(
		events
			.iter()
			.any(|e| matches!(e, EngineEvent::DownloadProgress { item, .. } if item == "fork"))
	);
	assert!(
		events.iter().any(
			|e| matches!(e, EngineEvent::VerifyResult { ok: true, item, .. } if item == "tools")
		)
	);
	assert_eq!(e.status(&w.dirs).unwrap().engine_ref, status.engine_ref);
}

#[test]
fn a_mismatching_archive_is_deleted_and_refused() {
	let tampered = fake_archive(&[("scripts/port.sh", "# evil")]);
	let w = world_with(&tampered, &good_tools(), &good_snapshot());
	let e = engine(&w, false);
	let (result, events) = prepare(&e, &w, false, &AtomicBool::new(false));
	assert_eq!(result.unwrap_err().code(), Some("RF-ENGINE-002"));
	let downloads = w.dirs.cache_root.join("downloads");
	assert!(!downloads.join("fork.tar.part").exists());
	assert!(!downloads.join("fork.tar").exists());
	assert!(!w.dirs.engine_root.exists());
	assert_eq!(w.extracts.load(Ordering::SeqCst), 0);
	assert!(
		events
			.iter()
			.any(|e| matches!(e, EngineEvent::VerifyResult { ok: false, .. }))
	);
}

#[test]
fn a_hostile_listing_is_refused_before_extraction() {
	let hostile = fake_archive(&[("scripts/port.sh", "x"), ("../escape.txt", "x")]);
	let w = world_with(&hostile, &good_tools(), &hostile);
	let e = engine(&w, false);
	let (result, _) = prepare(&e, &w, false, &AtomicBool::new(false));
	assert_eq!(result.unwrap_err().code(), Some("RF-ENGINE-003"));
	assert_eq!(w.extracts.load(Ordering::SeqCst), 0);
	assert!(!w.dirs.engine_root.exists());
	assert!(
		!w.dirs
			.engine_root
			.with_file_name("a1b2c3d4e5f6.partial")
			.exists()
	);
	assert!(
		!w.dirs
			.engine_root
			.parent()
			.unwrap()
			.join("escape.txt")
			.exists()
	);
}

#[test]
fn offline_refuses_a_network_source_but_uses_the_cache() {
	let w = world();
	let e = engine(&w, true);
	let (result, events) = prepare(&e, &w, true, &AtomicBool::new(false));
	assert_eq!(result.unwrap_err().code(), Some("RF-NET-001"));
	assert_eq!(w.fetches.load(Ordering::SeqCst), 0);
	assert_eq!(events.len(), 0);
	// Online, the artifacts are fetched and cached ...
	let (result, _) = prepare(&e, &w, false, &AtomicBool::new(false));
	result.unwrap();
	assert_eq!(w.fetches.load(Ordering::SeqCst), 2);
	// ... and a repair after drift works offline from the cache.
	fs::write(w.dirs.engine_root.join("README.md"), "changed!!").unwrap();
	let (result, _) = prepare(&e, &w, true, &AtomicBool::new(false));
	assert_eq!(result.unwrap().state, EngineState::Prepared);
	assert_eq!(w.fetches.load(Ordering::SeqCst), 2);
	assert_eq!(
		fs::read_to_string(w.dirs.engine_root.join("README.md")).unwrap(),
		"hello"
	);
}

#[test]
fn a_second_prepare_does_not_touch_the_source() {
	let w = world();
	let e = engine(&w, false);
	prepare(&e, &w, false, &AtomicBool::new(false)).0.unwrap();
	let (fetches, extracts) = (
		w.fetches.load(Ordering::SeqCst),
		w.extracts.load(Ordering::SeqCst),
	);
	let (result, _) = prepare(&e, &w, false, &AtomicBool::new(false));
	assert_eq!(result.unwrap().state, EngineState::Prepared);
	assert_eq!(w.fetches.load(Ordering::SeqCst), fetches);
	assert_eq!(w.extracts.load(Ordering::SeqCst), extracts);
}

#[test]
fn a_cancelled_prepare_leaves_nothing_behind() {
	let w = world();
	let e = engine(&w, false);
	let (result, _) = prepare(&e, &w, false, &AtomicBool::new(true));
	assert_eq!(result.unwrap_err(), EngineError::Cancelled);
	assert!(!w.dirs.engine_root.exists());
	assert_eq!(w.fetches.load(Ordering::SeqCst), 0);
}

#[test]
fn a_locked_engine_directory_is_reported() {
	let w = world();
	let e = engine(&w, false);
	let locks = w.dirs.cache_root.join("locks");
	fs::create_dir_all(&locks).unwrap();
	let held = fs::File::create(locks.join("engine-a1b2c3d4e5f6.lock")).unwrap();
	held.lock().unwrap();
	let (result, _) = prepare(&e, &w, false, &AtomicBool::new(false));
	let err = result.unwrap_err();
	assert_eq!(err.code(), Some("RF-IO-001"));
	assert!(err.to_string().contains("locked"));
	drop(held);
	prepare(&e, &w, false, &AtomicBool::new(false)).0.unwrap();
}

#[test]
fn a_stale_tree_from_another_prepare_is_replaced() {
	let w = world();
	let e = engine(&w, false);
	fs::create_dir_all(&w.dirs.engine_root).unwrap();
	fs::write(w.dirs.engine_root.join("leftover.txt"), "old").unwrap();
	assert_eq!(e.status(&w.dirs).unwrap().state, EngineState::Partial);
	prepare(&e, &w, false, &AtomicBool::new(false)).0.unwrap();
	assert!(!w.dirs.engine_root.join("leftover.txt").exists());
}

/// BUG-022. A process that another thread starts holds a copy of every open descriptor between
/// `fork` and `exec`, and on Unix the lock belongs to the open file description, so closing our
/// file does not release it while that copy lives. The hook keeps a duplicate of the lock file
/// (the same open file description) for the whole test, as that copy would be kept.
fn lock_can_be_taken_again(w: &World) -> bool {
	let path = w
		.dirs
		.cache_root
		.join("locks")
		.join("engine-a1b2c3d4e5f6.lock");
	let file = fs::OpenOptions::new()
		.read(true)
		.write(true)
		.open(path)
		.unwrap();
	file.try_lock().is_ok()
}

struct PanickingSource;

impl ArtifactSource for PanickingSource {
	fn needs_network(&self) -> bool {
		false
	}
	#[expect(
		clippy::panic,
		reason = "the test needs a panic inside the locked part"
	)]
	fn fetch(
		&self,
		_item: &PinnedArchive,
		_dest: &Path,
		_cancel: &AtomicBool,
		_progress: &mut dyn FnMut(u64, u64),
	) -> Result<(), EngineError> {
		panic!("a source that fails in the middle of prepare");
	}
}

#[test]
fn prepare_releases_the_engine_lock_while_a_copy_of_its_descriptor_is_still_open() {
	let _kept = reforgeon_engine::test_support::keep_copies_of_engine_locks();
	let w = world();
	let e = engine(&w, false);
	// Success.
	prepare(&e, &w, false, &AtomicBool::new(false)).0.unwrap();
	assert_eq!(
		reforgeon_engine::test_support::kept_copies_of_engine_locks(),
		1
	);
	assert!(lock_can_be_taken_again(&w), "after a success");
	// Cancel before any work: an error out of the locked part.
	let w = world();
	let e = engine(&w, false);
	let err = prepare(&e, &w, false, &AtomicBool::new(true))
		.0
		.unwrap_err();
	assert!(matches!(err, EngineError::Cancelled), "{err}");
	assert_eq!(
		reforgeon_engine::test_support::kept_copies_of_engine_locks(),
		2
	);
	assert!(lock_can_be_taken_again(&w), "after a cancel");
	// A panic that unwinds out of the locked part.
	let w = world();
	let pin = w.pins.lookup("native-recomp", COMMIT).unwrap().clone();
	let e = NativeRecompEngine::with_parts(
		pin,
		Box::new(PortScriptLauncher::new(trusted_bash())),
		Box::new(PanickingSource),
		Box::new(DirExtractor),
	)
	.unwrap();
	let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
		let _ = prepare(&e, &w, false, &AtomicBool::new(false));
	}));
	assert!(unwound.is_err(), "the source must panic");
	assert_eq!(
		reforgeon_engine::test_support::kept_copies_of_engine_locks(),
		3
	);
	assert!(lock_can_be_taken_again(&w), "after a panic");
}

/// Fails when the engine lock is free while the archives are read and unpacked.
struct LockWatch(PathBuf, Arc<AtomicUsize>);

impl Extractor for LockWatch {
	fn list(&self, archive: &Path, cancel: &AtomicBool) -> Result<Vec<String>, EngineError> {
		DirExtractor.list(archive, cancel)
	}
	fn extract(&self, archive: &Path, dest: &Path, cancel: &AtomicBool) -> Result<(), EngineError> {
		let file = fs::OpenOptions::new().write(true).open(&self.0).unwrap();
		assert!(
			matches!(file.try_lock(), Err(fs::TryLockError::WouldBlock)),
			"the engine lock is free while prepare works"
		);
		self.1.fetch_add(1, Ordering::SeqCst);
		DirExtractor.extract(archive, dest, cancel)
	}
}

#[test]
fn the_engine_lock_is_held_while_prepare_works() {
	let w = world();
	let lock = w.dirs.cache_root.join("locks");
	let lock = lock.join("engine-a1b2c3d4e5f6.lock");
	let pin = w.pins.lookup("native-recomp", COMMIT).unwrap().clone();
	let e = NativeRecompEngine::with_parts(
		pin,
		Box::new(PortScriptLauncher::new(trusted_bash())),
		Box::new(FileSource::new(w.artifacts.clone())),
		Box::new(LockWatch(lock, w.extracts.clone())),
	)
	.unwrap();
	prepare(&e, &w, false, &AtomicBool::new(false)).0.unwrap();
	assert_eq!(w.extracts.load(Ordering::SeqCst), 2);
	assert!(lock_can_be_taken_again(&w));
}

/// With one test thread every test runs on the same thread, so a failed test must not leave the
/// hook on, or its copies open, for the tests after it.
#[test]
fn the_lock_hook_ends_when_its_test_fails() {
	let failed = std::panic::catch_unwind(|| {
		let _kept = reforgeon_engine::test_support::keep_copies_of_engine_locks();
		let w = world();
		let e = engine(&w, false);
		prepare(&e, &w, false, &AtomicBool::new(false)).0.unwrap();
		assert_eq!(
			reforgeon_engine::test_support::kept_copies_of_engine_locks(),
			0,
			"this test fails on purpose"
		);
	});
	assert!(failed.is_err());
	assert_eq!(
		reforgeon_engine::test_support::kept_copies_of_engine_locks(),
		0,
		"copies stay open after the failed test"
	);
	let w = world();
	let e = engine(&w, false);
	prepare(&e, &w, false, &AtomicBool::new(false)).0.unwrap();
	assert_eq!(
		reforgeon_engine::test_support::kept_copies_of_engine_locks(),
		0,
		"the hook is still on"
	);
}
