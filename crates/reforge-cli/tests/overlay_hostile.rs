//! Hostile output of the game process through the real dispatcher: not one line may change a
//! setting, the counts are reported once, and the run result is the game's own
//! (EPIC-021, TASK-383).

use std::fs;

use serde_json::Value;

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

/// The reason the core reports for each line of the hostile script, in script order; `None` is
/// a line that is not on the channel at all and follows the ordinary log path.
const EXPECTED: [Option<&str>; 28] = [
	None,                  // 0  plain text
	None,                  // 1  a prefixed line on standard error
	None,                  // 2  valid JSON on standard output without the prefix
	None,                  // 3  the prefix behind a space
	Some("wrong-token"),   // 4  wrong token
	Some("missing-token"), // 5  no token
	Some("missing-token"), // 6  a token that is a number
	Some("wrong-token"),   // 7  a token one character short
	Some("too-long"),      // 8  a line over 4,096 bytes
	Some("invalid-json"),  // 9  not JSON
	Some("invalid-json"),  // 10 JSON that is not an object
	Some("invalid-json"),  // 11 text after the object
	Some("unknown-event"), // 12 an event that does not exist
	Some("unknown-key"),   // 13 a key that tries a path
	Some("bad-field"),     // 14 a list where a scalar belongs
	Some("global-key"),    // 15 engine.commit
	Some("global-key"),    // 16 overlay.hotkey
	Some("global-key"),    // 17 audio.output_device
	Some("unknown-key"),   // 18 a key that does not exist
	Some("invalid-value"), // 19 a string where an integer belongs
	Some("invalid-value"), // 20 a number where an enum string belongs
	Some("invalid-value"), // 21 a boolean where a string belongs
	Some("invalid-value"), // 22 a number for an enum
	Some("invalid-value"), // 23 an integer out of range
	Some("invalid-value"), // 24 a resolution out of range
	Some("bad-scope"),     // 25 a global scope claim
	Some("not-utf8"),      // 26 bytes that are not UTF-8
	None,                  // 27 plain text
];

fn built() -> Rig {
	let rig = Rig::new(true, false);
	let image = rig.game_image();
	assert_eq!(rig.cli(&["--json", "library", "add", &image]).code, 0);
	assert_eq!(rig.cli(&["--json", "build", GAME]).code, 0);
	rig
}

fn files(rig: &Rig) -> (Option<Vec<u8>>, bool) {
	(
		fs::read(rig.data().join("config.toml")).ok(),
		rig.data()
			.join("games")
			.join(GAME)
			.join("settings.toml")
			.exists(),
	)
}

fn dropped(run: &Run) -> Vec<Value> {
	run.lines()
		.into_iter()
		.filter(|l| l["event"] == "run.overlay_dropped")
		.collect()
}

#[test]
fn the_expected_table_covers_the_whole_hostile_script() {
	assert_eq!(
		overlay_script::hostile(&"0".repeat(32)).len(),
		EXPECTED.len()
	);
}

#[test]
fn each_hostile_line_alone_changes_no_setting_and_is_counted_once() {
	let rig = built();
	let before = files(&rig);
	for (index, expected) in EXPECTED.iter().enumerate() {
		rig.engine
			.set_run(RunScript::Overlay(OverlayPlay::One(index)));
		let run = rig.cli(&["--json", "run", GAME]);
		assert_eq!(run.code, 0, "line {index}: {}{}", run.stdout, run.stderr);
		assert_eq!(files(&rig), before, "line {index} changed a settings file");
		let events = dropped(&run);
		match expected {
			None => assert!(events.is_empty(), "line {index}: {events:?}"),
			Some(reason) => {
				assert_eq!(events.len(), 1, "line {index}: {events:?}");
				assert_eq!(events[0]["dropped"], 1, "line {index}");
				assert_eq!(events[0]["reasons"][reason], 1, "line {index}: {events:?}");
			}
		}
		assert!(
			!run.lines().iter().any(|l| l["event"] == "config.changed"),
			"line {index}"
		);
	}
}

#[test]
fn the_whole_hostile_script_in_one_run_is_reported_once_and_the_result_is_unchanged() {
	let rig = built();
	let before = files(&rig);
	rig.engine.set_run(RunScript::Overlay(OverlayPlay::Hostile));
	let run = rig.cli(&["--json", "run", GAME]);
	assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
	assert_eq!(files(&rig), before);
	let events = dropped(&run);
	assert_eq!(events.len(), 1, "one report, not one event per line");
	let counted = EXPECTED.iter().flatten().count();
	assert_eq!(events[0]["dropped"], counted);
	let finished = run
		.lines()
		.into_iter()
		.filter(|l| l["event"] == "job.finished")
		.count();
	assert_eq!(finished, 1);
	// The report comes before the exit it belongs to.
	let order: Vec<String> = run
		.lines()
		.iter()
		.filter_map(|l| l["event"].as_str().map(str::to_owned))
		.filter(|n| n.starts_with("run."))
		.collect();
	assert_eq!(order, ["run.started", "run.overlay_dropped", "run.exited"]);
	// Nothing of the channel, and not the token, is in any output.
	let token = rig
		.engine
		.last_token
		.lock()
		.expect("lock")
		.clone()
		.expect("token");
	let text = format!("{}{}", run.stdout, run.stderr);
	assert!(!text.contains(&token), "the token reached the output");
}

#[test]
fn a_failing_game_still_reports_its_own_failure_not_the_menu_s() {
	let rig = built();
	rig.engine.set_run(RunScript::Fail);
	let run = rig.cli(&["--json", "run", GAME]);
	assert_eq!(run.code, 22);
	assert_eq!(dropped(&run).len(), 0);
}
