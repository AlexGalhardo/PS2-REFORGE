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
	DELAY_MS_MAX, INI_MAX_TEXT_CHARS, LENGTH_MS_MAX, LIBRARY_MAX_BYTES, LIBRARY_MAX_SONGS,
	PACK_MAX_AUDIO_BYTES, PACK_MAX_ENTRIES, PACK_MAX_TOTAL_BYTES,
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

fn record_of(report: &PackReport, now: &str) -> Result<SongRecord, GhError> {
	let path = report.folder.to_str().ok_or_else(|| {
		GhError::new(
			GhCode::InvalidValue,
			"the pack folder path is not valid text",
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

fn record_is_valid(record: &SongRecord) -> bool {
	is_lower_hex(&record.fingerprint, 64)
		&& SongId::from_fingerprint(&record.fingerprint).is_ok_and(|id| id.0 == record.id)
		&& path_is_acceptable(&record.path)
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

/// Reads `songs.json` and checks every record. An absent file is an empty library; a file
/// that cannot be looked at is an error, never an empty library.
fn load(path: &Path) -> Result<Vec<SongRecord>, GhError> {
	match fs::symlink_metadata(path) {
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
		Err(_) => return Err(corrupt()),
		Ok(_) => {}
	}
	let file: LibraryFile = read_versioned(path, &POLICY).map_err(|_| corrupt())?;
	if file.songs.len() > LIBRARY_MAX_SONGS {
		return Err(corrupt());
	}
	let mut ids = HashSet::new();
	let mut prints = HashSet::new();
	for record in &file.songs {
		if !record_is_valid(record)
			|| !ids.insert(record.id.as_str())
			|| !prints.insert(record.fingerprint.as_str())
		{
			return Err(corrupt());
		}
	}
	Ok(file.songs)
}

fn save(path: &Path, songs: Vec<SongRecord>) -> Result<(), GhError> {
	let file = LibraryFile {
		schema_version: SCHEMA,
		updated_at: utc_now(),
		songs,
	};
	let size = serde_json::to_vec_pretty(&file).map_or(u64::MAX, |bytes| bytes.len() as u64);
	if size > LIBRARY_MAX_BYTES {
		return Err(GhError::new(
			GhCode::PackRejected,
			"the song library would be too large",
		));
	}
	write_versioned(path, &file, &POLICY).map_err(|_| write_failed())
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
			songs: load(&path)?,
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
	/// As [`Library::add_all`].
	pub fn add(
		layout: &DataDirLayout,
		game: &GameId,
		report: &PackReport,
		cancel: &AtomicBool,
	) -> Result<Option<SongId>, GhError> {
		Ok(
			Self::add_all(layout, game, std::slice::from_ref(report), cancel)?
				.and_then(|mut ids| ids.pop()),
		)
	}

	/// Adds validated packs in one write, under the writer lock. `Ok(None)` means the
	/// cancellation flag was set before anything was written; the file is untouched.
	///
	/// # Errors
	/// `RF-GH-004` when a fingerprint is already in the library or repeats in `reports`;
	/// `RF-GH-003` when the library has no room; `RF-GH-007` for a bad stored file or a
	/// failed write. A failed write leaves the previous file as it was.
	pub fn add_all(
		layout: &DataDirLayout,
		game: &GameId,
		reports: &[PackReport],
		cancel: &AtomicBool,
	) -> Result<Option<Vec<SongId>>, GhError> {
		if cancel.load(Ordering::SeqCst) {
			return Ok(None);
		}
		let now = utc_now();
		Self::modify(layout, game, cancel, |songs| {
			if songs.len().saturating_add(reports.len()) > LIBRARY_MAX_SONGS {
				return Err(GhError::new(
					GhCode::PackRejected,
					"the song library has no room for these songs",
				));
			}
			let mut ids = Vec::with_capacity(reports.len());
			for report in reports {
				let record = record_of(report, &now)?;
				if songs.iter().any(|s| s.fingerprint == record.fingerprint) {
					return Err(GhError::new(
						GhCode::SongState,
						"the song is already in the library",
					));
				}
				ids.push(SongId(record.id.clone()));
				songs.push(record);
			}
			Ok(ids)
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
		Self::modify(layout, game, &never, |songs| {
			let at = songs
				.iter()
				.position(|s| s.id == id.0)
				.ok_or_else(|| GhError::new(GhCode::SongState, "the song is not in the library"))?;
			Ok(songs.remove(at))
		})?
		.ok_or_else(write_failed)
	}

	/// Takes the writer lock, loads the file, applies `change`, and writes once. The
	/// cancellation flag is looked at again after the lock, before the write.
	fn modify<T>(
		layout: &DataDirLayout,
		game: &GameId,
		cancel: &AtomicBool,
		change: impl FnOnce(&mut Vec<SongRecord>) -> Result<T, GhError>,
	) -> Result<Option<T>, GhError> {
		let dir = ensure_ext_dir(layout, game)?;
		let _lock = ExtLock::acquire(&dir)?;
		let path = dir.join(LIBRARY_FILE);
		let mut songs = load(&path)?;
		let out = change(&mut songs)?;
		if cancel.load(Ordering::SeqCst) {
			return Ok(None);
		}
		save(&path, songs)?;
		Ok(Some(out))
	}
}
