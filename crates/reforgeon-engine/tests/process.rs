//! Process supervision against the fake engine.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use reforgeon_engine::{
	ALLOWED_ENV, LogOverflow, LogStream, MAX_LINE_BYTES, ProcessLimits, ProcessSpec, SYSTEM_ENV,
	Supervision, TRUNCATION_MARKER, supervise,
};

const FAKE: &str = env!("CARGO_BIN_EXE_reforgeon-fake-engine");

fn spec(dir: &Path, args: &[&str]) -> ProcessSpec {
	ProcessSpec {
		program: FAKE.into(),
		args: args.iter().map(Into::into).collect(),
		cwd: dir.to_path_buf(),
		path_dirs: vec![dir.join("tools")],
		scratch: dir.join("scratch dir \u{e9}"),
		jobs: None,
		scale: None,
		gpu_backend: None,
		settings_snapshot: None,
	}
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn run(
	spec: &ProcessSpec,
	limits: ProcessLimits,
	log: Option<&Path>,
) -> (reforgeon_engine::ProcessOutcome, Vec<(LogStream, String)>) {
	let cancel = AtomicBool::new(false);
	let sup = Supervision {
		limits,
		log_path: log,
		cancel: &cancel,
		overflow: LogOverflow::Terminate,
		pid_record: None,
	};
	let mut lines = Vec::new();
	let out = supervise(spec, &sup, &mut |_| {}, &mut |s, l| {
		lines.push((s, l.to_owned()));
	})
	.unwrap();
	(out, lines)
}

#[test]
fn reports_exit_status_and_output() {
	let dir = tempfile::tempdir().unwrap();
	let (out, lines) = run(
		&spec(dir.path(), &["success"]),
		ProcessLimits::default(),
		None,
	);
	assert_eq!(out.exit_code, Some(0));
	assert!(lines.iter().any(|(_, l)| l.starts_with("== [6/6]")));
	let (out, _) = run(
		&spec(dir.path(), &["exit-code", "7"]),
		ProcessLimits::default(),
		None,
	);
	assert_eq!(out.exit_code, Some(7));
}

#[test]
fn environment_is_scrubbed_to_the_allow_list() {
	let dir = tempfile::tempdir().unwrap();
	let mut s = spec(dir.path(), &["dump-env"]);
	s.jobs = Some(3);
	s.scale = Some(2);
	s.gpu_backend = Some("dx12");
	let (_, lines) = run(&s, ProcessLimits::default(), None);
	let vars: Vec<(String, String)> = lines
		.iter()
		.filter_map(|(_, l)| l.strip_prefix("ENV "))
		.filter_map(|l| l.split_once('='))
		.map(|(k, v)| (k.to_ascii_uppercase(), v.to_owned()))
		.collect();
	assert!(vars.len() > 3);
	for (k, _) in &vars {
		assert!(
			ALLOWED_ENV
				.iter()
				.chain(SYSTEM_ENV)
				.any(|a| a.eq_ignore_ascii_case(k)),
			"unexpected variable {k}"
		);
		assert!(!k.contains("PROXY"), "{k}");
	}
	let get = |name: &str| {
		vars.iter()
			.find(|(k, _)| k == name)
			.map(|(_, v)| v.as_str())
	};
	assert_eq!(get("PS2APP_NO_UPDATE_CHECK"), Some("1"));
	assert_eq!(get("PS2_JOBS"), Some("3"));
	assert_eq!(get("PS2_SCALE"), Some("2"));
	assert_eq!(get("PS2_GPU_BACKEND"), Some("dx12"));
	let scratch = s.scratch.to_string_lossy().into_owned();
	assert_eq!(get("HOME"), Some(scratch.as_str()));
	assert_eq!(get("TEMP"), Some(scratch.as_str()));
	let tools = dir.path().join("tools").to_string_lossy().into_owned();
	assert_eq!(get("PATH"), Some(tools.as_str()));
}

/// The control for [`SYSTEM_ENV`]: `supervise` is not involved, so whatever this child
/// sees was added by the system.
#[test]
fn the_system_adds_exactly_the_listed_variables_to_an_empty_environment() {
	let output = std::process::Command::new(FAKE)
		.arg("dump-env")
		.env_clear()
		.output()
		.unwrap();
	assert!(output.status.success(), "{:?}", output.status);
	let text = String::from_utf8(output.stdout).unwrap();
	let seen: Vec<&str> = text
		.lines()
		.filter_map(|l| l.strip_prefix("ENV "))
		.collect();
	let expected: Vec<String> = SYSTEM_ENV
		.iter()
		.map(|name| format!("{name}=ARM64"))
		.collect();
	assert_eq!(seen, expected);
}

#[test]
fn unset_options_are_not_exported() {
	let dir = tempfile::tempdir().unwrap();
	let (_, lines) = run(
		&spec(dir.path(), &["dump-env"]),
		ProcessLimits::default(),
		None,
	);
	assert!(!lines.iter().any(|(_, l)| l.starts_with("ENV PS2_JOBS=")
		|| l.starts_with("ENV PS2_SCALE=")
		|| l.starts_with("ENV PS2_GPU_BACKEND=")));
}

#[test]
fn a_backend_value_other_than_the_two_the_runner_knows_is_refused_before_the_start() {
	let dir = tempfile::tempdir().unwrap();
	for ok in ["dx12", "vulkan"] {
		let mut s = spec(dir.path(), &["dump-env"]);
		s.gpu_backend = Some(ok);
		assert!(s.command().is_ok(), "{ok}");
	}
	for bad in ["metal", "d3d12", "DX12", "", "vulkan;x"] {
		let mut s = spec(dir.path(), &["dump-env"]);
		s.gpu_backend = Some(bad);
		assert!(s.command().is_err(), "{bad:?} must not reach a program");
	}
}

#[test]
fn long_lines_are_capped() {
	let dir = tempfile::tempdir().unwrap();
	let (_, lines) = run(
		&spec(dir.path(), &["huge-lines"]),
		ProcessLimits::default(),
		None,
	);
	let big: Vec<_> = lines.iter().filter(|(_, l)| l.len() > 1000).collect();
	assert_eq!(big.len(), 2);
	for (_, l) in big {
		assert!(l.len() <= MAX_LINE_BYTES);
		assert!(l.ends_with(TRUNCATION_MARKER));
	}
	assert!(lines.iter().any(|(_, l)| l == "after the big line"));
}

#[test]
fn log_is_written_and_truncated_at_the_budget() {
	let dir = tempfile::tempdir().unwrap();
	let log = dir.path().join("logs").join("job.log");
	let (out, _) = run(
		&spec(dir.path(), &["success"]),
		ProcessLimits::default(),
		Some(&log),
	);
	assert_eq!(out.exit_code, Some(0));
	let text = std::fs::read_to_string(&log).unwrap();
	assert!(text.contains("== [1/6] disc"));

	let small = ProcessLimits {
		log_bytes: 100,
		..ProcessLimits::default()
	};
	let cancel = AtomicBool::new(false);
	let sup = Supervision {
		limits: small,
		log_path: Some(&log),
		cancel: &cancel,
		overflow: LogOverflow::Terminate,
		pid_record: None,
	};
	let err = supervise(
		&spec(dir.path(), &["success"]),
		&sup,
		&mut |_| {},
		&mut |_, _| {},
	)
	.unwrap_err();
	assert_eq!(err, reforgeon_engine::SuperviseError::LogBudget(100));
	let text = std::fs::read_to_string(&log).unwrap();
	assert!(text.contains("[log truncated at 100 bytes]"));
	assert!(text.len() < 200);
}

#[test]
fn a_missing_program_is_a_spawn_error() {
	let dir = tempfile::tempdir().unwrap();
	let mut s = spec(dir.path(), &[]);
	s.program = dir.path().join("does-not-exist");
	let cancel = AtomicBool::new(false);
	let sup = Supervision {
		limits: ProcessLimits::default(),
		log_path: None,
		cancel: &cancel,
		overflow: LogOverflow::Terminate,
		pid_record: None,
	};
	let err = supervise(&s, &sup, &mut |_| {}, &mut |_, _| {}).unwrap_err();
	assert!(matches!(err, reforgeon_engine::SuperviseError::Spawn(_)));
}

const PROCESSOR_ARCHITECTURE: &str = "PROCESSOR_ARCHITECTURE";
const INNER_MARKER: &str = "REFORGEON_TEST_INNER_PROCESSOR_ARCHITECTURE";
/// Printed only after the check of the inner test: a test that returns at once also "passes".
const INNER_CHECKED: &str = "INNER-CHECKED";

/// What a supervised child must see: the fixed value on Windows x64, what the system adds on
/// Windows on Arm (`SYSTEM_ENV`), and nothing elsewhere.
fn expected_processor_architecture() -> Option<&'static str> {
	if cfg!(all(windows, target_arch = "x86_64")) {
		Some("AMD64")
	} else if cfg!(all(windows, target_arch = "aarch64")) {
		Some("ARM64")
	} else {
		None
	}
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn processor_architecture_seen_by_a_supervised_child() -> Option<String> {
	let dir = tempfile::tempdir().unwrap();
	let (_, lines) = run(
		&spec(dir.path(), &["dump-env"]),
		ProcessLimits::default(),
		None,
	);
	let found: Vec<String> = lines
		.iter()
		.filter_map(|(_, l)| l.strip_prefix("ENV "))
		.filter_map(|l| l.split_once('='))
		.filter(|(k, _)| k.eq_ignore_ascii_case(PROCESSOR_ARCHITECTURE))
		.map(|(_, v)| v.to_owned())
		.collect();
	assert!(found.len() <= 1, "{found:?}");
	found.into_iter().next()
}

#[test]
fn a_supervised_child_gets_the_processor_architecture_the_build_needs() {
	assert_eq!(
		processor_architecture_seen_by_a_supervised_child().as_deref(),
		expected_processor_architecture()
	);
}

/// Runs only inside the child that [`the_parent_value_never_reaches_the_child`] starts.
#[test]
fn inner_child_of_the_parent_value_test() {
	if std::env::var_os(INNER_MARKER).is_none() {
		return;
	}
	assert_eq!(
		processor_architecture_seen_by_a_supervised_child().as_deref(),
		expected_processor_architecture()
	);
	println!("{INNER_CHECKED}");
}

/// The test binary starts itself with a different, empty, missing or hostile value, so the
/// parent of the supervised child really has that value.
#[test]
fn the_parent_value_never_reaches_the_child() {
	let me = std::env::current_exe().unwrap();
	let values: [Option<&str>; 7] = [
		None,
		Some(""),
		Some("ARM64"),
		Some("x86"),
		Some("AMD64\nEVIL=1"),
		Some("A;B&C %PATH% \"q\""),
		Some("AMD64 "),
	];
	for value in values {
		let mut cmd = std::process::Command::new(&me);
		cmd.args([
			"--exact",
			"inner_child_of_the_parent_value_test",
			"--nocapture",
			"--test-threads=1",
		])
		.env(INNER_MARKER, "1");
		match value {
			Some(v) => cmd.env(PROCESSOR_ARCHITECTURE, v),
			None => cmd.env_remove(PROCESSOR_ARCHITECTURE),
		};
		let out = cmd.output().unwrap();
		let text = String::from_utf8_lossy(&out.stdout).into_owned();
		assert!(
			out.status.success() && text.contains("1 passed") && text.contains(INNER_CHECKED),
			"parent value {value:?}: {text} {}",
			String::from_utf8_lossy(&out.stderr)
		);
	}
}
