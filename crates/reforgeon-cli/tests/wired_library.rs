//! The real `reforgeon` binary against a temporary data directory: identify and the library flow,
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

	fn reforgeon(&self, args: &[&str]) -> Output {
		Command::new(env!("CARGO_BIN_EXE_reforgeon"))
			.arg("--data-dir")
			.arg(self.data())
			.args(args)
			.env_remove("REFORGEON_DATA_DIR")
			.env_remove("REFORGE_DATA_DIR")
			.env_remove("REFORGEON_OFFLINE")
			.env_remove("REFORGE_OFFLINE")
			.env_remove("REFORGEON_LOG")
			.env_remove("REFORGE_LOG")
			.output()
			.expect("spawn reforgeon")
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

	let add = rig.reforgeon(&["--json", "library", "add", path_str(&image)]);
	assert_eq!(add.status.code(), Some(0), "{}", stderr(&add));
	let events = lines(&add);
	let last = events.last().expect("events");
	assert_eq!(last["event"], "job.finished");
	assert_eq!(last["result"]["outcome"], "added");
	assert_eq!(last["result"]["entry"]["game_id"], GAME);

	let listing = rig.reforgeon(&["--json", "library", "list"]);
	assert_eq!(listing.status.code(), Some(0), "{}", stderr(&listing));
	let doc = &lines(&listing)[0];
	assert_eq!(doc["ok"], true);
	assert_eq!(doc["data"]["games"][0]["game_id"], GAME);
	assert_eq!(doc["data"]["games"][0]["state"], "imported");
	assert_eq!(doc["data"]["games"][0]["region"], "NTSC-U");

	let show = rig.reforgeon(&["--json", "library", "show", GAME]);
	assert_eq!(show.status.code(), Some(0), "{}", stderr(&show));
	let doc = &lines(&show)[0];
	assert_eq!(doc["data"]["game"]["game_id"], GAME);
	assert_eq!(doc["data"]["image_present"], true);

	let human = rig.reforgeon(&["library", "list"]);
	assert_eq!(human.status.code(), Some(0));
	assert!(String::from_utf8_lossy(&human.stdout).contains(GAME));

	let refused = rig.reforgeon(&["library", "remove", GAME]);
	assert_eq!(refused.status.code(), Some(2));
	let removed = rig.reforgeon(&["--json", "library", "remove", GAME, "--yes"]);
	assert_eq!(removed.status.code(), Some(0), "{}", stderr(&removed));
	assert_eq!(lines(&removed)[0]["data"]["removed"], GAME);

	let missing = rig.reforgeon(&["--json", "library", "show", GAME]);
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

	let out = rig.reforgeon(&["--json", "identify", path_str(&image)]);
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
		let out = rig.reforgeon(&["--json", "identify", path_str(image)]);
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
fn an_empty_image_argument_is_an_unreadable_image() {
	let rig = Rig::new();
	for args in [
		&["identify", ""][..],
		&["analyze", ""],
		&["library", "add", ""],
	] {
		let mut json = vec!["--json"];
		json.extend_from_slice(args);
		let out = rig.reforgeon(&json);
		assert_eq!(out.status.code(), Some(10), "{args:?} {}", stderr(&out));
		let docs = lines(&out);
		assert_eq!(
			docs.len(),
			1,
			"{args:?} stdout holds one document: {docs:?}"
		);
		assert!(
			docs.iter().all(|d| d["event"] != "job.started"),
			"{args:?} no job started: {docs:?}"
		);
		let last = docs[0].clone();
		let error = if last["ok"] == false {
			&last["error"]
		} else {
			&last
		};
		assert_eq!(error["code"], "RF-DISC-001", "{args:?} {last}");
		assert_eq!(error["exit_code"], 10);
		assert!(
			error["message"]
				.as_str()
				.is_some_and(|m| m.contains("empty")),
			"{last}"
		);
	}
}

#[test]
fn a_directory_given_as_an_image_says_so() {
	let rig = Rig::new();
	let dir = rig.dir.path().join("a-folder");
	fs::create_dir(&dir).expect("dir");
	for args in [&["identify"][..], &["analyze"], &["library", "add"]] {
		let mut json = vec!["--json"];
		json.extend_from_slice(args);
		json.push(path_str(&dir));
		let out = rig.reforgeon(&json);
		assert_eq!(out.status.code(), Some(10), "{args:?} {}", stderr(&out));
		let docs = lines(&out);
		assert_eq!(
			docs.len(),
			1,
			"{args:?} stdout holds one document: {docs:?}"
		);
		assert!(
			docs.iter().all(|d| d["event"] != "job.started"),
			"{args:?} no job started: {docs:?}"
		);
		let last = docs[0].clone();
		let error = if last["ok"] == false {
			&last["error"]
		} else {
			&last
		};
		assert_eq!(error["code"], "RF-DISC-001", "{args:?} {last}");
		let message = error["message"].as_str().expect("message");
		assert!(message.contains("is a directory"), "{message}");
		let stdout = String::from_utf8_lossy(&out.stdout);
		let escaped = serde_json::to_string(path_str(&dir)).expect("json string");
		assert!(
			!stdout.contains(path_str(&dir)) && !stdout.contains(escaped.trim_matches('"')),
			"the directory path is not echoed on stdout"
		);
		assert!(!message.contains("permission"), "{message}");
	}
}

#[test]
fn analyze_of_an_unknown_game_id_fails_with_the_library_code() {
	let rig = Rig::new();
	let out = rig.reforgeon(&["--json", "analyze", GAME]);
	assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
	assert_eq!(lines(&out)[0]["error"]["code"], "RF-LIB-001");
}

#[test]
fn analyze_of_a_rebuilt_entry_without_an_image_exits_10_with_a_hint() {
	let rig = Rig::new();
	let image = rig.image("game.iso", &iso::game_iso());
	let add = rig.reforgeon(&["--json", "library", "add", path_str(&image)]);
	assert_eq!(add.status.code(), Some(0), "{}", stderr(&add));
	fs::write(rig.data().join("library.json"), b"garbage").expect("corrupt index");
	let _ = fs::remove_file(rig.data().join("library.json.bak"));

	let out = rig.reforgeon(&["--json", "analyze", GAME]);
	assert_eq!(out.status.code(), Some(10), "{}", stderr(&out));
	let last = lines(&out).pop().expect("events");
	assert_eq!(last["event"], "job.failed");
	assert_eq!(last["code"], "RF-LIB-008");
	let human = rig.reforgeon(&["analyze", GAME]);
	assert_eq!(human.status.code(), Some(10));
	let text = stderr(&human);
	assert!(text.contains("RF-LIB-008"), "{text}");
	assert!(text.contains("reforgeon library add"), "{text}");
}

#[test]
fn analyze_of_an_image_path_admits_it_to_the_library() {
	let rig = Rig::new();
	let image = rig.image("game.iso", &iso::game_iso());
	let before = fs::read(&image).expect("read");

	// The synthetic boot file is not an ELF, so the analysis job itself fails (RF-ELF-001, exit
	// 10); the point here is that the path was admitted first and the job ran on its game.
	let out = rig.reforgeon(&["--json", "analyze", path_str(&image)]);
	assert_eq!(out.status.code(), Some(10), "{}", stderr(&out));
	let events = lines(&out);
	assert_eq!(events[0]["event"], "job.started");
	assert_eq!(events[0]["game_id"], GAME);
	assert_eq!(events.last().expect("events")["code"], "RF-ELF-001");

	let listing = rig.reforgeon(&["--json", "library", "list"]);
	assert_eq!(lines(&listing)[0]["data"]["games"][0]["game_id"], GAME);
	assert_eq!(fs::read(&image).expect("read"), before);
}

impl Rig {
	fn reforgeon_in(&self, cwd: &Path, args: &[&str]) -> Output {
		Command::new(env!("CARGO_BIN_EXE_reforgeon"))
			.current_dir(cwd)
			.arg("--data-dir")
			.arg(self.data())
			.args(args)
			.env_remove("REFORGEON_DATA_DIR")
			.env_remove("REFORGE_DATA_DIR")
			.env_remove("REFORGEON_OFFLINE")
			.env_remove("REFORGE_OFFLINE")
			.env_remove("REFORGEON_LOG")
			.env_remove("REFORGE_LOG")
			.output()
			.expect("spawn reforgeon")
	}
}

/// SDD-050 section 4.3 and section 10 "Argument resolution": a file named like a `GameId` wins,
/// and the output says so.
#[test]
fn a_file_named_like_a_game_id_wins_and_the_output_says_so() {
	let rig = Rig::new();
	let image = rig.image("game.iso", &iso::game_iso());
	let added = rig.reforgeon(&["library", "add", path_str(&image)]);
	assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));

	let cwd = tempfile::tempdir().expect("cwd");
	fs::write(cwd.path().join(GAME), iso::game_iso()).expect("file named like the id");

	let human = rig.reforgeon_in(cwd.path(), &["analyze", GAME]);
	let note = stderr(&human);
	assert!(
		note.contains("existing file") && note.contains(GAME),
		"human mode must state the interpretation on stderr: {note}"
	);

	let json = rig.reforgeon_in(cwd.path(), &["--json", "analyze", GAME]);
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
	let plain = rig.reforgeon_in(empty.path(), &["--json", "analyze", GAME]);
	assert!(lines(&plain).iter().all(|e| e["event"] != "job.log"));
}

#[test]
fn a_non_image_file_named_like_a_game_id_is_read_as_the_file() {
	let rig = Rig::new();
	let image = rig.image("game.iso", &iso::game_iso());
	let added = rig.reforgeon(&["library", "add", path_str(&image)]);
	assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));

	let cwd = tempfile::tempdir().expect("cwd");
	fs::write(cwd.path().join(GAME), b"not a disc").expect("file");
	let expected = format!(
		"'{GAME}' was read as the existing file of that name; move the file to use the GameId"
	);

	let out = rig.reforgeon_in(cwd.path(), &["--json", "analyze", GAME]);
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

	let human = rig.reforgeon_in(cwd.path(), &["analyze", GAME]);
	let text = stderr(&human);
	assert!(text.contains(&expected), "human stderr: {text}");
	assert!(
		!text.contains(char::from(9)),
		"human stderr has a TAB: {text:?}"
	);

	// The interpretation note on a successful run carries no TAB either.
	fs::write(cwd.path().join(GAME), iso::game_iso()).expect("file");
	let ok = rig.reforgeon_in(cwd.path(), &["analyze", GAME]);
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

fn scan_folder(rig: &Rig) -> PathBuf {
	let dir = rig.dir.path().join("my games");
	fs::create_dir_all(&dir).expect("folder");
	let set = rig.reforgeon(&["config", "set", "paths.library_dirs", path_str(&dir)]);
	assert_eq!(set.status.code(), Some(0), "{}", stderr(&set));
	dir
}

fn scan_images(dir: &Path) {
	for (name, serial) in [
		("a.iso", "SLUS_216.72"),
		("b.iso", "SLUS_200.01"),
		("c.iso", "SLES_500.01"),
	] {
		fs::write(dir.join(name), iso::iso(serial, &[7u8; 4096], true)).expect("image");
	}
	fs::write(dir.join("notes.txt"), b"x").expect("file");
	fs::write(dir.join("cover.png"), b"x").expect("file");
}

#[test]
fn scan_prints_added_and_skipped_rows_and_leaves_the_folder_alone() {
	let rig = Rig::new();
	let dir = scan_folder(&rig);
	scan_images(&dir);
	let names = |d: &Path| {
		let mut v: Vec<(String, Vec<u8>)> = fs::read_dir(d)
			.expect("read")
			.map(|e| {
				let e = e.expect("entry");
				(
					e.file_name().to_string_lossy().into_owned(),
					fs::read(e.path()).expect("bytes"),
				)
			})
			.collect();
		v.sort();
		v
	};
	let before = names(&dir);

	let out = rig.reforgeon(&["library", "scan"]);
	assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
	let text = String::from_utf8_lossy(&out.stdout).into_owned();
	assert_eq!(text.matches("Added").count(), 3, "{text}");
	assert_eq!(text.matches("Skipped").count(), 2, "{text}");
	assert!(text.contains("3 added, 2 skipped, 5 examined in 1 folder(s)"));
	assert_eq!(names(&dir), before);
	// The text never repeats the folder.
	assert!(!text.contains(path_str(&dir)), "{text}");
}

#[test]
fn scan_json_is_the_documented_result_and_events_are_json_lines() {
	let rig = Rig::new();
	let dir = scan_folder(&rig);
	scan_images(&dir);
	let out = rig.reforgeon(&["--json", "library", "scan"]);
	assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
	let events = lines(&out);
	assert_eq!(events.first().expect("first")["kind"], "scan");
	let last = events.last().expect("last");
	assert_eq!(last["event"], "job.finished");
	let result = &last["result"];
	assert_eq!(result["added"].as_array().expect("added").len(), 3);
	assert_eq!(
		result["skipped"],
		serde_json::json!([
			{ "file": "cover.png", "reason": "extension", "code": null },
			{ "file": "notes.txt", "reason": "extension", "code": null },
		])
	);
	assert_eq!(result["missing_directories"], serde_json::json!([]));
	assert_eq!(result["link_directories"], serde_json::json!([]));
	assert_eq!(result["truncated"], false);
	assert_eq!(
		result["counts"],
		serde_json::json!({ "directories": 1, "examined": 5, "added": 3, "skipped": 2, "not_examined": 0 })
	);
}

#[test]
fn scan_with_no_directories_says_so_and_works_offline() {
	let rig = Rig::new();
	let out = rig.reforgeon(&["--offline", "library", "scan"]);
	assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
	let text = String::from_utf8_lossy(&out.stdout).into_owned();
	assert!(text.contains("nothing to scan"), "{text}");
	let json = rig.reforgeon(&["--offline", "--json", "library", "scan"]);
	assert_eq!(json.status.code(), Some(0));
	assert_eq!(
		lines(&json).last().expect("last")["result"]["counts"]["directories"],
		0
	);
}

#[test]
fn scan_does_not_take_the_game_flag() {
	let rig = Rig::new();
	let out = rig.reforgeon(&["library", "scan", "--game", GAME]);
	assert_eq!(out.status.code(), Some(2));
	assert!(
		stderr(&out).contains("--game is not valid"),
		"{}",
		stderr(&out)
	);
}

#[test]
fn scan_missing_directories_are_listed_and_the_output_holds_no_other_host_path() {
	let rig = Rig::new();
	let gone = rig.dir.path().join("not here");
	let set = rig.reforgeon(&["config", "set", "paths.library_dirs", path_str(&gone)]);
	assert_eq!(set.status.code(), Some(0));
	let out = rig.reforgeon(&["--json", "library", "scan"]);
	assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
	let all = String::from_utf8_lossy(&out.stdout).into_owned();
	let result = &lines(&out).last().expect("last")["result"].clone();
	assert_eq!(result["missing_directories"][0], path_str(&gone));
	// The only host path is the configured string; the data directory never appears.
	let data = serde_json::to_string(path_str(&rig.data())).expect("json");
	assert!(!all.contains(data.trim_matches('"')), "{all}");
	assert!(!stderr(&out).contains(path_str(rig.dir.path())));
}

#[cfg(unix)]
#[test]
fn scan_file_names_with_control_characters_are_escaped() {
	let rig = Rig::new();
	let dir = scan_folder(&rig);
	let name = "bad\u{1b}[2Jname.txt";
	fs::write(dir.join(name), b"x").expect("file");
	let human = rig.reforgeon(&["library", "scan"]);
	let text = String::from_utf8_lossy(&human.stdout).into_owned();
	assert!(!text.contains('\u{1b}'), "{text:?}");
	assert!(text.contains(r"\u{1b}"), "{text:?}");
	let json = rig.reforgeon(&["--json", "library", "scan"]);
	let raw = String::from_utf8_lossy(&json.stdout).into_owned();
	assert!(!raw.contains('\u{1b}'));
	assert!(raw.contains(r"\u001b"), "{raw}");
}
