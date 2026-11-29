//! Synthetic fixtures shared by the integration tests. Nothing here is real game data.
#![allow(dead_code, reason = "each test file uses a subset")]

use std::fs;
use std::path::Path;

use reforgeon_core::{
	CompatLevel, DataDirLayout, GameId, GameState, LibraryEntry, LibraryFile, SchemaPolicy,
	write_versioned,
};
use serde_json::json;

pub const GAME: &str = "SLUS-21672";

pub fn game() -> GameId {
	GameId::new(GAME).expect("valid game id")
}

pub fn layout(root: &Path) -> DataDirLayout {
	let layout = DataDirLayout::new(root);
	layout.ensure_dirs().expect("data dir");
	layout
}

pub fn entry(game: &str, latest: Option<&str>) -> LibraryEntry {
	LibraryEntry {
		game_id: game.to_owned(),
		title: None,
		image_path: "synthetic.iso".to_owned(),
		image_sha256: "0".repeat(64),
		image_format: "iso".to_owned(),
		added_at: "2026-01-01T00:00:00Z".to_owned(),
		state: GameState::Imported,
		base_state: None,
		last_error: None,
		latest_build_id: latest.map(str::to_owned),
		compat_level: CompatLevel::new(1).expect("level"),
		last_played_at: None,
		extra: reforgeon_core::Extra::new(),
	}
}

pub fn write_library(layout: &DataDirLayout, entries: Vec<LibraryEntry>) {
	let file = LibraryFile {
		schema_version: 1,
		updated_at: "2026-01-01T00:00:00Z".to_owned(),
		games: entries,
		extra: reforgeon_core::Extra::new(),
	};
	write_versioned(&layout.library_path(), &file, &SchemaPolicy::new(1)).expect("library");
}

pub fn report_json(game: &str, build: &str, level: &str) -> String {
	json!({
		"schema_version": 1,
		"game_id": game,
		"build_id": build,
		"level": level,
		"unknown_future_key": {"a": [1, 2, 3]},
	})
	.to_string()
}

pub fn write_report(layout: &DataDirLayout, game: &GameId, build: &str, body: &[u8]) {
	let dir = layout.reports_dir(game);
	fs::create_dir_all(&dir).expect("reports dir");
	fs::write(dir.join(format!("{build}.json")), body).expect("report");
}

/// Makes a file symlink; `Err` carries the reason it could not be made.
pub fn symlink_file(target: &Path, link: &Path) -> Result<(), String> {
	#[cfg(windows)]
	let result = std::os::windows::fs::symlink_file(target, link);
	#[cfg(unix)]
	let result = std::os::unix::fs::symlink(target, link);
	result.map_err(|e| e.to_string())
}

/// True when a link was made; otherwise prints why the test is skipped and, under `CI`,
/// fails (a silent skip would hide a regression).
pub fn link_made_or_skip(result: Result<(), String>) -> bool {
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

// ---- Synthetic packs (TASK-416 and later). Every byte below is made up for the tests. ----

/// A few bytes that carry the Ogg signature; nothing here is audio.
pub const OGG: &[u8] = b"OggS\x00\x02synthetic";
/// A few bytes that carry the PNG signature; nothing here is an image.
pub const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];
pub const INI: &str = "[song]\nname = Fixture\nartist = Nobody\n";
pub const CHART: &str = "[Song]\n{\n  Resolution = 192\n  MusicStream = \"song.ogg\"\n}\n\
[SyncTrack]\n{\n  0 = B 120000\n}\n[ExpertSingle]\n{\n  0 = N 0 0\n}\n";

/// Writes `bytes` to `dir/rel`, making the folders in between.
pub fn put(dir: &Path, rel: &str, bytes: &[u8]) {
	let path = dir.join(rel);
	if let Some(parent) = path.parent() {
		fs::create_dir_all(parent).expect("folder");
	}
	fs::write(path, bytes).expect("file");
}

/// A valid synthetic pack: `song.ini`, `notes.chart`, `song.ogg`, `guitar.ogg`, `album.png`.
pub fn write_pack(dir: &Path) {
	fs::create_dir_all(dir).expect("pack dir");
	put(dir, "song.ini", INI.as_bytes());
	put(dir, "notes.chart", CHART.as_bytes());
	put(dir, "song.ogg", OGG);
	put(dir, "guitar.ogg", b"OggS\x00\x02other");
	put(dir, "album.png", PNG);
}

/// A name and size listing of every file under `dir`, with modification times, to prove
/// that nothing in it changed.
pub fn snapshot(dir: &Path) -> Vec<String> {
	fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
		let mut entries: Vec<_> = fs::read_dir(dir)
			.expect("read dir")
			.map(|e| e.expect("entry"))
			.collect();
		entries.sort_by_key(fs::DirEntry::file_name);
		for entry in entries {
			let meta = fs::symlink_metadata(entry.path()).expect("meta");
			let rel = entry
				.path()
				.strip_prefix(base)
				.expect("inside")
				.to_string_lossy()
				.replace('\\', "/");
			out.push(format!("{rel} {} {:?}", meta.len(), meta.modified().ok()));
			if meta.is_dir() {
				walk(&entry.path(), base, out);
			}
		}
	}
	let mut out = Vec::new();
	walk(dir, dir, &mut out);
	out
}

/// Big-file tests run one at a time: each may reserve a few hundred MiB on Windows.
pub static BIG_FILES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Makes `path` `len` bytes long with `set_len` only, so that no content is written (the
/// file is sparse where the file system makes it so; Windows may reserve the space).
/// `Err` means there was no room or the file system refused; the caller skips.
pub fn big_file(path: &Path, len: u64) -> Result<(), String> {
	let file = fs::File::create(path).map_err(|e| e.to_string())?;
	file.set_len(len).map_err(|e| e.to_string())
}

/// Makes a directory junction on Windows; `Err` carries why it could not be made.
#[cfg(windows)]
pub fn junction(target: &Path, link: &Path) -> Result<(), String> {
	let out = std::process::Command::new("cmd")
		.args(["/C", "mklink", "/J"])
		.arg(link)
		.arg(target)
		.output()
		.map_err(|e| e.to_string())?;
	if out.status.success() {
		Ok(())
	} else {
		Err("mklink /J failed".to_owned())
	}
}

/// A pack folder in a temporary folder, with its report. `tag` makes the name and the audio
/// bytes differ, so every tag has its own fingerprint.
pub struct Made {
	pub dir: tempfile::TempDir,
	pub report: reforgeon_gh3::PackReport,
}

pub fn made(tag: &str) -> Made {
	let dir = tempfile::tempdir().expect("temp dir");
	write_pack(dir.path());
	put(
		dir.path(),
		"song.ini",
		format!("[song]\nname = Fixture {tag}\nartist = Nobody\n").as_bytes(),
	);
	put(
		dir.path(),
		"song.ogg",
		format!("OggS\x00\x02{tag}").as_bytes(),
	);
	let report =
		reforgeon_gh3::validate_pack(dir.path(), &std::sync::atomic::AtomicBool::new(false))
			.expect("synthetic pack validates");
	Made { dir, report }
}

/// Keeps the next write of `target` (by its folder's temporary file and a rename over it)
/// failing while the value lives. `None` means the platform or the user cannot do it here:
/// the caller skips and says so.
pub struct WriteBlock {
	#[cfg(windows)]
	_handle: fs::File,
	#[cfg(unix)]
	dir: std::path::PathBuf,
}

/// Windows: keeps the file open without delete sharing, so that a rename over it fails.
/// Unix: makes the folder read-only; `None` when the user can write anyway (root).
pub fn block_writes_to(target: &Path) -> Option<WriteBlock> {
	#[cfg(windows)]
	{
		use std::os::windows::fs::OpenOptionsExt;
		// FILE_SHARE_READ | FILE_SHARE_WRITE: no FILE_SHARE_DELETE.
		let handle = fs::OpenOptions::new()
			.read(true)
			.share_mode(3)
			.open(target)
			.ok()?;
		Some(WriteBlock { _handle: handle })
	}
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		let dir = target.parent()?.to_path_buf();
		fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).ok()?;
		let block = WriteBlock { dir: dir.clone() };
		if fs::File::create(dir.join(".probe-write")).is_ok() {
			let _ = fs::remove_file(dir.join(".probe-write"));
			eprintln!("skipped: the user can write to a read-only folder (root)");
			return None;
		}
		Some(block)
	}
}

#[cfg(unix)]
impl Drop for WriteBlock {
	fn drop(&mut self) {
		use std::os::unix::fs::PermissionsExt;
		let _ = fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700));
	}
}

/// A stored song record with the given fingerprint (its id follows from it).
pub fn record_json(fingerprint: &str, name: &str, path: &str) -> serde_json::Value {
	serde_json::json!({
		"id": format!("s-{}", &fingerprint[..12]),
		"fingerprint": fingerprint,
		"path": path,
		"added_at": "2026-01-01T00:00:00Z",
		"name": name,
		"artist": null, "album": null, "genre": null, "year": null, "charter": null,
		"length_ms": null, "delay_ms": null,
		"chart_file": "notes.chart",
		"total_bytes": 10,
		"image_count": 0,
		"audio": [],
	})
}

/// Writes `songs.json` with these records, in the game's extension folder.
pub fn write_records(layout: &DataDirLayout, game: &GameId, records: &[serde_json::Value]) {
	let dir = reforgeon_gh3::ext_data::ensure_ext_dir(layout, game).expect("dir");
	let file = serde_json::json!({
		"schema_version": 1,
		"updated_at": "2026-01-01T00:00:00Z",
		"songs": records,
	});
	fs::write(
		dir.join("songs.json"),
		serde_json::to_vec_pretty(&file).expect("json"),
	)
	.expect("write");
}

/// Makes a link to a folder: a junction on Windows (no privilege needed), a symbolic link on
/// Unix. `Err` carries why it could not be made.
pub fn dir_link(target: &Path, link: &Path) -> Result<(), String> {
	#[cfg(windows)]
	{
		junction(target, link)
	}
	#[cfg(unix)]
	{
		std::os::unix::fs::symlink(target, link).map_err(|e| e.to_string())
	}
}
