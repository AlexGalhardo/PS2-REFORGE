//! Cancellation, timeouts and tree termination against the fake engine.
//!
//! Every fake mode that blocks is bounded, so a failing test cannot leave a process behind.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use reforgeon_engine::{
	LogOverflow, ProcessLimits, ProcessSpec, SuperviseError, Supervision, supervise,
};

const FAKE: &str = env!("CARGO_BIN_EXE_reforgeon-fake-engine");

fn spec(dir: &Path, args: &[&str]) -> ProcessSpec {
	ProcessSpec {
		program: FAKE.into(),
		args: args.iter().map(Into::into).collect(),
		cwd: dir.to_path_buf(),
		path_dirs: Vec::new(),
		scratch: dir.join("scratch"),
		jobs: None,
		scale: None,
		gpu_backend: None,
		settings_snapshot: None,
	}
}

fn wait_for(limit: Duration, mut cond: impl FnMut() -> bool) -> bool {
	let end = Instant::now() + limit;
	while Instant::now() < end {
		if cond() {
			return true;
		}
		thread::sleep(Duration::from_millis(25));
	}
	false
}

fn read_marker(path: &Path) -> Option<u64> {
	std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

#[test]
fn cancelling_a_hung_process_tree_stops_the_child_process() {
	let dir = tempfile::tempdir().unwrap();
	let marker = dir.path().join("heartbeat.txt");
	let marker_arg = marker.to_string_lossy().into_owned();
	let cancel = AtomicBool::new(false);
	let s = spec(dir.path(), &["spawn-child", &marker_arg]);
	let sup = Supervision {
		limits: ProcessLimits::default(),
		log_path: None,
		cancel: &cancel,
		overflow: LogOverflow::Terminate,
		pid_record: None,
	};
	let result = thread::scope(|scope| {
		let worker = scope.spawn(|| supervise(&s, &sup, &mut |_| {}, &mut |_, _| {}));
		let first = {
			let mut seen = None;
			wait_for(Duration::from_secs(20), || {
				seen = read_marker(&marker);
				seen.is_some()
			});
			seen
		};
		assert!(first.is_some(), "grandchild never started");
		// The grandchild is alive and advancing before the cancel.
		let first = first.unwrap_or(0);
		assert!(
			wait_for(Duration::from_secs(10), || {
				read_marker(&marker).is_some_and(|v| v > first)
			}),
			"heartbeat did not advance before the cancel"
		);
		cancel.store(true, Ordering::SeqCst);
		worker.join().unwrap()
	});
	assert_eq!(result.unwrap_err(), SuperviseError::Cancelled);
	// After the call returns, the grandchild must not advance any more. The heartbeat
	// ticks every 50 ms, so a live grandchild advances many times in this window even
	// on a slow machine; a stalled one that stays silent is the only way to pass wrongly.
	let a = read_marker(&marker);
	assert!(a.is_some(), "heartbeat vanished");
	let end = Instant::now() + Duration::from_millis(1500);
	while Instant::now() < end {
		assert_eq!(
			read_marker(&marker),
			a,
			"the child kept running after cancellation"
		);
		thread::sleep(Duration::from_millis(50));
	}
}

#[test]
fn a_descendant_holding_the_pipes_does_not_hang_the_run() {
	let dir = tempfile::tempdir().unwrap();
	let marker = dir.path().join("heartbeat.txt");
	let marker_arg = marker.to_string_lossy().into_owned();
	let cancel = AtomicBool::new(false);
	let sup = Supervision {
		limits: ProcessLimits::default(),
		log_path: None,
		cancel: &cancel,
		overflow: LogOverflow::Terminate,
		pid_record: None,
	};
	let start = Instant::now();
	let out = supervise(
		&spec(dir.path(), &["leave-child", &marker_arg]),
		&sup,
		&mut |_| {},
		&mut |_, _| {},
	)
	.unwrap();
	assert_eq!(out.exit_code, Some(0));
	// The heartbeat itself would run for 60 s; the call must not wait for it.
	assert!(start.elapsed() < Duration::from_secs(30));
	// The orphan cannot be stopped once its leader is gone (see `supervise`); the test
	// tells it to stop so that no process outlives it.
	std::fs::write(format!("{marker_arg}.stop"), "").unwrap();
	let done = std::path::PathBuf::from(format!("{marker_arg}.done"));
	let deadline = Instant::now() + Duration::from_secs(20);
	while !done.exists() && Instant::now() < deadline {
		thread::sleep(Duration::from_millis(50));
	}
	assert!(done.exists(), "the lingering descendant did not stop");
}

#[test]
fn wall_clock_timeout_terminates_the_process() {
	const BUDGET: Duration = Duration::from_millis(1500);
	let dir = tempfile::tempdir().unwrap();
	let cancel = AtomicBool::new(false);
	let sup = Supervision {
		limits: ProcessLimits {
			wall_clock: BUDGET,
			..ProcessLimits::default()
		},
		log_path: None,
		cancel: &cancel,
		overflow: LogOverflow::Terminate,
		pid_record: None,
	};
	let start = Instant::now();
	let err = supervise(
		&spec(dir.path(), &["hang"]),
		&sup,
		&mut |_| {},
		&mut |_, _| {},
	)
	.unwrap_err();
	assert_eq!(err, SuperviseError::WallClock(BUDGET));
	// The budget is honoured (not cut short) and the 120 s hang is cut well before its end.
	assert!(start.elapsed() >= BUDGET);
	assert!(start.elapsed() < Duration::from_secs(30));
}

#[test]
fn flood_stops_at_the_log_budget() {
	let dir = tempfile::tempdir().unwrap();
	let cancel = AtomicBool::new(false);
	let log = dir.path().join("flood.log");
	let sup = Supervision {
		limits: ProcessLimits {
			log_bytes: 50_000,
			..ProcessLimits::default()
		},
		log_path: Some(&log),
		cancel: &cancel,
		overflow: LogOverflow::Terminate,
		pid_record: None,
	};
	let mut seen = 0_usize;
	let err = supervise(
		&spec(dir.path(), &["flood"]),
		&sup,
		&mut |_| {},
		&mut |_, _| {
			seen += 1;
		},
	)
	.unwrap_err();
	assert_eq!(err, SuperviseError::LogBudget(50_000));
	assert!(seen <= 50, "{seen} lines delivered");
	assert!(std::fs::metadata(&log).unwrap().len() < 51_000);
}

#[test]
fn a_cancel_flag_set_before_the_start_returns_cancelled() {
	let dir = tempfile::tempdir().unwrap();
	let cancel = AtomicBool::new(true);
	let sup = Supervision {
		limits: ProcessLimits::default(),
		log_path: None,
		cancel: &cancel,
		overflow: LogOverflow::Terminate,
		pid_record: None,
	};
	let start = Instant::now();
	let err = supervise(
		&spec(dir.path(), &["hang"]),
		&sup,
		&mut |_| {},
		&mut |_, _| {},
	)
	.unwrap_err();
	assert_eq!(err, SuperviseError::Cancelled);
	assert!(start.elapsed() < Duration::from_secs(30));
}

#[test]
fn pid_record_exists_while_running_and_is_removed_after() {
	let dir = tempfile::tempdir().unwrap();
	let record = dir.path().join("cache").join("locks").join("job.pid.json");
	let cancel = AtomicBool::new(false);
	let sup = Supervision {
		limits: ProcessLimits::default(),
		log_path: None,
		cancel: &cancel,
		overflow: LogOverflow::Terminate,
		pid_record: Some(&record),
	};
	let mut during = None;
	let mut pid = 0;
	let out = supervise(
		&spec(dir.path(), &["success"]),
		&sup,
		&mut |p| {
			pid = p;
			during = std::fs::read_to_string(&record).ok();
		},
		&mut |_, _| {},
	)
	.unwrap();
	assert_eq!(out.exit_code, Some(0));
	let during = during.unwrap();
	assert!(during.contains(&format!("\"pid\":{pid}")), "{during}");
	assert!(during.contains("started_unix"));
	assert!(!record.exists());
}

#[test]
fn pid_record_is_removed_after_a_cancel_too() {
	let dir = tempfile::tempdir().unwrap();
	let record = dir.path().join("job.pid.json");
	let cancel = AtomicBool::new(true);
	let sup = Supervision {
		limits: ProcessLimits::default(),
		log_path: None,
		cancel: &cancel,
		overflow: LogOverflow::Terminate,
		pid_record: Some(&record),
	};
	let err = supervise(
		&spec(dir.path(), &["hang"]),
		&sup,
		&mut |_| {},
		&mut |_, _| {},
	)
	.unwrap_err();
	assert_eq!(err, SuperviseError::Cancelled);
	assert!(!record.exists());
}
