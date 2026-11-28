//! Fake engine used by the tests of `reforge-engine`; never distributed.
//!
//! The first argument selects a mode. It prints what the real port script prints
//! (stage lines, rounds, the play line) and creates the files the script would.

use std::io::Write as _;
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

fn stages(upto: u32) {
	const TITLES: [&str; 6] = [
		"disc",
		"executable",
		"machine code to C++",
		"exploring",
		"vector unit programs",
		"builds",
	];
	for (i, title) in TITLES.iter().enumerate() {
		let n = u32::try_from(i + 1).unwrap_or(0);
		if n > upto {
			break;
		}
		println!("== [{n}/6] {title}");
	}
}

fn create_artifacts(game: &str) -> std::io::Result<()> {
	let native = format!("build/native-{game}");
	std::fs::create_dir_all(&native)?;
	std::fs::write(
		format!("{native}/ps2run{}", std::env::consts::EXE_SUFFIX),
		format!(
			"fake runner for {game}
"
		),
	)?;
	std::fs::create_dir_all(format!("generated/{game}"))?;
	std::fs::write(
		format!("generated/{game}/code.cpp"),
		"// generated
",
	)?;
	std::fs::create_dir_all(format!("games/{game}"))?;
	std::fs::write(
		format!("games/{game}/game.cfg"),
		"synthetic
",
	)
}

#[expect(clippy::too_many_lines, reason = "one match arm per fake mode")]
fn main() -> ExitCode {
	let mut args = std::env::args().skip(1);
	let mode = args.next().unwrap_or_default();
	match mode.as_str() {
		"success" | "no-artifacts" | "no-stage-6" | "fail-stage-3" => {
			let game = args.next().unwrap_or_default();
			let iso = args.next().unwrap_or_default();
			if !iso.is_empty() && !std::path::Path::new(&iso).is_file() {
				eprintln!("disc source {iso} does not exist");
				return ExitCode::from(6);
			}
			if mode == "fail-stage-3" {
				stages(3);
				eprintln!("error: translator crashed");
				return ExitCode::from(1);
			}
			if mode == "no-stage-6" {
				stages(5);
				return ExitCode::SUCCESS;
			}
			stages(6);
			println!("[port] testing round 1 of at most 8");
			println!("round 1: no new code, 0 new entry points, 0 new window images");
			println!("boots SCUS_974.81");
			println!("[port] ps2run exited with code 0");
			println!("play: native/ps2run --disc disc.iso");
			if !game.is_empty() && mode == "success" && create_artifacts(&game).is_err() {
				return ExitCode::from(7);
			}
			ExitCode::SUCCESS
		}
		"dump-env" => {
			for (k, v) in std::env::vars_os() {
				let k = k.to_string_lossy();
				if k.starts_with('=') {
					continue;
				}
				println!("ENV {k}={}", v.to_string_lossy());
			}
			ExitCode::SUCCESS
		}
		"huge-lines" => {
			let big = "x".repeat(200 * 1024);
			println!("{big}");
			eprintln!("{big}");
			println!("after the big line");
			ExitCode::SUCCESS
		}
		"hang" => {
			println!("hanging");
			let _ = std::io::stdout().flush();
			// Bounded so that a failed test cannot leave a process behind.
			std::thread::sleep(Duration::from_secs(120));
			ExitCode::SUCCESS
		}
		"flood" => {
			let line = "f".repeat(1000);
			let end = Instant::now() + Duration::from_secs(60);
			while Instant::now() < end {
				if writeln!(std::io::stdout(), "{line}").is_err() {
					break;
				}
			}
			ExitCode::SUCCESS
		}
		"spawn-child" => {
			let marker = args.next().unwrap_or_default();
			let me = std::env::current_exe().map_err(|_| ()).and_then(|exe| {
				Command::new(exe)
					.args(["heartbeat", &marker])
					.spawn()
					.map_err(|_| ())
			});
			if me.is_err() {
				return ExitCode::from(3);
			}
			println!("child started");
			let _ = std::io::stdout().flush();
			std::thread::sleep(Duration::from_secs(120));
			ExitCode::SUCCESS
		}
		"leave-child" => {
			// Exits at once while a descendant keeps the output pipes open.
			let marker = args.next().unwrap_or_default();
			let started = std::env::current_exe().map_err(|_| ()).and_then(|exe| {
				Command::new(exe)
					.args(["heartbeat", &marker])
					.spawn()
					.map_err(|_| ())
			});
			if started.is_err() {
				return ExitCode::from(3);
			}
			println!("leader exits");
			ExitCode::SUCCESS
		}
		"heartbeat" => {
			let marker = args.next().unwrap_or_default();
			let end = Instant::now() + Duration::from_secs(60);
			let mut n = 0_u64;
			while Instant::now() < end && !std::path::Path::new(&format!("{marker}.stop")).exists()
			{
				n += 1;
				// Replace the marker atomically: a plain write truncates first, and a reader
				// polling at that instant sees an empty file.
				let tmp = format!("{marker}.tmp");
				// A transient lock (antivirus, indexer) can fail one attempt; only a
				// failure that outlasts a few retries is reported.
				let written = (0..10).any(|attempt| {
					if attempt > 0 {
						std::thread::sleep(Duration::from_millis(20));
					}
					std::fs::write(&tmp, n.to_string()).is_ok()
						&& std::fs::rename(&tmp, &marker).is_ok()
				});
				if !written {
					return ExitCode::from(4);
				}
				std::thread::sleep(Duration::from_millis(50));
			}
			let _ = std::fs::write(format!("{marker}.done"), "");
			ExitCode::SUCCESS
		}
		"write-disc" => {
			let game = args.next().unwrap_or_default();
			let disc = format!("games/{game}/disc.iso");
			match std::fs::OpenOptions::new().append(true).open(&disc) {
				Ok(mut f) => {
					let _ = f.write_all(b"tampered");
					println!("wrote through {disc}");
					ExitCode::SUCCESS
				}
				Err(e) => {
					eprintln!("cannot write {disc}: {e}");
					ExitCode::from(5)
				}
			}
		}
		"run-ok" | "run-fail" => {
			let card = args.next().unwrap_or_default();
			println!("game running");
			if !card.is_empty()
				&& std::fs::write(
					&card,
					"memory card
",
				)
				.is_err()
			{
				return ExitCode::from(8);
			}
			if mode == "run-fail" {
				eprintln!("runner crashed");
				return ExitCode::from(3);
			}
			ExitCode::SUCCESS
		}
		"exit-code" => {
			let code: u8 = args.next().and_then(|a| a.parse().ok()).unwrap_or(1);
			println!("exiting");
			let _ = std::io::stdout().flush();
			ExitCode::from(code)
		}
		_ => {
			eprintln!("unknown mode {mode:?}");
			ExitCode::from(2)
		}
	}
}
