//! The engine service and the build job against an in-process fake engine.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use reforgeon_analysis::test_support::ElfBuilder;
use reforgeon_core::{
	ChdHook, ChdStage, Core, CoreDeps, CoreOptions, DataDirLayout, GameId, GameRef, GameState,
	HasErrorCode, JobHandle, LockManager, LockName,
};
use reforgeon_disc::test_support::{ChdWriter, IsoBuilder};
use serde_json::Value;
use tempfile::TempDir;

#[path = "support/fake_engine.rs"]
#[allow(dead_code, reason = "shared with the run tests")]
mod fake_engine;
use fake_engine::{BuildScript, FakeEngine};

#[path = "support/bounded.rs"]
mod bounded;
use bounded::WaitBounded;

const GAME: &str = "SLUS-21672";

struct Env {
	_dir: TempDir,
	core: Core,
	engine: Arc<FakeEngine>,
	image: PathBuf,
	id: GameId,
}

fn game_iso(fill: u8) -> Vec<u8> {
	game_iso_of(fill, None)
}

fn game_iso_of(fill: u8, sectors: Option<usize>) -> Vec<u8> {
	let builder = sectors.map_or_else(IsoBuilder::new, |n| IsoBuilder::new().sector_count(n));
	builder
		.boot_bytes(
			ElfBuilder::new()
				.exec_segment(0x0010_0000, &[u32::from(fill); 8])
				.build(),
		)
		.build()
}

fn env(prepared: bool, lock_timeout: Option<Duration>) -> Env {
	env_with(prepared, lock_timeout, None)
}

fn env_with(prepared: bool, lock_timeout: Option<Duration>, chd: Option<&[u8]>) -> Env {
	env_hooked(prepared, lock_timeout, chd, None)
}

fn env_hooked(
	prepared: bool,
	lock_timeout: Option<Duration>,
	chd: Option<&[u8]>,
	hook: Option<ChdHook>,
) -> Env {
	let dir = tempfile::tempdir().expect("temp dir");
	let user = dir.path().join("user files");
	fs::create_dir_all(&user).expect("user dir");
	let image = user.join(if chd.is_some() {
		"my game.chd"
	} else {
		"my game.iso"
	});
	if let Some(iso) = chd {
		ChdWriter::new(iso.to_vec()).write_to(&image).expect("chd");
	} else {
		fs::write(&image, game_iso(0)).expect("image");
	}
	let engine = Arc::new(FakeEngine::new(prepared));
	let mut deps = CoreDeps::default().with_engine(engine.clone());
	if let Some(timeout) = lock_timeout {
		deps = deps.with_lock_timeout(timeout);
	}
	if let Some(hook) = hook {
		deps = deps.with_chd_hook(hook);
	}
	let core = Core::open_with(
		CoreOptions {
			data_dir: dir.path().join("data"),
			offline: false,
		},
		deps,
	)
	.expect("open");
	core.library_add(&image)
		.expect("submit")
		.wait_bounded()
		.expect("added");
	Env {
		_dir: dir,
		core,
		engine,
		image,
		id: GameId::new(GAME).expect("id"),
	}
}

fn game(env: &Env) -> GameRef {
	GameRef::Id(env.id.clone())
}

fn state(env: &Env) -> GameState {
	env.core.library().get(&env.id).expect("entry").state
}

/// Every event of the job, in order, as JSON objects.
fn collect(sub: &reforgeon_core::Subscription, job: &str) -> Vec<Value> {
	let mut out = Vec::new();
	while let Some(event) = sub.recv_timeout(Duration::from_millis(500)) {
		let json = event.to_json();
		if json["job_id"] != job {
			continue;
		}
		let end = matches!(json["event"].as_str(), Some("job.finished" | "job.failed"));
		out.push(json);
		if end {
			break;
		}
	}
	out
}

fn names(events: &[Value]) -> Vec<&str> {
	events
		.iter()
		.filter_map(|e| e["event"].as_str())
		.filter(|n| *n != "job.progress")
		.collect()
}

fn run_build(env: &Env) -> (Result<Value, reforgeon_core::CoreError>, Vec<Value>) {
	let sub = env.core.subscribe();
	let handle = env.core.build(&game(env), None).expect("submit");
	let id = handle.id().as_str().to_owned();
	let result = handle.wait_bounded().map(|r| r.0);
	(result, collect(&sub, &id))
}

#[test]
fn a_successful_build_emits_the_stages_and_leaves_the_game_built() {
	let env = env(true, None);
	let (result, events) = run_build(&env);
	let manifest = result.expect("build succeeds");

	let names = names(&events);
	assert_eq!(names.first(), Some(&"job.started"));
	assert_eq!(names.last(), Some(&"job.finished"));
	let stages: Vec<_> = events
		.iter()
		.filter(|e| e["event"] == "build.stage")
		.map(|e| {
			(
				e["stage"].as_u64().expect("n"),
				e["status"].as_str().expect("s"),
			)
		})
		.collect();
	let mut want = Vec::new();
	for n in 1..=6u64 {
		want.push((n, "started"));
		want.push((n, "ok"));
	}
	assert_eq!(stages, want, "six stage pairs in order");
	assert_eq!(events.last().expect("last")["state"], "succeeded");

	assert_eq!(state(&env), GameState::Built);
	let entry = env.core.library().get(&env.id).expect("entry");
	assert_eq!(manifest["outcome"], "succeeded");
	assert_eq!(manifest["game_id"], GAME);
	assert_eq!(
		entry.latest_build_id.as_deref(),
		manifest["build_id"].as_str()
	);
	assert_eq!(entry.compat_level.number(), 3, "C3: a succeeded manifest");
	assert!(entry.last_error.is_none());
	let layout = env.core.layout();
	assert!(
		layout
			.builds_dir(&env.id)
			.join(manifest["build_id"].as_str().expect("id"))
			.join("build-manifest.json")
			.is_file()
	);
}

#[test]
fn a_stage_three_failure_gives_the_engine_code_and_build_failed() {
	let env = env(true, None);
	env.engine.set_build(BuildScript::FailAtStage(3));
	let (result, events) = run_build(&env);
	let err = result.expect_err("build fails");
	assert_eq!(err.code(), Some("RF-ENGINE-004"));
	assert_eq!(err.exit_code(), 21);

	let last = events.last().expect("last");
	assert_eq!(last["event"], "job.failed");
	assert_eq!(last["code"], "RF-ENGINE-004");
	let stages: Vec<_> = events
		.iter()
		.filter(|e| e["event"] == "build.stage")
		.map(|e| {
			(
				e["stage"].as_u64().expect("n"),
				e["status"].as_str().expect("s"),
			)
		})
		.collect();
	assert_eq!(
		stages,
		[
			(1, "started"),
			(1, "ok"),
			(2, "started"),
			(2, "ok"),
			(3, "started"),
			(3, "failed")
		]
	);
	assert_eq!(state(&env), GameState::BuildFailed);
	let entry = env.core.library().get(&env.id).expect("entry");
	assert_eq!(entry.last_error.as_deref(), Some("RF-ENGINE-004"));
	assert!(entry.latest_build_id.is_none());

	// The next build starts clean and can succeed from build-failed.
	env.engine.set_build(BuildScript::Succeed);
	let (second, _) = run_build(&env);
	second.expect("rebuild succeeds");
	assert_eq!(state(&env), GameState::Built);
}

#[test]
fn an_engine_that_is_not_prepared_gives_exit_20_and_changes_nothing() {
	let env = env(false, None);
	let (result, _) = run_build(&env);
	let err = result.expect_err("refused");
	assert_eq!(err.code(), Some("RF-ENGINE-001"));
	assert_eq!(err.exit_code(), 20);
	assert_eq!(state(&env), GameState::Imported);
	assert_eq!(env.engine.builds_started.load(Ordering::SeqCst), 0);

	// Preparing is a job with events; afterwards the build goes through.
	let sub = env.core.subscribe();
	let handle = env.core.engine_prepare().expect("submit");
	let id = handle.id().as_str().to_owned();
	let prepared = handle.wait_bounded().expect("prepared").0;
	assert_eq!(prepared["state"], "prepared");
	let events = collect(&sub, &id);
	assert!(
		events
			.iter()
			.any(|e| e["event"] == "engine.download.progress"),
		"engine events are mapped"
	);
	let (result, _) = run_build(&env);
	result.expect("build after prepare");
}

#[test]
fn a_disabled_toolchain_download_setting_refuses_prepare_with_rf_net_001() {
	let env = env(false, None);
	env.engine.needs_network.store(true, Ordering::SeqCst);
	env.core
		.settings()
		.set("network.allow_toolchain_download", "false", None)
		.expect("set");
	let err = env
		.core
		.engine_prepare()
		.expect("submit")
		.wait_bounded()
		.expect_err("refused");
	assert_eq!(err.code(), Some("RF-NET-001"));
	assert_eq!(err.exit_code(), 50);
	assert_eq!(env.engine.fetches.load(Ordering::SeqCst), 0);

	// Re-enabling the key lets the same preparation fetch.
	env.core
		.settings()
		.set("network.allow_toolchain_download", "true", None)
		.expect("set");
	env.core
		.engine_prepare()
		.expect("submit")
		.wait_bounded()
		.expect("prepared");
	assert_eq!(env.engine.fetches.load(Ordering::SeqCst), 1);
}

/// What the three call sites of `toolchain_download_blocked` must do with the setting:
/// refuse with `RF-NET-001` and fetch nothing while it is false, fetch once when it is true.
fn assert_download_setting_honoured(
	env: &Env,
	op: impl Fn(&Env) -> Result<Value, reforgeon_core::CoreError>,
) {
	env.engine.needs_network.store(true, Ordering::SeqCst);
	env.core
		.settings()
		.set("network.allow_toolchain_download", "false", None)
		.expect("set");
	let err = op(env).expect_err("refused while downloads are disabled");
	assert_eq!(err.code(), Some("RF-NET-001"));
	assert_eq!(env.engine.fetches.load(Ordering::SeqCst), 0);

	env.core
		.settings()
		.set("network.allow_toolchain_download", "true", None)
		.expect("set");
	op(env).expect("allowed once downloads are enabled");
	assert_eq!(env.engine.fetches.load(Ordering::SeqCst), 1);
}

#[test]
fn a_disabled_toolchain_download_setting_is_honoured_by_build() {
	let env = env(true, None);
	assert_download_setting_honoured(&env, |e| run_build(e).0);
}

#[test]
fn a_disabled_toolchain_download_setting_is_honoured_by_verify() {
	let env = env(true, None);
	assert_download_setting_honoured(&env, |e| {
		e.core
			.engine_verify()
			.expect("submit")
			.wait_bounded()
			.map(|r| r.0)
	});
}

#[test]
fn verify_is_a_job_with_a_result_and_verify_events() {
	let env = env(true, None);
	let sub = env.core.subscribe();
	let handle = env.core.engine_verify().expect("submit");
	let id = handle.id().as_str().to_owned();
	let result = handle.wait_bounded().expect("verified").0;
	assert_eq!(result["ok"], true);
	assert!(
		collect(&sub, &id)
			.iter()
			.any(|e| e["event"] == "engine.verify.result")
	);
	let status = env.core.engine_status().expect("status");
	assert_eq!(reforgeon_core::status_json(&status)["state"], "prepared");
}

#[test]
fn a_verify_mismatch_fails_the_job_with_the_hash_code() {
	let env = env(true, None);
	env.engine.verify_fails.store(true, Ordering::SeqCst);
	let sub = env.core.subscribe();
	let handle = env.core.engine_verify().expect("submit");
	let id = handle.id().as_str().to_owned();
	let err = handle.wait().expect_err("a mismatch is a failure");
	assert_eq!(err.code(), Some("RF-ENGINE-002"));
	assert_eq!(err.exit_code(), 20);
	let events = collect(&sub, &id);
	let order = names(&events);
	let result = order
		.iter()
		.position(|n| *n == "engine.verify.result")
		.expect("the result event is kept");
	assert_eq!(order.last(), Some(&"job.failed"));
	assert!(result < order.len() - 1);
	assert_eq!(events[result]["ok"], false);
	let failed = events.last().expect("terminal");
	assert_eq!(failed["code"], "RF-ENGINE-002");
	assert_eq!(failed["exit_code"], 20);
}

fn mtime(path: &Path) -> SystemTime {
	fs::metadata(path).expect("meta").modified().expect("mtime")
}

#[test]
fn the_original_image_is_unchanged_and_never_reaches_the_engine() {
	let env = env(true, None);
	let before_bytes = fs::read(&env.image).expect("read");
	let before_time = mtime(&env.image);
	let (result, _) = run_build(&env);
	result.expect("build succeeds");

	assert_eq!(fs::read(&env.image).expect("read"), before_bytes);
	assert_eq!(
		fs::metadata(&env.image).expect("meta").len(),
		before_bytes.len() as u64
	);
	assert_eq!(mtime(&env.image), before_time);

	let requests = env.engine.recorded();
	assert_eq!(requests.len(), 1);
	let text = &requests[0];
	for needle in ["my game", "user files"] {
		assert!(!text.contains(needle), "{needle} leaked into {text}");
	}
	let original = env.image.to_string_lossy().into_owned();
	assert!(!text.contains(&original));
	assert!(!text.contains(&original.replace('\\', "\\\\")));

	// The engine saw a sealed copy under cache/disc with the same bytes.
	let cache_disc = env.core.layout().cache_dir().join("disc");
	let copies: Vec<_> = fs::read_dir(&cache_disc)
		.expect("cache/disc")
		.map(|e| e.expect("entry").path())
		.collect();
	assert_eq!(copies.len(), 1, "no temporary file is left behind");
	assert_eq!(fs::read(&copies[0]).expect("copy"), before_bytes);
	assert!(
		fs::metadata(&copies[0])
			.expect("meta")
			.permissions()
			.readonly()
	);
	assert!(text.contains("cache"), "the request names the private copy");
}

#[test]
fn a_second_build_reuses_the_private_copy() {
	let env = env(true, None);
	run_build(&env).0.expect("first");
	let cache_disc = env.core.layout().cache_dir().join("disc");
	let copy = fs::read_dir(&cache_disc)
		.expect("dir")
		.next()
		.expect("one")
		.expect("entry")
		.path();
	let first = mtime(&copy);
	run_build(&env).0.expect("second");
	assert_eq!(mtime(&copy), first, "the sealed copy was reused");
	assert_eq!(fs::read_dir(&cache_disc).expect("dir").count(), 1);
}

#[test]
fn an_entry_without_a_recorded_image_is_refused_with_the_add_again_code() {
	let env = env(true, None);
	let data = env.core.layout().root().to_path_buf();
	let index = env.core.layout().library_path();
	let Env {
		_dir, core, engine, ..
	} = env;
	drop(core);
	fs::write(index, b"garbage").expect("corrupt index");
	let _ = fs::remove_file(data.join("library.json.bak"));
	let core = Core::open_with(
		CoreOptions {
			data_dir: data,
			offline: false,
		},
		CoreDeps::default().with_engine(engine),
	)
	.expect("reopen rebuilds the index without paths");
	let id = GameId::new(GAME).expect("id");
	let err = core
		.build(&GameRef::Id(id), None)
		.expect("submit")
		.wait_bounded()
		.expect_err("refused");
	assert_eq!(err.code(), Some("RF-LIB-008"));
	assert_eq!(err.exit_code(), 10);
}

#[test]
fn a_changed_image_is_refused_before_the_engine_is_called() {
	let env = env(true, None);
	let mut bytes = fs::read(&env.image).expect("read");
	bytes.extend_from_slice(&[9; 2048]);
	fs::write(&env.image, bytes).expect("change");
	let (result, _) = run_build(&env);
	let err = result.expect_err("refused");
	assert_eq!(err.code(), Some("RF-LIB-007"));
	assert_eq!(env.engine.builds_started.load(Ordering::SeqCst), 0);
	assert_eq!(state(&env), GameState::Imported);
}

#[test]
fn cancelling_a_running_build_ends_it_cancelled() {
	let env = env(true, None);
	env.engine.set_build(BuildScript::WaitForCancel);
	let handle = env.core.build(&game(&env), None).expect("submit");
	env.engine.wait_in_operation();
	handle.cancel().expect("cancel");
	let err = handle.wait_bounded().expect_err("cancelled");
	assert_eq!(err.exit_code(), 40);
	assert_eq!(err.code(), None);
	// SDD-000 section 3.2: a cancelled build with no earlier success is `build-failed`.
	assert_eq!(state(&env), GameState::BuildFailed);
	assert!(
		env.core
			.library()
			.get(&env.id)
			.expect("entry")
			.last_error
			.is_none(),
		"a cancellation records no error code"
	);
}

#[test]
fn a_build_holds_the_engine_and_game_locks_while_it_runs() {
	let env = env(true, None);
	env.engine.set_build(BuildScript::Gate);
	let handle: JobHandle = env.core.build(&game(&env), None).expect("submit");
	env.engine.wait_in_operation();

	let layout = DataDirLayout::new(env.core.data_dir());
	let short = LockManager::new(&layout).with_timeout(Duration::from_millis(150));
	let err = short
		.acquire(&LockName::Engine)
		.expect_err("engine lock is held");
	assert_eq!(err.code(), Some("RF-LIB-006"));
	let err = short
		.acquire(&LockName::Game(env.id.clone()))
		.expect_err("game lock is held");
	assert_eq!(err.code(), Some("RF-LIB-006"));

	env.engine.open_gate();
	handle.wait_bounded().expect("build succeeds");
	short
		.acquire(&LockName::Engine)
		.expect("released after the build");
}

#[test]
fn a_build_waits_for_a_heavy_job_of_another_process_and_gives_up() {
	let env = env(true, Some(Duration::from_millis(200)));
	let layout = DataDirLayout::new(env.core.data_dir());
	// Another thread holds the engine lock, as another process would; the lock order check
	// is per thread, so the test thread itself must not hold it while it calls into core.
	let (ready_tx, ready_rx) = std::sync::mpsc::channel();
	let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
	let holder = std::thread::spawn(move || {
		let guard = LockManager::new(&layout)
			.acquire(&LockName::Engine)
			.expect("take the engine lock");
		ready_tx.send(()).expect("ready");
		let _ = release_rx.recv_timeout(Duration::from_secs(60));
		drop(guard);
	});
	ready_rx
		.recv_timeout(Duration::from_secs(60))
		.expect("lock taken");
	let (result, _) = run_build(&env);
	let err = result.expect_err("lock not acquired in time");
	assert_eq!(err.code(), Some("RF-LIB-006"));
	assert_eq!(env.engine.builds_started.load(Ordering::SeqCst), 0);
	assert_eq!(
		state(&env),
		GameState::Imported,
		"a refusal is not a failed build"
	);
	release_tx.send(()).expect("release");
	holder.join().expect("holder thread");
	run_build(&env).0.expect("builds once the lock is free");
}

#[test]
fn an_unpinned_engine_is_reported_as_unknown() {
	let dir = tempfile::tempdir().expect("temp dir");
	let core = Core::open(CoreOptions {
		data_dir: dir.path().join("data"),
		offline: false,
	})
	.expect("open");
	core.settings()
		.set("engine.commit", &"0".repeat(40), None)
		.expect("a well-formed commit is accepted");
	let err = core.engine_status().expect_err("no pin holds that commit");
	assert_eq!(err.code(), Some("RF-ENGINE-008"));
	assert_eq!(err.exit_code(), 20);
}

#[test]
fn a_game_that_cannot_build_is_refused_at_submission() {
	let env = env(true, None);
	let missing = GameRef::Id(GameId::new("SLES-50001").expect("id"));
	assert_eq!(
		env.core.build(&missing, None).err().and_then(|e| e.code()),
		Some("RF-LIB-001")
	);
}

#[test]
fn an_image_swapped_with_the_same_size_and_time_never_becomes_a_private_copy() {
	let env = env(true, None);
	// The hash cache still holds the recorded hash for this path, size and time.
	let original = fs::metadata(&env.image)
		.expect("meta")
		.modified()
		.expect("mtime");
	let mut bytes = fs::read(&env.image).expect("read");
	let last = bytes.len() - 1;
	bytes[last] ^= 0xff;
	fs::write(&env.image, bytes).expect("swap");
	fs::File::options()
		.write(true)
		.open(&env.image)
		.expect("open")
		.set_modified(original)
		.expect("restore the time");

	let (result, _) = run_build(&env);
	assert_eq!(
		result.expect_err("refused").code(),
		Some("RF-LIB-007"),
		"the copy hashes differently from the recorded image"
	);
	assert_eq!(env.engine.builds_started.load(Ordering::SeqCst), 0);
	assert_eq!(state(&env), GameState::Imported);
	let cache_disc = env.core.layout().cache_dir().join("disc");
	let left: Vec<_> =
		fs::read_dir(&cache_disc).map_or_default(|d| d.flatten().map(|e| e.file_name()).collect());
	assert!(
		left.is_empty(),
		"nothing was adopted or left behind: {left:?}"
	);
}

fn cache_disc_files(env: &Env) -> Vec<PathBuf> {
	let cache_disc = env.core.layout().cache_dir().join("disc");
	fs::read_dir(&cache_disc).map_or_default(|d| d.flatten().map(|e| e.path()).collect())
}

#[test]
fn a_chd_with_the_recorded_hash_becomes_a_private_iso_and_leaves_no_temporary_file() {
	let env = env_with(true, None, Some(&game_iso(0)));
	run_build(&env).0.expect("build succeeds");
	let copies = cache_disc_files(&env);
	assert_eq!(copies.len(), 1, "only the sealed copy remains: {copies:?}");
	assert_eq!(fs::read(&copies[0]).expect("copy"), game_iso(0));
}

#[test]
fn a_chd_swapped_with_the_same_size_and_time_is_refused_and_leaves_nothing() {
	let env = env_with(true, None, Some(&game_iso(0)));
	let original = mtime(&env.image);
	let good = fs::read(&env.image).expect("read");
	let evil = ChdWriter::new(game_iso(1)).build();
	assert_eq!(evil.len(), good.len(), "same-size fixture");
	assert_ne!(evil, good);
	fs::write(&env.image, evil).expect("swap");
	fs::File::options()
		.write(true)
		.open(&env.image)
		.expect("open")
		.set_modified(original)
		.expect("restore the time");

	let (result, _) = run_build(&env);
	assert_eq!(result.expect_err("refused").code(), Some("RF-LIB-007"));
	assert_eq!(env.engine.builds_started.load(Ordering::SeqCst), 0);
	assert_eq!(state(&env), GameState::Imported);
	let left = cache_disc_files(&env);
	assert!(left.is_empty(), "nothing adopted or left behind: {left:?}");
}

/// The attack of a swap during the build: the evil file is at the path while the build copies
/// it, and the good file is put back as soon as the private copy is complete, before it is
/// hashed. The copy holds the evil bytes, so it must be refused; a build that trusted the path
/// again would seal them.
#[test]
fn a_chd_restored_during_the_build_never_seals_the_swapped_bytes() {
	let big = |fill| game_iso_of(fill, Some(4000));
	let good = ChdWriter::new(big(0)).build();
	let evil = ChdWriter::new(big(1)).build();
	assert_eq!(evil.len(), good.len(), "same-size fixture");
	let restored = Arc::new(AtomicBool::new(false));
	// The restore needs the original to be movable while the job still holds it open, which
	// Windows refuses (sharing violation); there the swapped copy is still refused, only the
	// restore is not possible.
	let hook: ChdHook = {
		let restored = Arc::clone(&restored);
		Arc::new(move |stage, original| {
			if stage == ChdStage::Copied {
				#[cfg(unix)]
				{
					fs::rename(original, original.with_extension("evil"))
						.expect("move the evil file");
					fs::rename(original.with_extension("good"), original)
						.expect("put the good file back");
					restored.store(true, Ordering::SeqCst);
				}
				#[cfg(not(unix))]
				{
					let _ = (original, &restored);
				}
			}
		})
	};
	let env = env_hooked(true, None, Some(&big(0)), Some(hook));
	assert_eq!(fs::read(&env.image).expect("read"), good);
	let original = mtime(&env.image);
	fs::write(env.image.with_extension("good"), &good).expect("good copy");
	fs::write(&env.image, &evil).expect("swap");
	for path in [env.image.clone(), env.image.with_extension("good")] {
		fs::File::options()
			.write(true)
			.open(&path)
			.expect("open")
			.set_modified(original)
			.expect("restore the time");
	}

	let (result, _) = run_build(&env);
	#[cfg(unix)]
	{
		assert!(
			restored.load(Ordering::SeqCst),
			"the swap happened in the window"
		);
		assert_eq!(
			fs::read(&env.image).expect("read"),
			good,
			"path holds the good file"
		);
	}
	assert_eq!(result.expect_err("refused").code(), Some("RF-LIB-007"));
	assert_eq!(env.engine.builds_started.load(Ordering::SeqCst), 0);
	assert_eq!(state(&env), GameState::Imported);
	let left = cache_disc_files(&env);
	assert!(left.is_empty(), "nothing adopted or left behind: {left:?}");
}

/// The CHD bytes are hashed (in the private copy) before they are exported, even when the
/// hash cache already holds the recorded hash.
#[test]
fn a_chd_is_verified_before_it_is_exported() {
	let env = env_with(true, None, Some(&game_iso_of(0, Some(4000))));
	let (result, events) = run_build(&env);
	result.expect("build succeeds");
	let messages: Vec<&str> = events
		.iter()
		.filter(|e| e["event"] == "job.progress")
		.filter_map(|e| e["message"].as_str())
		.collect();
	let first = |text: &str| messages.iter().position(|m| *m == text);
	let hashing = first("hashing the image").expect("the copy is hashed");
	let copying = first("copying the image").expect("the copy is exported");
	assert!(hashing < copying, "{messages:?}");
}

/// The build is cancelled while the CHD is being staged: the hook holds the job after the
/// private copy was created, the test cancels, and the copy loop must stop and remove it.
#[test]
fn a_cancelled_chd_build_leaves_no_temporary_file() {
	let (reached_tx, reached_rx) = std::sync::mpsc::channel::<PathBuf>();
	let (proceed_tx, proceed_rx) = std::sync::mpsc::channel::<()>();
	let reached_tx = Mutex::new(reached_tx);
	let proceed_rx = Mutex::new(proceed_rx);
	let copy_finished = Arc::new(AtomicBool::new(false));
	let copied = Arc::clone(&copy_finished);
	let hook: ChdHook = Arc::new(move |stage, original| {
		if stage == ChdStage::Copied {
			copied.store(true, Ordering::SeqCst);
		}
		if stage == ChdStage::Opened {
			reached_tx
				.lock()
				.expect("sender")
				.send(original.to_owned())
				.expect("signal");
			let _ = proceed_rx
				.lock()
				.expect("receiver")
				.recv_timeout(Duration::from_secs(30));
		}
	});
	let env = env_hooked(true, None, Some(&game_iso(0)), Some(hook));
	let handle = env.core.build(&game(&env), None).expect("submit");
	reached_rx
		.recv_timeout(Duration::from_secs(30))
		.expect("the job reached staging");
	let during: Vec<_> = cache_disc_files(&env);
	assert_eq!(during.len(), 1, "the private copy exists: {during:?}");
	let _ = handle.cancel();
	proceed_tx.send(()).expect("resume");
	let err = handle.wait_bounded().expect_err("cancelled");
	assert!(
		matches!(err, reforgeon_core::CoreError::Cancelled),
		"{err:?}"
	);
	assert!(
		!copy_finished.load(Ordering::SeqCst),
		"the copy stopped instead of finishing"
	);
	assert_eq!(env.engine.builds_started.load(Ordering::SeqCst), 0);
	let left = cache_disc_files(&env);
	assert!(left.is_empty(), "temporary files left: {left:?}");
}

/// The manifest `reforgeon-engine` writes (its golden file), read by core.
#[test]
fn core_reads_every_field_of_the_manifest_in_the_engines_own_shape() {
	let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/build-manifest.json");
	let manifest = reforgeon_core::BuildManifest::read(&path).expect("parses");
	assert_eq!(manifest.schema_version, 1);
	assert_eq!(manifest.build_id, "bld-20261128T140307Z-a1b2c3d4");
	assert_eq!(manifest.game_id, "SCUS-97481");
	assert_eq!(
		manifest.image_sha256,
		"cdb7a0b4819c405d4076dcecc01562e417f855fcbeed8de9fc92c022d6bdc351"
	);
	assert_eq!(manifest.engine.kind, "native-recomp");
	assert_eq!(
		manifest.engine.commit,
		"a1b2c3d4e5f60718293a4b5c6d7e8f9012345678"
	);
	assert_eq!(
		manifest.engine.toolchain_manifest_sha256,
		"499d8e9e363589b022df7499486e44df0eb7705c68a2091dff9b4f481190d07b"
	);
	assert_eq!(manifest.engine_contract_version, 1);
	assert_eq!(manifest.started_at, "2026-11-28T14:03:07Z");
	assert_eq!(manifest.finished_at, "<finished>");
	assert_eq!(manifest.duration_ms, 0);
	let stages: Vec<_> = manifest
		.stages
		.iter()
		.map(|s| (s.stage, s.name.as_str(), s.status.as_str(), s.duration_ms))
		.collect();
	assert_eq!(
		stages,
		[
			(1, "disc", "ok", 0),
			(2, "executable", "ok", 0),
			(3, "translate", "ok", 0),
			(4, "explore", "ok", 0),
			(5, "vector-units", "ok", 0),
			(6, "build", "ok", 0),
		]
	);
	assert_eq!(manifest.fallback_kind, "none");
	assert!(manifest.succeeded());
	assert_eq!(manifest.error_code, None);

	// What the engine adds beyond core's fields survives, so nothing is lost on a round trip.
	let original: Value =
		serde_json::from_slice(&fs::read(&path).expect("read")).expect("golden json");
	assert_eq!(serde_json::to_value(&manifest).expect("value"), original);
	for key in [
		"host",
		"options",
		"exploration",
		"artifacts",
		"log",
		"warnings",
	] {
		assert!(manifest.extra.contains_key(key), "{key} kept in extra");
	}
}

#[test]
fn a_build_by_the_emulator_fallback_does_not_raise_the_game_to_c3() {
	let env = env(true, None);
	env.engine.set_build(BuildScript::SucceedViaEmulator);
	let (result, _) = run_build(&env);
	let manifest = result.expect("build succeeds");
	assert_eq!(manifest["fallback_kind"], "emulator");
	assert_eq!(state(&env), GameState::Built);
	let entry = env.core.library().get(&env.id).expect("entry");
	assert!(
		entry.compat_level.number() < 3,
		"C3 needs a measured build, got C{}",
		entry.compat_level.number()
	);
}

#[test]
fn a_failed_or_cancelled_rebuild_of_a_built_game_leaves_it_built() {
	let env = env(true, None);
	run_build(&env).0.expect("first build");
	assert_eq!(state(&env), GameState::Built);

	env.engine.set_build(BuildScript::FailAtStage(3));
	let (result, _) = run_build(&env);
	result.expect_err("the rebuild fails");
	assert_eq!(state(&env), GameState::Built, "not build-failed");

	env.engine.set_build(BuildScript::WaitForCancel);
	let handle = env.core.build(&game(&env), None).expect("submit");
	env.engine.wait_in_operation();
	handle.cancel().expect("cancel");
	handle.wait_bounded().expect_err("cancelled");
	assert_eq!(state(&env), GameState::Built);
}
