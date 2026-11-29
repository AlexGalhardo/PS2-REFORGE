//! Floods of event lines from the game process: bursts, many keys and a long run of prefixed
//! lines. The caps hold, the last value of a burst is stored, memory and log stay bounded and
//! the run result is the game's own (EPIC-021, TASK-384).

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::time::{Duration, Instant};

use reforgeon_core::engine::{
	LogOverflow, LogStream, OVERLAY_MAX_LINES_PER_SECOND, OVERLAY_MAX_LOGGED_REJECTIONS,
	OVERLAY_MAX_PARSED_BYTES, OverlayHook, OverlayTap, ProcessLimits, RunOutput, TapStats,
};
use reforgeon_core::overlay_events::{
	Coalescer, MAX_DISTINCT_KEYS, OverlayEvent, parse_overlay_line,
};
use reforgeon_core::runtime_settings::OverlayToken;
use serde_json::{Value, json};

#[path = "support/elf.rs"]
mod elf;
#[path = "support/fake_engine.rs"]
#[allow(dead_code, reason = "shared helpers; each test file uses some")]
mod fake_engine;
#[path = "support/harness.rs"]
#[allow(dead_code, reason = "shared helpers; each test file uses some")]
mod harness;
#[path = "support/iso.rs"]
#[allow(dead_code, reason = "shared helpers; each test file uses some")]
mod iso;

use fake_engine::{OverlayPlay, RunScript, overlay_script};
use harness::{GAME, Rig, Run};

fn built() -> Rig {
	let rig = Rig::new(true, false);
	let image = rig.game_image();
	assert_eq!(rig.cli(&["--json", "library", "add", &image]).code, 0);
	assert_eq!(rig.cli(&["--json", "build", GAME]).code, 0);
	rig
}

fn play(rig: &Rig, play: OverlayPlay) -> (Run, Duration) {
	rig.engine.set_run(RunScript::Overlay(play));
	let started = Instant::now();
	let run = rig.cli(&["--json", "run", GAME]);
	let took = started.elapsed();
	assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
	(run, took)
}

fn event(run: &Run, name: &str) -> Vec<Value> {
	run.lines()
		.into_iter()
		.filter(|l| l["event"] == name)
		.collect()
}

fn stats(rig: &Rig) -> TapStats {
	rig.engine
		.tap_stats
		.lock()
		.expect("lock")
		.clone()
		.expect("a play ran")
}

fn run_log(rig: &Rig) -> String {
	let mut logs: Vec<_> = fs::read_dir(rig.data().join("logs"))
		.expect("logs")
		.flatten()
		.map(|e| e.path())
		.filter(|p| {
			p.file_name()
				.is_some_and(|n| n.to_string_lossy().starts_with("run-"))
		})
		.collect();
	logs.sort();
	fs::read_to_string(logs.last().expect("a run log")).expect("log")
}

#[test]
fn a_burst_on_one_key_persists_its_last_value() {
	let rig = built();
	let (run, took) = play(&rig, OverlayPlay::Burst);
	let value = rig.cli(&["--json", "config", "get", "video.fps_limit", "--game", GAME]);
	assert_eq!(value.last()["data"]["value"], 75);
	assert_eq!(value.last()["data"]["source"], "game");
	// 301 lines, but at most four flushes a second plus the closing one: 5 in a run of one
	// second, more only when a slow machine takes longer.
	let changed = u32::try_from(event(&run, "config.changed").len()).expect("count");
	assert!(changed >= 1, "nothing was announced");
	assert!(
		f64::from(changed) <= 4.0 * took.as_secs_f64().ceil() + 1.0,
		"{changed} config.changed events in {took:?}"
	);
	assert_eq!(event(&run, "run.overlay_dropped").len(), 0);
}

#[test]
fn many_distinct_keys_keep_at_most_64_pending_and_drop_the_rest() {
	let rig = built();
	let (run, _) = play(&rig, OverlayPlay::Distinct);
	let dropped = event(&run, "run.overlay_dropped");
	assert_eq!(dropped.len(), 1);
	assert_eq!(dropped[0]["reasons"]["key-cap"], 200 - MAX_DISTINCT_KEYS);
	// The 64 that were kept are not settings, and the file stays absent.
	assert_eq!(dropped[0]["reasons"]["unknown-key"], MAX_DISTINCT_KEYS);
	assert!(
		!rig.data()
			.join("games")
			.join(GAME)
			.join("settings.toml")
			.exists()
	);

	// The pending set never exceeds its documented ceiling, whatever order the keys come in.
	let token = OverlayToken::from_hex(&"ab".repeat(16)).expect("token");
	let mut coalescer = Coalescer::new();
	let mut worst = 0;
	for emit in overlay_script::flood_distinct(&token.hex()) {
		let line = String::from_utf8(emit.bytes).expect("text");
		let event = parse_overlay_line(reforgeon_core::engine::LogStream::Stdout, &line, &token)
			.expect("an authenticated line");
		assert!(matches!(event, OverlayEvent::SettingChanged { .. }));
		coalescer.push(event);
		worst = worst.max(coalescer.pending_bytes());
		assert!(coalescer.pending_keys() <= MAX_DISTINCT_KEYS);
	}
	assert!(worst <= 262_144, "{worst}");
}

#[test]
fn the_tap_itself_holds_no_per_line_state() {
	// The documented bound for what a flood can retain in the reader is 4,096 bytes of line and
	// 262,144 bytes of pending changes; the tap's own state is a few counters.
	assert!(std::mem::size_of::<OverlayTap>() <= 4096);
}

/// 100,000 prefixed lines of 200 bytes, 5,000 a second for 20 seconds.
#[test]
fn long_prefixed_flood() {
	let rig = built();
	let (run, took) = play(&rig, OverlayPlay::Long(true));
	assert!(
		took >= Duration::from_secs(19),
		"the flood was paced: {took:?}"
	);
	let stats = stats(&rig);
	assert_eq!(stats.prefixed_lines, 100_000);
	// 1,000 lines a second for 20 seconds is the most the rate cap lets through.
	assert!(stats.parsed_lines <= 20_000, "{stats:?}");
	assert!(stats.parsed_bytes <= OVERLAY_MAX_PARSED_BYTES, "{stats:?}");
	assert!(stats.byte_cap_hit, "{stats:?}");
	assert!(stats.over_rate > 0, "{stats:?}");
	assert!(stats.over_byte_cap > 0, "{stats:?}");
	assert_eq!(stats.logged_rejections, OVERLAY_MAX_LOGGED_REJECTIONS);
	assert!(
		stats.parsed_lines <= u64::from(OVERLAY_MAX_LINES_PER_SECOND) * 20,
		"{stats:?}"
	);

	// The log holds only the rejected-line notes, 20 of them, 256 bytes at most each.
	let log = run_log(&rig);
	let notes: Vec<&str> = log.lines().collect();
	assert_eq!(notes.len(), 20, "{log}");
	assert!(
		notes
			.iter()
			.all(|n| n.starts_with("[overlay rejected] ") && n.len() <= 256)
	);
	assert!(log.len() <= 5120, "{}", log.len());

	// One report, naming the byte cap; the run result is the game's.
	let dropped = event(&run, "run.overlay_dropped");
	assert_eq!(dropped.len(), 1);
	assert!(dropped[0]["reasons"]["byte-cap"].as_u64().expect("count") > 0);
	assert!(dropped[0]["reasons"]["rate"].as_u64().expect("count") > 0);

	// At most four flushes a second plus the closing one.
	let seconds = took.as_secs_f64().ceil();
	let flushes = u32::try_from(event(&run, "config.changed").len()).expect("count");
	assert!(
		f64::from(flushes) <= 4.0 * seconds + 1.0,
		"{flushes} flushes in {took:?}"
	);
	// What was stored is one of the values sent, inside the key's range.
	let value = rig.cli(&["--json", "config", "get", "video.fps_limit", "--game", GAME]);
	let stored = value.last()["data"]["value"].as_i64().expect("integer");
	assert!((20..=319).contains(&stored), "{stored}");
	assert_eq!(value.last()["data"]["source"], json!("game"));
}

/// Accepts every line it is offered, so that only the tap's own work is measured.
struct Count(u64);
impl OverlayHook for Count {
	fn accept(&mut self, _line: &str) -> bool {
		self.0 += 1;
		true
	}
}

fn time(lines: &[String], hook: Option<&mut Count>) -> (Duration, TapStats) {
	let mut sink = |_: LogStream, _: &str| {};
	let mut out = RunOutput::open(
		None,
		ProcessLimits::default(),
		LogOverflow::Truncate,
		hook.map(|h| h as &mut dyn OverlayHook),
		&mut sink,
	)
	.expect("output");
	let started = Instant::now();
	for line in lines {
		out.line(LogStream::Stdout, line).expect("a line");
	}
	let took = started.elapsed();
	let stats = out.stats().clone();
	out.finish().expect("finish");
	(took, stats)
}

#[test]
fn the_taps_cost_over_plain_output_is_under_two_seconds() {
	let token = "ab".repeat(16);
	let prefixed: Vec<String> = (0..overlay_script::LONG_FLOOD_LINES)
		.map(|i| String::from_utf8(overlay_script::long_flood_line(&token, i).bytes).expect("text"))
		.collect();
	let plain: Vec<String> = prefixed
		.iter()
		.map(|l| l[overlay_script::PREFIX.len() + 1..].to_owned())
		.collect();
	let (base, _) = time(&plain, None);
	let mut hook = Count(0);
	let (tapped, stats) = time(&prefixed, Some(&mut hook));
	assert!(
		tapped <= base + Duration::from_secs(2),
		"tapped {tapped:?}, plain {base:?}"
	);
	// All 100,000 lines are drained and counted; at most one second's worth is parsed in each
	// window that the feeding took, which is longer on a slow machine.
	assert_eq!(stats.prefixed_lines, 100_000);
	assert_eq!(hook.0, stats.parsed_lines);
	assert!(
		stats.parsed_lines <= u64::from(OVERLAY_MAX_LINES_PER_SECOND) * (tapped.as_secs() + 1),
		"{stats:?} in {tapped:?}"
	);
}
