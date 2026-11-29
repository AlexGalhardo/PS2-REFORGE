//! A set-up script is never started when it could download because of a missing or wrong file.
//!
//! The "scripts" are the fake engine. When a real script would download, the fake writes the
//! file name to `would-download.txt`; each start of a script adds a line to `script-runs.txt`.
//! A counter that stays at zero proves that the script did not run. Everything is synthetic,
//! in the test's own temporary folder, and every case runs with and without offline mode.
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use reforgeon_disc::GameId;
use reforgeon_engine::test_support::{CollectingSink, DirExtractor, sha256_hex};
use reforgeon_engine::{
	BuildId, BuildOptions, BuildOutcome, BuildRequest, EngineError, EngineState, Extractor,
	NativeRecompEngine, PortScriptLauncher, PrivateDisc, ProcessLimits, RunCtx, seal_read_only,
};

#[path = "support/script_world.rs"]
#[allow(dead_code, reason = "shared by the script-driven prepare tests")]
mod script_world;
use script_world::{
	COMMIT, CountingExtractor, LIBRARIES, NAMES, World, archive_bytes, engine_with, fake_program,
	file_of, prepare, script_runs, world, would_download,
};

/// Damages a file of the cache while the snapshot is unpacked, which is after the cache
/// was checked and before it is copied into the engine folder.
struct Damaging {
	target: PathBuf,
	kind: &'static str,
}

fn damage(path: &Path, kind: &str) {
	let mut bytes = fs::read(path).unwrap();
	match kind {
		"flip" => bytes[0] ^= 1,
		"truncate" => {
			bytes.pop();
		}
		_ => unreachable!(),
	}
	fs::write(path, bytes).unwrap();
}

impl Extractor for Damaging {
	fn list(&self, archive: &Path, cancel: &AtomicBool) -> Result<Vec<String>, EngineError> {
		DirExtractor.list(archive, cancel)
	}
	fn extract(&self, archive: &Path, dest: &Path, cancel: &AtomicBool) -> Result<(), EngineError> {
		damage(&self.target, self.kind);
		DirExtractor.extract(archive, dest, cancel)
	}
}

fn plain_engine(w: &World) -> NativeRecompEngine {
	engine_with(
		w,
		Box::new(CountingExtractor(DirExtractor, w.extracts.clone())),
		PortScriptLauncher::new(fake_program()),
	)
}

fn lower(err: &EngineError) -> String {
	err.to_string().to_lowercase()
}

#[test]
fn a_portable_archive_damaged_before_the_portable_script_stops_it() {
	for offline in [false, true] {
		for name in &NAMES[..6] {
			for kind in ["flip", "truncate"] {
				let w = world("");
				let target = w.dirs.cache_root.join("downloads").join(file_of(name));
				let e = engine_with(
					&w,
					Box::new(Damaging { target, kind }),
					PortScriptLauncher::new(fake_program()),
				);
				let (result, _) = prepare(&e, &w, offline);
				let err = result.unwrap_err();
				let why = format!("{name} {kind} offline={offline}");
				assert_eq!(err.code(), Some("RF-ENGINE-002"), "{why}: {err}");
				assert!(!lower(&err).contains("offline"), "{why}: {err}");
				assert_eq!(script_runs(&w), Vec::<String>::new(), "{why}");
				assert_eq!(would_download(&w), Vec::<String>::new(), "{why}");
				assert_ne!(e.status(&w.dirs).unwrap().state, EngineState::Prepared);
			}
		}
	}
}

#[test]
fn a_setup_archive_damaged_before_the_portable_script_stops_the_setup_script_only() {
	for offline in [false, true] {
		for name in &NAMES[6..] {
			for kind in ["flip", "truncate"] {
				let w = world("");
				let target = w.dirs.cache_root.join("downloads").join(file_of(name));
				let e = engine_with(
					&w,
					Box::new(Damaging { target, kind }),
					PortScriptLauncher::new(fake_program()),
				);
				let (result, _) = prepare(&e, &w, offline);
				let err = result.unwrap_err();
				let why = format!("{name} {kind} offline={offline}");
				assert_eq!(err.code(), Some("RF-ENGINE-002"), "{why}: {err}");
				assert_eq!(script_runs(&w), ["portable"], "{why}");
				assert_eq!(would_download(&w), Vec::<String>::new(), "{why}");
				assert_ne!(e.status(&w.dirs).unwrap().state, EngineState::Prepared);
			}
		}
	}
}

#[test]
fn a_setup_archive_missing_or_wrong_when_the_portable_script_ends_stops_the_setup_script() {
	for offline in [false, true] {
		for name in &NAMES[6..] {
			for (kind, code) in [
				("delete", "RF-ENGINE-001"),
				("dir", "RF-ENGINE-001"),
				("flip", "RF-ENGINE-002"),
				("truncate", "RF-ENGINE-002"),
			] {
				let w = world(&format!("damage-seed:{kind}:{}", file_of(name)));
				let e = plain_engine(&w);
				let (result, _) = prepare(&e, &w, offline);
				let err = result.unwrap_err();
				let why = format!("{name} {kind} offline={offline}");
				assert_eq!(err.code(), Some(code), "{why}: {err}");
				if code == "RF-ENGINE-001" {
					let text = err.to_string();
					assert!(text.contains(name), "{why}: {text}");
					assert!(
						text.contains("the setup script was not started"),
						"{why}: {text}"
					);
					assert!(!lower(&err).contains("offline"), "{why}: {text}");
					assert!(
						!text.contains(
							&w.dirs
								.cache_root
								.parent()
								.unwrap()
								.to_string_lossy()
								.into_owned()
						)
					);
				}
				assert_eq!(script_runs(&w), ["portable"], "{why}");
				assert_eq!(would_download(&w), Vec::<String>::new(), "{why}");
				assert_ne!(e.status(&w.dirs).unwrap().state, EngineState::Prepared);
			}
		}
	}
}

#[test]
fn a_copy_that_is_right_in_size_but_changed_by_the_setup_script_makes_prepare_fail() {
	for offline in [false, true] {
		let w = world(&format!("flip-seed:{}", file_of("dxc")));
		let e = plain_engine(&w);
		let (result, _) = prepare(&e, &w, offline);
		let err = result.unwrap_err();
		assert_eq!(err.code(), Some("RF-ENGINE-002"), "{err}");
		assert_eq!(script_runs(&w), ["portable", "setup"]);
		assert_ne!(e.status(&w.dirs).unwrap().state, EngineState::Prepared);
		assert!(!w.dirs.engine_root.join(".reforge-prepared.json").exists());
	}
}

#[test]
fn intact_archives_start_both_scripts_once_and_nothing_would_download() {
	for offline in [false, true] {
		let w = world("");
		let e = plain_engine(&w);
		let (result, _) = prepare(&e, &w, offline);
		assert_eq!(result.unwrap().state, EngineState::Prepared);
		assert_eq!(script_runs(&w), ["portable", "setup"]);
		assert_eq!(would_download(&w), Vec::<String>::new());
	}
}

#[test]
fn a_second_prepare_heals_a_changed_copy_from_the_cache_and_never_runs_a_script_on_it() {
	for offline in [false, true] {
		let w = world("");
		let e = plain_engine(&w);
		prepare(&e, &w, offline).0.unwrap();
		prepare(&e, &w, offline).0.unwrap();
		assert_eq!(
			script_runs(&w),
			["portable", "setup"],
			"an intact engine runs nothing"
		);
		let seed = w.dirs.engine_root.join("downloads").join(file_of("cmake"));
		damage(&seed, "flip");
		let (result, _) = prepare(&e, &w, offline);
		assert_eq!(result.unwrap().state, EngineState::Prepared);
		assert_eq!(script_runs(&w), ["portable", "setup", "portable", "setup"]);
		assert_eq!(would_download(&w), Vec::<String>::new());
		assert_eq!(fs::read(&seed).unwrap(), archive_bytes("cmake"));
	}
}

#[test]
fn a_second_prepare_with_a_missing_seed_and_a_missing_cache_file_runs_no_script() {
	for offline in [false, true] {
		let w = world("");
		let e = plain_engine(&w);
		prepare(&e, &w, offline).0.unwrap();
		fs::remove_file(w.dirs.engine_root.join("downloads").join(file_of("ninja"))).unwrap();
		fs::remove_file(w.dirs.cache_root.join("downloads").join(file_of("ninja"))).unwrap();
		fs::remove_file(w.artifacts.join(file_of("ninja"))).unwrap();
		let (result, _) = prepare(&e, &w, offline);
		assert!(result.is_err());
		assert_eq!(
			script_runs(&w),
			["portable", "setup"],
			"no new script start"
		);
		assert_eq!(would_download(&w), Vec::<String>::new());
	}
}

fn request(w: &World) -> BuildRequest {
	let content = b"synthetic disc image for the seed tests";
	let sha = sha256_hex(content);
	let cache_disc = w.dirs.cache_root.join("disc");
	fs::create_dir_all(&cache_disc).unwrap();
	let copy = cache_disc.join(format!("{sha}.iso"));
	if !copy.exists() {
		fs::write(&copy, content).unwrap();
		seal_read_only(&copy).unwrap();
	}
	BuildRequest {
		game_id: GameId::new("SCUS-97481").unwrap(),
		build_id: BuildId::from_parts("20261128T140307Z", COMMIT).unwrap(),
		disc: PrivateDisc::adopt(&cache_disc, &copy, &sha).unwrap(),
		options: BuildOptions::default(),
		limits: ProcessLimits::default(),
	}
}

fn build(e: &NativeRecompEngine, w: &World, offline: bool) -> Result<BuildOutcome, EngineError> {
	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline,
	};
	e.build(&request(w), &w.dirs, &mut ctx)
}

fn prepared_for_build(offline: bool) -> (World, NativeRecompEngine) {
	let w = world("");
	let e = plain_engine(&w);
	prepare(&e, &w, offline).0.unwrap();
	(w, e)
}

#[test]
fn a_normal_build_hashes_nothing_and_never_blocks_on_a_changed_copy() {
	for offline in [false, true] {
		let (w, e) = prepared_for_build(offline);
		damage(
			&w.dirs.engine_root.join("downloads").join(file_of("dxc")),
			"flip",
		);
		build(&e, &w, offline).unwrap();
		assert_eq!(script_runs(&w), ["portable", "setup", "port"]);
		assert_eq!(would_download(&w), Vec::<String>::new());
	}
}

#[test]
fn a_build_that_reruns_the_setup_script_finds_every_library_and_needs_no_copy() {
	for offline in [false, true] {
		let (w, e) = prepared_for_build(offline);
		let suffix = std::env::consts::EXE_SUFFIX;
		fs::remove_file(
			w.dirs
				.engine_root
				.join("build")
				.join("tools")
				.join(format!("eerecomp{suffix}")),
		)
		.unwrap();
		for name in &NAMES[6..] {
			damage(
				&w.dirs.engine_root.join("downloads").join(file_of(name)),
				"flip",
			);
		}
		build(&e, &w, offline).unwrap();
		assert_eq!(script_runs(&w), ["portable", "setup", "port", "setup"]);
		assert_eq!(would_download(&w), Vec::<String>::new());
	}
}

#[test]
fn a_missing_library_or_copy_stops_the_build_before_any_script_and_before_the_cleanup() {
	for offline in [false, true] {
		let mut removals: Vec<PathBuf> = LIBRARIES.iter().map(PathBuf::from).collect();
		removals.extend(
			NAMES[6..]
				.iter()
				.map(|n| Path::new("downloads").join(file_of(n))),
		);
		for rel in removals {
			let (w, e) = prepared_for_build(offline);
			fs::remove_file(w.dirs.engine_root.join(&rel)).unwrap();
			let marker = w.dirs.engine_root.join("generated").join("SCUS-97481");
			fs::create_dir_all(&marker).unwrap();
			let marker = marker.join("old.txt");
			fs::write(&marker, b"synthetic").unwrap();
			let err = build(&e, &w, offline).unwrap_err();
			let why = format!("{} offline={offline}", rel.display());
			assert_eq!(err.code(), Some("RF-ENGINE-001"), "{why}: {err}");
			assert!(!lower(&err).contains("offline"), "{why}: {err}");
			assert_eq!(script_runs(&w), ["portable", "setup"], "{why}");
			assert_eq!(would_download(&w), Vec::<String>::new(), "{why}");
			assert!(marker.is_file(), "{why}: the cleanup ran");
		}
	}
}
