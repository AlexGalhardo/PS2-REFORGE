//! Engine, build, run, config and doctor commands through the dispatcher and a `CoreBackend`
//! over a `Core` with an in-process fake engine.
//!
//! The fake engine of `reforgeon-engine` is a binary of that package and cannot be started from
//! here (`CARGO_BIN_EXE_*` belongs to its own package), and a dependency on it would break the
//! layering rule; the fake is injected through `Core::open_with` instead.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::sync::Arc;

use reforgeon_cli::app::{self, Streams};
use reforgeon_cli::args::{Action, parse};
use reforgeon_cli::core_backend::CoreBackend;
use reforgeon_cli::render::human::SystemClock;
use reforgeon_core::{Core, CoreDeps, CoreOptions};
use serde_json::Value;

#[path = "support/fake_engine.rs"]
#[allow(dead_code, reason = "shared helpers; each test file uses some")]
mod fake_engine;
#[path = "support/iso.rs"]
#[allow(dead_code, reason = "shared with the library tests")]
mod iso;

use fake_engine::{BuildScript, FakeEngine, RunScript};

const GAME: &str = "SLUS-21672";

struct Out {
	code: u8,
	stdout: String,
	stderr: String,
}

impl Out {
	fn lines(&self) -> Vec<Value> {
		self.stdout
			.lines()
			.map(|l| serde_json::from_str(l).expect("JSON line"))
			.collect()
	}

	fn named(&self, event: &str) -> Vec<Value> {
		self.lines()
			.into_iter()
			.filter(|e| e["event"] == event)
			.collect()
	}
}

struct Rig {
	dir: tempfile::TempDir,
	backend: CoreBackend,
	engine: Arc<FakeEngine>,
}

impl Rig {
	fn new(prepared: bool, offline: bool) -> Self {
		let dir = tempfile::tempdir().expect("temp dir");
		let engine = Arc::new(FakeEngine::new(prepared));
		let core = Core::open_with(
			CoreOptions {
				data_dir: dir.path().join("data"),
				offline,
			},
			CoreDeps::default().with_engine(engine.clone()),
		)
		.expect("open");
		Self {
			dir,
			backend: CoreBackend::with_core(core),
			engine,
		}
	}

	fn cli(&self, args: &[&str]) -> Out {
		let words: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
		let invocation = match parse(&words) {
			Ok(Action::Command(invocation)) => Some(invocation),
			_ => None,
		}
		.expect("a command");
		let (mut out, mut err) = (Vec::new(), Vec::new());
		let clock = SystemClock::start();
		let mut streams = Streams {
			out: &mut out,
			err: &mut err,
			out_color: false,
			err_color: false,
			terminal: false,
			clock: &clock,
		};
		let status = app::run(&invocation, &self.backend, &mut streams);
		Out {
			code: status.code(),
			stdout: String::from_utf8(out).expect("utf-8"),
			stderr: String::from_utf8(err).expect("utf-8"),
		}
	}

	fn add_game(&self) {
		let image = self.dir.path().join("game.iso");
		fs::write(&image, iso::game_iso()).expect("image");
		let out = self.cli(&[
			"--json",
			"library",
			"add",
			image.to_str().expect("utf-8 path"),
		]);
		assert_eq!(out.code, 0, "{}", out.stderr);
	}

	fn build(&self) -> Out {
		self.cli(&["--json", "build", GAME])
	}
}

#[test]
fn engine_status_before_and_after_prepare() {
	let rig = Rig::new(false, false);
	let before = rig.cli(&["--json", "engine", "status"]);
	assert_eq!(before.code, 0, "{}", before.stderr);
	assert_eq!(before.lines()[0]["data"]["state"], "not-prepared");

	let prepare = rig.cli(&["--json", "engine", "prepare"]);
	assert_eq!(prepare.code, 0, "{}", prepare.stderr);
	let events = prepare.lines();
	assert_eq!(events.first().expect("first")["event"], "job.started");
	assert_eq!(events.last().expect("last")["event"], "job.finished");
	assert_eq!(prepare.named("engine.download.progress").len(), 1);

	let after = rig.cli(&["--json", "engine", "status"]);
	assert_eq!(after.lines()[0]["data"]["state"], "prepared");
}

#[test]
fn offline_prepare_exits_50_with_the_network_code() {
	let rig = Rig::new(false, true);
	let json = rig.cli(&["--json", "engine", "prepare"]);
	assert_eq!(json.code, 50);
	let last = json.lines().pop().expect("events");
	assert_eq!(last["event"], "job.failed");
	assert_eq!(last["code"], "RF-NET-001");
	let human = rig.cli(&["engine", "prepare"]);
	assert_eq!(human.code, 50);
	assert!(human.stderr.contains("RF-NET-001"), "{}", human.stderr);
}

#[test]
fn verify_reports_one_result_per_item() {
	let rig = Rig::new(true, false);
	let out = rig.cli(&["--json", "engine", "verify"]);
	assert_eq!(out.code, 0, "{}", out.stderr);
	let results = out.named("engine.verify.result");
	assert_eq!(results.len(), 1);
	assert_eq!(results[0]["ok"], true);
}

#[test]
fn build_streams_six_stage_pairs_and_finishes_with_a_build_id() {
	let rig = Rig::new(true, false);
	rig.add_game();
	let out = rig.build();
	assert_eq!(out.code, 0, "{}", out.stderr);
	let stages = out.named("build.stage");
	assert_eq!(stages.len(), 12);
	for (n, pair) in stages.chunks(2).enumerate() {
		assert_eq!(pair[0]["stage"], n + 1);
		assert_eq!(pair[0]["status"], "started");
		assert_eq!(pair[1]["status"], "ok");
	}
	let last = out.lines().pop().expect("events");
	assert_eq!(last["event"], "job.finished");
	assert!(
		last["result"]["build_id"]
			.as_str()
			.is_some_and(|b| b.starts_with("bld-")),
		"{last}"
	);
	assert_eq!(out.named("job.finished").len(), 1);
}

#[test]
fn a_failing_stage_exits_21() {
	let rig = Rig::new(true, false);
	rig.add_game();
	rig.engine.set_build(BuildScript::FailAtStage(3));
	let out = rig.build();
	assert_eq!(out.code, 21);
	let last = out.lines().pop().expect("events");
	assert_eq!(last["event"], "job.failed");
	assert_eq!(last["exit_code"], 21);
	let human = rig.cli(&["build", GAME]);
	assert_eq!(human.code, 21);
	assert!(human.stderr.contains("RF-ENGINE-004"), "{}", human.stderr);
}

#[test]
fn building_without_a_prepared_engine_exits_20() {
	let rig = Rig::new(false, false);
	rig.add_game();
	let out = rig.build();
	assert_eq!(out.code, 20);
	assert_eq!(out.lines().pop().expect("events")["code"], "RF-ENGINE-001");
}

#[test]
fn run_streams_start_and_exit_and_a_failing_runner_exits_22() {
	let rig = Rig::new(true, false);
	rig.add_game();
	assert_eq!(rig.build().code, 0);

	let ok = rig.cli(&["--json", "run", GAME]);
	assert_eq!(ok.code, 0, "{}", ok.stderr);
	assert_eq!(ok.named("run.started").len(), 1);
	assert_eq!(ok.named("run.exited").len(), 1);
	assert_eq!(ok.named("job.finished").len(), 1);

	rig.engine.set_run(RunScript::Fail);
	let failed = rig.cli(&["--json", "run", GAME]);
	assert_eq!(failed.code, 22);
	assert_eq!(
		failed.lines().pop().expect("events")["code"],
		"RF-ENGINE-006"
	);
}

#[test]
fn run_without_a_build_exits_22_and_an_unknown_build_id_is_a_library_error() {
	let rig = Rig::new(true, false);
	rig.add_game();
	let none = rig.cli(&["--json", "run", GAME]);
	assert_eq!(none.code, 22);
	assert_eq!(none.lines()[0]["error"]["code"], "RF-LIB-004");
	let bad = rig.cli(&["--json", "run", GAME, "--build", "bld-x"]);
	assert_eq!(bad.code, 22);
	assert_eq!(bad.lines()[0]["error"]["code"], "RF-LIB-004");
}

#[test]
fn config_set_then_get_round_trips() {
	let rig = Rig::new(true, false);
	let set = rig.cli(&["--json", "config", "set", "run.scale", "2"]);
	assert_eq!(set.code, 0, "{}", set.stderr);
	let get = rig.cli(&["--json", "config", "get", "run.scale"]);
	assert_eq!(get.code, 0, "{}", get.stderr);
	let data = &get.lines()[0]["data"];
	assert_eq!(data["value"], 2);
	assert_eq!(data["source"], "global");
	let unknown = rig.cli(&["--json", "config", "get", "no.such.key"]);
	assert_eq!(unknown.code, 2);
	assert_eq!(unknown.lines()[0]["error"]["code"], "RF-CFG-001");
}

#[test]
fn doctor_exits_0_on_a_fresh_directory() {
	let rig = Rig::new(true, false);
	let out = rig.cli(&["doctor"]);
	assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
	let json = rig.cli(&["--json", "doctor"]);
	assert_eq!(json.code, 0);
	assert_eq!(json.lines()[0]["data"]["failures"], 0);
}

#[test]
fn the_real_binary_with_an_unpinned_commit_reports_the_core_error() {
	let dir = tempfile::tempdir().expect("temp dir");
	let unpinned = "0".repeat(40);
	let set = std::process::Command::new(env!("CARGO_BIN_EXE_reforgeon"))
		.args(["--data-dir"])
		.arg(dir.path().join("data"))
		.args(["config", "set", "engine.commit", &unpinned])
		.env_remove("REFORGEON_DATA_DIR")
		.env_remove("REFORGE_DATA_DIR")
		.env_remove("REFORGEON_OFFLINE")
		.env_remove("REFORGE_OFFLINE")
		.output()
		.expect("spawn reforgeon");
	assert_eq!(set.status.code(), Some(0));
	for sub in ["status", "prepare"] {
		let out = std::process::Command::new(env!("CARGO_BIN_EXE_reforgeon"))
			.args(["--json", "--data-dir"])
			.arg(dir.path().join("data"))
			.args(["engine", sub])
			.env_remove("REFORGEON_DATA_DIR")
			.env_remove("REFORGE_DATA_DIR")
			.env_remove("REFORGEON_OFFLINE")
			.env_remove("REFORGE_OFFLINE")
			.output()
			.expect("spawn reforgeon");
		assert_eq!(out.status.code(), Some(20), "{sub}");
		let doc: Value = serde_json::from_slice(&out.stdout).expect("one JSON document");
		assert_eq!(doc["error"]["code"], "RF-ENGINE-008");
	}
}

#[test]
fn a_failed_verify_exits_with_the_hash_mismatch_code() {
	let rig = Rig::new(true, false);
	rig.engine
		.verify_fails
		.store(true, std::sync::atomic::Ordering::SeqCst);
	let out = rig.cli(&["--json", "engine", "verify"]);
	assert_eq!(out.code, 20, "{}", out.stderr);
	assert_eq!(out.named("engine.verify.result")[0]["ok"], false);
	let human = rig.cli(&["engine", "verify"]);
	assert_eq!(human.code, 20);
	assert!(human.stderr.contains("RF-ENGINE-002"), "{}", human.stderr);
}
