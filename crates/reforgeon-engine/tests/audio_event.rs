//! `AudioWatch` fed by the real process path (`supervise`) with the fake runner.
//!
//! The fake runner's `audio-lines` mode prints what the real runner prints when it opens or
//! fails to open a sound device, or text that only looks like it (EPIC-029 `TASK-579`).
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::sync::atomic::AtomicBool;

use reforgeon_engine::{
	AudioState, AudioWatch, LogOverflow, LogStream, ProcessLimits, ProcessSpec, Supervision,
	supervise,
};

const FAKE: &str = env!("CARGO_BIN_EXE_reforgeon-fake-engine");

/// Final state and every transition the watch reported while the fake runner ran.
fn watch(case: &str) -> (AudioState, Vec<AudioState>) {
	let dir = tempfile::tempdir().unwrap();
	let spec = ProcessSpec {
		program: FAKE.into(),
		args: vec!["audio-lines".into(), case.into()],
		cwd: dir.path().to_path_buf(),
		path_dirs: vec![dir.path().join("tools")],
		scratch: dir.path().join("scratch"),
		jobs: None,
		scale: None,
		gpu_backend: None,
		settings_snapshot: None,
	};
	let cancel = AtomicBool::new(false);
	let sup = Supervision {
		limits: ProcessLimits::default(),
		log_path: None,
		cancel: &cancel,
		overflow: LogOverflow::Truncate,
		pid_record: None,
	};
	let mut audio = AudioWatch::new();
	let mut seen = Vec::new();
	let out = supervise(&spec, &sup, &mut |_| {}, &mut |stream: LogStream, line| {
		if let Some(state) = audio.observe(stream, line) {
			seen.push(state);
		}
	})
	.unwrap();
	assert_eq!(out.exit_code, Some(0));
	(audio.state(), seen)
}

#[test]
fn audio_event_the_named_device_line_means_opened() {
	assert_eq!(
		watch("opened"),
		(AudioState::Opened, vec![AudioState::Opened])
	);
}

#[test]
fn audio_event_the_generic_open_lines_mean_opened() {
	for case in ["opened-generic", "opened-no-stretch"] {
		assert_eq!(watch(case).0, AudioState::Opened, "{case}");
	}
}

#[test]
fn audio_event_no_sound_device_means_failed() {
	for case in ["failed", "failed-empty"] {
		assert_eq!(
			watch(case),
			(AudioState::Failed, vec![AudioState::Failed]),
			"{case}"
		);
	}
}

#[test]
fn audio_event_a_run_without_audio_lines_is_unknown_never_opened() {
	assert_eq!(watch("none"), (AudioState::Unknown, vec![]));
	assert_eq!(AudioWatch::new().state(), AudioState::Unknown);
}

#[test]
fn audio_event_standard_output_is_never_read() {
	assert_eq!(watch("stdout-only"), (AudioState::Unknown, vec![]));
	assert_eq!(
		watch("stdout-forge-after-failure"),
		(AudioState::Failed, vec![AudioState::Failed])
	);
}

#[test]
fn audio_event_the_first_decisive_line_wins() {
	assert_eq!(
		watch("forged-after-failure"),
		(AudioState::Failed, vec![AudioState::Failed])
	);
	assert_eq!(
		watch("forged-after-opened"),
		(AudioState::Opened, vec![AudioState::Opened])
	);
}

#[test]
fn audio_event_a_line_after_the_start_up_window_is_ignored() {
	assert_eq!(watch("late"), (AudioState::Unknown, vec![]));
}

#[test]
fn audio_event_a_repeated_line_gives_one_event() {
	assert_eq!(
		watch("repeated"),
		(AudioState::Opened, vec![AudioState::Opened])
	);
}

#[test]
fn audio_event_overlong_lines_are_ignored() {
	assert_eq!(watch("long"), (AudioState::Unknown, vec![]));
}

#[test]
fn audio_event_a_line_split_across_writes_is_read_once_whole() {
	assert_eq!(
		watch("split"),
		(AudioState::Opened, vec![AudioState::Opened])
	);
}

#[test]
fn audio_event_lookalike_lines_are_not_read() {
	assert_eq!(watch("lookalikes"), (AudioState::Unknown, vec![]));
}
