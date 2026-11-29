//! `NativeRecompEngine::run` against the fake engine.
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use reforgeon_engine::test_support::{CollectingSink, FakeEngineRoot};
use reforgeon_engine::{Backend, EngineError, EngineEvent, NativeRecompEngine, RunCtx};

const FAKE: &str = env!("CARGO_BIN_EXE_reforgeon-fake-engine");

fn built(run_mode: &str) -> (FakeEngineRoot, tempfile::TempDir, NativeRecompEngine) {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	let engine = root.engine("success", run_mode).unwrap();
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
	(root, dir, engine)
}

fn run_once(
	root: &FakeEngineRoot,
	engine: &NativeRecompEngine,
	req: &reforgeon_engine::RunRequest,
) -> (
	Result<reforgeon_engine::RunOutcome, EngineError>,
	Vec<EngineEvent>,
) {
	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline: true,
	};
	let result = engine.run(req, &root.dirs, &mut ctx);
	(result, sink.events())
}

#[test]
fn a_clean_exit_is_success_with_start_and_exit_events() {
	let (root, _dir, engine) = built("run-ok");
	let req = root.run_request();
	let (result, events) = run_once(&root, &engine, &req);
	let outcome = result.unwrap();
	assert_eq!(outcome.exit_code, Some(0));
	assert!(matches!(events.first(), Some(EngineEvent::RunStarted { pid }) if *pid > 0));
	assert!(matches!(
		events.last(),
		Some(EngineEvent::RunExited {
			exit_code: Some(0),
			..
		})
	));
	assert!(req.memory_card.is_file(), "the fake runner writes the card");
	let log = root
		.dirs
		.logs_root
		.join(format!("run-{}.log", root.build_id));
	assert!(
		std::fs::read_to_string(log)
			.unwrap()
			.contains("game running")
	);
	root.disc.validate().unwrap();
}

#[test]
fn a_non_zero_exit_is_a_run_failure() {
	let (root, _dir, engine) = built("run-fail");
	let (result, events) = run_once(&root, &engine, &root.run_request());
	let err = result.unwrap_err();
	assert_eq!(err.code(), Some("RF-ENGINE-006"));
	assert!(matches!(
		events.last(),
		Some(EngineEvent::RunExited {
			exit_code: Some(3),
			..
		})
	));
}

#[test]
fn a_memory_card_outside_the_saves_directory_is_refused() {
	let (root, dir, engine) = built("run-ok");
	let mut req = root.run_request();
	for bad in [
		dir.path().join("elsewhere").join("card.ps2"),
		root.data.join("games").join("SCUS-97481").join("saves"),
		root.data
			.join("games")
			.join("SCUS-97481")
			.join("saves")
			.join("..")
			.join("..")
			.join("evil.ps2"),
		root.data
			.join("games")
			.join("OTHER-00000")
			.join("saves")
			.join("c.ps2"),
	] {
		req.memory_card = bad;
		let (result, events) = run_once(&root, &engine, &req);
		assert_eq!(result.unwrap_err().code(), Some("RF-ENGINE-006"));
		assert_eq!(events.len(), 0);
	}
}

#[test]
fn running_without_a_build_is_refused() {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	let engine = root.engine("success", "run-ok").unwrap();
	let (result, _) = run_once(&root, &engine, &root.run_request());
	assert_eq!(result.unwrap_err().code(), Some("RF-ENGINE-006"));
}

#[test]
fn running_after_a_failed_build_is_refused() {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	let failing = root.engine("fail-stage-3", "run-ok").unwrap();
	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline: true,
	};
	failing
		.build(&root.build_request(), &root.dirs, &mut ctx)
		.unwrap_err();
	let (result, _) = run_once(&root, &failing, &root.run_request());
	assert_eq!(result.unwrap_err().code(), Some("RF-ENGINE-006"));
}

#[test]
fn cancelling_terminates_the_runner() {
	let (root, _dir, _) = built("run-ok");
	let hanging = root.engine("success", "hang").unwrap();
	let req = root.run_request();
	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let start = Instant::now();
	let result = std::thread::scope(|s| {
		let worker = s.spawn(|| {
			let mut ctx = RunCtx {
				sink: &sink,
				cancel: &cancel,
				offline: true,
			};
			hanging.run(&req, &root.dirs, &mut ctx)
		});
		{
			let end = Instant::now() + Duration::from_secs(20);
			loop {
				if sink
					.events()
					.iter()
					.any(|e| matches!(e, EngineEvent::RunStarted { .. }))
					|| Instant::now() > end
				{
					break;
				}
				std::thread::sleep(Duration::from_millis(25));
			}
		}
		cancel.store(true, Ordering::SeqCst);
		worker.join().unwrap()
	});
	assert_eq!(result.unwrap_err(), EngineError::Cancelled);
	assert!(start.elapsed() < Duration::from_secs(30));
	assert!(matches!(
		sink.events().last(),
		Some(EngineEvent::RunExited {
			exit_code: None,
			..
		})
	));
}

#[test]
fn run_options_a_backend_the_runner_lacks_is_refused_before_anything_is_made() {
	let (root, _dir, engine) = built("run-ok");
	let mut req = root.run_request();
	req.options.backend = Backend::Metal;
	let saves = req.memory_card.parent().unwrap().to_path_buf();
	assert!(!saves.exists(), "test premise: no saves folder yet");
	let (result, events) = run_once(&root, &engine, &req);
	assert_eq!(result.unwrap_err().code(), Some("RF-ENGINE-006"));
	assert_eq!(events.len(), 0, "no process started");
	assert!(!saves.exists(), "the refusal comes before the saves folder");
	assert!(!req.memory_card.exists());
	assert!(
		!root
			.dirs
			.logs_root
			.join(format!("run-{}.log", root.build_id))
			.exists(),
		"no run log"
	);
}

#[test]
fn run_options_full_screen_reaches_the_runner_process() {
	for (fullscreen, expected) in [
		(
			false,
			"game running
",
		),
		(
			true,
			"game running fullscreen
",
		),
	] {
		let (root, _dir, engine) = built("run-ok");
		let mut req = root.run_request();
		req.options.fullscreen = fullscreen;
		let (result, _) = run_once(&root, &engine, &req);
		result.unwrap();
		let log = std::fs::read_to_string(
			root.dirs
				.logs_root
				.join(format!("run-{}.log", root.build_id)),
		)
		.unwrap();
		assert!(log.contains(expected), "{fullscreen}: {log}");
		if !fullscreen {
			assert!(!log.contains("fullscreen"), "{log}");
		}
	}
}

/// The run log of the fake runner in `dump-env` mode: one `ENV name=value` line per variable the
/// process really received.
fn received_environment(backend: Backend) -> String {
	let (root, _dir, engine) = built("dump-env");
	let mut req = root.run_request();
	req.options.backend = backend;
	let (result, _) = run_once(&root, &engine, &req);
	result.unwrap();
	std::fs::read_to_string(
		root.dirs
			.logs_root
			.join(format!("run-{}.log", root.build_id)),
	)
	.unwrap()
}

fn backend_lines(log: &str) -> Vec<&str> {
	log.lines()
		.filter(|l| l.to_ascii_uppercase().contains("ENV PS2_GPU_BACKEND="))
		.collect()
}

#[test]
fn run_options_each_backend_reaches_the_runner_process_as_its_variable() {
	for (backend, expected) in [(Backend::Dx12, "dx12"), (Backend::Vulkan, "vulkan")] {
		let log = received_environment(backend);
		let lines = backend_lines(&log);
		assert_eq!(lines.len(), 1, "{backend:?}: {log}");
		assert!(
			lines[0].ends_with(&format!("ENV PS2_GPU_BACKEND={expected}")),
			"{backend:?}: {}",
			lines[0]
		);
	}
}

#[test]
fn run_options_the_automatic_backend_sets_no_variable() {
	let log = received_environment(Backend::Auto);
	assert!(
		log.contains("ENV PATH="),
		"test premise: the dump ran: {log}"
	);
	assert!(backend_lines(&log).is_empty(), "{log}");
}

const PROBE_MARK: &str = "REFORGEON_RUN_OPTIONS_PROBE";

/// Starts this test binary again with a `PS2_GPU_BACKEND` variable (in two letter cases) in its
/// environment (the test process itself must not change its own environment) and runs the probe
/// below in it. On Windows both names are the same variable; elsewhere they are two.
#[test]
fn run_options_a_backend_variable_of_the_parent_never_reaches_the_runner() {
	for name in ["PS2_GPU_BACKEND", "Ps2_Gpu_Backend"] {
		let output = std::process::Command::new(std::env::current_exe().unwrap())
			.args([
				"--exact",
				"run_options_inherited_backend_probe",
				"--nocapture",
			])
			.env(name, "dx12")
			.env(PROBE_MARK, name)
			.output()
			.unwrap();
		let text = String::from_utf8_lossy(&output.stdout).into_owned();
		assert!(output.status.success(), "{name}: {text}");
		assert!(
			text.contains("1 passed"),
			"{name}: the probe did not run: {text}"
		);
	}
}

/// Only does anything when started by the test above; on its own it passes.
#[test]
fn run_options_inherited_backend_probe() {
	let Some(name) = std::env::var_os(PROBE_MARK) else {
		return;
	};
	assert_eq!(
		std::env::var(&name).as_deref(),
		Ok("dx12"),
		"premise: the parent has the variable"
	);
	let auto = received_environment(Backend::Auto);
	assert!(auto.contains("ENV PATH="), "{auto}");
	assert!(backend_lines(&auto).is_empty(), "{auto}");
	let vulkan = received_environment(Backend::Vulkan);
	let lines = backend_lines(&vulkan);
	assert_eq!(lines.len(), 1, "{vulkan}");
	assert!(lines[0].ends_with("PS2_GPU_BACKEND=vulkan"), "{}", lines[0]);
}

/// Variables of the runner that would change the controllers (`docs/engine/runner-options.md`):
/// a script of virtual controllers, a log of the pad, the key file, a key test and SDL's own
/// controller mappings.
const INPUT_VARIABLES: [&str; 6] = [
	"PS2_PAD_SCRIPT",
	"PS2_PAD_LOG",
	"PS2_KEYS",
	"PS2_TEST_KEYS",
	"SDL_GAMECONTROLLERCONFIG",
	"SDL_GAMECONTROLLERCONFIG_FILE",
];

/// Variables of the runner that change what happens to the sound.
const AUDIO_VARIABLES: [&str; 5] = [
	"PS2_AUDIO_DUMP",
	"PS2_AUDIO_HEARD",
	"PS2_AUDIO_STRETCH",
	"PS2_AUDIO_STRETCH_MAX",
	"SDL_AUDIODRIVER",
];

/// Starts this test binary again with every variable of `names` set, running the probe `probe`.
fn with_parent_variables(probe: &str, names: &[&str]) {
	let mut command = std::process::Command::new(std::env::current_exe().unwrap());
	command
		.args(["--exact", probe, "--nocapture"])
		.env(PROBE_MARK, "1");
	for name in names {
		command.env(name, "from-the-parent");
	}
	let output = command.output().unwrap();
	let text = String::from_utf8_lossy(&output.stdout).into_owned();
	assert!(output.status.success(), "{text}");
	assert!(text.contains("1 passed"), "the probe did not run: {text}");
	// A probe that returns at once also "passes"; this line is printed only after every check.
	assert!(
		text.contains(&format!("PROBE-CHECKED {}", names.len())),
		"the probe ended before its checks: {text}"
	);
}

/// The probe: the parent has every variable of `names`; the runner has none of them.
fn assert_runner_has_none_of(names: &[&str]) {
	for name in names {
		assert_eq!(
			std::env::var(name).as_deref(),
			Ok("from-the-parent"),
			"premise: the parent has {name}"
		);
	}
	for backend in [Backend::Auto, Backend::Vulkan] {
		let log = received_environment(backend);
		assert!(log.contains("ENV PATH="), "the dump ran: {log}");
		let upper = log.to_ascii_uppercase();
		for name in names {
			assert!(
				!upper.contains(&format!("ENV {name}=")),
				"{name} reached the runner: {log}"
			);
		}
	}
	println!("PROBE-CHECKED {}", names.len());
}

#[test]
fn input_profile_the_users_controller_variables_never_reach_the_runner() {
	with_parent_variables("input_profile_probe", &INPUT_VARIABLES);
}

/// Only does anything when started by the test above.
#[test]
fn input_profile_probe() {
	if std::env::var_os(PROBE_MARK).is_some() {
		assert_runner_has_none_of(&INPUT_VARIABLES);
	}
}

#[test]
fn audio_event_the_users_sound_variables_never_reach_the_runner() {
	with_parent_variables("audio_event_probe", &AUDIO_VARIABLES);
}

/// Only does anything when started by the test above.
#[test]
fn audio_event_probe() {
	if std::env::var_os(PROBE_MARK).is_some() {
		assert_runner_has_none_of(&AUDIO_VARIABLES);
	}
}
