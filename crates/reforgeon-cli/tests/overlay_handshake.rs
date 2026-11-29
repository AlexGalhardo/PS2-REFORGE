//! The in-game menu handshake through the real dispatcher: the run writes the snapshot, the fake
//! runtime reports on its output, the change is stored for the game and `config get` shows it
//! after the run (EPIC-021, TASK-382).

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;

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

use fake_engine::{OverlayPlay, RunScript};
use harness::{GAME, Rig, Run};

struct Built {
	rig: Rig,
	image: std::path::PathBuf,
}

fn built() -> Built {
	let rig = Rig::new(true, false);
	let image = rig.game_image();
	assert_eq!(rig.cli(&["--json", "library", "add", &image]).code, 0);
	let build = rig.cli(&["--json", "build", GAME]);
	assert_eq!(build.code, 0, "{}", build.stderr);
	Built {
		rig,
		image: image.into(),
	}
}

fn names(run: &Run) -> Vec<String> {
	run.lines()
		.iter()
		.filter_map(|l| l["event"].as_str().map(str::to_owned))
		.collect()
}

fn token(rig: &Rig) -> String {
	rig.engine
		.last_token
		.lock()
		.expect("lock")
		.clone()
		.expect("the fake saw a token")
}

fn get(rig: &Rig, key: &str) -> (Value, String) {
	let run = rig.cli(&["--json", "config", "get", key, "--game", GAME]);
	assert_eq!(run.code, 0, "{}", run.stderr);
	let data = run.last()["data"].clone();
	(
		data["value"].clone(),
		data["source"].as_str().expect("source").to_owned(),
	)
}

#[test]
fn a_valid_change_made_in_the_menu_is_stored_for_the_game() {
	let Built { rig, image } = built();
	let before = fs::read(&image).expect("image");
	assert_eq!(
		get(&rig, "video.fps_limit"),
		(json!(0), "default".to_owned())
	);

	rig.engine.set_run(RunScript::Overlay(OverlayPlay::Ok));
	let run = rig.cli(&["--json", "run", GAME]);
	assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
	let names = names(&run);
	for expected in [
		"run.started",
		"run.exited",
		"config.changed",
		"job.finished",
	] {
		assert!(
			names.iter().any(|n| n == expected),
			"{expected} in {names:?}"
		);
	}
	assert!(
		!names.iter().any(|n| n == "run.overlay_dropped"),
		"{names:?}"
	);
	let changed = run
		.lines()
		.into_iter()
		.find(|l| l["event"] == "config.changed")
		.expect("event");
	assert_eq!(changed["keys"], json!(["video.fps_limit"]));

	// The change outlives the run, in the game's own scope.
	assert_eq!(get(&rig, "video.fps_limit"), (json!(60), "game".to_owned()));
	let other = rig.cli(&["--json", "config", "get", "video.fps_limit"]);
	assert_eq!(other.last()["data"]["source"], "default");
	let file = fs::read_to_string(rig.data().join("games").join(GAME).join("settings.toml"))
		.expect("the game's settings file");
	assert!(file.contains("fps_limit = 60"), "{file}");

	// What the run left behind and what it must not have touched.
	assert_eq!(
		fs::read(&image).expect("image"),
		before,
		"the disc image changed"
	);
	assert!(
		!rig.data()
			.join("games")
			.join(GAME)
			.join("runtime-settings.json")
			.exists()
	);
	let token = token(&rig);
	let log = fs::read_dir(rig.data().join("logs"))
		.expect("logs")
		.flatten()
		.map(|e| fs::read_to_string(e.path()).unwrap_or_default())
		.collect::<String>();
	assert!(!log.contains(&token), "the token reached a log file");
	assert!(
		!format!("{}{}", run.stdout, run.stderr).contains(&token),
		"the token reached the output"
	);
}

#[test]
fn the_human_output_of_a_run_with_menu_changes_exits_0_and_shows_no_channel_line() {
	let Built { rig, .. } = built();
	rig.engine.set_run(RunScript::Overlay(OverlayPlay::Ok));
	let run = rig.cli(&["run", GAME]);
	assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
	let text = format!("{}{}", run.stdout, run.stderr);
	assert!(!text.contains("@@reforge-overlay"), "{text}");
	assert!(!text.contains(&token(&rig)));
	assert_eq!(get(&rig, "video.fps_limit"), (json!(60), "game".to_owned()));
}

#[test]
fn a_change_for_a_game_never_reaches_another_games_file_or_the_global_config() {
	let Built { rig, .. } = built();
	rig.engine.set_run(RunScript::Overlay(OverlayPlay::Ok));
	assert_eq!(rig.cli(&["--json", "run", GAME]).code, 0);
	let config = fs::read_to_string(rig.data().join("config.toml")).unwrap_or_default();
	assert!(!config.contains("fps_limit"), "{config}");
	let games: Vec<String> = fs::read_dir(rig.data().join("games"))
		.expect("games")
		.flatten()
		.map(|e| e.file_name().to_string_lossy().into_owned())
		.collect();
	assert_eq!(games, [GAME]);
}
