//! The per-game song library (EPIC-020 D-5): `songs.json`, schema 1.
//!
//! The file lives in the game's extension directory under the data directory and holds one
//! record per song with the absolute path of the user's pack folder. It is local data: the
//! path is never put in an event, a report or an error. Every load checks the whole file
//! again, so a tampered record cannot make the extension touch another place; a path that
//! the core screening does not return unchanged (a network, namespace, device or relative
//! path) is refused without being opened.
//!
//! One writer at a time takes the extension directory's operating-system lock, reads the
//! file again under it, changes the records and writes the file once with the core's
//! `write_versioned`. Removing a song deletes its record only, never a file of the pack.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicBool, Ordering};

use reforgeon_core::{
	DataDirLayout, GameId, PathUse, SchemaPolicy, read_versioned, screen_user_path, utc_now,
	write_versioned,
};
use serde::{Deserialize, Serialize};

use crate::error::{GhCode, GhError};
use crate::ext_data::{ExtLock, ensure_ext_dir, ext_dir};
use crate::limits::{
	DELAY_MS_MAX, INI_MAX_TEXT_CHARS, LENGTH_MS_MAX, LIBRARY_MAX_BYTES, LIBRARY_MAX_PATH_BYTES,
	LIBRARY_MAX_SONGS, PACK_MAX_AUDIO_BYTES, PACK_MAX_ENTRIES, PACK_MAX_NAME_BYTES,
	PACK_MAX_TOTAL_BYTES,
};
use crate::model::{AudioKind, AudioRole};
use crate::pack::{PackReport, is_safe_name};
use crate::textin::check_text;

const LIBRARY_FILE: &str = "songs.json";
const SCHEMA: u32 = 1;
const POLICY: SchemaPolicy = SchemaPolicy::new(SCHEMA);
const ID_PREFIX: &str = "s-";
const ID_HEX_DIGITS: usize = 12;

const ROLES: &[&str] = &[
	"song", "guitar", "rhythm", "drums", "vocals", "crowd", "preview", "other",
];
const KINDS: &[&str] = &["ogg", "opus", "mp3", "wav"];

fn corrupt() -> GhError {
	GhError::new(
		GhCode::InvalidValue,
		"the stored song library is corrupt or from a newer version",
	)
}

fn write_failed() -> GhError {
	GhError::new(GhCode::InvalidValue, "cannot write the song library")
}

fn is_lower_hex(text: &str, len: usize) -> bool {
	text.len() == len && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A song id: `s-` and the first 12 hex digits of the pack fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SongId(String);

impl SongId {
	/// The id of the pack with this fingerprint.
	///
	/// # Errors
	/// `RF-GH-007` when `fingerprint` is not 64 lower-case hexadecimal digits.
	pub fn from_fingerprint(fingerprint: &str) -> Result<Self, GhError> {
		if !is_lower_hex(fingerprint, 64) {
			return Err(GhError::new(
				GhCode::InvalidValue,
				"the fingerprint is not valid",
			));
		}
		Ok(Self(format!(
			"{ID_PREFIX}{}",
			&fingerprint[..ID_HEX_DIGITS]
		)))
	}

	/// Parses a song id typed by the user.
	///
	/// # Errors
	/// `RF-GH-007` for anything that is not `s-` and 12 lower-case hexadecimal digits.
	pub fn parse(text: &str) -> Result<Self, GhError> {
		match text.strip_prefix(ID_PREFIX) {
			Some(rest) if is_lower_hex(rest, ID_HEX_DIGITS) => Ok(Self(text.to_owned())),
			_ => Err(GhError::new(
				GhCode::InvalidValue,
				"a song id is s- and 12 lower-case hexadecimal digits",
			)),
		}
	}

	#[must_use]
	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// An audio file of a stored song.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioRecord {
	pub role: String,
	pub file_name: String,
	pub size: u64,
	pub sha256: String,
	pub kind: String,
}

/// One stored song. `path` is the user's pack folder: local data, never shown elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SongRecord {
	pub id: String,
	pub fingerprint: String,
	pub path: String,
	pub added_at: String,
	pub name: String,
	pub artist: Option<String>,
	pub album: Option<String>,
	pub genre: Option<String>,
	pub year: Option<String>,
	pub charter: Option<String>,
	pub length_ms: Option<u32>,
	pub delay_ms: Option<i32>,
	pub chart_file: String,
	pub total_bytes: u64,
	pub image_count: u32,
	pub audio: Vec<AudioRecord>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LibraryFile {
	schema_version: u32,
	updated_at: String,
	songs: Vec<SongRecord>,
}

fn role_name(role: AudioRole) -> &'static str {
	match role {
		AudioRole::Song => "song",
		AudioRole::Guitar => "guitar",
		AudioRole::Rhythm => "rhythm",
		AudioRole::Drums => "drums",
		AudioRole::Vocals => "vocals",
		AudioRole::Crowd => "crowd",
		AudioRole::Preview => "preview",
		AudioRole::Other => "other",
	}
}

fn kind_name(kind: AudioKind) -> &'static str {
	match kind {
		AudioKind::Ogg => "ogg",
		AudioKind::Opus => "opus",
		AudioKind::Mp3 => "mp3",
		AudioKind::Wav => "wav",
	}
}

/// Builds the stored record of a validated pack.
///
/// # Errors
/// `RF-GH-003` when the pack folder's path cannot be stored and loaded again (see
/// [`path_can_be_stored`]); `RF-GH-007` for an invalid fingerprint.
fn record_of(report: &PackReport, now: &str) -> Result<SongRecord, GhError> {
	let path = path_can_be_stored(&report.folder)
		.then(|| report.folder.to_str())
		.flatten()
		.ok_or_else(|| {
			GhError::new(
				GhCode::PackRejected,
				"the pack folder path cannot be stored in the library",
			)
		})?;
	let meta = &report.meta;
	Ok(SongRecord {
		id: SongId::from_fingerprint(&report.fingerprint)?.0,
		fingerprint: report.fingerprint.clone(),
		path: path.to_owned(),
		added_at: now.to_owned(),
		name: meta.name.clone(),
		artist: meta.artist.clone(),
		album: meta.album.clone(),
		genre: meta.genre.clone(),
		year: meta.year.clone(),
		charter: meta.charter.clone(),
		length_ms: meta.length_ms,
		delay_ms: meta.delay_ms,
		chart_file: report.chart_file.clone(),
		total_bytes: report.total_bytes,
		image_count: report.image_count,
		audio: report
			.audio
			.iter()
			.map(|a| AudioRecord {
				role: role_name(a.role).to_owned(),
				file_name: a.file_name.clone(),
				size: a.size,
				sha256: a.sha256.clone(),
				kind: kind_name(a.kind).to_owned(),
			})
			.collect(),
	})
}

fn is_safe_relative(name: &str) -> bool {
	!name.is_empty() && name.split('/').all(is_safe_name)
}

fn optional_text(value: Option<&String>) -> bool {
	value.is_none_or(|v| check_text(v, INI_MAX_TEXT_CHARS).is_ok())
}

/// The path check of a stored record: absolute, plain components, and returned unchanged by
/// the core screening. Nothing on disk is looked at.
fn path_is_acceptable(text: &str) -> bool {
	let path = Path::new(text);
	path.is_absolute()
		&& !path
			.components()
			.any(|c| matches!(c, Component::CurDir | Component::ParentDir))
		&& screen_user_path(path, PathUse::Read).is_ok_and(|screened| screened == path)
}

/// The one rule for a path that is stored in the library: valid text, at most
/// `LIBRARY_MAX_PATH_BYTES` long, and acceptable on load (see `path_is_acceptable`).
fn path_text_ok(text: &str) -> bool {
	text.len() <= LIBRARY_MAX_PATH_BYTES && path_is_acceptable(text)
}

/// True when `path` can be stored in the library and loaded again. The import, the record
/// builder and the loader all use this one check, so a path that passes it never makes a
/// later load fail. A path that is not valid Unicode, is relative, is too long, or is not
/// returned unchanged by the core screening does not pass.
#[must_use]
pub fn path_can_be_stored(path: &Path) -> bool {
	path.to_str().is_some_and(path_text_ok)
}

fn record_is_valid(record: &SongRecord) -> bool {
	is_lower_hex(&record.fingerprint, 64)
		&& SongId::from_fingerprint(&record.fingerprint).is_ok_and(|id| id.0 == record.id)
		&& path_text_ok(&record.path)
		&& record.added_at.len() <= 40
		&& check_text(&record.added_at, 40).is_ok()
		&& !record.name.is_empty()
		&& check_text(&record.name, INI_MAX_TEXT_CHARS).is_ok()
		&& [
			&record.artist,
			&record.album,
			&record.genre,
			&record.year,
			&record.charter,
		]
		.into_iter()
		.all(|v| optional_text(v.as_ref()))
		&& record.length_ms.is_none_or(|v| v <= LENGTH_MS_MAX)
		&& record
			.delay_ms
			.is_none_or(|v| (-DELAY_MS_MAX..=DELAY_MS_MAX).contains(&v))
		&& is_safe_relative(&record.chart_file)
		&& record.total_bytes <= PACK_MAX_TOTAL_BYTES
		&& usize::try_from(record.image_count).is_ok_and(|n| n <= PACK_MAX_ENTRIES)
		&& record.audio.len() <= PACK_MAX_ENTRIES
		&& record.audio.iter().all(|a| {
			ROLES.contains(&a.role.as_str())
				&& KINDS.contains(&a.kind.as_str())
				&& is_safe_relative(&a.file_name)
				&& is_lower_hex(&a.sha256, 64)
				&& a.size <= PACK_MAX_AUDIO_BYTES
		})
}

/// Characters of the longest relative name inside a pack: four names (three folders and a
/// file), each at most `PACK_MAX_NAME_BYTES`, and three separators.
const RELATIVE_NAME_MAX: u64 = (4 * PACK_MAX_NAME_BYTES + 3) as u64;

/// An upper bound of the weight of one stored record without its folder path, worked out
/// from the existing limits: six text fields of at most 128 characters (4 bytes each), the
/// chart name, and at most 128 audio entries (the pack's entry limit) with a relative name
/// each. A record never needs more, so one record cannot by itself fill the library file
/// (the assertion below, and a test that builds this worst case).
pub const RECORD_MAX_BYTES: u64 = 4096
	+ 6 * (4 * INI_MAX_TEXT_CHARS as u64 + 64)
	+ RELATIVE_NAME_MAX
	+ PACK_MAX_ENTRIES as u64 * (RELATIVE_NAME_MAX + 300);

const _: () = assert!(
	RECORD_MAX_BYTES + LIBRARY_MAX_PATH_BYTES as u64 + 1024 <= LIBRARY_MAX_BYTES,
	"one record must fit the library file with room to spare"
);

/// Counts the bytes and the line breaks that are written, and keeps nothing.
struct Counter {
	bytes: u64,
	lines: u64,
}

impl std::io::Write for Counter {
	fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
		self.bytes = self.bytes.saturating_add(buf.len() as u64);
		self.lines = self
			.lines
			.saturating_add(buf.iter().fold(0u64, |n, b| n + u64::from(*b == b'\n')));
		Ok(buf.len())
	}

	fn flush(&mut self) -> std::io::Result<()> {
		Ok(())
	}
}

/// The bytes that one record adds to `songs.json` in the form `write_versioned` writes:
/// its own pretty text, four spaces of indentation on each line, and the separator.
#[must_use]
pub fn record_weight(record: &SongRecord) -> u64 {
	let mut counter = Counter { bytes: 0, lines: 0 };
	// Writing to a counter cannot fail; a serialisation error would count what was written.
	let _ = serde_json::to_writer_pretty(&mut counter, record);
	counter
		.bytes
		.saturating_add(4 * (counter.lines + 1))
		.saturating_add(2)
}

/// The size of the file with no song, in the form `write_versioned` writes.
fn empty_len() -> u64 {
	let file = LibraryFile {
		schema_version: SCHEMA,
		updated_at: "0000-00-00T00:00:00Z".to_owned(),
		songs: Vec::new(),
	};
	to_file_bytes(&file).map_or(0, |bytes| bytes.len() as u64)
}

/// The exact bytes `write_versioned` writes for `file`: the record as a JSON value, pretty,
/// and a final line break.
fn to_file_bytes(file: &LibraryFile) -> Result<Vec<u8>, GhError> {
	let value = serde_json::to_value(file).map_err(|_| write_failed())?;
	let mut bytes = serde_json::to_vec_pretty(&value).map_err(|_| write_failed())?;
	bytes.push(b'\n');
	Ok(bytes)
}

/// The size of the file that holds these songs, worked out from the records without
/// building the file. A test compares it with the real file.
#[must_use]
pub fn encoded_len(songs: &[SongRecord]) -> u64 {
	SizeTally::of(songs).total()
}

/// The running size of a library file while songs are collected.
#[derive(Debug, Clone, Copy)]
pub struct SizeTally {
	songs: usize,
	weights: u64,
}

impl SizeTally {
	#[must_use]
	pub fn of(songs: &[SongRecord]) -> Self {
		let mut tally = Self {
			songs: 0,
			weights: 0,
		};
		for record in songs {
			tally.add(record_weight(record));
		}
		tally
	}

	/// The file size now.
	#[must_use]
	pub fn total(&self) -> u64 {
		self.total_with(None)
	}

	/// The file size if one record of this weight were added.
	#[must_use]
	pub fn total_with(&self, extra: Option<u64>) -> u64 {
		let (songs, weights) = match extra {
			Some(w) => (self.songs + 1, self.weights.saturating_add(w)),
			None => (self.songs, self.weights),
		};
		if songs == 0 {
			empty_len()
		} else {
			empty_len().saturating_add(2).saturating_add(weights)
		}
	}

	pub fn add(&mut self, weight: u64) {
		self.songs += 1;
		self.weights = self.weights.saturating_add(weight);
	}
}

/// The weight a pack's record would add, or why it cannot be stored.
///
/// # Errors
/// As the record builder: `RF-GH-003` for a folder path that cannot be stored.
pub fn weight_of_report(report: &PackReport) -> Result<u64, GhError> {
	Ok(record_weight(&record_of(report, "0000-00-00T00:00:00Z")?))
}

/// The id a pack's record would get.
///
/// # Errors
/// `RF-GH-007` for an invalid fingerprint.
pub fn id_of_report(report: &PackReport) -> Result<SongId, GhError> {
	SongId::from_fingerprint(&report.fingerprint)
}

/// The checks of a whole library, used by the load and again before every save: at most
/// `LIBRARY_MAX_SONGS` songs, every record valid, no id and no fingerprint twice, and a file
/// that fits `max_bytes`.
fn validate_all(songs: &[SongRecord], max_bytes: u64) -> Result<(), GhError> {
	if songs.len() > LIBRARY_MAX_SONGS {
		return Err(corrupt());
	}
	let mut ids = HashSet::new();
	let mut prints = HashSet::new();
	for record in songs {
		if !record_is_valid(record)
			|| !ids.insert(record.id.as_str())
			|| !prints.insert(record.fingerprint.as_str())
		{
			return Err(corrupt());
		}
	}
	if encoded_len(songs) > max_bytes {
		return Err(GhError::new(
			GhCode::PackRejected,
			"the song library would be too large",
		));
	}
	Ok(())
}

/// Reads `songs.json` and checks every record. An absent file is an empty library; a file
/// that cannot be looked at is an error, never an empty library.
fn load(path: &Path, max_bytes: u64) -> Result<Vec<SongRecord>, GhError> {
	match fs::symlink_metadata(path) {
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
		Err(_) => return Err(corrupt()),
		Ok(_) => {}
	}
	let file: LibraryFile = read_versioned(path, &POLICY).map_err(|_| corrupt())?;
	validate_all(&file.songs, max_bytes).map_err(|_| corrupt())?;
	Ok(file.songs)
}

/// Checks the whole list again and writes it once.
fn save(path: &Path, songs: Vec<SongRecord>, max_bytes: u64) -> Result<(), GhError> {
	validate_all(&songs, max_bytes)?;
	let file = LibraryFile {
		schema_version: SCHEMA,
		updated_at: utc_now(),
		songs,
	};
	write_versioned(path, &file, &POLICY).map_err(|_| write_failed())
}

/// The result of [`Library::add_all`]: a song is added or skipped by its index in `reports`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddOutcome {
	/// The cancellation flag was set before anything was written.
	Cancelled,
	Done {
		/// `(index, id)` of the songs that were added, in order.
		added: Vec<(usize, SongId)>,
		/// `(index, code)` of the songs that were not: `RF-GH-004` for an id or fingerprint
		/// already taken, `RF-GH-003` when the library has no room or no bytes left.
		skipped: Vec<(usize, GhCode)>,
	},
}

/// A read-only copy of the library at one moment.
#[derive(Debug)]
pub struct Library {
	songs: Vec<SongRecord>,
}

impl Library {
	/// Reads the library of `game`. Creates nothing.
	///
	/// # Errors
	/// `RF-GH-007` when the stored file is corrupt, from a newer version, not a regular file,
	/// or holds a record that fails the checks (including a path the screening refuses).
	pub fn open(layout: &DataDirLayout, game: &GameId) -> Result<Self, GhError> {
		let path = ext_dir(layout, game)?.join(LIBRARY_FILE);
		Ok(Self {
			songs: load(&path, LIBRARY_MAX_BYTES)?,
		})
	}

	#[must_use]
	pub fn songs(&self) -> &[SongRecord] {
		&self.songs
	}

	#[must_use]
	pub fn get(&self, id: &SongId) -> Option<&SongRecord> {
		self.songs.iter().find(|s| s.id == id.0)
	}

	/// Adds one validated pack. See [`Library::add_all`].
	///
	/// # Errors
	/// `RF-GH-004` when the song, or its id, is already in the library; `RF-GH-003` when the
	/// library has no room; otherwise as [`Library::add_all`].
	pub fn add(
		layout: &DataDirLayout,
		game: &GameId,
		report: &PackReport,
		cancel: &AtomicBool,
	) -> Result<Option<SongId>, GhError> {
		let outcome = Self::add_all(layout, game, std::slice::from_ref(report), cancel)?;
		let AddOutcome::Done { mut added, skipped } = outcome else {
			return Ok(None);
		};
		if let Some((_, id)) = added.pop() {
			return Ok(Some(id));
		}
		let code = skipped.first().map_or(GhCode::SongState, |s| s.1);
		Err(GhError::new(code, skipped_text(code)))
	}

	/// Adds validated packs in one write, under the writer lock. The checks run on the file
	/// as it is under the lock: a song whose fingerprint or id is taken (in the library or
	/// earlier in `reports`), or that would not fit the song count or the byte limit, is
	/// skipped by index; the others are added. Nothing is written when none is added.
	///
	/// # Errors
	/// `RF-GH-007` for a bad stored file or a failed write. A failed write leaves the
	/// previous file as it was.
	pub fn add_all(
		layout: &DataDirLayout,
		game: &GameId,
		reports: &[PackReport],
		cancel: &AtomicBool,
	) -> Result<AddOutcome, GhError> {
		Self::add_all_with_limit(layout, game, reports, cancel, LIBRARY_MAX_BYTES)
	}

	/// [`Library::add_all`] with a chosen byte limit (a crate-private test seam).
	pub(crate) fn add_all_with_limit(
		layout: &DataDirLayout,
		game: &GameId,
		reports: &[PackReport],
		cancel: &AtomicBool,
		max_bytes: u64,
	) -> Result<AddOutcome, GhError> {
		if cancel.load(Ordering::SeqCst) {
			return Ok(AddOutcome::Cancelled);
		}
		let now = utc_now();
		let done = Self::modify(layout, game, cancel, max_bytes, |songs| {
			let mut tally = SizeTally::of(songs);
			let mut ids: HashSet<String> = songs.iter().map(|s| s.id.clone()).collect();
			let mut prints: HashSet<String> = songs.iter().map(|s| s.fingerprint.clone()).collect();
			let mut added = Vec::new();
			let mut skipped = Vec::new();
			for (index, report) in reports.iter().enumerate() {
				let record = match record_of(report, &now) {
					Ok(record) => record,
					Err(e) => {
						skipped.push((index, e.code));
						continue;
					}
				};
				if prints.contains(&record.fingerprint) || ids.contains(&record.id) {
					skipped.push((index, GhCode::SongState));
					continue;
				}
				let weight = record_weight(&record);
				if songs.len() >= LIBRARY_MAX_SONGS || tally.total_with(Some(weight)) > max_bytes {
					skipped.push((index, GhCode::PackRejected));
					continue;
				}
				tally.add(weight);
				ids.insert(record.id.clone());
				prints.insert(record.fingerprint.clone());
				added.push((index, SongId(record.id.clone())));
				songs.push(record);
			}
			let changed = !added.is_empty();
			Ok(((added, skipped), changed))
		})?;
		Ok(match done {
			None => AddOutcome::Cancelled,
			Some((added, skipped)) => AddOutcome::Done { added, skipped },
		})
	}

	/// Removes the record of a song. Never touches a file of the pack.
	///
	/// # Errors
	/// `RF-GH-004` when the song is not in the library; `RF-GH-007` for a bad stored file or
	/// a failed write.
	pub fn remove(
		layout: &DataDirLayout,
		game: &GameId,
		id: &SongId,
	) -> Result<SongRecord, GhError> {
		let never = AtomicBool::new(false);
		Self::modify(layout, game, &never, LIBRARY_MAX_BYTES, |songs| {
			let at = songs
				.iter()
				.position(|s| s.id == id.0)
				.ok_or_else(|| GhError::new(GhCode::SongState, "the song is not in the library"))?;
			Ok((songs.remove(at), true))
		})?
		.ok_or_else(write_failed)
	}

	/// Takes the writer lock, loads the file, applies `change` and, when it says that
	/// something changed, checks the whole list again and writes once. The cancellation flag
	/// is looked at again after the lock, before the write.
	fn modify<T>(
		layout: &DataDirLayout,
		game: &GameId,
		cancel: &AtomicBool,
		max_bytes: u64,
		change: impl FnOnce(&mut Vec<SongRecord>) -> Result<(T, bool), GhError>,
	) -> Result<Option<T>, GhError> {
		let dir = ensure_ext_dir(layout, game)?;
		let _lock = ExtLock::acquire(&dir)?;
		let path = dir.join(LIBRARY_FILE);
		let mut songs = load(&path, max_bytes)?;
		let (out, changed) = change(&mut songs)?;
		if cancel.load(Ordering::SeqCst) {
			return Ok(None);
		}
		if changed {
			save(&path, songs, max_bytes)?;
		}
		Ok(Some(out))
	}
}

fn skipped_text(code: GhCode) -> &'static str {
	if code == GhCode::SongState {
		"the song, or its id, is already in the library"
	} else {
		"the song library has no room for this song"
	}
}

#[cfg(test)]
pub(crate) mod tests {
	use std::path::Path;
	use std::sync::atomic::AtomicBool;

	use super::*;
	use crate::ini::SongMeta;

	fn never() -> AtomicBool {
		AtomicBool::new(false)
	}

	/// A made-up report whose fingerprint is `prefix` followed by `tail` zeros and ones.
	pub(crate) fn report(
		folder: &Path,
		prefix: &str,
		tail: char,
		artist: Option<&str>,
	) -> PackReport {
		PackReport {
			folder: folder.to_path_buf(),
			meta: SongMeta {
				name: format!("Song {prefix}{tail}"),
				artist: artist.map(str::to_owned),
				..SongMeta::default()
			},
			chart_file: "notes.chart".to_owned(),
			chart_format: "chart",
			chart_ignored: 0,
			audio: Vec::new(),
			image_count: 0,
			total_bytes: 10,
			fingerprint: format!("{prefix}{}", tail.to_string().repeat(64 - prefix.len())),
			unmatched_streams: Vec::new(),
			notes: Vec::new(),
		}
	}

	fn data() -> (tempfile::TempDir, DataDirLayout, GameId) {
		let root = tempfile::tempdir().expect("data dir");
		let layout = DataDirLayout::new(root.path());
		layout.ensure_dirs().expect("layout");
		(root, layout, GameId::new("SLUS-21672").expect("id"))
	}

	#[test]
	fn the_computed_size_is_the_size_of_the_written_file() {
		let (root, layout, game) = data();
		let folder = root.path().to_path_buf();
		let empty = root.path().join("empty.json");
		save(&empty, Vec::new(), LIBRARY_MAX_BYTES).expect("saved");
		assert_eq!(fs::metadata(&empty).expect("meta").len(), encoded_len(&[]));
		let path = ext_dir(&layout, &game).expect("dir").join(LIBRARY_FILE);
		for (n, artist) in [None, Some("Somebody \"quoted\""), Some("")]
			.into_iter()
			.enumerate()
		{
			let report = report(&folder, &format!("{n:012x}"), 'a', artist);
			Library::add(&layout, &game, &report, &never()).expect("added");
			let songs = Library::open(&layout, &game)
				.expect("open")
				.songs()
				.to_vec();
			assert_eq!(songs.len(), n + 1);
			assert_eq!(
				fs::metadata(&path).expect("meta").len(),
				encoded_len(&songs),
				"{} songs",
				n + 1
			);
		}
	}

	#[test]
	fn the_limit_is_exact_on_both_sides() {
		let (root, ..) = data();
		let records: Vec<SongRecord> = (0..3)
			.map(|n| {
				record_of(&report(root.path(), &format!("{n:012x}"), 'b', None), "x")
					.expect("record")
			})
			.collect();
		let total = encoded_len(&records);
		assert!(validate_all(&records, total).is_ok());
		let over = validate_all(&records, total - 1).expect_err("one byte over");
		assert_eq!(over.code, GhCode::PackRejected);
	}

	#[test]
	fn the_worst_case_record_stays_inside_the_bound() {
		let wide = "\u{1D11E}".repeat(INI_MAX_TEXT_CHARS);
		let name = |part: &str| vec![part.repeat(PACK_MAX_NAME_BYTES); 4].join("/");
		let record = SongRecord {
			id: "s-000000000000".to_owned(),
			fingerprint: "0".repeat(64),
			path: String::new(),
			added_at: "2026-01-01T00:00:00Z".to_owned(),
			name: wide.clone(),
			artist: Some(wide.clone()),
			album: Some(wide.clone()),
			genre: Some(wide.clone()),
			year: Some(wide.clone()),
			charter: Some(wide),
			length_ms: Some(LENGTH_MS_MAX),
			delay_ms: Some(-DELAY_MS_MAX),
			chart_file: name("c"),
			total_bytes: PACK_MAX_TOTAL_BYTES,
			image_count: u32::MAX,
			audio: (0..PACK_MAX_ENTRIES)
				.map(|_| AudioRecord {
					role: "preview".to_owned(),
					file_name: name("a"),
					size: PACK_MAX_AUDIO_BYTES,
					sha256: "f".repeat(64),
					kind: "opus".to_owned(),
				})
				.collect(),
		};
		assert!(record_weight(&record) <= RECORD_MAX_BYTES);
		let mut with_path = record;
		with_path.path = "p".repeat(LIBRARY_MAX_PATH_BYTES);
		assert!(record_weight(&with_path) <= RECORD_MAX_BYTES + LIBRARY_MAX_PATH_BYTES as u64);
		assert!(record_weight(&with_path) + empty_len() + 2 < LIBRARY_MAX_BYTES);
	}

	#[test]
	fn the_shared_path_check_has_one_answer_everywhere() {
		let (root, ..) = data();
		assert!(path_can_be_stored(root.path()));
		assert!(!path_can_be_stored(Path::new("relative/dir")));
		assert!(!path_can_be_stored(
			&root.path().join("a".repeat(LIBRARY_MAX_PATH_BYTES))
		));
		assert!(!path_can_be_stored(
			&root.path().join("x").join("..").join("y")
		));
		#[cfg(windows)]
		{
			use std::os::windows::ffi::OsStringExt;
			let odd = std::ffi::OsString::from_wide(&[0x61, 0xD800]);
			assert!(!path_can_be_stored(&root.path().join(odd)));
			assert!(!path_can_be_stored(Path::new(r"\\server\share\x")));
		}
		#[cfg(unix)]
		{
			use std::os::unix::ffi::OsStringExt;
			let odd = std::ffi::OsString::from_vec(vec![b'a', 0xFF]);
			assert!(!path_can_be_stored(&root.path().join(odd)));
		}
	}

	#[test]
	fn two_songs_with_the_same_id_are_not_saved_together_and_the_library_stays_readable() {
		let (root, layout, game) = data();
		let first = report(root.path(), "abcdefabcdef", '1', None);
		let clash = report(root.path(), "abcdefabcdef", '2', None);
		assert_ne!(first.fingerprint, clash.fingerprint);
		// In one batch: the later song is skipped by index.
		let outcome = Library::add_all(&layout, &game, &[first.clone(), clash.clone()], &never())
			.expect("no error");
		let AddOutcome::Done { added, skipped } = outcome else {
			panic!("not cancelled");
		};
		assert_eq!(added.len(), 1);
		assert_eq!(added[0].0, 0);
		assert_eq!(skipped, [(1, GhCode::SongState)]);
		assert_eq!(
			Library::open(&layout, &game).expect("opens").songs().len(),
			1
		);
		// Against a saved song, through the single add and through add_all.
		let before =
			fs::read(ext_dir(&layout, &game).expect("dir").join(LIBRARY_FILE)).expect("read");
		let refused = Library::add(&layout, &game, &clash, &never()).expect_err("clash");
		assert_eq!(refused.code, GhCode::SongState);
		let outcome = Library::add_all(&layout, &game, &[clash], &never()).expect("no error");
		assert_eq!(
			outcome,
			AddOutcome::Done {
				added: Vec::new(),
				skipped: vec![(0, GhCode::SongState)]
			}
		);
		let after =
			fs::read(ext_dir(&layout, &game).expect("dir").join(LIBRARY_FILE)).expect("read");
		assert_eq!(before, after, "nothing was rewritten");
		assert_eq!(
			Library::open(&layout, &game).expect("opens").songs().len(),
			1
		);
	}

	#[test]
	fn a_save_that_would_break_the_load_checks_is_refused_and_keeps_the_old_file() {
		let (root, layout, game) = data();
		let report = report(root.path(), "000000000001", '1', None);
		Library::add(&layout, &game, &report, &never()).expect("added");
		let path = ext_dir(&layout, &game).expect("dir").join(LIBRARY_FILE);
		let before = fs::read(&path).expect("read");
		let mut songs = Library::open(&layout, &game)
			.expect("open")
			.songs()
			.to_vec();
		let mut twin = songs[0].clone();
		twin.fingerprint = format!("{}{}", &twin.fingerprint[..12], "9".repeat(52));
		songs.push(twin);
		assert!(save(&path, songs, LIBRARY_MAX_BYTES).is_err());
		assert_eq!(fs::read(&path).expect("read"), before);
	}

	#[test]
	fn songs_that_do_not_fit_are_skipped_by_index_and_the_others_are_added() {
		let (root, layout, game) = data();
		let long = "x".repeat(INI_MAX_TEXT_CHARS);
		let reports = [
			report(root.path(), "000000000001", '1', None),
			report(root.path(), "000000000002", '2', None),
			report(root.path(), "000000000003", '3', Some(&long)),
			report(root.path(), "000000000004", '4', None),
		];
		let weight = |i: usize| weight_of_report(&reports[i]).expect("weight");
		let fits = |ws: &[u64]| empty_len() + 2 + ws.iter().sum::<u64>();
		// Exactly enough for songs 0, 1 and 3: the large third one does not fit.
		let limit = fits(&[weight(0), weight(1), weight(3)]);
		assert!(weight(2) > weight(3));
		let outcome = Library::add_all_with_limit(&layout, &game, &reports, &never(), limit)
			.expect("no error");
		let AddOutcome::Done { added, skipped } = outcome else {
			panic!("not cancelled");
		};
		assert_eq!(added.iter().map(|a| a.0).collect::<Vec<_>>(), [0, 1, 3]);
		assert_eq!(skipped, [(2, GhCode::PackRejected)]);
		let size = fs::metadata(ext_dir(&layout, &game).expect("dir").join(LIBRARY_FILE))
			.expect("meta")
			.len();
		assert_eq!(size, limit, "the file is exactly the limit");
		assert_eq!(
			Library::open(&layout, &game).expect("opens").songs().len(),
			3
		);

		// One byte less: the last of the three no longer fits.
		let (_root2, layout2, game2) = data();
		let outcome = Library::add_all_with_limit(&layout2, &game2, &reports, &never(), limit - 1)
			.expect("no error");
		let AddOutcome::Done { added, skipped } = outcome else {
			panic!("not cancelled");
		};
		assert_eq!(added.iter().map(|a| a.0).collect::<Vec<_>>(), [0, 1]);
		assert_eq!(
			skipped,
			[(2, GhCode::PackRejected), (3, GhCode::PackRejected)]
		);
	}
}
