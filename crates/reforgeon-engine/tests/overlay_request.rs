//! The settings snapshot reaches the runner as a typed field and one environment variable,
//! and the fake runtime reads it back (EPIC-021, TASK-377).
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use reforgeon_engine::test_support::{CollectingSink, FakeEngineRoot};
use reforgeon_engine::{
	ALLOWED_ENV, EngineError, EngineEvent, EngineEventSink, LogStream, NativeRecompEngine, RunCtx,
	RunRequest, SETTINGS_SNAPSHOT_FILE,
};

const FAKE: &str = env!("CARGO_BIN_EXE_reforgeon-fake-engine");
const TOKEN: &str = "0123456789abcdef0123456789abcdef";

struct Rig {
	root: FakeEngineRoot,
	_dir: tempfile::TempDir,
	engine: NativeRecompEngine,
}

fn rig(run_mode: &str) -> Rig {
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
	Rig {
		root,
		_dir: dir,
		engine,
	}
}

fn snapshot_path(rig: &Rig) -> PathBuf {
	rig.root
		.data
		.join("games")
		.join(rig.root.game_id.as_str())
		.join(SETTINGS_SNAPSHOT_FILE)
}

fn write_snapshot(rig: &Rig) -> PathBuf {
	let path = snapshot_path(rig);
	fs::create_dir_all(path.parent().unwrap()).unwrap();
	let doc = serde_json::json!({
		"schema": 1,
		"game": rig.root.game_id.as_str(),
		"token": TOKEN,
		"values": {
			"video.fps_limit": {"value": 0, "source": "default"},
			"audio.volume": {"value": 100, "source": "default"},
		},
	});
	fs::write(&path, doc.to_string()).unwrap();
	path
}

/// Collects the events and accepts every overlay line it is offered, keeping them.
#[derive(Default)]
struct Recording {
	inner: CollectingSink,
	overlay: Mutex<Vec<String>>,
}

impl EngineEventSink for Recording {
	fn emit(&self, event: EngineEvent) {
		self.inner.emit(event);
	}

	fn overlay_line(&self, line: &str) -> bool {
		self.overlay.lock().unwrap().push(line.to_owned());
		true
	}
}

fn run_recording(rig: &Rig, req: &RunRequest) -> (Result<(), EngineError>, Recording) {
	let sink = Recording::default();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline: true,
	};
	let result = rig.engine.run(req, &rig.root.dirs, &mut ctx).map(|_| ());
	(result, sink)
}

fn run(rig: &Rig, req: &RunRequest) -> (Result<(), EngineError>, Vec<EngineEvent>) {
	let (result, sink) = run_recording(rig, req);
	(result, sink.inner.events())
}

fn logged(events: &[EngineEvent]) -> Vec<(LogStream, String)> {
	events
		.iter()
		.filter_map(|e| match e {
			EngineEvent::Log { stream, line } => Some((*stream, line.clone())),
			_ => None,
		})
		.collect()
}

#[test]
fn the_fake_reads_the_snapshot_and_prints_events_with_its_token() {
	let rig = rig("overlay-ok");
	let mut req = rig.root.run_request();
	req.settings_snapshot = Some(write_snapshot(&rig));
	let (result, sink) = run_recording(&rig, &req);
	result.unwrap();
	let lines = logged(&sink.inner.events());
	assert!(
		lines
			.iter()
			.any(|(s, l)| *s == LogStream::Stdout && l == "snapshot values: 2"),
		"{lines:?}"
	);
	assert!(
		lines
			.iter()
			.all(|(_, l)| !l.starts_with("@@reforge-overlay")),
		"a prefixed line reached the log sink: {lines:?}"
	);
	let prefixed = sink.overlay.lock().unwrap().clone();
	assert_eq!(prefixed.len(), 4, "{prefixed:?}");
	for line in &prefixed {
		let json: serde_json::Value =
			serde_json::from_str(line.strip_prefix("@@reforge-overlay ").unwrap()).unwrap();
		assert_eq!(json["token"], TOKEN, "{line}");
	}
	assert!(prefixed[2].contains("\"key\":\"video.fps_limit\""));
	assert!(req.memory_card.is_file());
}

#[test]
fn without_a_snapshot_the_runner_gets_no_variable() {
	let rig = rig("overlay-ok");
	let req = rig.root.run_request();
	let (result, events) = run(&rig, &req);
	assert!(result.is_err(), "the fake needs the snapshot");
	assert!(
		logged(&events)
			.iter()
			.any(|(s, l)| *s == LogStream::Stderr && l == "no readable settings snapshot")
	);
}

#[test]
fn the_path_is_a_typed_environment_value_not_an_argument() {
	let rig = rig("overlay-ok");
	let mut req = rig.root.run_request();
	let path = write_snapshot(&rig);
	req.settings_snapshot = Some(path.clone());
	let launcher = reforgeon_engine::FakeLauncher {
		program: FAKE.into(),
		build_mode: "success".into(),
		run_mode: "overlay-ok".into(),
	};
	let layout = reforgeon_engine::RunLayout::in_build_dir(&rig.root.dirs.builds_root);
	let spec = reforgeon_engine::Launcher::run_spec(
		&launcher,
		&req,
		&rig.root.dirs,
		&layout,
		&rig.root.data.join("scratch"),
	)
	.unwrap();
	assert_eq!(spec.settings_snapshot.as_ref(), Some(&path));
	assert!(
		spec.args.iter().all(|a| a.as_os_str() != path.as_os_str()),
		"the path must not be an argument"
	);
	let cmd = spec.command().unwrap();
	let value = cmd
		.get_envs()
		.find(|(k, _)| *k == "REFORGEON_SETTINGS_SNAPSHOT")
		.and_then(|(_, v)| v)
		.unwrap();
	assert_eq!(value, path.as_os_str());
	// Nothing outside the allow-list reaches the child, whatever the host environment holds.
	for (key, value) in cmd.get_envs().filter(|(_, v)| v.is_some()) {
		let key = key.to_string_lossy().to_ascii_uppercase();
		assert!(ALLOWED_ENV.contains(&key.as_str()), "{key} is not allowed");
		let _ = value;
	}
}

#[test]
fn a_snapshot_path_outside_the_game_directory_is_refused_before_the_start() {
	let rig = rig("overlay-ok");
	let own = write_snapshot(&rig);
	let other_game = rig
		.root
		.data
		.join("games")
		.join("OTHER-00000")
		.join(SETTINGS_SNAPSHOT_FILE);
	let elsewhere = rig.root.data.join("elsewhere.json");
	let dotted = own
		.parent()
		.unwrap()
		.join("..")
		.join(rig.root.game_id.as_str())
		.join(SETTINGS_SNAPSHOT_FILE);
	for bad in [
		other_game,
		elsewhere,
		dotted,
		PathBuf::from("runtime-settings.json"),
	] {
		let mut req = rig.root.run_request();
		req.settings_snapshot = Some(bad.clone());
		let (result, events) = run(&rig, &req);
		assert!(
			matches!(result, Err(EngineError::RunFailed(_))),
			"{bad:?}: {result:?}"
		);
		assert!(
			!events
				.iter()
				.any(|e| matches!(e, EngineEvent::RunStarted { .. })),
			"{bad:?} started the runner"
		);
	}
}
