//! `build-manifest.json` written by the build, compared with a synthetic golden file.
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::sync::atomic::AtomicBool;

use reforgeon_engine::test_support::{CollectingSink, FakeEngineRoot};
use reforgeon_engine::{EngineError, RunCtx};
use serde_json::{Value, json};

const FAKE: &str = env!("CARGO_BIN_EXE_reforgeon-fake-engine");
const GOLDEN: &str = include_str!("golden/build-manifest.json");

fn normalise(mut v: Value) -> Value {
	v["finished_at"] = json!("<finished>");
	v["duration_ms"] = json!(0);
	v["host"] = json!({"os": "<os>", "arch": "<arch>"});
	if let Some(stages) = v["stages"].as_array_mut() {
		for s in stages {
			s["duration_ms"] = json!(0);
		}
	}
	if let Some(exe) = v["artifacts"]["executable"].as_str() {
		v["artifacts"]["executable"] = json!(exe.trim_end_matches(".exe"));
	}
	v
}

fn run_build(
	mode: &str,
) -> (
	FakeEngineRoot,
	tempfile::TempDir,
	Result<reforgeon_engine::BuildOutcome, EngineError>,
) {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	let engine = root.engine(mode, "run-ok").unwrap();
	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline: true,
	};
	let result = engine.build(&root.build_request(), &root.dirs, &mut ctx);
	(root, dir, result)
}

#[test]
fn a_successful_build_matches_the_golden_manifest() {
	let (root, _dir, result) = run_build("success");
	let outcome = result.unwrap();
	let build_dir = root.dirs.builds_root.join(root.build_id.as_str());
	assert_eq!(outcome.manifest_path, build_dir.join("build-manifest.json"));
	let text = std::fs::read_to_string(&outcome.manifest_path).unwrap();
	let got = normalise(serde_json::from_str(&text).unwrap());
	let want: Value = serde_json::from_str(GOLDEN).unwrap();
	assert_eq!(got, want, "actual manifest:\n{got:#}");
	assert_eq!(got["schema_version"], 1);
}

#[test]
fn outputs_are_relocated_and_paths_are_relative() {
	let (root, _dir, result) = run_build("success");
	let outcome = result.unwrap();
	let build_dir = outcome.manifest_path.parent().unwrap().to_path_buf();
	assert!(build_dir.join("native").is_dir());
	assert!(build_dir.join("game").join("game.cfg").is_file());
	assert!(build_dir.join("generated").join("code.cpp").is_file());
	assert!(!build_dir.join("game").join("disc.iso").exists());
	assert!(
		!root
			.dirs
			.engine_root
			.join("build")
			.join("native-SCUS-97481")
			.exists()
	);
	assert!(
		!root
			.dirs
			.engine_root
			.join("games")
			.join("SCUS-97481")
			.exists()
	);
	let v: Value =
		serde_json::from_str(&std::fs::read_to_string(&outcome.manifest_path).unwrap()).unwrap();
	let exe = v["artifacts"]["executable"].as_str().unwrap();
	assert!(exe.starts_with("native/"), "{exe}");
	assert!(!exe.contains('\\'));
	assert!(build_dir.join(exe).is_file());
	assert_eq!(v["artifacts"]["in_place"], false);
	assert_eq!(v["artifacts"]["executable_size_bytes"], 27);
	root.disc.validate().unwrap();
	assert!(!build_dir.join("build-manifest.json.tmp").exists());
}

#[test]
fn a_failed_build_records_the_outcome_and_the_error_code() {
	let (root, _dir, result) = run_build("fail-stage-3");
	assert_eq!(result.unwrap_err().code(), Some("RF-ENGINE-004"));
	let path = root
		.dirs
		.builds_root
		.join(root.build_id.as_str())
		.join("build-manifest.json");
	let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
	assert_eq!(v["schema_version"], 1);
	assert_eq!(v["outcome"], "failed");
	assert_eq!(v["error_code"], "RF-ENGINE-004");
	assert_eq!(v["failed_stage"], 3);
	assert_eq!(v["artifacts"], Value::Null);
	assert_eq!(v["cancelled"], false);
	let statuses: Vec<_> = v["stages"]
		.as_array()
		.unwrap()
		.iter()
		.map(|s| s["status"].as_str().unwrap().to_owned())
		.collect();
	assert_eq!(
		statuses,
		["ok", "ok", "failed", "skipped", "skipped", "skipped"]
	);
}

#[test]
fn relocation_that_is_impossible_runs_in_place() {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	// A file named like the destination makes both rename and copy impossible.
	let build_dir = root.dirs.builds_root.join(root.build_id.as_str());
	std::fs::create_dir_all(&build_dir).unwrap();
	std::fs::write(build_dir.join("native"), b"in the way").unwrap();
	let engine = root.engine("success", "run-ok").unwrap();
	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline: true,
	};
	let outcome = engine
		.build(&root.build_request(), &root.dirs, &mut ctx)
		.unwrap();
	let v: Value =
		serde_json::from_str(&std::fs::read_to_string(&outcome.manifest_path).unwrap()).unwrap();
	assert_eq!(v["artifacts"]["in_place"], true);
	assert!(
		v["artifacts"]["executable"]
			.as_str()
			.unwrap()
			.starts_with("build/native-")
	);
	assert_eq!(outcome.warnings.len(), 1);
}
