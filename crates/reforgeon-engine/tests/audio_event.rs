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

/// What one run of the fake runner gave the watch.
struct Seen {
	state: AudioState,
	transitions: Vec<AudioState>,
	stderr_lines: usize,
	stdout_lines: usize,
}

fn run_case(case: &str) -> Seen {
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
	let (mut transitions, mut stderr_lines, mut stdout_lines) = (Vec::new(), 0, 0);
	let out = supervise(&spec, &sup, &mut |_| {}, &mut |stream: LogStream, line| {
		match stream {
			LogStream::Stderr => stderr_lines += 1,
			LogStream::Stdout => stdout_lines += 1,
		}
		if let Some(state) = audio.observe(stream, line) {
			transitions.push(state);
		}
	})
	.unwrap();
	assert_eq!(out.exit_code, Some(0), "{case}");
	Seen {
		state: audio.state(),
		transitions,
		stderr_lines,
		stdout_lines,
	}
}

/// Final state and every transition the watch reported while the fake runner ran.
fn watch(case: &str) -> (AudioState, Vec<AudioState>) {
	let seen = run_case(case);
	(seen.state, seen.transitions)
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
	for case in ["failed", "failed-empty", "failed-bare"] {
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

/// A result of `Unknown` proves nothing when the fake printed nothing. Every case is therefore
/// pinned with the number of lines that really came through the supervisor: the first error
/// line of every case is the runner's start-up line.
#[test]
fn audio_event_every_case_delivers_the_lines_it_prints() {
	for (case, stderr, stdout) in [
		("opened", 3, 0),
		("opened-generic", 2, 0),
		("opened-no-stretch", 2, 0),
		("failed", 2, 0),
		("failed-empty", 2, 0),
		("failed-bare", 2, 0),
		("none", 2, 0),
		("stdout-only", 1, 2),
		("stdout-forge-after-failure", 2, 1),
		("forged-after-failure", 3, 0),
		("forged-after-opened", 3, 0),
		("late", 402, 0),
		("repeated", 1001, 0),
		("long", 3, 0),
		("split", 2, 0),
		("crlf", 3, 0),
		("lookalikes", 14, 0),
		("invalid-utf8", 2, 0),
		("invalid-utf8-long", 2, 0),
	] {
		let seen = run_case(case);
		assert_eq!(
			(seen.stderr_lines, seen.stdout_lines),
			(stderr, stdout),
			"{case}"
		);
	}
}

/// The real runner writes through the C library, which ends a line with a carriage return and
/// a line feed on Windows.
#[test]
fn audio_event_lines_that_end_with_carriage_return_and_line_feed_are_read() {
	assert_eq!(
		watch("crlf"),
		(AudioState::Opened, vec![AudioState::Opened])
	);
}

#[test]
fn audio_event_a_case_the_fake_does_not_know_fails_the_test() {
	let result = std::panic::catch_unwind(|| run_case("no-such-case"));
	assert!(result.is_err(), "an unknown case must not look like a run");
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

/// What a new watch makes of one error line.
fn decide(line: &str) -> Option<AudioState> {
	AudioWatch::new().observe(LogStream::Stderr, line)
}

fn named(name: &str, rate: &str, channels: &str) -> String {
	format!(
		"[audio] sound device {name} (wasapi): {rate} Hz, {channels} channels; the game's sound is 48000 Hz stereo"
	)
}

#[test]
fn audio_event_numbers_that_the_runner_never_prints_are_not_read() {
	assert_eq!(
		decide(&named("Speakers", "1000000", "64")),
		Some(AudioState::Opened)
	);
	let read: Vec<_> = [
		("+48000", "2"),
		("048000", "2"),
		("48000", "+2"),
		("48000", "02"),
		("0", "2"),
		("48000", "0"),
		("1000001", "2"),
		("48000", "65"),
		("-1", "2"),
		("", "2"),
		("48000", ""),
		("4294967297", "2"),
		("\u{0664}\u{0668}", "2"),
	]
	.into_iter()
	.filter(|(rate, channels)| decide(&named("Speakers", rate, channels)).is_some())
	.collect();
	assert_eq!(read, []);
}

#[test]
fn audio_event_the_line_limit_is_512_bytes_and_counts_bytes() {
	let empty = named("", "48000", "2").len();
	for (filler, width) in [("x", 1), ("\u{e9}", 2)] {
		let room = 512 - empty;
		let name = format!(
			"{}{}",
			filler.repeat(room / width),
			"x".repeat(room % width)
		);
		let line = named(&name, "48000", "2");
		assert_eq!(line.len(), 512);
		assert_eq!(decide(&line), Some(AudioState::Opened), "{filler}");
		let longer = named(&format!("{name}x"), "48000", "2");
		assert_eq!(decide(&longer), None, "{filler}");
	}
}

#[test]
fn audio_event_only_the_first_256_error_lines_are_read() {
	let failed = "[audio] no sound device: x";
	for (before, expected) in [(255, Some(AudioState::Failed)), (256, None)] {
		let mut audio = AudioWatch::new();
		for n in 0..before {
			// Lines of the standard output do not count. Lines that are too long do.
			assert_eq!(audio.observe(LogStream::Stdout, failed), None);
			let line = if n % 2 == 0 { "x" } else { &"x".repeat(600) };
			assert_eq!(audio.observe(LogStream::Stderr, line), None);
		}
		assert_eq!(
			audio.observe(LogStream::Stderr, failed),
			expected,
			"{before}"
		);
		assert_eq!(audio.state(), expected.unwrap_or_default(), "{before}");
	}
}

/// Why the result is only a hint. The real line can be there and still not be read.
#[test]
fn audio_event_a_forged_line_wins_when_the_real_line_cannot_be_read() {
	for real in [
		format!("[audio] no sound device: {}", "y".repeat(600)),
		"[audio] no sound device: \t".to_owned(),
	] {
		let mut audio = AudioWatch::new();
		assert_eq!(audio.observe(LogStream::Stderr, &real), None);
		let forged = named("Speakers", "48000", "2");
		assert_eq!(
			audio.observe(LogStream::Stderr, &forged),
			Some(AudioState::Opened)
		);
	}
}

#[test]
fn audio_event_invalid_text_is_read_without_a_failure() {
	assert_eq!(
		watch("invalid-utf8"),
		(AudioState::Opened, vec![AudioState::Opened])
	);
	// 150 invalid bytes fit in 512 bytes, but not the 450 bytes of their replacement.
	assert_eq!(watch("invalid-utf8-long"), (AudioState::Unknown, vec![]));
}

/// The watch can keep no text of a line, so it cannot show a device name.
#[test]
fn audio_event_the_watch_keeps_no_text() {
	let mut audio = AudioWatch::new();
	audio.observe(
		LogStream::Stderr,
		&named("Private Headphones", "48000", "2"),
	);
	assert!(!format!("{audio:?}").contains("Private"));
	assert!(!std::mem::needs_drop::<AudioWatch>());
	assert!(size_of::<AudioWatch>() <= 2 * size_of::<usize>());
}
