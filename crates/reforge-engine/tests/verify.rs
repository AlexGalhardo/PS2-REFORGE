//! `status` and `verify` against the preparation record of the fake root.
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

use reforge_engine::test_support::{CollectingSink, FakeEngineRoot};
use reforge_engine::{EngineEvent, EngineState, NativeRecompEngine, RECORD_FILE, RunCtx};

const FAKE: &str = env!("CARGO_BIN_EXE_reforge-fake-engine");

fn setup() -> (FakeEngineRoot, tempfile::TempDir, NativeRecompEngine) {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	let engine = root.engine("success", "run-ok").unwrap();
	(root, dir, engine)
}

fn verify(
	engine: &NativeRecompEngine,
	root: &FakeEngineRoot,
	cancel: &AtomicBool,
) -> (
	Result<reforge_engine::VerifyReport, reforge_engine::EngineError>,
	Vec<EngineEvent>,
) {
	let sink = CollectingSink::new();
	let mut ctx = RunCtx {
		sink: &sink,
		cancel,
		offline: true,
	};
	let result = engine.verify(&root.dirs, &mut ctx);
	(result, sink.events())
}

fn try_build(engine: &NativeRecompEngine, root: &FakeEngineRoot) -> Option<&'static str> {
	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline: true,
	};
	engine
		.build(&root.build_request(), &root.dirs, &mut ctx)
		.err()
		.and_then(|e| e.code())
}

#[test]
fn an_untouched_tree_is_prepared_and_verifies() {
	let (root, _dir, engine) = setup();
	let status = engine.status(&root.dirs).unwrap();
	assert_eq!(status.state, EngineState::Prepared);
	assert_eq!(status.engine_ref, root.engine_ref().unwrap());
	assert!(!status.tools_ok, "no tools are recorded for the fake root");
	let cancel = AtomicBool::new(false);
	let (report, events) = verify(&engine, &root, &cancel);
	let report = report.unwrap();
	assert!(report.ok);
	assert_eq!(report.mismatches.len(), 0);
	assert_eq!(events.len(), 1);
	assert!(matches!(
		&events[0],
		EngineEvent::VerifyResult { item, ok: true, .. } if item == "scripts/port.sh"
	));
}

#[test]
fn a_modified_file_is_reported_and_marks_the_tree_drifted() {
	let (root, _dir, engine) = setup();
	let script = root.dirs.engine_root.join("scripts").join("port.sh");
	let original = fs::read(&script).unwrap();
	let mut changed = original.clone();
	changed[0] = b'!';
	fs::write(&script, changed).unwrap();
	// Same size: the cheap status cannot see it, verify can.
	assert_eq!(
		engine.status(&root.dirs).unwrap().state,
		EngineState::Prepared
	);
	let cancel = AtomicBool::new(false);
	let (report, events) = verify(&engine, &root, &cancel);
	let report = report.unwrap();
	assert!(!report.ok);
	assert_eq!(report.mismatches, ["scripts/port.sh"]);
	assert!(matches!(
		&events[0],
		EngineEvent::VerifyResult {
			ok: false,
			found: Some(_),
			expected: Some(_),
			..
		}
	));
	assert_eq!(
		engine.status(&root.dirs).unwrap().state,
		EngineState::Drifted
	);
	assert_eq!(try_build(&engine, &root), Some("RF-ENGINE-001"));
	// Restoring the file and verifying again clears the state.
	fs::write(&script, original).unwrap();
	let (report, _) = verify(&engine, &root, &cancel);
	assert!(report.unwrap().ok);
	assert_eq!(
		engine.status(&root.dirs).unwrap().state,
		EngineState::Prepared
	);
}

#[test]
fn a_missing_or_resized_file_is_drifted_without_hashing() {
	let (root, _dir, engine) = setup();
	let script = root.dirs.engine_root.join("scripts").join("port.sh");
	fs::write(&script, b"different length content").unwrap();
	assert_eq!(
		engine.status(&root.dirs).unwrap().state,
		EngineState::Drifted
	);
	fs::remove_file(&script).unwrap();
	assert_eq!(
		engine.status(&root.dirs).unwrap().state,
		EngineState::Drifted
	);
	let cancel = AtomicBool::new(false);
	let (report, _) = verify(&engine, &root, &cancel);
	assert_eq!(report.unwrap().mismatches, ["scripts/port.sh"]);
}

#[test]
fn a_missing_record_is_not_prepared_and_blocks_builds() {
	let (root, _dir, engine) = setup();
	fs::remove_file(root.dirs.engine_root.join(RECORD_FILE)).unwrap();
	// Files without a record: something is placed, so the state is Partial.
	assert_eq!(
		engine.status(&root.dirs).unwrap().state,
		EngineState::Partial
	);
	assert_eq!(try_build(&engine, &root), Some("RF-ENGINE-001"));
	let cancel = AtomicBool::new(false);
	assert_eq!(
		verify(&engine, &root, &cancel).0.unwrap_err().code(),
		Some("RF-ENGINE-001")
	);
	fs::remove_dir_all(&root.dirs.engine_root).unwrap();
	assert_eq!(
		engine.status(&root.dirs).unwrap().state,
		EngineState::NotPrepared
	);
	assert_eq!(try_build(&engine, &root), Some("RF-ENGINE-001"));
}

#[test]
fn a_record_for_another_commit_is_refused_with_the_pin_code() {
	let (root, _dir, engine) = setup();
	let path = root.dirs.engine_root.join(RECORD_FILE);
	let text = fs::read_to_string(&path).unwrap();
	let other = "f".repeat(40);
	fs::write(&path, text.replace(&root.pin.commit, &other)).unwrap();
	assert_eq!(try_build(&engine, &root), Some("RF-ENGINE-008"));
	assert_eq!(
		engine.status(&root.dirs).unwrap().state,
		EngineState::Partial
	);
}

#[test]
fn a_garbled_record_is_reported_as_not_prepared() {
	let (root, _dir, engine) = setup();
	fs::write(root.dirs.engine_root.join(RECORD_FILE), "{ broken").unwrap();
	assert_eq!(
		engine.status(&root.dirs).unwrap().state,
		EngineState::Partial
	);
	assert_eq!(try_build(&engine, &root), Some("RF-ENGINE-001"));
}

#[test]
fn recorded_tools_are_checked_for_presence() {
	let (root, _dir, engine) = setup();
	let path = root.dirs.engine_root.join(RECORD_FILE);
	let text = fs::read_to_string(&path).unwrap();
	let with_tool = text.replace(
		"\"tools\": []",
		"\"tools\": [{\"name\": \"eerecomp\", \"path\": \"tools/eerecomp\"}]",
	);
	assert_ne!(text, with_tool, "the record layout changed");
	fs::write(&path, with_tool).unwrap();
	let status = engine.status(&root.dirs).unwrap();
	assert_eq!(status.state, EngineState::Prepared);
	assert!(!status.tools_ok);
	fs::create_dir_all(root.dirs.engine_root.join("tools")).unwrap();
	fs::write(root.dirs.engine_root.join("tools").join("eerecomp"), b"x").unwrap();
	assert!(engine.status(&root.dirs).unwrap().tools_ok);
}

#[test]
fn verify_honours_cancellation() {
	let (root, _dir, engine) = setup();
	let cancel = AtomicBool::new(true);
	cancel.store(true, Ordering::SeqCst);
	let (result, events) = verify(&engine, &root, &cancel);
	assert_eq!(result.unwrap_err(), reforge_engine::EngineError::Cancelled);
	assert_eq!(events.len(), 0);
}
