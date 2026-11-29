//! A run with the in-game menu channel against the in-process fake engine (EPIC-021,
//! TASK-380): the snapshot, the tap, the handler, the events and the clean-up.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use reforgeon_analysis::test_support::ElfBuilder;
use reforgeon_core::{Core, CoreDeps, CoreOptions, GameId, GameRef, HasErrorCode, Subscription};
use reforgeon_disc::test_support::IsoBuilder;
use serde_json::{Value, json};
use tempfile::TempDir;

#[path = "support/fake_engine.rs"]
#[allow(dead_code, reason = "shared with the build tests")]
mod fake_engine;
use fake_engine::{FakeEngine, OVERLAY_LOG_BUDGET, OverlayPlay, RunScript};

#[path = "support/bounded.rs"]
mod bounded;
use bounded::WaitBounded;

const GAME: &str = "SLUS-21672";

struct Env {
	_dir: TempDir,
	core: Core,
	engine: Arc<FakeEngine>,
	id: GameId,
}

fn env() -> Env {
	let dir = tempfile::tempdir().expect("temp dir");
	let user = dir.path().join("user files");
	fs::create_dir_all(&user).expect("user dir");
	let image = user.join("my game.iso");
	let iso = IsoBuilder::new()
		.boot_bytes(
			ElfBuilder::new()
				.exec_segment(0x0010_0000, &[0; 32])
				.build(),
		)
		.build();
	fs::write(&image, iso).expect("image");
	let engine = Arc::new(FakeEngine::new(true));
	let core = Core::open_with(
		CoreOptions {
			data_dir: dir.path().join("data"),
			offline: false,
		},
		CoreDeps::default()
			.with_engine(engine.clone())
			.with_lock_timeout(Duration::from_millis(300)),
	)
	.expect("open");
	core.library_add(&image)
		.expect("submit")
		.wait_bounded()
		.expect("added");
	let id = GameId::new(GAME).expect("id");
	core.build(&GameRef::Id(id.clone()), None)
		.expect("submit")
		.wait_bounded()
		.expect("built");
	Env {
		_dir: dir,
		core,
		engine,
		id,
	}
}

fn collect(sub: &Subscription, job: &str) -> Vec<Value> {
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

fn run(env: &Env, play: OverlayPlay) -> (Result<Value, reforgeon_core::CoreError>, Vec<Value>) {
	env.engine.set_run(RunScript::Overlay(play));
	let sub = env.core.subscribe();
	let handle = env
		.core
		.run(&GameRef::Id(env.id.clone()), None)
		.expect("submit");
	let id = handle.id().as_str().to_owned();
	let result = handle.wait_bounded().map(|r| r.0);
	(result, collect(&sub, &id))
}

fn snapshot_file(env: &Env) -> PathBuf {
	env.core
		.layout()
		.game_dir(&env.id)
		.join("runtime-settings.json")
}

fn run_log(env: &Env) -> String {
	let build = env
		.core
		.library()
		.get(&env.id)
		.expect("entry")
		.latest_build_id
		.expect("a build");
	let path = env
		.core
		.layout()
		.logs_dir()
		.join(format!("run-{build}.log"));
	fs::read_to_string(path).unwrap_or_default()
}

fn token(env: &Env) -> String {
	env.engine
		.last_token
		.lock()
		.expect("lock")
		.clone()
		.expect("the fake saw a token")
}

fn value(env: &Env, key: &str) -> (Value, &'static str) {
	let r = env.core.settings().get(key, Some(&env.id)).expect("get");
	(r.value, r.source.as_str())
}

fn no_trace_of_the_channel(env: &Env, events: &[Value]) {
	let token = token(env);
	let all = Value::Array(events.to_vec()).to_string();
	assert!(!all.contains(&token), "the token is in an event");
	// A prefixed line may only be in an event when it came from standard error, which is
	// level `warn`, and never the channel's own.
	for e in events {
		let message = e["message"].as_str().unwrap_or_default();
		if message.starts_with("@@reforge-overlay") {
			assert_eq!(e["event"], "job.log", "{e}");
			assert_eq!(
				e["level"], "warn",
				"a standard-output channel line is in an event: {e}"
			);
		}
	}
	let log = run_log(env);
	assert!(!log.contains(&token), "the token is in the run log");
	assert!(
		!snapshot_file(env).exists(),
		"the snapshot outlived the run"
	);
}

#[test]
fn a_run_applies_a_valid_event_and_reports_it() {
	let env = env();
	let (result, events) = run(&env, OverlayPlay::Ok);
	let result = result.expect("the run succeeds");
	assert_eq!(result["exit_code"], 0);
	assert_eq!(value(&env, "video.fps_limit"), (json!(60), "game"));
	let names = names(&events);
	assert!(names.contains(&"config.changed"), "{names:?}");
	assert!(!names.contains(&"run.overlay_dropped"), "{names:?}");
	let changed = events
		.iter()
		.find(|e| e["event"] == "config.changed")
		.expect("event");
	assert_eq!(changed["keys"], json!(["video.fps_limit"]));
	assert_eq!(names.last(), Some(&"job.finished"));
	no_trace_of_the_channel(&env, &events);
	// The menu's paused time is in the run record.
	let runs = fs::read_to_string(env.core.layout().reports_dir(&env.id).join("runs.jsonl"))
		.expect("runs.jsonl");
	let line: Value = serde_json::from_str(runs.lines().last().expect("a line")).expect("json");
	// The fake says 1200 ms; the record never claims more than the run lasted.
	let duration = line["duration_ms"].as_u64().expect("duration");
	assert_eq!(line["paused_ms"], duration.min(1200));
}

#[test]
fn the_snapshot_exists_during_the_run_and_never_after() {
	let env = env();
	for (script, expect_ok) in [
		(RunScript::Overlay(OverlayPlay::Ok), true),
		(RunScript::Fail, false),
	] {
		env.engine.set_run(script);
		let handle = env
			.core
			.run(&GameRef::Id(env.id.clone()), None)
			.expect("submit");
		let outcome = handle.wait_bounded();
		assert_eq!(outcome.is_ok(), expect_ok);
		assert!(!snapshot_file(&env).exists(), "{script:?}");
	}
	// The request the engine saw named the snapshot, a path under the game's own folder.
	let requests: Vec<String> = env
		.engine
		.recorded()
		.into_iter()
		.filter(|r| r.starts_with("RunRequest"))
		.collect();
	assert_eq!(requests.len(), 2);
	assert!(
		requests
			.iter()
			.all(|r| r.contains("settings_snapshot: Some(") && r.contains("runtime-settings.json")),
		"{requests:?}"
	);
}

#[test]
fn a_cancelled_run_leaves_no_snapshot() {
	let env = env();
	env.engine.set_run(RunScript::WaitForCancel);
	let handle = env
		.core
		.run(&GameRef::Id(env.id.clone()), None)
		.expect("submit");
	env.engine.wait_in_operation();
	assert!(
		snapshot_file(&env).is_file(),
		"the snapshot exists while the game runs"
	);
	handle.cancel().expect("cancel");
	let err = handle.wait_bounded().expect_err("cancelled");
	assert_eq!(err.exit_code(), 40);
	assert!(!snapshot_file(&env).exists());
}

#[test]
fn a_run_whose_log_budget_is_gone_still_applies_a_later_event() {
	let env = env();
	let (result, events) = run(&env, OverlayPlay::Fill(3000));
	result.expect("the run succeeds");
	let log = run_log(&env);
	assert!(
		log.contains("[log truncated at"),
		"the budget must be exhausted first"
	);
	assert!(
		u64::try_from(log.len()).expect("len") <= OVERLAY_LOG_BUDGET + 64,
		"{}",
		log.len()
	);
	assert_eq!(value(&env, "audio.volume"), (json!(42), "game"));
	assert!(names(&events).contains(&"config.changed"));
	no_trace_of_the_channel(&env, &events);
}

#[test]
fn hostile_output_changes_nothing_and_is_reported_once() {
	let env = env();
	let (result, events) = run(&env, OverlayPlay::Hostile);
	let result = result.expect("the run result is unchanged");
	assert_eq!(result["exit_code"], 0);
	assert!(
		!env.core.layout().settings_path(&env.id).exists(),
		"a setting was written"
	);
	let names = names(&events);
	assert_eq!(
		names
			.iter()
			.filter(|n| **n == "run.overlay_dropped")
			.count(),
		1,
		"{names:?}"
	);
	assert!(!names.contains(&"config.changed"));
	let dropped = events
		.iter()
		.find(|e| e["event"] == "run.overlay_dropped")
		.expect("event");
	assert!(
		dropped["dropped"].as_u64().expect("count") >= 15,
		"{dropped}"
	);
	let reasons = dropped["reasons"].as_object().expect("reasons");
	for expected in [
		"wrong-token",
		"missing-token",
		"too-long",
		"invalid-json",
		"unknown-event",
		"unknown-key",
		"global-key",
		"invalid-value",
		"bad-scope",
		"not-utf8",
	] {
		assert!(reasons.contains_key(expected), "{expected} in {reasons:?}");
	}
	// Never one event per dropped line: a handful of events in all.
	assert!(events.len() < 40, "{}", events.len());
	// The lines that were not the channel's (the stderr forgery, the unprefixed line) went to
	// the log sink, with the token replaced.
	no_trace_of_the_channel(&env, &events);
	assert!(
		events.iter().any(|e| e["event"] == "job.log"),
		"the forged lines that are not channel lines still log"
	);
}

#[test]
fn a_burst_stores_its_last_value_and_a_wide_flood_is_capped() {
	let env = env();
	let (result, events) = run(&env, OverlayPlay::Burst);
	result.expect("the run succeeds");
	assert_eq!(value(&env, "video.fps_limit"), (json!(75), "game"));
	// Many events, few writes: far fewer config.changed events than lines.
	let changed = events
		.iter()
		.filter(|e| e["event"] == "config.changed")
		.count();
	assert!((1..=5).contains(&changed), "{changed}");
	no_trace_of_the_channel(&env, &events);

	let (result, events) = run(&env, OverlayPlay::Distinct);
	result.expect("the run succeeds");
	let dropped = events
		.iter()
		.find(|e| e["event"] == "run.overlay_dropped")
		.expect("reported");
	assert_eq!(dropped["reasons"]["key-cap"], 136);
	assert_eq!(dropped["reasons"]["unknown-key"], 64);
	let stats = env
		.engine
		.tap_stats
		.lock()
		.expect("lock")
		.clone()
		.expect("stats");
	assert_eq!(stats.accepted, 200, "authenticated lines are all accepted");
}

#[test]
fn a_run_without_overlay_output_has_no_overlay_events() {
	let env = env();
	env.engine.set_run(RunScript::Exit(0));
	let sub = env.core.subscribe();
	let handle = env
		.core
		.run(&GameRef::Id(env.id.clone()), None)
		.expect("submit");
	let id = handle.id().as_str().to_owned();
	handle.wait_bounded().expect("run");
	let events = collect(&sub, &id);
	let names = names(&events);
	assert!(!names.contains(&"run.overlay_dropped"), "{names:?}");
	assert!(!names.contains(&"config.changed"), "{names:?}");
	assert!(Path::new(&snapshot_file(&env)).parent().is_some());
}
