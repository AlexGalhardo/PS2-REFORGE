//! Golden outputs of every command in human and JSON modes, and the privacy scan of those
//! outputs.
//!
//! The scenario runs in process over a core with an injected fake engine (the real binary has
//! no engine pin); `--help` and `--version` are goldens of the real binary. Timestamps, job and
//! build ids, durations and the temporary directory are normalised before comparing.
//! `REFORGE_BLESS_GOLDEN=1` rewrites the files and then fails the test on purpose; it is
//! refused when `CI` is set.

#![expect(
	clippy::expect_used,
	clippy::panic,
	reason = "test helpers fail loudly by design"
)]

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
#[path = "support/normalise.rs"]
mod normalise;

use std::fs;
use std::path::PathBuf;

use harness::{GAME, Rig, Run};

/// One step of the scenario: a name for the golden file and the arguments after the mode flag.
const STEPS: &[(&str, &[&str])] = &[
	("identify", &["identify", "@image"]),
	("library-add", &["library", "add", "@image"]),
	("library-list", &["library", "list"]),
	("library-show", &["library", "show", GAME]),
	("analyze", &["analyze", GAME]),
	("config-set", &["config", "set", "run.scale", "2"]),
	("config-get", &["config", "get", "run.scale"]),
	("config-list", &["config", "list"]),
	("engine-status-before", &["engine", "status"]),
	("engine-prepare", &["engine", "prepare"]),
	("engine-verify", &["engine", "verify"]),
	("engine-status-after", &["engine", "status"]),
	("build", &["build", GAME]),
	("run", &["run", GAME]),
	("report", &["report", GAME]),
	("doctor", &["doctor"]),
	("library-remove", &["library", "remove", GAME, "--yes"]),
];

fn golden_dir() -> PathBuf {
	PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("tests")
		.join("golden")
}

/// Runs the whole scenario in one mode over a fresh data directory.
fn scenario(json: bool) -> (Rig, Vec<(String, Vec<String>, Run)>) {
	let rig = Rig::new(false, false);
	let image = rig.game_image();
	let mut runs = Vec::new();
	for (name, args) in STEPS {
		let mut words: Vec<String> = Vec::new();
		if json {
			words.push("--json".to_owned());
		}
		words.extend(args.iter().map(|a| {
			if *a == "@image" {
				image.clone()
			} else {
				(*a).to_owned()
			}
		}));
		let refs: Vec<&str> = words.iter().map(String::as_str).collect();
		let run = rig.cli(&refs);
		runs.push(((*name).to_owned(), words, run));
	}
	(rig, runs)
}

fn render(rig: &Rig, words: &[String], run: &Run) -> String {
	let command = normalise::text(rig, &words.join(" "));
	format!(
		"$ reforge {command}\nexit: {}\n--- stdout ---\n{}--- stderr ---\n{}",
		run.code,
		normalise::text(rig, &run.stdout),
		normalise::text(rig, &run.stderr),
	)
}

/// Compares `actual` with the golden file; with the bless switch it writes the file instead.
/// Returns true when a file was written.
fn check(name: &str, actual: &str) -> bool {
	let path = golden_dir().join(name);
	if std::env::var_os("REFORGE_BLESS_GOLDEN").is_some() {
		assert!(
			std::env::var_os("CI").is_none(),
			"REFORGE_BLESS_GOLDEN is set while CI is set; refusing to bless"
		);
		fs::create_dir_all(golden_dir()).expect("golden dir");
		fs::write(&path, actual).expect("bless");
		return true;
	}
	let golden = fs::read_to_string(&path).unwrap_or_else(|e| panic!("golden {name}: {e}"));
	assert_eq!(actual, golden.replace("\r\n", "\n"), "{name}");
	false
}

fn finish(blessed: bool) {
	assert!(
		!blessed,
		"goldens were rewritten; unset REFORGE_BLESS_GOLDEN and rerun to verify them"
	);
}

#[test]
fn every_command_matches_its_golden_in_both_modes() {
	let mut blessed = false;
	for (json, suffix) in [(false, "human"), (true, "json")] {
		let (rig, runs) = scenario(json);
		for (name, words, run) in &runs {
			assert!(
				run.code == 0,
				"{name} ({suffix}) exited {}: {}",
				run.code,
				run.stderr
			);
			blessed |= check(&format!("{name}.{suffix}.txt"), &render(&rig, words, run));
		}
	}
	finish(blessed);
}

#[test]
fn help_and_version_of_the_real_binary_match_their_goldens() {
	let rig = Rig::new(false, false);
	let mut blessed = false;
	for (name, args) in [
		("help.human.txt", vec!["--help"]),
		("version.human.txt", vec!["--version"]),
		("version.json.txt", vec!["--version", "--json"]),
	] {
		let run = rig.binary(&args);
		assert_eq!(run.code, 0, "{args:?}: {}", run.stderr);
		blessed |= check(name, &render(&rig, &args.map_owned(), &run));
	}
	finish(blessed);
}

trait MapOwned {
	fn map_owned(&self) -> Vec<String>;
}

impl MapOwned for Vec<&str> {
	fn map_owned(&self) -> Vec<String> {
		self.iter().map(|s| (*s).to_owned()).collect()
	}
}

/// Every 64-digit hexadecimal run of `text`.
fn hashes(text: &str) -> Vec<String> {
	let mut found = Vec::new();
	let mut run = String::new();
	for c in text.chars().chain(std::iter::once(' ')) {
		if c.is_ascii_hexdigit() {
			run.push(c);
		} else {
			if run.len() == 64 {
				found.push(run.clone());
			}
			run.clear();
		}
	}
	found
}

#[test]
fn no_output_holds_a_host_path_a_foreign_hash_or_a_disc_file_name() {
	for json in [false, true] {
		let (rig, runs) = scenario(json);
		let image_hash = runs
			.iter()
			.find(|(name, _, _)| name == "identify")
			.map(|(_, _, run)| {
				if json {
					run.last()["result"]["image"]["sha256"]
						.as_str()
						.map(str::to_owned)
				} else {
					run.stdout
						.split('"')
						.skip_while(|s| *s != "sha256")
						.nth(2)
						.map(str::to_owned)
				}
			})
			.expect("the identify step")
			.expect("the image hash");
		let mode = if json { "json" } else { "human" };
		for (name, _, run) in &runs {
			let mut text = format!("{}\n{}", run.stdout, run.stderr);
			// The image path is what the user typed, so the output may repeat it.
			for form in normalise::path_forms(&rig.dir.path().join("game.iso")) {
				text = text.replace(&form, "");
			}
			for form in normalise::path_forms(rig.dir.path()) {
				assert!(!text.contains(&form), "{name} ({mode}) holds the host path");
			}
			let drive = text.as_bytes().windows(3).any(|w| {
				w[0].is_ascii_alphabetic() && w[1] == b':' && matches!(w[2], b'\\' | b'/')
			});
			assert!(!drive, "{name} ({mode}) holds a drive path");
			for hash in hashes(&text) {
				// The fake engine's constants are one repeated digit; every other hash must be
				// the hash of the image.
				let constant = hash.chars().all(|c| hash.starts_with(c));
				assert!(
					constant || hash == image_hash,
					"{name} ({mode}) holds the hash {hash}"
				);
			}
			assert!(
				!text.to_ascii_uppercase().contains("SYSTEM.CNF"),
				"{name} ({mode}) names a file of the disc"
			);
		}
	}
}
