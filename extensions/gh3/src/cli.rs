//! Command line of the extension (EPIC-020 section 6.4, D-12, D-13).
//!
//! A small hand-written parser for exactly the commands of the plan (the maintainer chose it
//! over `clap` on 2026-11-29) and the functions that run them. Both are plain functions over
//! injected arguments, environment and writers, so they are tested without starting the
//! program.
//!
//! Parser rules, the smallest safe ones where the plan says nothing:
//!
//! - Options may stand anywhere before a bare `--`; after it every argument is positional.
//! - `--name value` and `--name=value` are the same. A value may not be empty and, when it
//!   is the next argument, may not start with `--` (that is a missing value).
//! - A flag takes no value (`--json=1` is refused). An option may not be repeated, except
//!   `--song`, which may be repeated up to 2,000 times.
//! - There are no short options: any other argument that starts with `-` and is longer than
//!   one character is an unknown option.
//! - Command words, the game id, song ids and `--song` values must be valid Unicode; the
//!   import folder and the `--data-dir` value are kept as `OsString` until the core screens
//!   them. Anything else is a usage error. Nothing panics on any argument.
//! - Every usage error exits with 2 and carries `RF-GH-007` (D-13).
//!
//! Output: with `--json`, stdout holds one JSON object (or JSON lines for the events of an
//! import) and no human text; errors go to stderr. Human text is passed through
//! [`sanitize`]. No path is printed except the one stored folder of `songs show`, which D-5
//! allows. The typed import folder is never echoed.
//!
//! Order for the commands that change the library: the gate (D-4) is decided first, from the
//! library entry and the report of the game's latest build, before anything is read from the
//! user's folder or written. `notice accept` is not a library change and does not need the
//! gate (section 6.4); `songs add --accept-notice` records the acknowledgement only after the
//! gate has offered the extension.
//!
//! Cancellation: std has no stable, dependency-free way to catch Ctrl+C, so the program
//! passes a flag that is never set. A killed import writes nothing before its single final
//! atomic write, so the previous library stays.

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use reforgeon_core::data_dir::{Platform, locate};
use reforgeon_core::{DataDirLayout, GameId};
use serde_json::{Value, json};

use crate::error::{GhCode, GhError};
use crate::events::{ImportEvent, ImportStage};
use crate::gate::{Gate, GateReport, check};
use crate::import::{ImportOutcome, import};
use crate::library::{Library, SongId, SongRecord};
use crate::notice::{NOTICE_VERSION, accept, is_accepted, notice_text};
use crate::pack::validate_pack;

/// Most `--song` options of one command.
const MAX_SONG_OPTIONS: usize = 2_000;

/// The exit code of a cancelled import (SDD-000); the program cannot be cancelled by a
/// signal yet, so this is for the library function only.
const EXIT_CANCELLED: i32 = 40;

/// What the user asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
	Help,
	Version,
	Status {
		game: String,
	},
	NoticeShow,
	NoticeAccept {
		game: String,
	},
	SongsAdd {
		game: String,
		folder: OsString,
		accept_notice: bool,
	},
	SongsList {
		game: String,
	},
	SongsShow {
		game: String,
		id: String,
	},
	SongsRemove {
		game: String,
		id: String,
	},
	ModBuild {
		game: String,
		songs: Vec<String>,
	},
}

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
	pub json: bool,
	pub data_dir: Option<OsString>,
	pub command: Command,
}

/// Why a command line was refused. Each is fixed text; none repeats an argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageError {
	NoCommand,
	UnknownCommand,
	UnknownOption,
	RepeatedOption,
	MissingValue,
	EmptyValue,
	FlagWithValue,
	NotText,
	MissingArgument,
	ExtraArgument,
	OptionNotForCommand,
	TooManySongs,
	NeedsYes,
}

impl UsageError {
	/// Fixed message.
	#[must_use]
	pub fn message(self) -> &'static str {
		match self {
			Self::NoCommand => "no command given",
			Self::UnknownCommand => "unknown command",
			Self::UnknownOption => "unknown option",
			Self::RepeatedOption => "an option was given more than once",
			Self::MissingValue => "an option needs a value",
			Self::EmptyValue => "a value is empty",
			Self::FlagWithValue => "a flag takes no value",
			Self::NotText => "a command word or an id is not valid text",
			Self::MissingArgument => "a required argument is missing",
			Self::ExtraArgument => "there are more arguments than the command takes",
			Self::OptionNotForCommand => "an option does not belong to this command",
			Self::TooManySongs => "too many --song options",
			Self::NeedsYes => "removing a song record needs --yes",
		}
	}
}

#[derive(Default)]
#[allow(clippy::struct_excessive_bools, reason = "one flag per option")]
struct Opts {
	json: bool,
	help: bool,
	version: bool,
	accept_notice: bool,
	yes: bool,
	data_dir: Option<OsString>,
	songs: Vec<String>,
}

fn flag(slot: &mut bool, inline: Option<&str>) -> Result<(), UsageError> {
	if inline.is_some() {
		return Err(UsageError::FlagWithValue);
	}
	if *slot {
		return Err(UsageError::RepeatedOption);
	}
	*slot = true;
	Ok(())
}

/// The value of a value option: inline (`--name=value`) or the next argument.
fn value_of<'a>(
	inline: Option<&str>,
	rest: &mut impl Iterator<Item = &'a OsString>,
) -> Result<OsString, UsageError> {
	let value = if let Some(text) = inline {
		OsString::from(text)
	} else {
		let next = rest.next().ok_or(UsageError::MissingValue)?;
		if next.to_str().is_some_and(|t| t.starts_with("--")) {
			return Err(UsageError::MissingValue);
		}
		next.clone()
	};
	if value.is_empty() {
		return Err(UsageError::EmptyValue);
	}
	Ok(value)
}

fn read_options(args: &[OsString]) -> Result<(Opts, Vec<OsString>), UsageError> {
	let mut opts = Opts::default();
	let mut positional = Vec::new();
	let mut rest = args.iter();
	let mut only_positional = false;
	while let Some(arg) = rest.next() {
		let Some(text) = arg.to_str() else {
			positional.push(arg.clone());
			continue;
		};
		if only_positional || !text.starts_with('-') || text == "-" {
			positional.push(arg.clone());
			continue;
		}
		if text == "--" {
			only_positional = true;
			continue;
		}
		let Some(long) = text.strip_prefix("--") else {
			return Err(UsageError::UnknownOption);
		};
		let (name, inline) = match long.split_once('=') {
			Some((name, value)) => (name, Some(value)),
			None => (long, None),
		};
		match name {
			"json" => flag(&mut opts.json, inline)?,
			"help" => flag(&mut opts.help, inline)?,
			"version" => flag(&mut opts.version, inline)?,
			"accept-notice" => flag(&mut opts.accept_notice, inline)?,
			"yes" => flag(&mut opts.yes, inline)?,
			"data-dir" => {
				if opts.data_dir.is_some() {
					return Err(UsageError::RepeatedOption);
				}
				opts.data_dir = Some(value_of(inline, &mut rest)?);
			}
			"song" => {
				let value = value_of(inline, &mut rest)?;
				let text = value.into_string().map_err(|_| UsageError::NotText)?;
				if opts.songs.len() >= MAX_SONG_OPTIONS {
					return Err(UsageError::TooManySongs);
				}
				opts.songs.push(text);
			}
			_ => return Err(UsageError::UnknownOption),
		}
	}
	Ok((opts, positional))
}

fn text(arg: &OsString) -> Result<String, UsageError> {
	let value = arg.to_str().ok_or(UsageError::NotText)?;
	if value.is_empty() {
		return Err(UsageError::EmptyValue);
	}
	Ok(value.to_owned())
}

/// Takes the positional arguments of a command: exactly `words.len() + extra` of them.
fn exact(positional: &[OsString], extra: usize) -> Result<&[OsString], UsageError> {
	use std::cmp::Ordering;
	match positional.len().cmp(&extra) {
		Ordering::Less => Err(UsageError::MissingArgument),
		Ordering::Greater => Err(UsageError::ExtraArgument),
		Ordering::Equal => Ok(positional),
	}
}

/// Parses a command line (without the program name). Runs nothing and reads nothing.
///
/// # Errors
/// A [`UsageError`] for anything that is not a command of section 6.4.
pub fn parse(args: &[OsString]) -> Result<Parsed, UsageError> {
	let (opts, positional) = read_options(args)?;
	let done = |command| Parsed {
		json: opts.json,
		data_dir: opts.data_dir.clone(),
		command,
	};
	if opts.help {
		return Ok(done(Command::Help));
	}
	if opts.version {
		return Ok(done(Command::Version));
	}
	let first = positional.first().ok_or(UsageError::NoCommand)?;
	let first = first.to_str().ok_or(UsageError::NotText)?;
	let second = positional.get(1).and_then(|s| s.to_str());
	// The words of the command and how many arguments follow them.
	let (words, needed) = match (first, second) {
		("status", _) => (1, 1),
		("notice", Some("show")) => (2, 0),
		("notice", Some("accept") | None) | ("songs", Some("list")) | ("mod", Some("build")) => {
			(2, 1)
		}
		("songs", Some("add" | "show" | "remove")) => (2, 2),
		_ => return Err(UsageError::UnknownCommand),
	};
	let rest = exact(positional.get(words..).unwrap_or_default(), needed)?;
	let command = match (first, second) {
		("status", _) => Command::Status {
			game: text(&rest[0])?,
		},
		("notice", Some("show")) => Command::NoticeShow,
		("notice", _) => Command::NoticeAccept {
			game: text(&rest[0])?,
		},
		("songs", Some("add")) => Command::SongsAdd {
			game: text(&rest[0])?,
			folder: non_empty(&rest[1])?,
			accept_notice: false,
		},
		("songs", Some("list")) => Command::SongsList {
			game: text(&rest[0])?,
		},
		("songs", Some("show")) => Command::SongsShow {
			game: text(&rest[0])?,
			id: text(&rest[1])?,
		},
		("songs", _) => Command::SongsRemove {
			game: text(&rest[0])?,
			id: text(&rest[1])?,
		},
		_ => Command::ModBuild {
			game: text(&rest[0])?,
			songs: Vec::new(),
		},
	};
	let mut parsed = done(command);
	apply_options(&mut parsed.command, &opts)?;
	Ok(parsed)
}

fn non_empty(arg: &OsString) -> Result<OsString, UsageError> {
	if arg.is_empty() {
		Err(UsageError::EmptyValue)
	} else {
		Ok(arg.clone())
	}
}

/// Gives the command the options that belong to it and refuses the others.
fn apply_options(command: &mut Command, opts: &Opts) -> Result<(), UsageError> {
	let stray = |used: bool, belongs: bool| {
		if used && !belongs {
			Err(UsageError::OptionNotForCommand)
		} else {
			Ok(())
		}
	};
	stray(
		opts.accept_notice,
		matches!(command, Command::SongsAdd { .. }),
	)?;
	stray(opts.yes, matches!(command, Command::SongsRemove { .. }))?;
	stray(
		!opts.songs.is_empty(),
		matches!(command, Command::ModBuild { .. }),
	)?;
	match command {
		Command::SongsAdd { accept_notice, .. } => *accept_notice = opts.accept_notice,
		Command::SongsRemove { .. } if !opts.yes => return Err(UsageError::NeedsYes),
		Command::ModBuild { songs, .. } => songs.clone_from(&opts.songs),
		_ => {}
	}
	Ok(())
}

/// Removes control and bidirectional characters (D-13). Line breaks are removed too: the
/// result is one line.
#[must_use]
pub fn sanitize(text: &str) -> String {
	text.chars()
		.filter(|c| !c.is_control() && !is_bidi(*c))
		.collect()
}

/// [`sanitize`] for a text of several lines: each line is cleaned, the breaks stay.
#[must_use]
pub fn sanitize_lines(text: &str) -> String {
	text.lines().map(sanitize).collect::<Vec<_>>().join("\n")
}

fn is_bidi(c: char) -> bool {
	matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// stdout and stderr of one run; a failed write turns a success into exit 1.
struct Io<'a> {
	out: &'a mut dyn Write,
	err: &'a mut dyn Write,
	json: bool,
	failed: bool,
}

impl Io<'_> {
	fn out(&mut self, line: &str) {
		if writeln!(self.out, "{line}").is_err() {
			self.failed = true;
		}
	}

	fn err(&mut self, line: &str) {
		if writeln!(self.err, "{line}").is_err() {
			self.failed = true;
		}
	}

	fn json(&mut self, value: &Value) {
		self.out(&value.to_string());
	}

	/// The error as human lines, or as one JSON object, on stderr. Every line has the code.
	fn error(&mut self, code: GhCode, message: &str, detail: &str) {
		if self.json {
			let value = json!({
				"error": {
					"code": code.as_str(), "message": message, "detail": detail,
					"hint": code.hint(),
				}
			});
			self.err(&value.to_string());
		} else {
			let detail = if detail.is_empty() {
				String::new()
			} else {
				format!(" ({})", sanitize(detail))
			};
			self.err(&format!("error {code}: {}{detail}", sanitize(message)));
			self.err(&format!("{code} hint: {}", sanitize(code.hint())));
		}
	}

	fn gh_error(&mut self, error: &GhError) -> i32 {
		self.error(error.code, error.code.message(), &error.detail);
		error.code.exit_code()
	}

	fn usage_error(&mut self, error: UsageError) -> i32 {
		self.error(GhCode::InvalidValue, "usage error", error.message());
		GhCode::InvalidValue.exit_code()
	}
}

/// The help text. It lists only the commands of the plan; none reads or prints a game file.
#[must_use]
pub fn usage() -> String {
	"\
reforgeon-gh3: song library for the rhythm title SLUS-21672 (not affiliated with the owners of the game)

usage: reforgeon-gh3 [--json] [--data-dir <folder>] <command>

commands:
  status <GameId>                              gate, notice and library
  notice show                                  print the rights notice
  notice accept <GameId>                       record that the notice was read
  songs add <GameId> <folder> [--accept-notice]  import a folder of song folders
  songs list <GameId>                          list the library
  songs show <GameId> <song-id>                show one song and check its pack
  songs remove <GameId> <song-id> --yes        remove the record (never your files)
  mod build <GameId> [--song <song-id>]...     not available in this build

options: --json, --data-dir <folder>, --help, --version. Use `--` before an argument
that starts with a dash."
		.to_owned()
}

fn status_json(
	game: &GameId,
	report: GateReport,
	notice: Option<bool>,
	songs: Option<usize>,
) -> Value {
	let (state, level) = match report.gate {
		Gate::Unsupported => ("unsupported", None),
		Gate::Blocked { level } => ("blocked", level.map(|l| l.to_string())),
		Gate::Offered => ("offered", None),
	};
	json!({
		"schema_version": 1,
		"game_id": game.as_str(),
		"supported": report.gate != Gate::Unsupported,
		"gate": { "state": state, "level": level, "reason": report.describe() },
		"notice": notice.map(|accepted| json!({ "accepted": accepted, "version": NOTICE_VERSION })),
		"library": songs.map(|n| json!({ "songs": n })),
	})
}

fn game_of(text: &str) -> Result<GameId, GhError> {
	GameId::new(text).map_err(|_| GhError::new(GhCode::InvalidValue, "the game id is not valid"))
}

/// Runs a command line. `get_env` reads one environment variable. Returns the exit code.
pub fn run(
	args: &[OsString],
	get_env: &dyn Fn(&str) -> Option<String>,
	out: &mut dyn Write,
	err: &mut dyn Write,
	cancel: &AtomicBool,
) -> i32 {
	let json_asked = args.iter().any(|a| a == OsStr::new("--json"));
	let mut io = Io {
		out,
		err,
		json: json_asked,
		failed: false,
	};
	let code = match parse(args) {
		Err(e) => io.usage_error(e),
		Ok(parsed) => {
			io.json = parsed.json;
			execute(&parsed, get_env, &mut io, cancel)
		}
	};
	if code == 0 && io.failed { 1 } else { code }
}

fn execute(
	parsed: &Parsed,
	get_env: &dyn Fn(&str) -> Option<String>,
	io: &mut Io<'_>,
	cancel: &AtomicBool,
) -> i32 {
	match &parsed.command {
		Command::Help => {
			io.out(&usage());
			return 0;
		}
		Command::Version => {
			io.out(&format!("reforgeon-gh3 {}", crate::VERSION));
			return 0;
		}
		Command::NoticeShow => return notice_show(io),
		_ => {}
	}
	let Ok(location) = locate(
		parsed.data_dir.as_deref().map(Path::new),
		get_env,
		Platform::current(),
	) else {
		return io.gh_error(&GhError::new(
			GhCode::InvalidValue,
			"no data folder: pass --data-dir or set REFORGEON_DATA_DIR",
		));
	};
	let layout = DataDirLayout::new(location.path);
	let result = dispatch(&parsed.command, &layout, io, cancel);
	match result {
		Ok(code) => code,
		Err(e) => io.gh_error(&e),
	}
}

fn notice_show(io: &mut Io<'_>) -> i32 {
	match notice_text("en") {
		Ok(text) => {
			if io.json {
				io.json(&json!({
					"schema_version": 1,
					"notice": { "version": NOTICE_VERSION, "key": crate::notice::NOTICE_KEY, "text": text },
				}));
			} else {
				io.out(&sanitize_lines(&text));
			}
			0
		}
		Err(e) => io.gh_error(&e),
	}
}

fn dispatch(
	command: &Command,
	layout: &DataDirLayout,
	io: &mut Io<'_>,
	cancel: &AtomicBool,
) -> Result<i32, GhError> {
	match command {
		Command::Status { game } => Ok(status(layout, &game_of(game)?, io)),
		Command::NoticeAccept { game } => {
			let game = game_of(game)?;
			// The arguments and the game come first; the folders are made only then.
			supported(&game)?;
			prepare(layout)?;
			accept(layout, &game)?;
			emit_ok(
				io,
				&json!({ "schema_version": 1, "notice_accepted": NOTICE_VERSION }),
				"the notice is recorded as read",
			);
			Ok(0)
		}
		Command::SongsAdd {
			game,
			folder,
			accept_notice,
		} => songs_add(layout, &game_of(game)?, folder, *accept_notice, io, cancel),
		Command::SongsList { game } => songs_list(layout, &game_of(game)?, io),
		Command::SongsShow { game, id } => songs_show(layout, &game_of(game)?, id, io, cancel),
		Command::SongsRemove { game, id } => {
			let game = game_of(game)?;
			offered(layout, &game)?;
			let id = SongId::parse(id)?;
			// A song that is not there needs no folder and no lock file.
			if Library::open(layout, &game)?.get(&id).is_none() {
				return Err(GhError::new(
					GhCode::SongState,
					"the song is not in the library",
				));
			}
			prepare(layout)?;
			Library::remove(layout, &game, &id)?;
			emit_ok(
				io,
				&json!({ "schema_version": 1, "removed": id.as_str() }),
				"the song record was removed; your files were not touched",
			);
			Ok(0)
		}
		Command::ModBuild { game, songs } => {
			let game = game_of(game)?;
			offered(layout, &game)?;
			for id in songs {
				SongId::parse(id)?;
			}
			Err(GhError::new(
				GhCode::NoTargetFormat,
				"this build has no writer for the game's formats",
			))
		}
		Command::Help | Command::Version | Command::NoticeShow => Ok(0),
	}
}

fn emit_ok(io: &mut Io<'_>, value: &Value, human: &str) {
	if io.json {
		io.json(value);
	} else {
		io.out(human);
	}
}

/// Makes the data folder and the core's fixed folders (user-only on Unix), as the core does,
/// before the first write of a command. Called only after the checks of the command, and
/// after the gate when it has one.
fn prepare(layout: &DataDirLayout) -> Result<(), GhError> {
	layout
		.ensure_dirs()
		.map_err(|_| GhError::new(GhCode::InvalidValue, "cannot create the data folders"))
}

/// The gate for a command that changes the library.
fn offered(layout: &DataDirLayout, game: &GameId) -> Result<(), GhError> {
	check(layout, game).require_offered()
}

/// A game that this extension does not support has no library to read.
fn supported(game: &GameId) -> Result<(), GhError> {
	if crate::gate::SUPPORTED_GAMES.contains(&game.as_str()) {
		Ok(())
	} else {
		Err(GhError::new(
			GhCode::UnsupportedGame,
			"game is not supported by this extension",
		))
	}
}

fn status(layout: &DataDirLayout, game: &GameId, io: &mut Io<'_>) -> i32 {
	let report = check(layout, game);
	let (notice, songs) = if report.gate == Gate::Unsupported {
		(None, None)
	} else {
		(
			is_accepted(layout, game).ok(),
			Library::open(layout, game).ok().map(|l| l.songs().len()),
		)
	};
	if io.json {
		io.json(&status_json(game, report, notice, songs));
	} else {
		io.out(&format!("game: {}", game.as_str()));
		io.out(&format!(
			"supported: {}",
			if report.gate == Gate::Unsupported {
				"no"
			} else {
				"yes"
			}
		));
		io.out(&format!("gate: {}", sanitize(&report.describe())));
		if let Some(accepted) = notice {
			io.out(&format!(
				"notice: {}",
				if accepted { "accepted" } else { "not accepted" }
			));
		}
		if let Some(n) = songs {
			io.out(&format!("songs: {n}"));
		}
	}
	0
}

fn song_json(record: &SongRecord) -> Value {
	json!({
		"id": record.id, "name": record.name, "artist": record.artist,
		"album": record.album, "genre": record.genre, "year": record.year,
		"charter": record.charter, "length_ms": record.length_ms, "delay_ms": record.delay_ms,
		"audio_files": record.audio.len(), "fingerprint": record.fingerprint,
		"added_at": record.added_at,
	})
}

fn songs_list(layout: &DataDirLayout, game: &GameId, io: &mut Io<'_>) -> Result<i32, GhError> {
	supported(game)?;
	let library = Library::open(layout, game)?;
	if io.json {
		let songs: Vec<Value> = library
			.songs()
			.iter()
			.map(|s| {
				let mut v = song_json(s);
				v["status"] = json!("not-checked");
				v
			})
			.collect();
		io.json(&json!({ "schema_version": 1, "game_id": game.as_str(), "songs": songs }));
	} else if library.songs().is_empty() {
		io.out("no songs in the library");
	} else {
		for s in library.songs() {
			let artist = s
				.artist
				.as_deref()
				.map_or_else(String::new, |a| format!(" - {}", sanitize(a)));
			io.out(&format!(
				"{}  {}{}  ({} audio file{})",
				s.id,
				sanitize(&s.name),
				artist,
				s.audio.len(),
				if s.audio.len() == 1 { "" } else { "s" }
			));
		}
	}
	Ok(0)
}

fn songs_show(
	layout: &DataDirLayout,
	game: &GameId,
	id: &str,
	io: &mut Io<'_>,
	cancel: &AtomicBool,
) -> Result<i32, GhError> {
	supported(game)?;
	let id = SongId::parse(id)?;
	let library = Library::open(layout, game)?;
	let record = library
		.get(&id)
		.ok_or_else(|| GhError::new(GhCode::SongState, "the song is not in the library"))?;
	// D-5: every later use of a pack validates the folder again and refuses a changed
	// fingerprint. This reads the folder only; it inherits the open risks of D-092.
	let (status, refusal) = match validate_pack(Path::new(&record.path), cancel) {
		Ok(report) if report.fingerprint == record.fingerprint => ("ok", None),
		Ok(_) => ("changed", Some("the pack changed since it was imported")),
		Err(e) => ("rejected", Some(e.reason.as_str())),
	};
	if io.json {
		let mut value = song_json(record);
		value["schema_version"] = json!(1);
		value["status"] = json!(status);
		value["path"] = json!(record.path);
		io.json(&value);
	} else {
		io.out(&format!("id: {}", record.id));
		io.out(&format!("name: {}", sanitize(&record.name)));
		for (label, value) in [
			("artist", &record.artist),
			("album", &record.album),
			("genre", &record.genre),
			("year", &record.year),
			("charter", &record.charter),
		] {
			if let Some(v) = value {
				io.out(&format!("{label}: {}", sanitize(v)));
			}
		}
		io.out(&format!("audio files: {}", record.audio.len()));
		io.out(&format!("fingerprint: {}", record.fingerprint));
		io.out(&format!("folder: {}", sanitize(&record.path)));
		io.out(&format!("status: {status}"));
	}
	match refusal {
		None => Ok(0),
		Some(why) => Err(GhError::new(GhCode::PackRejected, why)),
	}
}

fn songs_add(
	layout: &DataDirLayout,
	game: &GameId,
	folder: &OsString,
	accept_notice: bool,
	io: &mut Io<'_>,
	cancel: &AtomicBool,
) -> Result<i32, GhError> {
	// The gate comes first: nothing is read from the folder and nothing is written before
	// the extension is offered, also not the acknowledgement of the notice.
	offered(layout, game)?;
	if accept_notice && !is_accepted(layout, game)? {
		if let Ok(text) = notice_text("en") {
			io.err(&sanitize_lines(&text));
		}
		prepare(layout)?;
		accept(layout, game)?;
	}
	// Folders are made only when the notice is accepted, so that a refused import makes none.
	if is_accepted(layout, game)? {
		prepare(layout)?;
	}
	let mut human_lines: Vec<String> = Vec::new();
	let json = io.json;
	let mut printed: Vec<String> = Vec::new();
	let outcome = import(
		layout,
		game,
		Path::new(folder),
		&mut |event| {
			if json {
				printed.push(event.to_json_line());
			} else if let Some(line) = human_event(&event) {
				human_lines.push(line);
			}
		},
		cancel,
	);
	for line in printed {
		io.out(&line);
	}
	for line in human_lines {
		io.out(&line);
	}
	match outcome? {
		ImportOutcome::Finished(_) => Ok(0),
		ImportOutcome::Cancelled => Ok(EXIT_CANCELLED),
	}
}

fn human_event(event: &ImportEvent) -> Option<String> {
	match event {
		ImportEvent::Started { total } => Some(format!("found {total} song folder(s)")),
		ImportEvent::Progress {
			stage: ImportStage::Register,
			done,
			total,
		} if done == total => Some(format!("saved {done} song(s) to the library")),
		ImportEvent::Progress { .. } | ImportEvent::Failed { .. } => None,
		ImportEvent::Finished { songs, rejected } => {
			let mut lines = vec![format!(
				"imported {songs} song(s), {} not imported",
				rejected.len()
			)];
			lines.extend(
				rejected
					.iter()
					.map(|r| format!("song folder #{}: not imported ({})", r.position, r.code)),
			);
			Some(lines.join("\n"))
		}
		ImportEvent::Cancelled => Some("cancelled; nothing was written".to_owned()),
	}
}
