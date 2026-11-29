//! The standard-output tap of the run (EPIC-021, D-16): counters and caps in isolation, then
//! against the fake runtime through a real pipe.
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use reforgeon_engine::{
	LogOverflow, LogStream, OVERLAY_LOG_LINE_BYTES, OVERLAY_MAX_LINE_BYTES,
	OVERLAY_MAX_LINES_PER_SECOND, OVERLAY_MAX_LOGGED_REJECTIONS, OVERLAY_MAX_PARSED_BYTES,
	OverlayHook, OverlayTap, ProcessLimits, ProcessSpec, Supervision, TapOutcome, TapStats,
	supervise_with_overlay,
};

const FAKE: &str = env!("CARGO_BIN_EXE_reforgeon-fake-engine");
const TOKEN: &str = "0123456789abcdef0123456789abcdef";
const PREFIX: &str = "@@reforge-overlay";

/// Accepts a line that contains `GOOD`, and remembers what it was offered.
#[derive(Default)]
struct Hook {
	offered: Vec<String>,
	finished: Vec<TapStats>,
	secret: Option<String>,
	idles: u32,
}

impl OverlayHook for Hook {
	fn accept(&mut self, line: &str) -> bool {
		self.offered.push(line.to_owned());
		line.contains("GOOD") || line.contains(&format!("\"token\":\"{TOKEN}\""))
	}

	fn idle(&mut self) {
		self.idles += 1;
	}

	fn secret(&self) -> Option<&str> {
		self.secret.as_deref()
	}

	fn finished(&mut self, stats: &TapStats) {
		self.finished.push(stats.clone());
	}
}

fn route(tap: &mut OverlayTap, hook: &mut Hook, stream: LogStream, line: &str) -> TapOutcome {
	tap.route(stream, line, Instant::now(), hook)
}

#[test]
fn only_a_stdout_line_at_column_zero_with_the_prefix_is_an_overlay_line() {
	let mut tap = OverlayTap::new();
	let mut hook = Hook::default();
	for (stream, line) in [
		(LogStream::Stderr, format!("{PREFIX} GOOD")),
		(LogStream::Stdout, "GOOD".to_owned()),
		(LogStream::Stdout, format!(" {PREFIX} GOOD")),
		(LogStream::Stdout, format!("x{PREFIX} GOOD")),
		(LogStream::Stdout, "@@reforge-overla GOOD".to_owned()),
		(LogStream::Stdout, String::new()),
	] {
		assert_eq!(
			route(&mut tap, &mut hook, stream, &line),
			TapOutcome::NotOverlay,
			"{line:?}"
		);
	}
	assert_eq!(hook.offered.len(), 0);
	assert_eq!(tap.stats(), &TapStats::default());
}

#[test]
fn an_accepted_line_is_written_nowhere() {
	let mut tap = OverlayTap::new();
	let mut hook = Hook::default();
	let out = route(
		&mut tap,
		&mut hook,
		LogStream::Stdout,
		&format!("{PREFIX} GOOD"),
	);
	assert_eq!(out, TapOutcome::Consumed { log: None });
	assert_eq!(tap.stats().accepted, 1);
	assert_eq!(tap.stats().rejected, 0);
}

#[test]
fn a_rejected_line_is_logged_cut_and_redacted() {
	let mut tap = OverlayTap::new();
	let mut hook = Hook::default();
	let long = format!(
		"{PREFIX} {{\"t\":\"{TOKEN}\",\"pad\":\"{}\",\"more\":\"{}\"}}",
		"p".repeat(180),
		"q".repeat(400)
	);
	let TapOutcome::Consumed { log: Some(note) } =
		route(&mut tap, &mut hook, LogStream::Stdout, &long)
	else {
		panic!("a rejected line is logged");
	};
	assert!(note.len() <= OVERLAY_LOG_LINE_BYTES, "{}", note.len());
	assert!(!note.contains(TOKEN));
	assert!(note.contains("<redacted>"), "{note}");
	assert!(note.starts_with("[overlay rejected] "));
	// A run of 31 hexadecimal characters is not a token and stays.
	let near = format!("{PREFIX} {}", "a".repeat(31));
	let TapOutcome::Consumed { log: Some(note) } =
		route(&mut tap, &mut hook, LogStream::Stdout, &near)
	else {
		panic!("logged");
	};
	assert!(note.ends_with(&"a".repeat(31)), "{note}");
	// A token that straddles the cut of the log line leaves no readable part.
	let straddle = format!("{PREFIX} {}{TOKEN}", "z".repeat(225));
	let TapOutcome::Consumed { log: Some(note) } =
		route(&mut tap, &mut hook, LogStream::Stdout, &straddle)
	else {
		panic!("logged");
	};
	assert!(note.len() <= OVERLAY_LOG_LINE_BYTES);
	assert!(!note.contains("0123456789abcdef"), "{note}");
	// Upper-case hexadecimal runs are redacted as well.
	let upper = format!("{PREFIX} {}", TOKEN.to_ascii_uppercase());
	let TapOutcome::Consumed { log: Some(note) } =
		route(&mut tap, &mut hook, LogStream::Stdout, &upper)
	else {
		panic!("logged");
	};
	assert!(!note.contains("ABCDEF"), "{note}");
}

#[test]
fn only_the_first_twenty_rejected_lines_are_logged() {
	let mut tap = OverlayTap::new();
	let mut hook = Hook::default();
	let mut logged = 0;
	for i in 0..60 {
		if let TapOutcome::Consumed { log: Some(_) } = route(
			&mut tap,
			&mut hook,
			LogStream::Stdout,
			&format!("{PREFIX} bad {i}"),
		) {
			logged += 1;
		}
	}
	assert_eq!(logged, OVERLAY_MAX_LOGGED_REJECTIONS);
	assert_eq!(tap.stats().rejected, 60);
	assert_eq!(tap.stats().logged_rejections, OVERLAY_MAX_LOGGED_REJECTIONS);
}

#[test]
fn a_line_over_the_size_cap_is_counted_and_never_parsed() {
	let mut tap = OverlayTap::new();
	let mut hook = Hook::default();
	let at_cap = format!(
		"{PREFIX} GOOD{}",
		"x".repeat(OVERLAY_MAX_LINE_BYTES - PREFIX.len() - 5)
	);
	assert_eq!(at_cap.len(), OVERLAY_MAX_LINE_BYTES);
	route(&mut tap, &mut hook, LogStream::Stdout, &at_cap);
	assert_eq!(hook.offered.len(), 1, "a line at the cap is parsed");
	let over = format!("{at_cap}x");
	let out = route(&mut tap, &mut hook, LogStream::Stdout, &over);
	assert!(matches!(out, TapOutcome::Consumed { .. }));
	assert_eq!(hook.offered.len(), 1, "a longer line is not offered");
	assert_eq!(tap.stats().oversized, 1);
}

#[test]
fn the_rate_cap_drops_the_rest_of_the_second() {
	let mut tap = OverlayTap::new();
	let mut hook = Hook::default();
	let start = Instant::now();
	let line = format!("{PREFIX} GOOD");
	for _ in 0..1500 {
		tap.route(LogStream::Stdout, &line, start, &mut hook);
	}
	assert_eq!(hook.offered.len(), OVERLAY_MAX_LINES_PER_SECOND as usize);
	assert_eq!(tap.stats().over_rate, 500);
	tap.route(
		LogStream::Stdout,
		&line,
		start + Duration::from_millis(999),
		&mut hook,
	);
	assert_eq!(hook.offered.len(), 1000, "still the same second");
	tap.route(
		LogStream::Stdout,
		&line,
		start + Duration::from_millis(1000),
		&mut hook,
	);
	assert_eq!(hook.offered.len(), 1001, "a new second starts a new window");
}

#[test]
fn the_byte_cap_ends_parsing_for_the_rest_of_the_run() {
	let mut tap = OverlayTap::new();
	let mut hook = Hook::default();
	let start = Instant::now();
	let big = format!("{PREFIX} GOOD{}", "x".repeat(4000));
	let mut now = start;
	for i in 0..400_u64 {
		// Spread over seconds so that the rate cap does not interfere.
		now = start + Duration::from_secs(i);
		tap.route(LogStream::Stdout, &big, now, &mut hook);
	}
	let stats = tap.stats().clone();
	assert!(stats.byte_cap_hit);
	assert!(stats.parsed_bytes <= OVERLAY_MAX_PARSED_BYTES, "{stats:?}");
	assert!(
		stats.parsed_bytes > OVERLAY_MAX_PARSED_BYTES - 5000,
		"{stats:?}"
	);
	let offered = hook.offered.len();
	// Even a short line is no longer parsed.
	tap.route(
		LogStream::Stdout,
		&format!("{PREFIX} GOOD"),
		now + Duration::from_secs(10),
		&mut hook,
	);
	assert_eq!(hook.offered.len(), offered);
	assert!(tap.stats().over_byte_cap > 0);
	assert_eq!(
		tap.stats().prefixed_lines,
		401,
		"every prefixed line is counted"
	);
}

proptest! {
	#[test]
	fn no_line_can_make_the_tap_panic_or_grow(
		lines in proptest::collection::vec(".{0,300}", 0..40),
		stderr in any::<bool>(),
	) {
		let mut tap = OverlayTap::new();
		let mut hook = Hook::default();
		let stream = if stderr { LogStream::Stderr } else { LogStream::Stdout };
		for line in &lines {
			let with_prefix = format!("{PREFIX}{line}");
			let _ = tap.route(stream, line, Instant::now(), &mut hook);
			let _ = tap.route(stream, &with_prefix, Instant::now(), &mut hook);
		}
		prop_assert!(tap.stats().logged_rejections <= OVERLAY_MAX_LOGGED_REJECTIONS);
		prop_assert!(tap.stats().parsed_bytes <= OVERLAY_MAX_PARSED_BYTES);
	}
}

// ---- against a real child process -------------------------------------------------------

struct Run {
	hook: Hook,
	log: String,
	lines: Vec<(LogStream, String)>,
}

fn snapshot(dir: &Path) -> std::path::PathBuf {
	let path = dir.join("runtime-settings.json");
	let doc = serde_json::json!({"schema": 1, "game": "G", "token": TOKEN, "values": {}});
	std::fs::write(&path, doc.to_string()).unwrap();
	path
}

fn run_fake(mode: &str, extra: Option<&str>, log_bytes: u64) -> Run {
	let dir = tempfile::tempdir().unwrap();
	let mut args = vec![mode.to_owned(), String::new()];
	args.extend(extra.map(str::to_owned));
	let spec = ProcessSpec {
		program: FAKE.into(),
		args: args.iter().map(Into::into).collect(),
		cwd: dir.path().to_path_buf(),
		path_dirs: vec![dir.path().join("tools")],
		scratch: dir.path().join("scratch"),
		jobs: None,
		scale: None,
		gpu_backend: None,
		settings_snapshot: Some(snapshot(dir.path())),
	};
	let log_path = dir.path().join("run.log");
	let cancel = AtomicBool::new(false);
	let sup = Supervision {
		limits: ProcessLimits {
			wall_clock: Duration::from_secs(120),
			log_bytes,
		},
		log_path: Some(&log_path),
		cancel: &cancel,
		overflow: LogOverflow::Truncate,
		pid_record: None,
	};
	let mut hook = Hook {
		secret: Some(TOKEN.to_owned()),
		..Hook::default()
	};
	let mut lines = Vec::new();
	let out = supervise_with_overlay(
		&spec,
		&sup,
		&mut |_| {},
		&mut |s, l| lines.push((s, l.to_owned())),
		Some(&mut hook),
	)
	.unwrap();
	assert_eq!(out.exit_code, Some(0), "the tap never changes the result");
	Run {
		hook,
		log: std::fs::read_to_string(&log_path).unwrap(),
		lines,
	}
}

#[test]
fn a_well_behaved_runtime_is_heard_and_leaves_no_trace_in_the_log() {
	let run = run_fake("overlay-ok", None, 1 << 20);
	assert_eq!(run.hook.offered.len(), 4);
	assert_eq!(run.hook.finished.len(), 1, "finished runs once");
	assert_eq!(run.hook.finished[0].accepted, 4);
	assert!(!run.log.contains(PREFIX), "{}", run.log);
	assert!(!run.log.contains(TOKEN));
	assert!(
		run.lines.iter().all(|(_, l)| !l.contains(PREFIX)),
		"{:?}",
		run.lines
	);
	assert!(run.log.contains("game running"));
}

#[test]
fn hostile_output_never_leaks_the_token_and_stays_within_the_log_caps() {
	let run = run_fake("overlay-hostile", None, 1 << 20);
	assert!(!run.log.contains(TOKEN), "the token is in the run log");
	assert!(
		run.lines.iter().all(|(_, l)| !l.contains(TOKEN)),
		"the token reached the line callback"
	);
	let notes: Vec<&str> = run
		.log
		.lines()
		.filter(|l| l.starts_with("[overlay rejected] "))
		.collect();
	assert_ne!(notes.len(), 0);
	assert!(
		notes.len() <= OVERLAY_MAX_LOGGED_REJECTIONS as usize,
		"{}",
		notes.len()
	);
	assert!(notes.iter().all(|n| n.len() <= OVERLAY_LOG_LINE_BYTES));
	// A prefixed line on stderr is not an overlay line: it is never offered to the hook, and it
	// follows the normal path with the token replaced.
	assert!(
		run.lines.iter().any(|(s, l)| *s == LogStream::Stderr
			&& l.starts_with(PREFIX)
			&& l.contains("<redacted>")),
		"{:?}",
		run.lines
	);
	assert!(run.hook.offered.iter().all(|l| !l.is_empty()));
	let stats = &run.hook.finished[0];
	assert!(stats.oversized >= 1, "{stats:?}");
	let offered = u64::try_from(run.hook.offered.len()).unwrap();
	assert_eq!(stats.rejected, offered - stats.accepted + stats.oversized);
	assert!(
		run.lines
			.iter()
			.all(|(s, l)| *s == LogStream::Stderr || !l.starts_with(PREFIX))
	);
}

#[test]
fn events_still_arrive_after_the_log_budget_is_gone() {
	// 3,000 filler lines of about 120 bytes against a 16 KiB budget: the log stops early.
	let run = run_fake("overlay-fill", Some("3000"), 16 * 1024);
	assert!(run.log.contains("[log truncated at"), "{}", run.log.len());
	assert!(run.log.len() < 17 * 1024);
	assert_eq!(
		run.hook.finished[0].accepted, 1,
		"the late event is applied"
	);
	assert!(run.hook.offered.iter().any(|l| l.contains("audio.volume")));
}

#[test]
fn the_idle_hook_runs_while_the_output_is_quiet() {
	let run = run_fake("overlay-ok", None, 1 << 20);
	// The fake exits at once, so the count is small; only a panic or a hang would matter.
	assert!(run.hook.idles < 1000);
}

#[test]
fn a_flood_through_a_real_pipe_is_drained_counted_and_bounded() {
	// 100,000 prefixed lines of 200 bytes, about 20 MB, written as fast as the pipe takes them.
	let run = run_fake("overlay-flood-long", None, 1 << 20);
	let stats = &run.hook.finished[0];
	assert_eq!(
		stats.prefixed_lines, 100_000,
		"the stream was drained to the end"
	);
	assert!(stats.parsed_bytes <= OVERLAY_MAX_PARSED_BYTES, "{stats:?}");
	assert!(
		stats.parsed_lines <= u64::from(OVERLAY_MAX_LINES_PER_SECOND) * 30,
		"{stats:?}"
	);
	// Every line is accepted by this hook, so nothing is logged for them, and nothing else
	// reaches the log or the line callback.
	assert!(run.log.len() <= 5120, "{}", run.log.len());
	assert_eq!(run.lines.len(), 0, "{:?}", run.lines.first());
}

struct Secret(String);
impl OverlayHook for Secret {
	fn accept(&mut self, _line: &str) -> bool {
		false
	}
	fn secret(&self) -> Option<&str> {
		Some(&self.0)
	}
}

#[test]
fn a_secret_cut_by_the_line_limit_is_redacted_on_both_streams() {
	let secret = "0123456789abcdef0123456789abcdef".to_owned();
	for stream in [LogStream::Stdout, LogStream::Stderr] {
		for kept in [8, 20, 31, 32] {
			// The assembler keeps the first bytes of a long line: cut inside the secret.
			let keep = reforgeon_engine::MAX_LINE_BYTES - reforgeon_engine::TRUNCATION_MARKER.len();
			let raw = format!(
				"{}{secret} tail
",
				"x".repeat(keep - kept)
			);
			let mut assembler = reforgeon_engine::LineAssembler::new();
			let mut lines = Vec::new();
			for chunk in raw.as_bytes().chunks(8191) {
				assembler.push(chunk, &mut lines);
			}
			assert_eq!(lines.len(), 1);
			let mut seen = Vec::new();
			let mut sink = |_: LogStream, line: &str| seen.push(line.to_owned());
			let mut hook = Secret(secret.clone());
			let mut out = reforgeon_engine::RunOutput::open(
				None,
				reforgeon_engine::ProcessLimits::default(),
				reforgeon_engine::LogOverflow::Truncate,
				Some(&mut hook),
				&mut sink,
			)
			.expect("output");
			out.line(stream, &lines[0]).expect("line");
			out.finish().expect("finish");
			assert!(!seen[0].contains(&secret[..8]), "{stream:?} {kept}");
			assert!(seen[0].contains("<redacted>"), "{stream:?} {kept}");
		}
	}
}
