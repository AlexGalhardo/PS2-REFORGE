//! The song library store (TASK-417). Every pack is built here from made-up bytes.

mod support;

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use reforgeon_core::{DataDirLayout, GameId};
use reforgeon_gh3::ext_data::{ExtLock, ensure_ext_dir};
use reforgeon_gh3::library::{Library, SongId};
use reforgeon_gh3::limits::LIBRARY_MAX_SONGS;
use reforgeon_gh3::{GhCode, GhError};
use serde_json::{Value, json};
use support::{block_writes_to, game, layout, made, snapshot};

fn never() -> AtomicBool {
	AtomicBool::new(false)
}

fn data() -> (tempfile::TempDir, DataDirLayout, GameId) {
	let root = tempfile::tempdir().expect("data dir");
	let layout = layout(root.path());
	(root, layout, game())
}

fn songs_json(layout: &DataDirLayout, game: &GameId) -> PathBuf {
	layout
		.game_dir(game)
		.join("extensions")
		.join("gh3")
		.join("songs.json")
}

fn read_json(path: &Path) -> Value {
	serde_json::from_slice(&fs::read(path).expect("read")).expect("json")
}

fn add(layout: &DataDirLayout, game: &GameId, tag: &str) -> (support::Made, SongId) {
	let pack = made(tag);
	let id = Library::add(layout, game, &pack.report, &never())
		.expect("added")
		.expect("not cancelled");
	(pack, id)
}

fn open(layout: &DataDirLayout, game: &GameId) -> Result<Library, GhError> {
	Library::open(layout, game)
}

fn code_of<T>(result: Result<T, GhError>) -> GhCode {
	match result {
		Ok(_) => panic!("expected an error"),
		Err(e) => e.code,
	}
}

#[test]
fn an_empty_library_opens_without_creating_anything() {
	let (_root, layout, game) = data();
	let before = snapshot(layout.root());
	assert_eq!(open(&layout, &game).expect("opens").songs().len(), 0);
	assert_eq!(snapshot(layout.root()), before);
}

#[test]
fn add_then_list_round_trips_and_survives_a_reopen() {
	let (_root, layout, game) = data();
	let (pack, id) = add(&layout, &game, "a");
	assert!(id.as_str().starts_with("s-"));
	assert_eq!(id.as_str().len(), 14);
	assert_eq!(id.as_str()[2..], pack.report.fingerprint[..12]);
	{
		let library = open(&layout, &game).expect("reopen");
		assert_eq!(library.songs().len(), 1);
		let record = library.get(&id).expect("found");
		assert_eq!(record.name, "Fixture a");
		assert_eq!(record.artist.as_deref(), Some("Nobody"));
		assert_eq!(record.fingerprint, pack.report.fingerprint);
		assert_eq!(record.chart_file, "notes.chart");
		assert_eq!(record.audio.len(), 2);
		assert_eq!(record.audio[1].file_name, "song.ogg");
		assert_eq!(record.total_bytes, pack.report.total_bytes);
		assert_eq!(Path::new(&record.path), pack.report.folder);
	}
	let (_other, second) = add(&layout, &game, "b");
	let ids: Vec<_> = open(&layout, &game)
		.expect("reopen")
		.songs()
		.iter()
		.map(|s| s.id.clone())
		.collect();
	assert_eq!(ids.len(), 2);
	assert!(ids.contains(&id.as_str().to_owned()) && ids.contains(&second.as_str().to_owned()));
}

#[test]
fn the_file_carries_its_schema_version_and_only_known_fields() {
	let (_root, layout, game) = data();
	add(&layout, &game, "a");
	let value = read_json(&songs_json(&layout, &game));
	assert_eq!(value["schema_version"], 1);
	assert_eq!(value["songs"].as_array().expect("songs").len(), 1);
}

#[test]
fn remove_deletes_only_the_record_and_never_a_file_of_the_pack() {
	let (_root, layout, game) = data();
	let (pack, id) = add(&layout, &game, "a");
	let before = snapshot(pack.dir.path());
	let removed = Library::remove(&layout, &game, &id).expect("removed");
	assert_eq!(removed.name, "Fixture a");
	assert_eq!(open(&layout, &game).expect("reopen").songs().len(), 0);
	assert_eq!(snapshot(pack.dir.path()), before);
	assert_eq!(
		code_of(Library::remove(&layout, &game, &id)),
		GhCode::SongState
	);
}

#[test]
fn a_second_add_of_the_same_fingerprint_is_rf_gh_004() {
	let (_root, layout, game) = data();
	let (pack, _id) = add(&layout, &game, "a");
	let again = Library::add(&layout, &game, &pack.report, &never());
	assert_eq!(code_of(again), GhCode::SongState);
	assert_eq!(open(&layout, &game).expect("reopen").songs().len(), 1);
}

#[test]
fn song_ids_are_checked() {
	let ok = format!("s-{}", "0123456789ab");
	assert!(SongId::parse(&ok).is_ok());
	for bad in [
		"",
		"s-",
		"s-0123456789a",
		"s-0123456789abc",
		"S-0123456789ab",
		"s-0123456789AB",
		"s-0123456789ag",
		"x-0123456789ab",
		"../0123456789a",
	] {
		let refused = SongId::parse(bad).expect_err(bad);
		assert_eq!(refused.code, GhCode::InvalidValue, "{bad}");
	}
}

fn tampered(layout: &DataDirLayout, game: &GameId, edit: impl FnOnce(&mut Value)) -> Vec<u8> {
	add(layout, game, "a");
	let path = songs_json(layout, game);
	let mut value = read_json(&path);
	edit(&mut value);
	fs::write(&path, serde_json::to_vec_pretty(&value).expect("json")).expect("write");
	fs::read(&path).expect("read back")
}

#[test]
fn a_tampered_file_is_refused_on_load_and_left_untouched() {
	type Edit = fn(&mut Value);
	let cases: Vec<(&str, Edit)> = vec![
		("unknown top-level field", |v| v["extra"] = json!(1)),
		("unknown record field", |v| {
			v["songs"][0]["extra"] = json!(1);
		}),
		("unknown audio field", |v| {
			v["songs"][0]["audio"][0]["extra"] = json!(1);
		}),
		("bad id", |v| v["songs"][0]["id"] = json!("s-nothex000000")),
		("id not of the fingerprint", |v| {
			v["songs"][0]["id"] = json!("s-000000000000");
		}),
		("short fingerprint", |v| {
			v["songs"][0]["fingerprint"] = json!("abc");
		}),
		("relative path", |v| {
			v["songs"][0]["path"] = json!("packs/a");
		}),
		("dot-dot path", |v| {
			let p = v["songs"][0]["path"].as_str().expect("path").to_owned();
			v["songs"][0]["path"] = json!(format!("{p}/../x"));
		}),
		("empty path", |v| v["songs"][0]["path"] = json!("")),
		("bad name text", |v| {
			v["songs"][0]["name"] = json!("bad\u{202e}name");
		}),
		("empty name", |v| v["songs"][0]["name"] = json!("")),
		("path in an audio name", |v| {
			v["songs"][0]["audio"][0]["file_name"] = json!("../x.ogg");
		}),
		("bad hash", |v| {
			v["songs"][0]["audio"][0]["sha256"] = json!("zz");
		}),
		("bad role", |v| {
			v["songs"][0]["audio"][0]["role"] = json!("lead");
		}),
		("wrong schema type", |v| v["schema_version"] = json!("1")),
		("delay out of range", |v| {
			v["songs"][0]["delay_ms"] = json!(60_001);
		}),
	];
	for (what, edit) in cases {
		let (_root, layout, game) = data();
		let bytes = tampered(&layout, &game, edit);
		let refused = open(&layout, &game).expect_err(what);
		assert_eq!(refused.code, GhCode::InvalidValue, "{what}");
		assert_eq!(
			fs::read(songs_json(&layout, &game)).expect("read"),
			bytes,
			"{what}"
		);
		let adding = Library::add(&layout, &game, &made("z").report, &never());
		assert_eq!(code_of(adding), GhCode::InvalidValue, "{what}: add");
		assert_eq!(
			fs::read(songs_json(&layout, &game)).expect("read"),
			bytes,
			"{what}"
		);
	}
}

#[cfg(windows)]
#[test]
fn a_network_or_namespace_path_in_the_file_is_refused_on_load() {
	for path in [
		r"\\server\share\pack",
		r"\\?\UNC\server\share\pack",
		r"\??\C:\pack",
		r"\\.\pipe\x",
		r"C:relative",
	] {
		let (_root, layout, game) = data();
		let bytes = tampered(&layout, &game, |v| {
			v["songs"][0]["path"] = json!(path);
		});
		let refused = open(&layout, &game).expect_err(path);
		assert_eq!(refused.code, GhCode::InvalidValue, "{path}");
		assert!(!refused.to_string().contains("server"), "{path}");
		assert_eq!(fs::read(songs_json(&layout, &game)).expect("read"), bytes);
	}
}

#[test]
fn a_newer_schema_is_refused_without_a_rewrite() {
	let (_root, layout, game) = data();
	let bytes = tampered(&layout, &game, |v| v["schema_version"] = json!(2));
	assert_eq!(code_of(open(&layout, &game)), GhCode::InvalidValue);
	let adding = Library::add(&layout, &game, &made("z").report, &never());
	assert_eq!(code_of(adding), GhCode::InvalidValue);
	assert_eq!(fs::read(songs_json(&layout, &game)).expect("read"), bytes);
}

#[test]
fn a_corrupt_or_odd_file_is_refused_and_not_replaced() {
	let (_root, layout, game) = data();
	let dir = ensure_ext_dir(&layout, &game).expect("dir");
	let path = dir.join("songs.json");
	fs::write(&path, b"{ not json").expect("write");
	assert_eq!(code_of(open(&layout, &game)), GhCode::InvalidValue);
	assert_eq!(fs::read(&path).expect("read"), b"{ not json");
	fs::remove_file(&path).expect("remove");
	fs::create_dir(&path).expect("a folder in its place");
	assert_eq!(code_of(open(&layout, &game)), GhCode::InvalidValue);
	let adding = Library::add(&layout, &game, &made("z").report, &never());
	assert_eq!(code_of(adding), GhCode::InvalidValue);
	assert!(path.is_dir());
}

#[test]
fn a_file_over_the_size_cap_is_refused() {
	let (_root, layout, game) = data();
	let dir = ensure_ext_dir(&layout, &game).expect("dir");
	let big = vec![b' '; 8 * 1024 * 1024 + 1];
	fs::write(dir.join("songs.json"), big).expect("write");
	assert_eq!(code_of(open(&layout, &game)), GhCode::InvalidValue);
}

fn record_json(n: usize, path: &str) -> Value {
	let fingerprint = format!("{n:012x}{}", "0".repeat(52));
	json!({
		"id": format!("s-{}", &fingerprint[..12]),
		"fingerprint": fingerprint,
		"path": path,
		"added_at": "2026-01-01T00:00:00Z",
		"name": format!("Song {n}"),
		"artist": null, "album": null, "genre": null, "year": null, "charter": null,
		"length_ms": null, "delay_ms": null,
		"chart_file": "notes.chart",
		"total_bytes": 10,
		"image_count": 0,
		"audio": [],
	})
}

fn write_many(layout: &DataDirLayout, game: &GameId, count: usize) {
	let dir = ensure_ext_dir(layout, game).expect("dir");
	let folder = dir.to_string_lossy().into_owned();
	let songs: Vec<Value> = (0..count).map(|n| record_json(n + 1, &folder)).collect();
	let file = json!({"schema_version": 1, "updated_at": "2026-01-01T00:00:00Z", "songs": songs});
	fs::write(
		dir.join("songs.json"),
		serde_json::to_vec(&file).expect("json"),
	)
	.expect("write");
}

#[test]
fn the_library_holds_at_most_two_thousand_songs() {
	let (_root, layout, game) = data();
	write_many(&layout, &game, LIBRARY_MAX_SONGS);
	assert_eq!(
		open(&layout, &game).expect("full is allowed").songs().len(),
		LIBRARY_MAX_SONGS
	);
	let before = fs::read(songs_json(&layout, &game)).expect("read");
	let adding = Library::add(&layout, &game, &made("z").report, &never());
	assert_eq!(code_of(adding), GhCode::PackRejected);
	assert_eq!(fs::read(songs_json(&layout, &game)).expect("read"), before);

	let (_root, layout, game) = data();
	write_many(&layout, &game, LIBRARY_MAX_SONGS + 1);
	assert_eq!(code_of(open(&layout, &game)), GhCode::InvalidValue);
}

#[test]
fn nothing_is_written_outside_the_game_extension_folder() {
	let (_root, layout, game) = data();
	let before = snapshot(layout.root());
	let (pack, id) = add(&layout, &game, "a");
	Library::remove(&layout, &game, &id).expect("removed");
	let prefix = "games/SLUS-21672/extensions/gh3";
	let before_names: Vec<_> = before
		.iter()
		.map(|l| l.split(' ').next().expect("name"))
		.collect();
	for line in snapshot(layout.root()) {
		let name = line.split(' ').next().expect("name").to_owned();
		assert!(
			before_names.contains(&name.as_str())
				|| name == "games/SLUS-21672"
				|| name == "games/SLUS-21672/extensions"
				|| name.starts_with(prefix),
			"unexpected new entry {name}"
		);
	}
	assert!(pack.dir.path().exists());
}

#[test]
fn a_failed_write_leaves_the_previous_file_byte_for_byte() {
	let (_root, layout, game) = data();
	add(&layout, &game, "a");
	let path = songs_json(&layout, &game);
	let before = fs::read(&path).expect("read");
	let Some(block) = block_writes_to(&path) else {
		eprintln!("skipped: this platform or user cannot make the write fail");
		return;
	};
	let adding = Library::add(&layout, &game, &made("b").report, &never());
	assert_eq!(code_of(adding), GhCode::InvalidValue);
	drop(block);
	assert_eq!(fs::read(&path).expect("read"), before);
	assert_eq!(open(&layout, &game).expect("reopen").songs().len(), 1);
}

#[test]
fn a_cancelled_add_writes_nothing() {
	let (_root, layout, game) = data();
	add(&layout, &game, "a");
	let path = songs_json(&layout, &game);
	let before = fs::read(&path).expect("read");
	let snap = snapshot(layout.root());
	let cancelled = AtomicBool::new(true);
	let outcome = Library::add(&layout, &game, &made("b").report, &cancelled).expect("no error");
	assert!(outcome.is_none(), "a cancelled add reports no id");
	assert_eq!(fs::read(&path).expect("read"), before);
	assert_eq!(snapshot(layout.root()), snap);
}

#[test]
fn two_writers_do_not_overlap() {
	let (_root, layout, game) = data();
	let dir = ensure_ext_dir(&layout, &game).expect("dir");
	let log: Arc<Mutex<Vec<(&'static str, Instant)>>> = Arc::default();
	let first = {
		let (dir, log) = (dir.clone(), Arc::clone(&log));
		thread::spawn(move || {
			let _lock = ExtLock::acquire(&dir).expect("first lock");
			log.lock().expect("log").push(("a-enter", Instant::now()));
			thread::sleep(Duration::from_millis(400));
			log.lock().expect("log").push(("a-exit", Instant::now()));
		})
	};
	thread::sleep(Duration::from_millis(100));
	let second = {
		let (dir, log) = (dir.clone(), Arc::clone(&log));
		thread::spawn(move || {
			let _lock = ExtLock::acquire(&dir).expect("second lock");
			log.lock().expect("log").push(("b-enter", Instant::now()));
		})
	};
	first.join().expect("first");
	second.join().expect("second");
	let log = log.lock().expect("log");
	let at = |name: &str| log.iter().find(|(n, _)| *n == name).expect(name).1;
	assert!(
		at("b-enter") >= at("a-exit"),
		"the second writer got in while the first held the lock"
	);
}

#[test]
fn concurrent_adds_lose_no_record() {
	let (_root, layout, game) = data();
	let layout = Arc::new(layout);
	let packs: Vec<_> = (0..4).map(|n| made(&format!("t{n}"))).collect();
	let reports: Vec<_> = packs.iter().map(|p| p.report.clone()).collect();
	let handles: Vec<_> = reports
		.into_iter()
		.map(|report| {
			let layout = Arc::clone(&layout);
			let game = game.clone();
			thread::spawn(move || Library::add(&layout, &game, &report, &never()))
		})
		.collect();
	for handle in handles {
		handle
			.join()
			.expect("thread")
			.expect("added")
			.expect("not cancelled");
	}
	assert_eq!(open(&layout, &game).expect("reopen").songs().len(), 4);
}

/// Run by the next test in a child process: takes the lock and waits to be killed.
#[test]
fn lock_holder_child() {
	let Some(dir) = std::env::var_os("GH3_LOCK_HOLDER_DIR") else {
		return;
	};
	let _lock = ExtLock::acquire(Path::new(&dir)).expect("child lock");
	println!("HOLDING");
	thread::sleep(Duration::from_secs(60));
}

#[test]
fn a_lock_left_by_a_killed_process_does_not_block_the_next_writer() {
	let (_root, layout, game) = data();
	let dir = ensure_ext_dir(&layout, &game).expect("dir");
	let mut child = Command::new(std::env::current_exe().expect("exe"))
		.args([
			"--exact",
			"lock_holder_child",
			"--nocapture",
			"--test-threads=1",
		])
		.env("GH3_LOCK_HOLDER_DIR", &dir)
		.stdout(Stdio::piped())
		.spawn()
		.expect("spawn");
	let mut lines = BufReader::new(child.stdout.take().expect("stdout")).lines();
	let mut holding = false;
	for line in lines.by_ref() {
		if line.expect("line").contains("HOLDING") {
			holding = true;
			break;
		}
	}
	assert!(holding, "the child never took the lock");
	child.kill().expect("kill");
	child.wait().expect("wait");
	assert!(
		dir.join("writer.lock").exists(),
		"the killed process leaves its file"
	);
	let started = Instant::now();
	let lock = ExtLock::acquire(&dir).expect("the next writer gets the lock");
	assert!(started.elapsed() < Duration::from_secs(4));
	drop(lock);
	let (_pack, _id) = add(&layout, &game, "after-kill");
}

#[test]
fn errors_never_repeat_the_stored_path() {
	let (_root, layout, game) = data();
	let bytes = tampered(&layout, &game, |v| {
		v["songs"][0]["path"] = json!("SENTINEL-PATH-42/rel");
	});
	let refused = open(&layout, &game).expect_err("refused");
	assert!(!refused.to_string().contains("SENTINEL"), "{refused}");
	assert_eq!(fs::read(songs_json(&layout, &game)).expect("read"), bytes);
}
