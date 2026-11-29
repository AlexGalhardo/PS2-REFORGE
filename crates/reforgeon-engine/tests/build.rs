//! `NativeRecompEngine::build` against the fake engine.
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use reforgeon_engine::test_support::{CollectingSink, FakeEngineRoot};
use reforgeon_engine::{EngineError, EngineEvent, MAX_LINE_BYTES, RunCtx, StageName, StageStatus};

const FAKE: &str = env!("CARGO_BIN_EXE_reforgeon-fake-engine");

struct Run {
	root: FakeEngineRoot,
	_dir: tempfile::TempDir,
	events: Vec<EngineEvent>,
	result: Result<reforgeon_engine::BuildOutcome, EngineError>,
}

fn build_with(mode: &str, tweak: impl FnOnce(&mut reforgeon_engine::BuildRequest)) -> Run {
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
	let mut req = root.build_request();
	tweak(&mut req);
	let result = engine.build(&req, &root.dirs, &mut ctx);
	Run {
		events: sink.events(),
		root,
		_dir: dir,
		result,
	}
}

fn stage_events(events: &[EngineEvent]) -> Vec<(u8, StageStatus)> {
	events
		.iter()
		.filter_map(|e| match e {
			EngineEvent::BuildStage { n, status, .. } => Some((*n, *status)),
			_ => None,
		})
		.collect()
}

#[test]
fn success_emits_the_six_stages_in_order() {
	let run = build_with("success", |_| {});
	let outcome = run.result.unwrap();
	assert_eq!(outcome.warnings.len(), 0);
	let mut want = Vec::new();
	for n in 1..=6 {
		want.push((n, StageStatus::Started));
		want.push((n, StageStatus::Finished));
	}
	assert_eq!(stage_events(&run.events), want);
	let names: Vec<_> = run
		.events
		.iter()
		.filter_map(|e| match e {
			EngineEvent::BuildStage {
				name,
				status: StageStatus::Started,
				..
			} => Some(*name),
			_ => None,
		})
		.collect();
	assert_eq!(names, StageName::ALL);
	assert!(run.events.iter().any(|e| matches!(
		e,
		EngineEvent::BuildStage {
			status: StageStatus::Finished,
			duration_ms: Some(_),
			..
		}
	)));
	let log = std::fs::read_to_string(
		run.root
			.dirs
			.builds_root
			.join(run.root.build_id.as_str())
			.join("build.log"),
	)
	.unwrap();
	assert!(log.contains("== [3/6] machine code to C++"));
	run.root.disc.validate().unwrap();
}

#[test]
fn a_failure_in_stage_three_names_the_stage() {
	let run = build_with("fail-stage-3", |_| {});
	let err = run.result.unwrap_err();
	assert_eq!(err.code(), Some("RF-ENGINE-004"));
	assert!(matches!(
		err,
		EngineError::BuildFailed { stage: Some(3), .. }
	));
	let stages = stage_events(&run.events);
	assert_eq!(stages.last(), Some(&(3, StageStatus::Failed)));
	assert!(stages.contains(&(2, StageStatus::Finished)));
	run.root.disc.validate().unwrap();
}

#[test]
fn zero_exit_without_stage_six_is_unexpected_output() {
	let run = build_with("no-stage-6", |_| {});
	assert_eq!(run.result.unwrap_err().code(), Some("RF-ENGINE-005"));
}

#[test]
fn zero_exit_without_the_runner_is_unexpected_output() {
	let run = build_with("no-artifacts", |_| {});
	assert_eq!(run.result.unwrap_err().code(), Some("RF-ENGINE-005"));
}

#[test]
fn huge_lines_are_capped_in_events() {
	let run = build_with("huge-lines", |_| {});
	// The huge-lines mode prints no stage lines and exits zero.
	assert_eq!(run.result.unwrap_err().code(), Some("RF-ENGINE-005"));
	let longest = run
		.events
		.iter()
		.filter_map(|e| match e {
			EngineEvent::Log { line, .. } => Some(line.len()),
			_ => None,
		})
		.max()
		.unwrap();
	assert!(longest <= MAX_LINE_BYTES);
	assert!(longest > 1000);
}

#[test]
fn nothing_is_emitted_after_the_outcome() {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	let engine = root.engine("success", "run-ok").unwrap();
	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline: true,
	};
	engine
		.build(&root.build_request(), &root.dirs, &mut ctx)
		.unwrap();
	let count = sink.events().len();
	std::thread::sleep(Duration::from_millis(300));
	assert_eq!(sink.events().len(), count);
}

#[test]
fn a_cancelled_build_reports_cancelled_without_a_code() {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	let engine = root.engine("hang", "run-ok").unwrap();
	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let req = root.build_request();
	let result = std::thread::scope(|s| {
		let worker = s.spawn(|| {
			let mut ctx = RunCtx {
				sink: &sink,
				cancel: &cancel,
				offline: true,
			};
			engine.build(&req, &root.dirs, &mut ctx)
		});
		// Cancel once the fake engine is demonstrably running.
		let end = std::time::Instant::now() + Duration::from_secs(20);
		while std::time::Instant::now() < end
			&& !sink
				.events()
				.iter()
				.any(|e| matches!(e, EngineEvent::Log { line, .. } if line == "hanging"))
		{
			std::thread::sleep(Duration::from_millis(25));
		}
		cancel.store(true, Ordering::SeqCst);
		worker.join().unwrap()
	});
	let err = result.unwrap_err();
	assert_eq!(err, EngineError::Cancelled);
	assert_eq!(err.code(), None);
}

#[test]
fn a_timeout_is_a_limit_error() {
	let run = build_with("hang", |req| {
		req.limits.wall_clock = Duration::from_millis(1500);
	});
	assert_eq!(run.result.unwrap_err().code(), Some("RF-ENGINE-007"));
}

#[test]
fn an_unprepared_engine_is_refused() {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	std::fs::remove_dir_all(&root.dirs.engine_root).unwrap();
	let engine = root.engine("success", "run-ok").unwrap();
	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline: true,
	};
	let err = engine
		.build(&root.build_request(), &root.dirs, &mut ctx)
		.unwrap_err();
	assert_eq!(err.code(), Some("RF-ENGINE-001"));
	assert_eq!(sink.events().len(), 0);
}

#[test]
fn a_tampered_private_copy_is_refused_before_the_script_starts() {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	let engine = root.engine("success", "run-ok").unwrap();
	let mut perms = std::fs::metadata(root.disc.path()).unwrap().permissions();
	#[expect(
		clippy::permissions_set_readonly_false,
		reason = "unseals a synthetic copy"
	)]
	perms.set_readonly(false);
	std::fs::set_permissions(root.disc.path(), perms).unwrap();
	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline: true,
	};
	let err = engine
		.build(&root.build_request(), &root.dirs, &mut ctx)
		.unwrap_err();
	assert_eq!(err.code(), Some("RF-ENGINE-009"));
	assert_eq!(sink.events().len(), 0);
}
