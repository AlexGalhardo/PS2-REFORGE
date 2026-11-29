//! The command line (TASK-419). Commands run in the process with an injected environment and
//! writers; a few tests start the real program with an explicit, new data folder. Every pack
//! is made here from made-up bytes.

mod support;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::sync::atomic::AtomicBool;

use proptest::prelude::*;
use reforgeon_core::{DataDirLayout, GameId};
use reforgeon_gh3::cli::{self, Command, UsageError, parse, sanitize, sanitize_lines};
use serde_json::Value;
use support::{
	GAME, entry, layout, put, report_json, snapshot, write_library, write_pack, write_report,
};

const BUILD: &str = "bld-20260101T000000Z-aaaaaaaa";

struct Out {
	code: i32,
	stdout: String,
	stderr: String,
}

fn os(args: &[&str]) -> Vec<OsString> {
	args.iter().map(OsString::from).collect()
}

/// Runs the command in the process. The environment is empty, so no variable can choose a
/// data folder, and every call names its own.
fn run_args(args: &[OsString]) -> Out {
	let (mut out, mut err) = (Vec::new(), Vec::new());
	let code = cli::run(args, &|_| None, &mut out, &mut err, &AtomicBool::new(false));
	Out {
		code,
		stdout: String::from_utf8(out).expect("stdout is text"),
		stderr: String::from_utf8(err).expect("stderr is text"),
	}
}

fn run_in(data: &Path, args: &[&str]) -> Out {
	let mut all = os(args);
	all.push(OsString::from("--data-dir"));
	all.push(data.as_os_str().to_owned());
	run_args(&all)
}

struct Data {
	root: tempfile::TempDir,
}

impl Data {
	fn path(&self) -> &Path {
		self.root.path()
	}
	fn layout(&self) -> DataDirLayout {
		layout(self.path())
	}
}

/// A data folder where the game's latest report says `level`.
fn data_at(level: &str) -> Data {
	let root = tempfile::tempdir().expect("data dir");
	let layout = layout(root.path());
	write_library(&layout, vec![entry(GAME, Some(BUILD))]);
	let game = GameId::new(GAME).expect("id");
	write_report(
		&layout,
		&game,
		BUILD,
		report_json(GAME, BUILD, level).as_bytes(),
	);
	Data { root }
}

fn offered() -> Data {
	data_at("C6")
}

fn song(root: &Path, name: &str, tag: &str) {
	let dir = root.join(name);
	write_pack(&dir);
	put(
		&dir,
		"song.ini",
		format!("[song]\nname = Fixture {tag}\nartist = Nobody\n").as_bytes(),
	);
	put(&dir, "song.ogg", format!("OggS\x00\x02{tag}").as_bytes());
}

fn songs_json(data: &Data) -> PathBuf {
	data.layout()
		.game_dir(&GameId::new(GAME).expect("id"))
		.join("extensions")
		.join("gh3")
		.join("songs.json")
}

fn golden(name: &str, actual: &str) {
	let path = Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("tests")
		.join("golden")
		.join(name);
	if std::env::var_os("GH3_BLESS_GOLDEN").is_some() {
		assert!(
			std::env::var_os("CI").is_none(),
			"the goldens are never blessed under CI"
		);
		fs::create_dir_all(path.parent().expect("dir")).expect("dir");
		fs::write(&path, actual).expect("bless");
	}
	let expected = fs::read_to_string(&path)
		.unwrap_or_else(|_| panic!("golden file {name} is missing; run with GH3_BLESS_GOLDEN=1"));
	assert_eq!(actual, expected.replace("\r\n", "\n"), "golden {name}");
}

fn normalised(mut value: Value) -> String {
	fn walk(value: &mut Value) {
		match value {
			Value::Object(map) => {
				for (key, v) in map.iter_mut() {
					if key == "added_at" {
						*v = Value::String("<time>".to_owned());
					} else {
						walk(v);
					}
				}
			}
			Value::Array(items) => items.iter_mut().for_each(walk),
			_ => {}
		}
	}
	walk(&mut value);
	serde_json::to_string_pretty(&value).expect("json") + "\n"
}

// ---- The parser, without running anything ----

#[test]
fn the_parser_accepts_the_commands_of_the_plan() {
	let p = |args: &[&str]| parse(&os(args)).expect("parses");
	assert_eq!(
		p(&["status", GAME]).command,
		Command::Status { game: GAME.into() }
	);
	assert_eq!(p(&["notice", "show"]).command, Command::NoticeShow);
	assert_eq!(
		p(&["notice", "accept", GAME]).command,
		Command::NoticeAccept { game: GAME.into() }
	);
	assert_eq!(
		p(&["songs", "add", GAME, "dir", "--accept-notice"]).command,
		Command::SongsAdd {
			game: GAME.into(),
			folder: "dir".into(),
			accept_notice: true
		}
	);
	assert_eq!(
		p(&["songs", "list", GAME]).command,
		Command::SongsList { game: GAME.into() }
	);
	assert_eq!(
		p(&["songs", "show", GAME, "s-0123456789ab"]).command,
		Command::SongsShow {
			game: GAME.into(),
			id: "s-0123456789ab".into()
		}
	);
	assert_eq!(
		p(&["songs", "remove", GAME, "s-0123456789ab", "--yes"]).command,
		Command::SongsRemove {
			game: GAME.into(),
			id: "s-0123456789ab".into()
		}
	);
	assert_eq!(
		p(&["mod", "build", GAME, "--song", "a", "--song=b"]).command,
		Command::ModBuild {
			game: GAME.into(),
			songs: vec!["a".into(), "b".into()]
		}
	);
	let global = p(&["--json", "status", "--data-dir=x", GAME]);
	assert!(global.json);
	assert_eq!(global.data_dir, Some("x".into()));
	assert_eq!(p(&["--help"]).command, Command::Help);
	assert_eq!(p(&["--version"]).command, Command::Version);
}

#[test]
fn the_parser_refuses_everything_else_with_a_fixed_reason() {
	let cases: &[(&[&str], UsageError)] = &[
		(&[], UsageError::NoCommand),
		(&["--json"], UsageError::NoCommand),
		(&["bogus"], UsageError::UnknownCommand),
		(&["songs"], UsageError::UnknownCommand),
		(&["songs", "bogus", GAME], UsageError::UnknownCommand),
		(&["latency", "get", GAME], UsageError::UnknownCommand),
		(&["status", GAME, "--bogus"], UsageError::UnknownOption),
		(&["status", GAME, "-x"], UsageError::UnknownOption),
		(
			&["status", GAME, "--json", "--json"],
			UsageError::RepeatedOption,
		),
		(
			&["status", GAME, "--data-dir", "a", "--data-dir", "b"],
			UsageError::RepeatedOption,
		),
		(&["status", GAME, "--data-dir"], UsageError::MissingValue),
		(
			&["status", GAME, "--data-dir", "--json"],
			UsageError::MissingValue,
		),
		(&["status", GAME, "--data-dir="], UsageError::EmptyValue),
		(&["status", GAME, "--data-dir", ""], UsageError::EmptyValue),
		(&["status", GAME, "--json=1"], UsageError::FlagWithValue),
		(&["status"], UsageError::MissingArgument),
		(&["status", GAME, "extra"], UsageError::ExtraArgument),
		(&["status", ""], UsageError::EmptyValue),
		(&["songs", "add", GAME], UsageError::MissingArgument),
		(&["songs", "add", GAME, ""], UsageError::EmptyValue),
		(&["songs", "add", GAME, "a", "b"], UsageError::ExtraArgument),
		(&["notice", "show", GAME], UsageError::ExtraArgument),
		(
			&["status", GAME, "--accept-notice"],
			UsageError::OptionNotForCommand,
		),
		(
			&["songs", "list", GAME, "--yes"],
			UsageError::OptionNotForCommand,
		),
		(
			&["songs", "list", GAME, "--song", "a"],
			UsageError::OptionNotForCommand,
		),
		(
			&["songs", "remove", GAME, "s-0123456789ab"],
			UsageError::NeedsYes,
		),
		(&["mod", "build", GAME, "--song"], UsageError::MissingValue),
		(
			&["mod", "build", GAME, "--song", ""],
			UsageError::EmptyValue,
		),
	];
	for (args, expected) in cases {
		assert_eq!(
			parse(&os(args)).expect_err(&args.join(" ")),
			*expected,
			"{args:?}"
		);
	}
	let many: Vec<String> = (0..2_001)
		.flat_map(|n| ["--song".to_owned(), format!("s{n}")])
		.collect();
	let mut args = os(&["mod", "build", GAME]);
	args.extend(many.iter().map(OsString::from));
	assert_eq!(
		parse(&args).expect_err("too many"),
		UsageError::TooManySongs
	);
}

#[test]
fn a_double_dash_makes_everything_after_it_positional() {
	let parsed = parse(&os(&["songs", "add", GAME, "--", "--json"])).expect("parses");
	assert!(!parsed.json);
	assert_eq!(
		parsed.command,
		Command::SongsAdd {
			game: GAME.into(),
			folder: "--json".into(),
			accept_notice: false
		}
	);
	assert_eq!(
		parse(&os(&["status", GAME, "--", "--json"])).expect_err("extra"),
		UsageError::ExtraArgument
	);
}

#[cfg(unix)]
fn not_unicode() -> OsString {
	use std::os::unix::ffi::OsStringExt;
	OsString::from_vec(vec![b'f', 0xFF, 0xFE])
}

#[cfg(windows)]
fn not_unicode() -> OsString {
	use std::os::windows::ffi::OsStringExt;
	OsString::from_wide(&[0x66, 0xD800, 0x67])
}

#[test]
fn arguments_that_are_not_unicode_never_panic_and_the_folder_stays_an_os_string() {
	let odd = not_unicode();
	let mut args = os(&["songs", "add", GAME]);
	args.push(odd.clone());
	let parsed = parse(&args).expect("a folder may be any OsString");
	assert_eq!(
		parsed.command,
		Command::SongsAdd {
			game: GAME.into(),
			folder: odd.clone(),
			accept_notice: false
		}
	);
	for words in [
		vec![odd.clone()],
		vec![OsString::from("status"), odd.clone()],
		vec![OsString::from("songs"), odd.clone(), OsString::from(GAME)],
		vec![
			OsString::from("songs"),
			OsString::from("show"),
			OsString::from(GAME),
			odd.clone(),
		],
		vec![
			OsString::from("mod"),
			OsString::from("build"),
			OsString::from(GAME),
			OsString::from("--song"),
			odd.clone(),
		],
	] {
		assert!(parse(&words).is_err());
	}
	let mut with_dir = os(&["status", GAME, "--data-dir"]);
	with_dir.push(odd);
	assert!(
		parse(&with_dir)
			.expect("a data folder may be any OsString")
			.data_dir
			.is_some()
	);
}

fn token() -> impl Strategy<Value = OsString> {
	prop_oneof![
		proptest::sample::select(vec![
			"status",
			"notice",
			"show",
			"accept",
			"songs",
			"add",
			"list",
			"remove",
			"mod",
			"build",
			"latency",
			"--json",
			"--data-dir",
			"--song",
			"--yes",
			"--accept-notice",
			"--",
			"--help",
			"--version",
			"-",
			"-x",
			"--data-dir=",
			GAME,
			"s-0123456789ab",
			"",
		])
		.prop_map(OsString::from),
		"\\PC{0,12}".prop_map(OsString::from),
		proptest::collection::vec(any::<u8>(), 0..8).prop_map(|bytes| {
			#[cfg(unix)]
			{
				use std::os::unix::ffi::OsStringExt;
				OsString::from_vec(bytes)
			}
			#[cfg(windows)]
			{
				use std::os::windows::ffi::OsStringExt;
				let wide: Vec<u16> = bytes.iter().map(|b| u16::from(*b) | 0xD800).collect();
				OsString::from_wide(&wide)
			}
		}),
	]
}

proptest! {
	#![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

	#[test]
	fn random_arguments_never_panic_and_only_the_documented_exit_codes_come_out(
		args in proptest::collection::vec(token(), 0..7)
	) {
		let _ = parse(&args);
		// Run with an empty, new data folder: the gate stops every command that would write
		// a song, and the commands that may write do so inside this folder only.
		let data = tempfile::tempdir().expect("data dir");
		let mut all = args;
		all.push(OsString::from("--data-dir"));
		all.push(data.path().as_os_str().to_owned());
		let result = run_args(&all);
		prop_assert!(matches!(result.code, 0 | 1 | 2 | 40), "exit {}", result.code);
		if result.code != 0 {
			prop_assert!(result.stderr.contains("RF-GH-"), "{}", result.stderr);
		}
	}
}

// ---- Output rules ----

#[test]
fn text_is_cleaned_of_control_and_bidirectional_characters() {
	let hostile = "a\u{0}b\u{7}c\u{1b}[31md\u{202E}e\u{2066}f\u{200F}g\u{FEFF}h\r\ni\tj\u{85}k";
	assert_eq!(sanitize(hostile), "abc[31mdefghijk");
	assert_eq!(
		sanitize_lines("one\u{202E}\ntwo\u{7}\nthree"),
		"one\ntwo\nthree"
	);
	assert_eq!(sanitize("plain \u{1D11E} text"), "plain \u{1D11E} text");
}

/// No stdout or stderr of any command holds a control character other than the line break,
/// a bidirectional character, or the text of a hostile argument.
fn assert_clean(out: &Out, hostile: &[&str]) {
	for stream in [&out.stdout, &out.stderr] {
		for c in stream.chars() {
			assert!(
				c == '\n' || !c.is_control(),
				"control character {c:?} in {stream:?}"
			);
			assert!(
				!matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}'),
				"bidirectional character in {stream:?}"
			);
		}
		for h in hostile {
			assert!(!stream.contains(h), "{h:?} echoed in {stream:?}");
		}
	}
}

#[test]
fn hostile_arguments_are_never_echoed_and_never_panic() {
	let data = offered();
	let hostile = "SENT\u{1b}[2J\u{202E}INEL";
	let odd = not_unicode();
	for args in [
		vec![OsString::from("status"), OsString::from(hostile)],
		vec![
			OsString::from("songs"),
			OsString::from("show"),
			OsString::from(GAME),
			OsString::from(hostile),
		],
		vec![
			OsString::from("songs"),
			OsString::from("remove"),
			OsString::from(GAME),
			OsString::from(hostile),
			OsString::from("--yes"),
		],
		vec![
			OsString::from("mod"),
			OsString::from("build"),
			OsString::from(GAME),
			OsString::from("--song"),
			OsString::from(hostile),
		],
		vec![OsString::from(hostile)],
		vec![
			OsString::from("songs"),
			OsString::from("add"),
			OsString::from(hostile),
			OsString::from("x"),
		],
		vec![
			OsString::from("songs"),
			OsString::from("add"),
			OsString::from(GAME),
			odd.clone(),
		],
		vec![OsString::from("--bogus"), OsString::from(hostile)],
	] {
		for json in [false, true] {
			let mut all = args.clone();
			if json {
				all.push(OsString::from("--json"));
			}
			all.push(OsString::from("--data-dir"));
			all.push(data.path().as_os_str().to_owned());
			let out = run_args(&all);
			assert!(
				out.code == 1 || out.code == 2,
				"{args:?}: exit {}",
				out.code
			);
			assert!(out.stderr.contains("RF-GH-"), "{args:?}: {}", out.stderr);
			assert_clean(&out, &["SENT", "INEL", "[2J"]);
			assert!(!out.stderr.contains('\u{FFFD}'));
			if json {
				for line in out.stderr.lines() {
					let value: Value =
						serde_json::from_str(line).expect("one JSON object per line");
					assert!(
						value["error"]["code"]
							.as_str()
							.expect("code")
							.starts_with("RF-GH-")
					);
				}
				for line in out.stdout.lines() {
					let event: Value =
						serde_json::from_str(line).expect("stdout holds events only");
					assert!(
						event["event"]
							.as_str()
							.is_some_and(|e| e.starts_with("import."))
					);
				}
			}
		}
	}
}

// ---- Commands ----

#[test]
fn status_reports_the_gate_the_notice_and_the_library() {
	let data = data_at("C3");
	let human = run_in(data.path(), &["status", GAME]);
	assert_eq!(human.code, 0, "{}", human.stderr);
	golden("status.txt", &human.stdout);
	let json = run_in(data.path(), &["status", GAME, "--json"]);
	assert_eq!(json.code, 0);
	assert_eq!(json.stderr, "");
	golden(
		"status.json",
		&normalised(serde_json::from_str(&json.stdout).expect("one JSON object")),
	);
	assert_eq!(json.stdout.lines().count(), 1, "one object");

	let other = run_in(data.path(), &["status", "SLUS-20000", "--json"]);
	assert_eq!(other.code, 0);
	let value: Value = serde_json::from_str(&other.stdout).expect("json");
	assert_eq!(value["supported"], false);
	assert_eq!(value["gate"]["state"], "unsupported");
	assert!(value["library"].is_null() && value["notice"].is_null());

	let bad = run_in(data.path(), &["status", "not-a-game"]);
	assert_eq!(bad.code, 2);
	assert!(bad.stderr.contains("RF-GH-007"));
}

#[test]
fn notice_show_prints_the_notice_without_any_data_folder() {
	let human = run_args(&os(&["notice", "show"]));
	assert_eq!(human.code, 0, "{}", human.stderr);
	golden("notice_show.txt", &human.stdout);
	assert!(human.stdout.contains("not affiliated"));
	let json = run_args(&os(&["notice", "show", "--json"]));
	assert_eq!(json.code, 0);
	golden(
		"notice_show.json",
		&normalised(serde_json::from_str(&json.stdout).expect("json")),
	);
}

#[test]
fn songs_add_is_stopped_by_the_gate_before_anything_is_read_or_written() {
	let data = data_at("C3");
	let snap = snapshot(data.path());
	for extra in [&[][..], &["--accept-notice"][..]] {
		let mut args = vec!["songs", "add", GAME, "this-folder-does-not-exist"];
		args.extend_from_slice(extra);
		let out = run_in(data.path(), &args);
		assert_eq!(out.code, 1);
		assert!(out.stderr.contains("RF-GH-002"), "{}", out.stderr);
		assert!(
			out.stderr.contains("C3"),
			"the reason names the level: {}",
			out.stderr
		);
		assert_eq!(out.stdout, "");
		assert_eq!(
			snapshot(data.path()),
			snap,
			"nothing was written, not even the notice"
		);
	}
	assert!(!songs_json(&data).exists());

	let unsupported = run_in(
		data.path(),
		&["songs", "add", "SLUS-20000", "x", "--accept-notice"],
	);
	assert_eq!(unsupported.code, 1);
	assert!(unsupported.stderr.contains("RF-GH-001"));
	assert_eq!(snapshot(data.path()), snap);
	// Every command that changes the library is behind the gate.
	for args in [
		vec!["songs", "remove", GAME, "s-0123456789ab", "--yes"],
		vec!["mod", "build", GAME],
	] {
		let out = run_in(data.path(), &args);
		assert_eq!(
			(out.code, out.stderr.contains("RF-GH-002")),
			(1, true),
			"{args:?}"
		);
	}
	assert_eq!(snapshot(data.path()), snap);
}

#[test]
fn songs_add_needs_the_notice_and_accepts_it_only_when_asked() {
	let data = offered();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a", "one");
	song(folder.path(), "b", "two");
	let typed = folder.path().to_string_lossy().into_owned();
	let refused = run_in(data.path(), &["songs", "add", GAME, &typed]);
	assert_eq!(refused.code, 1);
	assert!(refused.stderr.contains("RF-GH-005"), "{}", refused.stderr);
	assert!(!songs_json(&data).exists());

	let added = run_in(
		data.path(),
		&["songs", "add", GAME, &typed, "--accept-notice"],
	);
	assert_eq!(added.code, 0, "{}", added.stderr);
	assert!(
		added.stdout.contains("imported 2 song(s), 0 not imported"),
		"{}",
		added.stdout
	);
	assert!(
		added.stderr.contains("not affiliated"),
		"the notice is printed first"
	);
	assert!(!added.stdout.contains(&typed) && !added.stderr.contains(&typed));
	let again = run_in(data.path(), &["songs", "add", GAME, &typed]);
	assert_eq!(again.code, 0, "{}", again.stderr);
	assert!(
		again.stdout.contains("0 song(s), 2 not imported"),
		"{}",
		again.stdout
	);
	assert!(
		again
			.stdout
			.contains("song folder #1: not imported (RF-GH-004)")
	);
	assert!(
		!again.stderr.contains("not affiliated"),
		"no notice once it is accepted"
	);
}

#[test]
fn songs_add_json_is_events_only_and_rejected_songs_use_position_and_code() {
	let data = offered();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a", "one");
	fs::create_dir(folder.path().join("b-broken")).expect("folder");
	song(folder.path(), "c", "three");
	let typed = folder.path().to_string_lossy().into_owned();
	let out = run_in(data.path(), &["notice", "accept", GAME]);
	assert_eq!(out.code, 0, "{}", out.stderr);
	let out = run_in(data.path(), &["songs", "add", GAME, &typed, "--json"]);
	assert_eq!(out.code, 0, "{}", out.stderr);
	let events: Vec<Value> = out
		.stdout
		.lines()
		.map(|l| serde_json::from_str(l).expect("every stdout line is one JSON object"))
		.collect();
	assert_eq!(events.first().expect("first")["event"], "import.started");
	let last = events.last().expect("last");
	assert_eq!(last["event"], "import.finished");
	assert_eq!(last["songs"], 2);
	assert_eq!(last["rejected"][0]["position"], 2);
	assert_eq!(last["rejected"][0]["code"], "RF-GH-003");
	assert!(!out.stdout.contains(&typed));
	assert_eq!(out.stderr, "");
	assert_clean(&out, &["b-broken"]);
}

#[test]
fn songs_list_and_show_work_from_the_library() {
	let data = offered();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a", "one");
	song(folder.path(), "b", "two");
	let typed = folder.path().to_string_lossy().into_owned();
	assert_eq!(
		run_in(
			data.path(),
			&["songs", "add", GAME, &typed, "--accept-notice"]
		)
		.code,
		0
	);

	let human = run_in(data.path(), &["songs", "list", GAME]);
	assert_eq!(human.code, 0, "{}", human.stderr);
	golden("songs_list.txt", &human.stdout);
	let json = run_in(data.path(), &["songs", "list", GAME, "--json"]);
	let value: Value = serde_json::from_str(&json.stdout).expect("json");
	golden("songs_list.json", &normalised(value.clone()));
	for out in [&human, &json] {
		assert!(!out.stdout.contains(&typed), "the list shows no folder");
		assert!(
			!out.stdout
				.contains(&data.path().to_string_lossy().into_owned())
		);
	}

	let id = value["songs"][0]["id"].as_str().expect("id").to_owned();
	let shown = run_in(data.path(), &["songs", "show", GAME, &id]);
	assert_eq!(shown.code, 0, "{}", shown.stderr);
	assert!(shown.stdout.contains("status: ok"));
	assert!(
		shown.stdout.contains("folder: "),
		"show may print the stored folder"
	);
	let shown_json = run_in(data.path(), &["songs", "show", GAME, &id, "--json"]);
	let v: Value = serde_json::from_str(&shown_json.stdout).expect("json");
	assert_eq!(
		(v["status"].as_str(), v["id"].as_str()),
		(Some("ok"), Some(id.as_str()))
	);

	let missing = run_in(data.path(), &["songs", "show", GAME, "s-ffffffffffff"]);
	assert_eq!(missing.code, 1);
	assert!(missing.stderr.contains("RF-GH-004"));
	let bad = run_in(data.path(), &["songs", "show", GAME, "bogus"]);
	assert_eq!(bad.code, 2);
	assert!(bad.stderr.contains("RF-GH-007"));
	let other = run_in(data.path(), &["songs", "list", "SLUS-20000"]);
	assert_eq!(other.code, 1);
	assert!(other.stderr.contains("RF-GH-001"));
}

#[test]
fn songs_show_checks_the_pack_again_and_refuses_a_changed_one() {
	let data = offered();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a", "one");
	let typed = folder.path().to_string_lossy().into_owned();
	run_in(
		data.path(),
		&["songs", "add", GAME, &typed, "--accept-notice"],
	);
	let list = run_in(data.path(), &["songs", "list", GAME, "--json"]);
	let value: Value = serde_json::from_str(&list.stdout).expect("json");
	let id = value["songs"][0]["id"].as_str().expect("id").to_owned();

	put(&folder.path().join("a"), "song.ogg", b"OggS\x00\x02changed");
	let changed = run_in(data.path(), &["songs", "show", GAME, &id]);
	assert_eq!(changed.code, 1);
	assert!(
		changed.stdout.contains("status: changed"),
		"{}",
		changed.stdout
	);
	assert!(changed.stderr.contains("RF-GH-003"));

	fs::remove_file(folder.path().join("a").join("notes.chart")).expect("remove");
	let broken = run_in(data.path(), &["songs", "show", GAME, &id, "--json"]);
	assert_eq!(broken.code, 1);
	let v: Value = serde_json::from_str(&broken.stdout).expect("json");
	assert_eq!(v["status"], "rejected");
}

#[test]
fn songs_remove_needs_yes_and_never_touches_the_pack() {
	let data = offered();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a", "one");
	let typed = folder.path().to_string_lossy().into_owned();
	run_in(
		data.path(),
		&["songs", "add", GAME, &typed, "--accept-notice"],
	);
	let list: Value =
		serde_json::from_str(&run_in(data.path(), &["songs", "list", GAME, "--json"]).stdout)
			.expect("json");
	let id = list["songs"][0]["id"].as_str().expect("id").to_owned();
	let before = snapshot(folder.path());
	let no_yes = run_in(data.path(), &["songs", "remove", GAME, &id]);
	assert_eq!(no_yes.code, 2);
	assert!(no_yes.stderr.contains("RF-GH-007"));
	let removed = run_in(data.path(), &["songs", "remove", GAME, &id, "--yes"]);
	assert_eq!(removed.code, 0, "{}", removed.stderr);
	assert_eq!(snapshot(folder.path()), before);
	let after = run_in(data.path(), &["songs", "list", GAME]);
	assert!(after.stdout.contains("no songs"));
	let bad = run_in(data.path(), &["songs", "remove", GAME, "x", "--yes"]);
	assert_eq!(bad.code, 2);
}

#[test]
fn mod_build_is_refused_with_rf_gh_006_and_writes_nothing() {
	let data = offered();
	let snap = snapshot(data.path());
	let out = run_in(data.path(), &["mod", "build", GAME]);
	assert_eq!(out.code, 1);
	assert!(out.stderr.contains("RF-GH-006"), "{}", out.stderr);
	assert_eq!(out.stdout, "");
	assert_eq!(snapshot(data.path()), snap);
	let bad = run_in(data.path(), &["mod", "build", GAME, "--song", "bogus"]);
	assert_eq!(bad.code, 2);
}

#[test]
fn a_data_folder_is_always_asked_for_and_never_guessed() {
	let none = run_args(&os(&["status", GAME]));
	assert_eq!(none.code, 2);
	assert!(none.stderr.contains("RF-GH-007") && none.stderr.contains("--data-dir"));
	let empty = run_args(&os(&["status", GAME, "--data-dir="]));
	assert_eq!(empty.code, 2);
	// With the variable, and no flag, the folder is the variable's.
	let data = offered();
	let var = data.path().to_string_lossy().into_owned();
	let (mut out, mut err) = (Vec::new(), Vec::new());
	let code = cli::run(
		&os(&["status", GAME]),
		&|name| (name == "REFORGEON_DATA_DIR").then(|| var.clone()),
		&mut out,
		&mut err,
		&AtomicBool::new(false),
	);
	assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
}

#[test]
fn help_and_version_print_to_stdout_and_offer_no_game_file_option() {
	let help = run_args(&os(&["--help"]));
	assert_eq!(help.code, 0);
	assert_eq!(help.stderr, "");
	for word in [
		"status",
		"notice",
		"songs",
		"mod build",
		"--json",
		"--data-dir",
	] {
		assert!(help.stdout.contains(word), "{word}");
	}
	for forbidden in ["image", "iso", "disc", "--game-file", "--read", "--print"] {
		assert!(
			!help.stdout.to_lowercase().contains(forbidden),
			"{forbidden}"
		);
	}
	let version = run_args(&os(&["--version"]));
	assert!(version.stdout.starts_with("reforgeon-gh3 "));
}

// ---- The real program ----

/// Starts the program with an empty environment but for new, checked folders, and with an
/// explicit data folder. Never the default data folder.
fn spawn(data: &Path, args: &[&str]) -> std::process::Output {
	let scratch = tempfile::tempdir().expect("scratch");
	let local = scratch.path().join("local");
	fs::create_dir_all(&local).expect("local");
	assert!(local.starts_with(std::env::temp_dir()) || local.is_absolute());
	let mut command = Process::new(env!("CARGO_BIN_EXE_reforgeon-gh3"));
	command
		.env_clear()
		.env("LOCALAPPDATA", &local)
		.env("TEMP", scratch.path())
		.env("TMP", scratch.path());
	if let Some(root) = std::env::var_os("SystemRoot") {
		command.env("SystemRoot", root);
	}
	command.args(args).arg("--data-dir").arg(data);
	command.output().expect("the program starts")
}

#[test]
fn the_real_program_runs_with_an_explicit_data_folder() {
	let data = data_at("C3");
	let out = spawn(data.path(), &["status", GAME, "--json"]);
	assert_eq!(
		out.status.code(),
		Some(0),
		"{}",
		String::from_utf8_lossy(&out.stderr)
	);
	let value: Value = serde_json::from_slice(&out.stdout).expect("json");
	assert_eq!(value["gate"]["state"], "blocked");
	let blocked = spawn(data.path(), &["songs", "add", GAME, "nowhere"]);
	assert_eq!(blocked.status.code(), Some(1));
	assert!(String::from_utf8_lossy(&blocked.stderr).contains("RF-GH-002"));
	let usage = spawn(data.path(), &["bogus"]);
	assert_eq!(usage.status.code(), Some(2));
	let none = Process::new(env!("CARGO_BIN_EXE_reforgeon-gh3"))
		.env_clear()
		.args(["notice", "show"])
		.output()
		.expect("starts");
	assert_eq!(
		none.status.code(),
		Some(0),
		"notice show needs no data folder"
	);
}

// ---- Folders: only after the gate, only when a command writes ----

/// A parent folder that holds a data folder that does not exist yet.
struct Fresh {
	parent: tempfile::TempDir,
}

impl Fresh {
	fn new() -> Self {
		Self {
			parent: tempfile::tempdir().expect("parent"),
		}
	}
	fn data(&self) -> PathBuf {
		self.parent.path().join("data")
	}
}

#[test]
fn read_only_commands_create_nothing_also_when_the_data_folder_does_not_exist() {
	let fresh = Fresh::new();
	let before = snapshot(fresh.parent.path());
	for args in [
		vec!["status", GAME],
		vec!["status", GAME, "--json"],
		vec!["songs", "list", GAME],
		vec!["songs", "show", GAME, "s-0123456789ab"],
		vec!["notice", "show"],
	] {
		let out = run_in(&fresh.data(), &args);
		assert!(out.code == 0 || out.code == 1, "{args:?}: {}", out.stderr);
		assert_eq!(snapshot(fresh.parent.path()), before, "{args:?}");
		assert!(!fresh.data().exists(), "{args:?}: the data folder was made");
	}
}

#[test]
fn commands_that_the_gate_refuses_create_nothing_not_even_the_data_folder() {
	let fresh = Fresh::new();
	let before = snapshot(fresh.parent.path());
	for args in [
		vec!["songs", "add", GAME, "nowhere"],
		vec!["songs", "add", GAME, "nowhere", "--accept-notice"],
		vec!["songs", "remove", GAME, "s-0123456789ab", "--yes"],
		vec!["mod", "build", GAME],
	] {
		let out = run_in(&fresh.data(), &args);
		assert_eq!(out.code, 1, "{args:?}");
		assert!(out.stderr.contains("RF-GH-002"), "{args:?}: {}", out.stderr);
		assert_eq!(snapshot(fresh.parent.path()), before, "{args:?}");
		assert!(!fresh.data().exists());
	}
}

#[test]
fn notice_accept_checks_its_arguments_first_and_then_makes_the_folders_it_writes_in() {
	let fresh = Fresh::new();
	let before = snapshot(fresh.parent.path());
	for args in [
		vec!["notice", "accept", "not-a-game"],
		vec!["notice", "accept", "SLUS-20000"],
	] {
		let out = run_in(&fresh.data(), &args);
		assert!(out.code == 1 || out.code == 2, "{args:?}");
		assert_eq!(
			snapshot(fresh.parent.path()),
			before,
			"{args:?}: nothing was made"
		);
		assert!(!fresh.data().exists());
	}
	let out = run_in(&fresh.data(), &["notice", "accept", GAME]);
	assert_eq!(out.code, 0, "{}", out.stderr);
	// The core's own folders are made first, as the core does, then the extension's.
	for part in ["games", "cache", "logs", "engine", "builds", "diagnostics"] {
		assert!(fresh.data().join(part).is_dir(), "{part}");
	}
	assert!(
		fresh
			.data()
			.join("games")
			.join(GAME)
			.join("extensions")
			.join("gh3")
			.join("config.toml")
			.is_file()
	);
}

#[test]
fn removing_a_song_that_is_not_in_the_library_creates_nothing() {
	let data = offered();
	let before = snapshot(data.path());
	let out = run_in(
		data.path(),
		&["songs", "remove", GAME, "s-0123456789ab", "--yes"],
	);
	assert_eq!(out.code, 1);
	assert!(out.stderr.contains("RF-GH-004"), "{}", out.stderr);
	assert_eq!(snapshot(data.path()), before, "no folder, no lock file");
}

#[test]
fn songs_add_without_an_accepted_notice_creates_nothing() {
	let data = offered();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a", "one");
	let before = snapshot(data.path());
	let typed = folder.path().to_string_lossy().into_owned();
	let out = run_in(data.path(), &["songs", "add", GAME, &typed]);
	assert_eq!(out.code, 1);
	assert!(out.stderr.contains("RF-GH-005"));
	assert_eq!(snapshot(data.path()), before);
}

#[test]
fn a_blessing_of_the_goldens_is_refused_in_ci() {
	// A run that may rewrite the expected files must never pass by doing so under CI.
	assert!(
		std::env::var_os("CI").is_none() || std::env::var_os("GH3_BLESS_GOLDEN").is_none(),
		"GH3_BLESS_GOLDEN is set under CI"
	);
}

/// Unix: the real program, started through a shell that sets umask 022 for that child only,
/// makes every new folder with mode 0700 and leaves an existing folder alone. The program
/// path and every other path are arguments of the shell, never shell text.
#[cfg(unix)]
#[test]
fn the_real_program_makes_user_only_folders_even_with_a_permissive_umask() {
	use std::os::unix::fs::{MetadataExt, PermissionsExt};
	fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
		for entry in fs::read_dir(dir).expect("read dir") {
			let path = entry.expect("entry").path();
			if path.is_dir() {
				out.push(path.clone());
				walk(&path, out);
			}
		}
	}
	if !Path::new("/bin/sh").exists() {
		eprintln!("skipped: /bin/sh is not available");
		return;
	}
	let fresh = Fresh::new();
	let data = fresh.data();
	// An existing parent keeps its mode.
	fs::create_dir(&data).expect("root");
	fs::set_permissions(&data, fs::Permissions::from_mode(0o755)).expect("mode");
	fs::create_dir(data.join("games")).expect("games");
	fs::set_permissions(data.join("games"), fs::Permissions::from_mode(0o755)).expect("mode");
	let scratch = tempfile::tempdir().expect("scratch");
	let mut command = Process::new("/bin/sh");
	command
		.env_clear()
		.env("TMPDIR", scratch.path())
		.args(["-c", "umask 022; exec \"$0\" \"$@\""])
		.arg(env!("CARGO_BIN_EXE_reforgeon-gh3"))
		.args(["notice", "accept", GAME, "--data-dir"])
		.arg(&data);
	let out = command.output().expect("the shell starts");
	assert_eq!(
		out.status.code(),
		Some(0),
		"{}",
		String::from_utf8_lossy(&out.stderr)
	);
	assert_eq!(fs::metadata(&data).expect("meta").mode() & 0o777, 0o755);
	assert_eq!(
		fs::metadata(data.join("games")).expect("meta").mode() & 0o777,
		0o755
	);
	let mut found = Vec::new();
	walk(&data, &mut found);
	assert!(found.len() >= 8, "{found:?}");
	for dir in found {
		if dir == data.join("games") {
			continue;
		}
		let mode = fs::metadata(&dir).expect("meta").mode() & 0o777;
		assert_eq!(mode, 0o700, "{}", dir.display());
	}
}
