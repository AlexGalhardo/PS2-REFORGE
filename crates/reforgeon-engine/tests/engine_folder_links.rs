//! BUG-018: the cleanup before a build never reaches through a link.
//!
//! Every folder here is synthetic and lives in the test's own temporary folder. Each link
//! points to another folder of the same temporary folder, and a marker file there must
//! survive. `assert_inside` is called before every build, so a test can never delete
//! something outside its own folder.
#![expect(
	clippy::unwrap_used,
	clippy::panic,
	reason = "test helpers outside #[test] functions"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use reforgeon_engine::test_support::{CollectingSink, FakeEngineRoot};
use reforgeon_engine::{
	BuildOutcome, EngineError, EngineEvent, EngineEventSink, RunCtx, StageStatus,
};

const FAKE: &str = env!("CARGO_BIN_EXE_reforgeon-fake-engine");

/// A directory link: a junction on Windows (needs no privilege), a symlink elsewhere.
/// `Err` holds the reason it cannot be made.
fn try_dir_link(target: &Path, link: &Path) -> Result<(), String> {
	#[cfg(windows)]
	{
		let root = std::env::var_os("SystemRoot").map(PathBuf::from);
		let cmd = root
			.filter(|p| p.is_absolute())
			.map(|p| p.join("System32").join("cmd.exe"))
			.ok_or_else(|| "SystemRoot is not an absolute path".to_owned())?;
		let status = std::process::Command::new(cmd)
			.args(["/C", "mklink", "/J"])
			.arg(link)
			.arg(target)
			.stdout(std::process::Stdio::null())
			.stderr(std::process::Stdio::null())
			.status()
			.map_err(|e| format!("cmd.exe did not start: {e}"))?;
		if status.success() {
			Ok(())
		} else {
			Err(format!("mklink /J exited with {:?}", status.code()))
		}
	}
	#[cfg(unix)]
	{
		std::os::unix::fs::symlink(target, link).map_err(|e| format!("symlink failed: {e}"))
	}
	#[cfg(not(any(windows, unix)))]
	{
		let _ = (target, link);
		Err("no directory links on this platform".to_owned())
	}
}

/// A file link, or `Err` with the reason (Windows needs a privilege for it).
fn try_file_link(target: &Path, link: &Path) -> Result<(), String> {
	#[cfg(windows)]
	let made = std::os::windows::fs::symlink_file(target, link);
	#[cfg(unix)]
	let made = std::os::unix::fs::symlink(target, link);
	#[cfg(not(any(windows, unix)))]
	let made: std::io::Result<()> = Err(std::io::Error::other("no symlinks"));
	made.map_err(|e| format!("symlink failed: {e}"))
}

/// True when the link was made. A link that cannot be made skips the test with a printed
/// reason, and fails it under CI, where a skip would hide a regression.
fn made_or_skip(result: Result<(), String>) -> bool {
	match result {
		Ok(()) => true,
		Err(why) => {
			eprintln!("skipped: cannot create a link here: {why}");
			assert!(
				std::env::var_os("CI").is_none(),
				"link test cannot run under CI: {why}"
			);
			false
		}
	}
}

struct World {
	dir: tempfile::TempDir,
	root: FakeEngineRoot,
	game: String,
}

fn world() -> World {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	let game = root.game_id.as_str().to_owned();
	World { dir, root, game }
}

impl World {
	fn engine_root(&self) -> &Path {
		&self.root.dirs.engine_root
	}

	/// The three per-game folders, relative to the engine root.
	fn per_game(&self) -> [PathBuf; 3] {
		[
			Path::new("games").join(&self.game),
			Path::new("generated").join(&self.game),
			Path::new("build").join(format!("native-{}", self.game)),
		]
	}

	/// Panics unless `path` is inside this test's temporary folder.
	fn assert_inside(&self, path: &Path) {
		let base = fs::canonicalize(self.dir.path()).unwrap();
		let real = fs::canonicalize(path).unwrap();
		assert!(
			real.starts_with(&base),
			"{} is outside the test folder",
			real.display()
		);
	}

	/// Plain per-game folders with one marker each under `base`, and an old disc name.
	fn fill_plain(&self, base: &Path) {
		for rel in self.per_game() {
			let dir = base.join(&rel);
			fs::create_dir_all(&dir).unwrap();
			fs::write(dir.join("marker.txt"), b"synthetic").unwrap();
		}
		fs::write(
			base.join("games").join(&self.game).join("disc.iso"),
			b"synthetic old disc name",
		)
		.unwrap();
	}

	fn build(&self) -> Result<BuildOutcome, EngineError> {
		self.build_with(&CollectingSink::new())
	}

	fn build_with(&self, sink: &dyn EngineEventSink) -> Result<BuildOutcome, EngineError> {
		self.assert_inside(self.engine_root());
		for rel in self.per_game() {
			let path = self.engine_root().join(rel);
			if path.exists() {
				self.assert_inside(&path);
			}
		}
		let engine = self.root.engine("success", "run-ok").unwrap();
		let cancel = AtomicBool::new(false);
		let mut ctx = RunCtx {
			sink,
			cancel: &cancel,
			offline: true,
		};
		engine.build(&self.root.build_request(), &self.root.dirs, &mut ctx)
	}
}

/// What must hold after a refused build: the I/O error, and no path in its text.
fn assert_refused(w: &World, result: Result<BuildOutcome, EngineError>) {
	let Err(err) = result else {
		panic!("a build through a link must be refused");
	};
	assert_eq!(err.code(), Some("RF-IO-001"), "{err}");
	let text = err.to_string();
	let base = w.dir.path().to_string_lossy().into_owned();
	assert!(
		!text.contains(&base),
		"the message holds a private path: {text}"
	);
	assert!(
		!text.contains(&w.game),
		"the message holds the game id: {text}"
	);
}

fn assert_survives(files: &[PathBuf]) {
	for f in files {
		assert!(f.is_file(), "{} was removed", f.display());
	}
}

/// Links `link_rel` (relative to the engine root) to a folder of the test and puts markers
/// where the cleanup would reach them through the link. Returns the markers, or `None`
/// when the link cannot be made here.
fn link_case(w: &World, link_rel: &Path) -> Option<Vec<PathBuf>> {
	// `cmd` reads a forward slash as a switch, so the path is rebuilt with native separators.
	let link_rel: PathBuf = link_rel.components().collect();
	let link_rel = link_rel.as_path();
	let outside = w.dir.path().join("outside");
	fs::create_dir_all(&outside).unwrap();
	let mut markers = Vec::new();
	for rel in w.per_game() {
		if let Ok(inner) = rel.strip_prefix(link_rel) {
			let dir = outside.join(inner);
			fs::create_dir_all(&dir).unwrap();
			let marker = dir.join("marker.txt");
			fs::write(&marker, b"synthetic").unwrap();
			markers.push(marker);
			if rel.starts_with("games") {
				let disc = dir.join("disc.iso");
				fs::write(&disc, b"synthetic").unwrap();
				markers.push(disc);
			}
		}
	}
	let link = w.engine_root().join(link_rel);
	fs::create_dir_all(link.parent().unwrap()).unwrap();
	if !made_or_skip(try_dir_link(&outside, &link)) {
		return None;
	}
	w.assert_inside(&outside);
	Some(markers)
}

fn refused_through_link_at(w: &World, link_rel: &str) {
	let Some(markers) = link_case(w, Path::new(link_rel)) else {
		return;
	};
	let result = w.build();
	assert_survives(&markers);
	assert_refused(w, result);
}

#[test]
fn a_link_for_the_games_folder_is_refused() {
	refused_through_link_at(&world(), "games");
}

#[test]
fn a_link_for_the_game_folder_is_refused() {
	let w = world();
	let rel = format!("games/{}", w.game);
	refused_through_link_at(&w, &rel);
}

#[test]
fn a_link_for_the_generated_folder_is_refused() {
	refused_through_link_at(&world(), "generated");
}

#[test]
fn a_link_for_the_generated_game_folder_is_refused() {
	let w = world();
	let rel = format!("generated/{}", w.game);
	refused_through_link_at(&w, &rel);
}

#[test]
fn a_link_for_the_build_folder_is_refused() {
	refused_through_link_at(&world(), "build");
}

#[test]
fn a_link_for_the_native_game_folder_is_refused() {
	let w = world();
	let rel = format!("build/native-{}", w.game);
	refused_through_link_at(&w, &rel);
}

#[test]
fn a_link_for_the_engine_folder_itself_is_refused() {
	let w = world();
	let real = w.dir.path().join("data").join("engine-real");
	fs::rename(w.engine_root(), &real).unwrap();
	if !made_or_skip(try_dir_link(&real, w.engine_root())) {
		return;
	}
	w.fill_plain(&real);
	let mut markers: Vec<PathBuf> = w
		.per_game()
		.iter()
		.map(|rel| real.join(rel).join("marker.txt"))
		.collect();
	markers.push(real.join("games").join(&w.game).join("disc.iso"));
	let result = w.build();
	assert_survives(&markers);
	assert_refused(&w, result);
}

#[test]
fn nothing_is_removed_when_only_the_third_folder_is_a_link() {
	let w = world();
	w.fill_plain(w.engine_root());
	let outside = w.dir.path().join("outside");
	let outside_native = outside.join(format!("native-{}", w.game));
	fs::create_dir_all(&outside_native).unwrap();
	let outside_marker = outside_native.join("marker.txt");
	fs::write(&outside_marker, b"synthetic").unwrap();
	fs::remove_dir_all(w.engine_root().join("build")).unwrap();
	if !made_or_skip(try_dir_link(&outside, &w.engine_root().join("build"))) {
		return;
	}
	let mut markers = vec![
		outside_marker,
		w.engine_root().join("games").join(&w.game).join("disc.iso"),
	];
	for rel in &w.per_game()[..2] {
		markers.push(w.engine_root().join(rel).join("marker.txt"));
	}
	let result = w.build();
	assert_survives(&markers);
	assert_refused(&w, result);
}

#[test]
fn plain_folders_are_still_cleaned_and_the_build_runs() {
	let w = world();
	w.fill_plain(w.engine_root());
	let old = w
		.engine_root()
		.join("generated")
		.join(&w.game)
		.join("marker.txt");
	w.build().unwrap();
	assert!(!old.exists(), "an old plain folder was not cleaned");
}

#[test]
fn a_hard_linked_disc_name_is_removed_and_never_its_target() {
	let w = world();
	let dir = w.engine_root().join("games").join(&w.game);
	fs::create_dir_all(&dir).unwrap();
	let target = w.root.disc.path().to_path_buf();
	let before = fs::read(&target).unwrap();
	fs::hard_link(&target, dir.join("disc.iso")).unwrap();
	w.build().unwrap();
	assert_eq!(fs::read(&target).unwrap(), before);
}

#[test]
fn a_file_link_for_the_disc_name_is_removed_and_never_its_target() {
	let w = world();
	let dir = w.engine_root().join("games").join(&w.game);
	fs::create_dir_all(&dir).unwrap();
	let outside = w.dir.path().join("outside-disc.bin");
	fs::write(&outside, b"synthetic").unwrap();
	if !made_or_skip(try_file_link(&outside, &dir.join("disc.iso"))) {
		return;
	}
	w.build().unwrap();
	assert_eq!(fs::read(&outside).unwrap(), b"synthetic");
}

/// Moves a folder out of the engine folder and leaves a link in its place when the last stage
/// ends. That event is sent after the script has exited and before its outputs are moved.
struct SwapAfterScript {
	link: PathBuf,
	outside: PathBuf,
	markers: Vec<PathBuf>,
	made: AtomicBool,
}

impl EngineEventSink for SwapAfterScript {
	fn emit(&self, event: EngineEvent) {
		if !matches!(
			event,
			EngineEvent::BuildStage {
				n: 6,
				status: StageStatus::Finished,
				..
			}
		) {
			return;
		}
		fs::rename(&self.link, &self.outside).unwrap();
		for marker in &self.markers {
			fs::write(marker, b"synthetic").unwrap();
		}
		let made = made_or_skip(try_dir_link(&self.outside, &self.link));
		self.made.store(made, Ordering::SeqCst);
	}
}

#[test]
fn a_link_made_while_the_script_ran_stops_every_move_after_it() {
	let names = ["games", "generated", "build"];
	for case in 0..7 {
		let w = world();
		let per_game = w.per_game();
		let link_rel = match case {
			0..3 => PathBuf::from(names[case]),
			3..6 => per_game[case - 3].clone(),
			_ => PathBuf::new(),
		};
		let outside = w.dir.path().join("outside");
		let link = if case == 6 {
			w.engine_root().to_path_buf()
		} else {
			w.engine_root().join(&link_rel)
		};
		let mut markers: Vec<PathBuf> = Vec::new();
		for rel in &per_game {
			if let Ok(inner) = rel.strip_prefix(&link_rel) {
				let inside: PathBuf = outside.components().chain(inner.components()).collect();
				markers.push(inside.join("marker.txt"));
				if rel.starts_with("games") {
					markers.push(inside.join("disc.iso"));
				}
			}
		}
		let why = format!("case {case} {}", link_rel.display());
		assert!(!markers.is_empty(), "{why}");
		// The disc name is the private copy's hard link, so it is not written as a marker.
		let sink = SwapAfterScript {
			link,
			outside,
			markers: markers
				.iter()
				.filter(|m| m.ends_with("marker.txt"))
				.cloned()
				.collect(),
			made: AtomicBool::new(false),
		};
		let result = w.build_with(&sink);
		if !sink.made.load(Ordering::SeqCst) {
			assert!(sink.outside.exists(), "{why}: the last stage never ended");
			return;
		}
		for marker in &markers {
			assert!(marker.is_file(), "{why}: {} is gone", marker.display());
		}
		assert_refused(&w, result);
	}
}
