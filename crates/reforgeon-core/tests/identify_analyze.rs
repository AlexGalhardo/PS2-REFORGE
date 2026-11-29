//! `identify`, `library_add` and `analyze` on synthetic images and temporary data directories.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

use reforgeon_analysis::test_support::ElfBuilder;
use reforgeon_core::{
	Core, CoreDeps, CoreOptions, GameEvent, GameId, GameRef, GameState, HasErrorCode, JobHandle,
	LockManager, LockName,
};
use reforgeon_disc::DiscImage;
use reforgeon_disc::DiscLimits;
use reforgeon_disc::test_support::IsoBuilder;
use serde_json::Value;
use tempfile::TempDir;

#[path = "support/bounded.rs"]
mod bounded;
use bounded::WaitBounded;

struct Env {
	_dir: TempDir,
	core: Core,
	image: PathBuf,
}

fn boot_elf() -> Vec<u8> {
	ElfBuilder::new()
		.exec_segment(0x0010_0000, &[0; 32])
		.build()
}

fn env_with(iso: &[u8]) -> Env {
	env_with_deps(iso, CoreDeps::default())
}

fn env_with_deps(iso: &[u8], deps: CoreDeps) -> Env {
	let dir = tempfile::tempdir().expect("temp dir");
	let user = dir.path().join("user files");
	fs::create_dir_all(&user).expect("user dir");
	let image = user.join("my game.iso");
	fs::write(&image, iso).expect("image");
	let core = Core::open_with(
		CoreOptions {
			data_dir: dir.path().join("data"),
			offline: false,
		},
		deps,
	)
	.expect("open");
	Env {
		_dir: dir,
		core,
		image,
	}
}

fn default_env() -> Env {
	env_with(&IsoBuilder::new().boot_bytes(boot_elf()).build())
}

struct Snapshot {
	bytes: Vec<u8>,
	size: u64,
	modified: SystemTime,
}

fn snapshot(path: &Path) -> Snapshot {
	let meta = fs::metadata(path).expect("metadata");
	Snapshot {
		bytes: fs::read(path).expect("read"),
		size: meta.len(),
		modified: meta.modified().expect("mtime"),
	}
}

fn assert_unchanged(path: &Path, before: &Snapshot) {
	let after = snapshot(path);
	assert_eq!(after.bytes, before.bytes, "content changed");
	assert_eq!(after.size, before.size, "size changed");
	assert_eq!(after.modified, before.modified, "modification time changed");
}

fn finish(handle: JobHandle) -> Value {
	handle.wait_bounded().expect("job succeeds").0
}

fn failure(handle: JobHandle) -> reforgeon_core::CoreError {
	handle.wait_bounded().expect_err("job fails")
}

fn independent_sha(path: &Path) -> String {
	let image = DiscImage::open(path, &DiscLimits::default()).expect("open image");
	image
		.sha256(&mut |_, _| {}, &AtomicBool::new(false))
		.expect("hash")
		.as_str()
		.to_owned()
}

#[test]
fn identity_matches_the_builder_inputs() {
	let env = default_env();
	let identity = finish(env.core.identify(&env.image).expect("submit"));
	assert_eq!(identity["schema_version"], 1);
	assert_eq!(identity["game_id"], "SLUS-21672");
	assert_eq!(identity["region"], "NTSC-U");
	assert_eq!(identity["disc_version"], "1.00");
	assert_eq!(identity["video_mode"], "NTSC");
	assert_eq!(identity["media"], "cd");
	assert_eq!(identity["boot_executable"]["name"], "SLUS_216.72");
	assert_eq!(
		identity["boot_executable"]["size_bytes"],
		u64::try_from(boot_elf().len()).expect("fits")
	);
	assert_eq!(identity["image"]["format"], "iso");
	assert_eq!(
		identity["image"]["size_bytes"],
		fs::metadata(&env.image).expect("meta").len()
	);
	assert_eq!(identity["image"]["sha256"], independent_sha(&env.image));
	assert_eq!(identity["tool_version"], env!("CARGO_PKG_VERSION"));
	assert!(
		env.core.library().list().expect("list").is_empty(),
		"identify alone must not admit the game"
	);
}

#[test]
fn bad_images_map_to_their_exit_codes() {
	let not_ps2 = env_with(&IsoBuilder::new().without_system_cnf().build());
	let err = failure(not_ps2.core.identify(&not_ps2.image).expect("submit"));
	assert_eq!(err.code(), Some("RF-DISC-003"));
	assert_eq!(err.exit_code(), 12);

	let raw = env_with(&reforgeon_disc::test_support::deterministic_bytes(
		7,
		64 * 1024,
	));
	let err = failure(raw.core.identify(&raw.image).expect("submit"));
	assert_eq!(err.code(), Some("RF-DISC-002"));
	assert_eq!(err.exit_code(), 11);

	let mut truncated = IsoBuilder::new().build();
	truncated.truncate(2048 * 17);
	let truncated = env_with(&truncated);
	let err = failure(truncated.core.identify(&truncated.image).expect("submit"));
	assert_eq!(err.exit_code(), 10, "{err}");
}

#[test]
fn a_missing_image_is_an_io_failure_of_the_disc_layer() {
	let env = default_env();
	let err = failure(
		env.core
			.identify(&env.image.with_file_name("absent.iso"))
			.expect("submit"),
	);
	assert_eq!(err.code(), Some("RF-DISC-001"));
	assert_eq!(err.exit_code(), 10);
}

#[test]
fn library_add_admits_the_game_and_refuses_a_duplicate() {
	let env = default_env();
	let added = finish(env.core.library_add(&env.image).expect("submit"));
	assert_eq!(added["outcome"], "added");
	assert_eq!(added["entry"]["game_id"], "SLUS-21672");
	assert_eq!(added["entry"]["state"], "imported");

	let id = GameId::new("SLUS-21672").expect("id");
	let entry = env.core.library().get(&id).expect("entry");
	assert_eq!(entry.image_sha256, independent_sha(&env.image));
	assert!(env.core.layout().identity_path(&id).is_file());

	let err = failure(env.core.library_add(&env.image).expect("submit"));
	assert_eq!(err.code(), Some("RF-LIB-002"));
}

#[test]
fn the_hash_cache_is_keyed_on_path_size_and_modification_time() {
	let env = default_env();
	finish(env.core.identify(&env.image).expect("submit"));
	let cache = env.core.layout().cache_dir().join("hash-cache.json");
	let text = fs::read_to_string(&cache).expect("cache written");
	let real = independent_sha(&env.image);
	let fake = "f".repeat(64);
	assert!(text.contains(&real));

	// An entry that still matches is trusted: proof that the image is not read again.
	fs::write(&cache, text.replace(&real, &fake)).expect("tamper");
	let hit = finish(env.core.identify(&env.image).expect("submit"));
	assert_eq!(hit["image"]["sha256"], fake.as_str());

	// A different size misses the cache and the real hash comes back.
	let mut bytes = fs::read(&env.image).expect("read");
	bytes.extend_from_slice(&[0; 2048]);
	fs::write(&env.image, bytes).expect("grow");
	let miss = finish(env.core.identify(&env.image).expect("submit"));
	assert_eq!(miss["image"]["sha256"], independent_sha(&env.image));
}

#[test]
fn analyze_of_an_unknown_game_is_not_found() {
	let env = default_env();
	let by_path = env.core.analyze(&GameRef::Path(env.image.clone()));
	assert_eq!(
		by_path.err().and_then(|e| e.code()),
		Some("RF-LIB-001"),
		"path not in the library"
	);
	let id = GameId::new("SLES-50001").expect("id");
	let by_id = env.core.analyze(&GameRef::Id(id));
	assert_eq!(by_id.err().and_then(|e| e.code()), Some("RF-LIB-001"));
}

#[test]
fn analyze_writes_analysis_json_with_the_envelope() {
	let env = default_env();
	finish(env.core.library_add(&env.image).expect("add"));
	let before = snapshot(&env.image);

	// Both ways of naming the game reach the same entry.
	let by_path = finish(
		env.core
			.analyze(&GameRef::Path(env.image.clone()))
			.expect("submit"),
	);
	let id = GameId::new("SLUS-21672").expect("id");
	let by_id = finish(env.core.analyze(&GameRef::Id(id.clone())).expect("submit"));
	assert_eq!(by_path["game_id"], by_id["game_id"]);

	let text = fs::read_to_string(env.core.layout().analysis_path(&id)).expect("analysis.json");
	let stored: Value = serde_json::from_str(&text).expect("valid JSON");
	assert_eq!(stored["schema_version"], 1);
	assert_eq!(stored["game_id"], "SLUS-21672");
	assert_eq!(stored["image_sha256"], independent_sha(&env.image));
	assert_eq!(stored["tool_version"], env!("CARGO_PKG_VERSION"));
	assert!(
		stored["analyzed_at"]
			.as_str()
			.is_some_and(|t| t.ends_with('Z'))
	);
	for block in ["input", "elf", "segments", "instruction_stats", "evidence"] {
		assert!(stored.get(block).is_some(), "missing block {block}");
	}
	assert_eq!(stored["evidence"]["satisfied"], true);
	assert!(!text.contains("my game"), "no host path in analysis.json");

	let entry = env.core.library().get(&id).expect("entry");
	assert_eq!(entry.state, GameState::Imported);
	assert_eq!(entry.compat_level.number(), 2, "C2 on satisfied evidence");
	assert_unchanged(&env.image, &before);
}

#[test]
fn analyze_refuses_to_replace_a_newer_analysis_file() {
	let env = default_env();
	finish(env.core.library_add(&env.image).expect("add"));
	let id = GameId::new("SLUS-21672").expect("id");
	let path = env.core.layout().analysis_path(&id);
	let newer = br#"{"schema_version":7,"game_id":"SLUS-21672","future":{"k":[1]}}"#;
	fs::write(&path, newer).expect("plant");
	let before = snapshot(&path);

	let err = failure(env.core.analyze(&GameRef::Id(id.clone())).expect("submit"));
	assert_eq!(err.code(), Some("RF-LIB-003"));
	assert_unchanged(&path, &before);
	assert_eq!(fs::read(&path).expect("read"), newer);
	let siblings: Vec<_> = fs::read_dir(path.parent().expect("dir"))
		.expect("dir")
		.flatten()
		.map(|e| e.file_name().to_string_lossy().into_owned())
		.filter(|n| n.starts_with("analysis.json"))
		.collect();
	assert_eq!(siblings, ["analysis.json"], "no .bak or temp file");
}

/// BUG-011: the version check and the write of `analysis.json` happen under the game lock.
/// The game is already built, so the job does not touch its state and the write is the
/// first thing that needs the game lock. The job is queued behind two blockers, another
/// holder takes the lock, then the queue is released: the write must be refused. Without
/// the acquisition in `analyze` the job would write regardless and this test fails.
#[test]
fn analyze_takes_the_game_lock_for_its_write() {
	use reforgeon_core::JobKind;
	use std::sync::mpsc::channel;

	let env = env_with_deps(
		&IsoBuilder::new().boot_bytes(boot_elf()).build(),
		CoreDeps::default().with_lock_timeout(Duration::from_millis(200)),
	);
	finish(env.core.library_add(&env.image).expect("add"));
	let id = GameId::new("SLUS-21672").expect("id");
	let path = env.core.layout().analysis_path(&id);
	for event in [GameEvent::BuildStarted, GameEvent::BuildSucceeded] {
		env.core.library().set_state(&id, event).expect("advance");
	}
	assert_ne!(stored_state(&env), GameState::Imported);

	let (open_gate, gate) = channel::<()>();
	let gate = std::sync::Arc::new(std::sync::Mutex::new(gate));
	let blockers: Vec<JobHandle> = (0..2)
		.map(|_| {
			let gate = std::sync::Arc::clone(&gate);
			env.core
				.scheduler()
				.submit(JobKind::Report, None, move |_| {
					let _ = gate
						.lock()
						.expect("gate")
						.recv_timeout(Duration::from_secs(60));
					Ok(serde_json::json!({}))
				})
				.expect("blocker")
		})
		.collect();
	// A game that is not `imported` keeps its state, so submitting takes no game lock.
	let analysis = env.core.analyze(&GameRef::Id(id.clone())).expect("queued");

	let (held_tx, held_rx) = channel();
	let (release_tx, release_rx) = channel::<()>();
	let layout = env.core.layout().clone();
	let held_game = id.clone();
	// The lock order is per thread, so the other holder lives on its own thread.
	let holder = std::thread::spawn(move || {
		let guard = LockManager::new(&layout).acquire(&LockName::Game(held_game));
		held_tx.send(guard.is_ok()).expect("signal");
		let _ = release_rx.recv_timeout(Duration::from_secs(30));
		drop(guard);
	});
	assert!(held_rx.recv_timeout(Duration::from_secs(30)).expect("held"));

	let released = std::time::Instant::now();
	drop(open_gate);
	let err = failure(analysis);
	// The job waits the configured 200 ms, not the 10 s default of the library store.
	assert!(
		released.elapsed() < Duration::from_secs(5),
		"the library update ignored the configured lock timeout: {:?}",
		released.elapsed()
	);
	assert_eq!(err.code(), Some("RF-LIB-006"));
	assert!(!path.exists(), "nothing is written while the lock is held");

	release_tx.send(()).expect("release");
	holder.join().expect("holder thread");
	for blocker in blockers {
		let _ = blocker.wait_bounded();
	}
	finish(env.core.analyze(&GameRef::Id(id)).expect("submit"));
	assert!(path.is_file());
}

#[test]
fn analyze_regenerates_a_corrupt_or_current_version_analysis_file() {
	let env = default_env();
	finish(env.core.library_add(&env.image).expect("add"));
	let id = GameId::new("SLUS-21672").expect("id");
	let path = env.core.layout().analysis_path(&id);
	let cases: [&[u8]; 4] = [
		br#"{"schema_version":"seven","game_id":"SLUS-21672"}"#,
		br#"{"game_id":"SLUS-21672"}"#,
		b"not json at all",
		br#"{"schema_version":1,"game_id":"stale"}"#,
	];
	for planted in cases {
		fs::write(&path, planted).expect("plant");
		finish(env.core.analyze(&GameRef::Id(id.clone())).expect("submit"));
		let stored: Value =
			serde_json::from_slice(&fs::read(&path).expect("read")).expect("valid JSON");
		assert_eq!(stored["schema_version"], 1, "{planted:?}");
		assert_eq!(stored["game_id"], "SLUS-21672", "{planted:?}");
		assert!(stored.get("evidence").is_some(), "{planted:?}");
	}
}

#[test]
fn analyze_refuses_an_image_that_changed_on_disk() {
	let env = default_env();
	finish(env.core.library_add(&env.image).expect("add"));
	let mut bytes = fs::read(&env.image).expect("read");
	bytes.extend_from_slice(&[1; 2048]);
	fs::write(&env.image, bytes).expect("change");

	let err = failure(
		env.core
			.analyze(&GameRef::Path(env.image.clone()))
			.expect("submit"),
	);
	assert_eq!(err.code(), Some("RF-LIB-007"));
	let id = GameId::new("SLUS-21672").expect("id");
	assert_eq!(
		env.core.library().get(&id).expect("entry").state,
		GameState::Imported,
		"a failed analysis leaves the game imported"
	);
}

#[test]
fn analyze_of_an_entry_without_a_recorded_image_asks_to_add_it_again() {
	let Env { _dir, core, image } = default_env();
	finish(core.library_add(&image).expect("add"));
	let root = core.layout().root().to_path_buf();
	let index = core.layout().library_path();
	drop(core);
	fs::write(index, b"garbage").expect("corrupt index");
	let _ = fs::remove_file(root.join("library.json.bak"));
	let core = Core::open_with(
		CoreOptions {
			data_dir: root,
			offline: false,
		},
		CoreDeps::default(),
	)
	.expect("reopen");
	let id = GameId::new("SLUS-21672").expect("id");
	assert_eq!(core.library().get(&id).expect("entry").image_path, "");

	let err = failure(core.analyze(&GameRef::Id(id.clone())).expect("submit"));
	assert_eq!(err.code(), Some("RF-LIB-008"));
	assert_eq!(err.exit_code(), 10);
	assert!(err.to_string().contains("reforgeon library add"), "{err}");
}

#[test]
fn analyze_reports_a_malformed_executable_as_an_elf_error() {
	let env = env_with(&IsoBuilder::new().boot_bytes(vec![0x55; 4096]).build());
	finish(env.core.library_add(&env.image).expect("add"));
	let err = failure(
		env.core
			.analyze(&GameRef::Path(env.image.clone()))
			.expect("submit"),
	);
	assert_eq!(err.code(), Some("RF-ELF-001"));
	assert_eq!(err.exit_code(), 10);
	let id = GameId::new("SLUS-21672").expect("id");
	let entry = env.core.library().get(&id).expect("entry");
	assert_eq!(entry.last_error.as_deref(), Some("RF-ELF-001"));
}

#[test]
fn identify_and_add_leave_the_image_untouched() {
	let env = default_env();
	let before = snapshot(&env.image);
	finish(env.core.identify(&env.image).expect("submit"));
	finish(env.core.library_add(&env.image).expect("submit"));
	assert_unchanged(&env.image, &before);
}

fn stored_state(env: &Env) -> GameState {
	env.core
		.library()
		.get(&GameId::new("SLUS-21672").expect("id"))
		.expect("entry")
		.state
}

#[test]
fn an_analysis_cancelled_while_queued_returns_the_game_to_imported() {
	use reforgeon_core::JobKind;
	use std::sync::mpsc::channel;

	let env = default_env();
	finish(env.core.library_add(&env.image).expect("add"));
	// Two light jobs fill the light class, so the analysis has to wait in the queue.
	let (release, gate) = channel::<()>();
	let gate = std::sync::Arc::new(std::sync::Mutex::new(gate));
	let blockers: Vec<JobHandle> = (0..2)
		.map(|_| {
			let gate = std::sync::Arc::clone(&gate);
			env.core
				.scheduler()
				.submit(JobKind::Report, None, move |_| {
					let _ = gate
						.lock()
						.expect("gate")
						.recv_timeout(std::time::Duration::from_secs(60));
					Ok(serde_json::json!({}))
				})
				.expect("blocker")
		})
		.collect();

	let analysis = env
		.core
		.analyze(&GameRef::Id(GameId::new("SLUS-21672").expect("id")))
		.expect("queued");
	assert_eq!(stored_state(&env), GameState::AnalysisPending);
	analysis.cancel().expect("cancel");
	assert_eq!(
		analysis.wait_bounded().expect_err("cancelled"),
		reforgeon_core::CoreError::Cancelled
	);
	assert_eq!(stored_state(&env), GameState::Imported);

	drop(release);
	for blocker in blockers {
		let _ = blocker.wait_bounded();
	}
	assert_eq!(stored_state(&env), GameState::Imported);
}
