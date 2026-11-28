//! The exit-code matrix of SDD-000 section 6.3 and the fake-engine slice of the roadmap release
//! gate, end to end.
//!
//! The real binary has no engine pin, so a build cannot exist there. Every case below says
//! whether it spawns the real binary (`binary`) or runs the dispatcher in process over a core
//! with an injected fake engine (`in process`); the matrix test lists them side by side.

#[path = "support/elf.rs"]
mod elf;
#[path = "support/fake_engine.rs"]
#[allow(dead_code, reason = "shared helpers; each test file uses some")]
mod fake_engine;
#[path = "support/harness.rs"]
#[allow(dead_code, reason = "shared helpers; each test file uses some")]
mod harness;
#[path = "support/iso.rs"]
#[allow(dead_code, reason = "shared helpers; each test file uses some")]
mod iso;

use fake_engine::{BuildScript, RunScript};
use harness::{GAME, Rig, Run};

/// Where a case ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Via {
	Binary,
	InProcess,
}

/// The two runs of one case, human and JSON.
fn both(rig: &Rig, via: Via, args: &[&str]) -> (Run, Run) {
	let mut json_args = vec!["--json"];
	json_args.extend_from_slice(args);
	match via {
		Via::Binary => (rig.binary(args), rig.binary(&json_args)),
		Via::InProcess => (rig.cli(args), rig.cli(&json_args)),
	}
}

/// Asserts the exit code in both modes and, when `rf` is given, the registry code in the text
/// on standard error and in the JSON output.
fn expect(rig: &Rig, via: Via, args: &[&str], code: u8, rf: Option<&str>) {
	let (human, json) = both(rig, via, args);
	assert_eq!(human.code, code, "human {args:?}: {}", human.stderr);
	assert_eq!(json.code, code, "json {args:?}: {}", json.stdout);
	if let Some(rf) = rf {
		assert!(
			human.stderr.contains(rf),
			"human {args:?} lacks {rf}: {}",
			human.stderr
		);
		assert_eq!(json.json_code().as_deref(), Some(rf), "json {args:?}");
	}
}

#[test]
fn exit_0_success_binary() {
	let rig = Rig::new(true, false);
	expect(&rig, Via::Binary, &["library", "list"], 0, None);
	expect(&rig, Via::Binary, &["doctor"], 0, None);
}

#[test]
fn exit_1_unknown_game_binary() {
	let rig = Rig::new(true, false);
	expect(&rig, Via::Binary, &["report", GAME], 1, Some("RF-LIB-001"));
}

#[test]
fn exit_2_usage_binary() {
	let rig = Rig::new(true, false);
	expect(
		&rig,
		Via::Binary,
		&["library", "show", "not-an-id"],
		2,
		Some("RF-CFG-004"),
	);
	expect(
		&rig,
		Via::Binary,
		&["config", "get", "no.such.key"],
		2,
		Some("RF-CFG-001"),
	);
}

#[test]
fn exit_10_11_12_unreadable_images_binary() {
	let rig = Rig::new(true, false);
	let missing = rig.dir.path().join("missing.iso");
	let missing = missing.to_str().expect("utf-8 path");
	expect(
		&rig,
		Via::Binary,
		&["identify", missing],
		10,
		Some("RF-DISC-001"),
	);
	let raw = rig.image("raw.bin", &iso::raw_dump());
	expect(
		&rig,
		Via::Binary,
		&["identify", &raw],
		11,
		Some("RF-DISC-002"),
	);
	let no_cnf = rig.image("plain.iso", &iso::iso("SLUS_216.72", &[7; 64], false));
	expect(
		&rig,
		Via::Binary,
		&["identify", &no_cnf],
		12,
		Some("RF-DISC-003"),
	);
}

#[test]
fn exit_20_engine_not_prepared_binary_and_in_process() {
	// The real binary has no engine pin: RF-ENGINE-008.
	let rig = Rig::new(false, false);
	expect(
		&rig,
		Via::Binary,
		&["engine", "status"],
		20,
		Some("RF-ENGINE-008"),
	);
	// With an injected engine that is not prepared, a build asks for the preparation.
	let image = rig.game_image();
	assert_eq!(rig.cli(&["library", "add", &image]).code, 0);
	expect(
		&rig,
		Via::InProcess,
		&["build", GAME],
		20,
		Some("RF-ENGINE-001"),
	);
	// With a prepared engine, a hash mismatch found by verify is exit 20 as well.
	let rig = Rig::new(true, false);
	rig.engine
		.verify_fails
		.store(true, std::sync::atomic::Ordering::SeqCst);
	// The stream ends with exactly one terminal event (SDD-050 section 5), so the JSON side of
	// a mismatch is `job.finished` with `result.ok == false`; the code is in the text.
	let (human, json) = both(&rig, Via::InProcess, &["engine", "verify"]);
	assert_eq!((human.code, json.code), (20, 20));
	assert!(human.stderr.contains("RF-ENGINE-002"), "{}", human.stderr);
	assert_eq!(json.last()["result"]["ok"], false);
}

#[test]
fn exit_21_failed_build_in_process() {
	let rig = Rig::new(true, false);
	let image = rig.game_image();
	assert_eq!(rig.cli(&["library", "add", &image]).code, 0);
	rig.engine.set_build(BuildScript::FailAtStage(3));
	expect(
		&rig,
		Via::InProcess,
		&["build", GAME],
		21,
		Some("RF-ENGINE-004"),
	);
}

#[test]
fn exit_22_failed_run_in_process_and_run_without_build_binary() {
	let rig = Rig::new(true, false);
	let image = rig.game_image();
	assert_eq!(rig.binary(&["library", "add", &image]).code, 0);
	expect(&rig, Via::Binary, &["run", GAME], 22, Some("RF-LIB-004"));

	let rig = Rig::new(true, false);
	let image = rig.game_image();
	assert_eq!(rig.cli(&["library", "add", &image]).code, 0);
	assert_eq!(rig.cli(&["build", GAME]).code, 0);
	rig.engine.set_run(RunScript::Fail);
	expect(
		&rig,
		Via::InProcess,
		&["run", GAME],
		22,
		Some("RF-ENGINE-006"),
	);
}

#[test]
fn exit_30_unusable_data_directory_binary() {
	// The data directory would have to be created below a regular file.
	let rig = Rig::new(true, false);
	let blocker = rig.image("blocker", b"a file, not a directory");
	let below = std::path::Path::new(&blocker).join("data");
	for json in [false, true] {
		let mut args = vec!["--data-dir", below.to_str().expect("utf-8 path")];
		if json {
			args.push("--json");
		}
		args.push("doctor");
		let run = harness::spawn(&args, None, &[]);
		assert_eq!(run.code, 30, "json={json}: {}{}", run.stdout, run.stderr);
		let text = if json { &run.stdout } else { &run.stderr };
		assert!(text.contains("RF-IO-"), "{text}");
	}
}

#[test]
fn exit_40_cancelled_through_the_marker_in_process() {
	let rig = Rig::new(true, false);
	let image = rig.game_image();
	assert_eq!(rig.cli(&["library", "add", &image]).code, 0);
	rig.engine.set_build(BuildScript::WaitForCancel);
	for json in [true, false] {
		let args: &[&str] = if json {
			&["--json", "build", GAME]
		} else {
			&["build", GAME]
		};
		let run = rig.cli_cancelled(args);
		assert_eq!(run.code, 40, "{}{}", run.stdout, run.stderr);
		if json {
			let last = run.last();
			assert_eq!(last["event"], "job.finished");
			assert_eq!(last["state"], "cancelled");
		}
	}
}

#[test]
fn exit_50_offline_prepare_in_process() {
	let rig = Rig::new(false, true);
	expect(
		&rig,
		Via::InProcess,
		&["engine", "prepare"],
		50,
		Some("RF-NET-001"),
	);
}

/// The roadmap release gate "Fake-engine slice", in process: identify, library add, analyze,
/// engine prepare, build, run and report, each in JSON mode with a terminal event and exit 0.
#[test]
fn the_fake_engine_slice_runs_end_to_end_in_process() {
	let rig = Rig::new(false, false);
	let image = rig.game_image();
	let step = |args: &[&str]| {
		let run = rig.cli(args);
		assert_eq!(run.code, 0, "{args:?}: {}{}", run.stdout, run.stderr);
		let events = run.lines();
		assert_eq!(
			events
				.iter()
				.filter(|e| e["event"] == "job.started")
				.count(),
			1,
			"{args:?}"
		);
		let last = events.last().expect("events").clone();
		assert_eq!(last["event"], "job.finished", "{args:?}");
		assert_eq!(last["state"], "succeeded", "{args:?}");
		last["result"].clone()
	};

	let identity = step(&["--json", "identify", &image]);
	assert_eq!(identity["game_id"], GAME);
	let added = step(&["--json", "library", "add", &image]);
	assert_eq!(added["outcome"], "added");

	let analysis = step(&["--json", "analyze", GAME]);
	assert_eq!(analysis["evidence"]["level"], "C2");
	assert_eq!(analysis["evidence"]["satisfied"], true);

	step(&["--json", "engine", "prepare"]);
	let build = step(&["--json", "build", GAME]);
	assert_eq!(build["outcome"], "succeeded");
	assert_eq!(build["fallback_kind"], "none");
	let ran = step(&["--json", "run", GAME]);
	assert_eq!(ran["exit_code"], 0);

	let report = step(&["--json", "report", GAME]);
	assert_eq!(report["level"], "C3");
	assert_eq!(report["first_failing"]["level"], "C4");
	for key in ["json", "markdown"] {
		let path = rig
			.data()
			.join(report["paths"][key].as_str().expect("path"));
		assert!(path.is_file(), "{key} report is missing");
	}
}

/// The part of the slice that needs no engine, with the real binary: identify, library add and
/// a successful analyze reaching C2.
#[test]
fn the_engine_free_part_of_the_slice_runs_with_the_real_binary() {
	let rig = Rig::new(false, false);
	let image = rig.game_image();
	for args in [
		vec!["--json", "identify", &image],
		vec!["--json", "library", "add", &image],
		vec!["--json", "analyze", GAME],
	] {
		let run = rig.binary(&args);
		assert_eq!(run.code, 0, "{args:?}: {}", run.stderr);
		let last = run.last();
		assert_eq!(last["event"], "job.finished", "{args:?}");
		if args[1] == "analyze" {
			assert_eq!(last["result"]["evidence"]["level"], "C2");
		}
	}
}
