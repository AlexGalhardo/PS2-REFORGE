//! The real `reforge` binary against a temporary data directory: identify and the library flow,
//! and the exit codes of unreadable images. Nothing here touches a real disc.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

#[path = "support/iso.rs"]
mod iso;

const GAME: &str = "SLUS-21672";

struct Rig {
	dir: tempfile::TempDir,
}

impl Rig {
	fn new() -> Self {
		Self {
			dir: tempfile::tempdir().expect("temp dir"),
		}
	}

	fn data(&self) -> PathBuf {
		self.dir.path().join("data")
	}

	fn image(&self, name: &str, bytes: &[u8]) -> PathBuf {
		let path = self.dir.path().join(name);
		fs::write(&path, bytes).expect("image");
		path
	}

	fn reforge(&self, args: &[&str]) -> Output {
		Command::new(env!("CARGO_BIN_EXE_reforge"))
			.arg("--data-dir")
			.arg(self.data())
			.args(args)
			.env_remove("REFORGE_DATA_DIR")
			.env_remove("REFORGE_OFFLINE")
			.env_remove("REFORGE_LOG")
			.output()
			.expect("spawn reforge")
	}
}

fn lines(out: &Output) -> Vec<Value> {
	String::from_utf8_lossy(&out.stdout)
		.lines()
		.map(|l| serde_json::from_str(l).expect("one JSON value per line"))
		.collect()
}

fn path_str(p: &Path) -> &str {
	p.to_str().expect("utf-8 temp path")
}

fn stderr(out: &Output) -> String {
	String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn add_list_show_remove_round_trip() {
	let rig = Rig::new();
	let image = rig.image("game.iso", &iso::game_iso());
	let before = fs::read(&image).expect("read");

	let add = rig.reforge(&["--json", "library", "add", path_str(&image)]);
	assert_eq!(add.status.code(), Some(0), "{}", stderr(&add));
	let events = lines(&add);
	let last = events.last().expect("events");
	assert_eq!(last["event"], "job.finished");
	assert_eq!(last["result"]["outcome"], "added");
	assert_eq!(last["result"]["entry"]["game_id"], GAME);

	let listing = rig.reforge(&["--json", "library", "list"]);
	assert_eq!(listing.status.code(), Some(0), "{}", stderr(&listing));
	let doc = &lines(&listing)[0];
	assert_eq!(doc["ok"], true);
	assert_eq!(doc["data"]["games"][0]["game_id"], GAME);
	assert_eq!(doc["data"]["games"][0]["state"], "imported");
	assert_eq!(doc["data"]["games"][0]["region"], "NTSC-U");

	let show = rig.reforge(&["--json", "library", "show", GAME]);
	assert_eq!(show.status.code(), Some(0), "{}", stderr(&show));
	let doc = &lines(&show)[0];
	assert_eq!(doc["data"]["game"]["game_id"], GAME);
	assert_eq!(doc["data"]["image_present"], true);

	let human = rig.reforge(&["library", "list"]);
	assert_eq!(human.status.code(), Some(0));
	assert!(String::from_utf8_lossy(&human.stdout).contains(GAME));

	let refused = rig.reforge(&["library", "remove", GAME]);
	assert_eq!(refused.status.code(), Some(2));
	let removed = rig.reforge(&["--json", "library", "remove", GAME, "--yes"]);
	assert_eq!(removed.status.code(), Some(0), "{}", stderr(&removed));
	assert_eq!(lines(&removed)[0]["data"]["removed"], GAME);

	let missing = rig.reforge(&["--json", "library", "show", GAME]);
	assert_eq!(missing.status.code(), Some(1));
	assert_eq!(lines(&missing)[0]["error"]["code"], "RF-LIB-001");

	assert_eq!(
		fs::read(&image).expect("read"),
		before,
		"the image is untouched"
	);
}

#[test]
fn identify_streams_one_started_and_one_finished() {
	let rig = Rig::new();
	let image = rig.image("game.iso", &iso::game_iso());
	let before = fs::read(&image).expect("read");

	let out = rig.reforge(&["--json", "identify", path_str(&image)]);
	assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
	let events = lines(&out);
	assert_eq!(events.first().expect("first")["event"], "job.started");
	let terminals = events
		.iter()
		.filter(|e| e["event"] == "job.finished" || e["event"] == "job.failed")
		.count();
	assert_eq!(terminals, 1);
	let last = events.last().expect("last");
	assert_eq!(last["event"], "job.finished");
	assert_eq!(last["result"]["game_id"], GAME);
	assert_eq!(fs::read(&image).expect("read"), before);
}

#[test]
fn unreadable_images_use_the_disc_exit_codes() {
	let rig = Rig::new();
	let not_ps2 = rig.image("plain.iso", &iso::iso("DATA.BIN", &[1u8; 64], false));
	let raw = rig.image("raw.iso", &iso::raw_dump());
	let mut cut = iso::game_iso();
	cut.truncate(16 * 2048 + 100);
	let truncated = rig.image("cut.iso", &cut);

	for (image, exit) in [(&not_ps2, 12), (&raw, 11), (&truncated, 10)] {
		let out = rig.reforge(&["--json", "identify", path_str(image)]);
		assert_eq!(out.status.code(), Some(exit), "{image:?} {}", stderr(&out));
		let events = lines(&out);
		let last = events.last().expect("events");
		assert_eq!(last["event"], "job.failed");
		assert_eq!(last["exit_code"], exit);
		assert!(
			last["code"]
				.as_str()
				.is_some_and(|c| c.starts_with("RF-DISC-")),
			"{last}"
		);
	}
	assert_eq!(fs::read(&raw).expect("read"), iso::raw_dump());
}

#[test]
fn analyze_of_an_unknown_game_id_fails_with_the_library_code() {
	let rig = Rig::new();
	let out = rig.reforge(&["--json", "analyze", GAME]);
	assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
	assert_eq!(lines(&out)[0]["error"]["code"], "RF-LIB-001");
}

#[test]
fn analyze_of_an_image_path_admits_it_to_the_library() {
	let rig = Rig::new();
	let image = rig.image("game.iso", &iso::game_iso());
	let before = fs::read(&image).expect("read");

	// The synthetic boot file is not an ELF, so the analysis job itself fails (RF-ELF-001, exit
	// 10); the point here is that the path was admitted first and the job ran on its game.
	let out = rig.reforge(&["--json", "analyze", path_str(&image)]);
	assert_eq!(out.status.code(), Some(10), "{}", stderr(&out));
	let events = lines(&out);
	assert_eq!(events[0]["event"], "job.started");
	assert_eq!(events[0]["game_id"], GAME);
	assert_eq!(events.last().expect("events")["code"], "RF-ELF-001");

	let listing = rig.reforge(&["--json", "library", "list"]);
	assert_eq!(lines(&listing)[0]["data"]["games"][0]["game_id"], GAME);
	assert_eq!(fs::read(&image).expect("read"), before);
}

impl Rig {
	fn reforge_in(&self, cwd: &Path, args: &[&str]) -> Output {
		Command::new(env!("CARGO_BIN_EXE_reforge"))
			.current_dir(cwd)
			.arg("--data-dir")
			.arg(self.data())
			.args(args)
			.env_remove("REFORGE_DATA_DIR")
			.env_remove("REFORGE_OFFLINE")
			.env_remove("REFORGE_LOG")
			.output()
			.expect("spawn reforge")
	}
}

/// SDD-050 section 4.3 and section 10 "Argument resolution": a file named like a `GameId` wins,
/// and the output says so.
#[test]
fn a_file_named_like_a_game_id_wins_and_the_output_says_so() {
	let rig = Rig::new();
	let image = rig.image("game.iso", &iso::game_iso());
	let added = rig.reforge(&["library", "add", path_str(&image)]);
	assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));

	let cwd = tempfile::tempdir().expect("cwd");
	fs::write(cwd.path().join(GAME), iso::game_iso()).expect("file named like the id");

	let human = rig.reforge_in(cwd.path(), &["analyze", GAME]);
	let note = stderr(&human);
	assert!(
		note.contains("existing file") && note.contains(GAME),
		"human mode must state the interpretation on stderr: {note}"
	);

	let json = rig.reforge_in(cwd.path(), &["--json", "analyze", GAME]);
	let events = lines(&json);
	assert_eq!(events[0]["event"], "job.started");
	let log = events
		.iter()
		.find(|e| e["event"] == "job.log")
		.expect("a job.log event states the interpretation");
	assert_eq!(log["level"], "warn");
	assert_eq!(log["source"], "reforge");
	assert_eq!(log["job_id"], events[0]["job_id"]);
	assert!(
		log["message"]
			.as_str()
			.expect("message")
			.contains("existing file")
	);

	// Without such a file the argument is a game and nothing is said.
	let empty = tempfile::tempdir().expect("cwd");
	let plain = rig.reforge_in(empty.path(), &["--json", "analyze", GAME]);
	assert!(lines(&plain).iter().all(|e| e["event"] != "job.log"));
}

#[test]
fn a_non_image_file_named_like_a_game_id_is_read_as_the_file() {
	let rig = Rig::new();
	let image = rig.image("game.iso", &iso::game_iso());
	let added = rig.reforge(&["library", "add", path_str(&image)]);
	assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));

	let cwd = tempfile::tempdir().expect("cwd");
	fs::write(cwd.path().join(GAME), b"not a disc").expect("file");
	let expected = format!(
		"'{GAME}' was read as the existing file of that name; move the file to use the GameId"
	);

	let out = rig.reforge_in(cwd.path(), &["--json", "analyze", GAME]);
	let last = lines(&out).last().expect("output").clone();
	let code = last["error"]["code"].as_str().map(str::to_owned);
	assert!(
		code.as_deref().is_some_and(|c| c.starts_with("RF-DISC-")),
		"the file, not the library game, must be read: {code:?}"
	);
	let hint = last["error"]["hint"]
		.as_str()
		.expect("hint in the error document");
	assert!(hint.contains(&expected), "JSON hint: {hint}");
	assert!(
		!hint.contains(char::from(9)),
		"JSON hint has a TAB: {hint:?}"
	);

	let human = rig.reforge_in(cwd.path(), &["analyze", GAME]);
	let text = stderr(&human);
	assert!(text.contains(&expected), "human stderr: {text}");
	assert!(
		!text.contains(char::from(9)),
		"human stderr has a TAB: {text:?}"
	);

	// The interpretation note on a successful run carries no TAB either.
	fs::write(cwd.path().join(GAME), iso::game_iso()).expect("file");
	let ok = rig.reforge_in(cwd.path(), &["analyze", GAME]);
	let ok_text = stderr(&ok);
	assert!(
		ok_text.contains("using the file as an image (rename or move the file to name the game)"),
		"exact note: {ok_text:?}"
	);
	assert!(
		!ok_text.contains(char::from(9)),
		"note has a TAB: {ok_text:?}"
	);
}
