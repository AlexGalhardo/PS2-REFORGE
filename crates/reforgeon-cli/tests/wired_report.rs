//! `report` through the dispatcher and a `CoreBackend` over a `Core` with an in-process fake
//! engine (the real binary's engine is never prepared in a test, so a build cannot exist there).

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::sync::Arc;

use reforgeon_cli::app::{self, Streams};
use reforgeon_cli::args::{Action, parse};
use reforgeon_cli::core_backend::CoreBackend;
use reforgeon_cli::render::human::SystemClock;
use reforgeon_core::{Core, CoreDeps, CoreOptions};
use serde_json::Value;

#[path = "support/fake_engine.rs"]
#[allow(dead_code, reason = "shared helpers; each test file uses some")]
mod fake_engine;
#[path = "support/iso.rs"]
#[allow(dead_code, reason = "shared with the other wired tests")]
mod iso;

const GAME: &str = "SLUS-21672";

struct Rig {
	dir: tempfile::TempDir,
	backend: CoreBackend,
}

struct Out {
	code: u8,
	stdout: String,
	stderr: String,
}

impl Rig {
	fn new() -> Self {
		let dir = tempfile::tempdir().expect("temp dir");
		let engine = Arc::new(fake_engine::FakeEngine::new(true));
		let core = Core::open_with(
			CoreOptions {
				data_dir: dir.path().join("data"),
				offline: false,
			},
			CoreDeps::default().with_engine(engine),
		)
		.expect("open");
		Self {
			dir,
			backend: CoreBackend::with_core(core),
		}
	}

	fn cli(&self, args: &[&str]) -> Out {
		let words: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
		let invocation = match parse(&words) {
			Ok(Action::Command(invocation)) => Some(invocation),
			_ => None,
		}
		.expect("a command");
		let (mut out, mut err) = (Vec::new(), Vec::new());
		let clock = SystemClock::start();
		let mut streams = Streams {
			out: &mut out,
			err: &mut err,
			out_color: false,
			err_color: false,
			terminal: false,
			clock: &clock,
		};
		let status = app::run(&invocation, &self.backend, &mut streams);
		Out {
			code: status.code(),
			stdout: String::from_utf8(out).expect("utf-8"),
			stderr: String::from_utf8(err).expect("utf-8"),
		}
	}

	fn add_and_build(&self) {
		let image = self.dir.path().join("game.iso");
		fs::write(&image, iso::game_iso()).expect("image");
		let path = image.to_str().expect("utf-8 path");
		assert_eq!(self.cli(&["library", "add", path]).code, 0);
		assert_eq!(self.cli(&["build", GAME]).code, 0);
	}
}

fn last_event(out: &Out) -> Value {
	let line = out.stdout.lines().last().expect("an event");
	serde_json::from_str(line).expect("JSON line")
}

#[test]
fn report_writes_the_files_and_finishes_with_the_summary() {
	let rig = Rig::new();
	rig.add_and_build();
	let out = rig.cli(&["--json", "report", GAME]);
	assert_eq!(out.code, 0, "{}", out.stderr);
	let last = last_event(&out);
	assert_eq!(last["event"], "job.finished");
	let result = &last["result"];
	assert!(result["level"].as_str().is_some(), "{last}");
	let json_path = result["paths"]["json"].as_str().expect("json path");
	let on_disk = rig.dir.path().join("data").join(json_path);
	assert!(on_disk.is_file(), "{json_path}");
	let human = rig.cli(&["report", GAME]);
	assert_eq!(human.code, 0, "{}", human.stderr);
	assert!(
		!human.stderr.contains("not implemented"),
		"{}",
		human.stderr
	);
}

#[test]
fn report_without_a_build_exits_22_and_an_unknown_game_exits_1() {
	let rig = Rig::new();
	let image = rig.dir.path().join("game.iso");
	fs::write(&image, iso::game_iso()).expect("image");
	let path = image.to_str().expect("utf-8 path");
	assert_eq!(rig.cli(&["library", "add", path]).code, 0);
	let none = rig.cli(&["--json", "report", GAME]);
	assert_eq!(none.code, 22, "{}", none.stdout);
	assert_eq!(
		serde_json::from_str::<Value>(none.stdout.lines().next().expect("doc")).expect("JSON")["error"]
			["code"],
		"RF-LIB-004"
	);
	let unknown = rig.cli(&["--json", "report", "SLUS-99999"]);
	assert_eq!(unknown.code, 1);
	assert!(unknown.stdout.contains("RF-LIB-001"), "{}", unknown.stdout);
}
