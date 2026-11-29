//! Import flow (EPIC-020 D-10, D-12).
//!
//! A folder of song folders is imported in stages: `scan` (list the song folders), then for
//! each song folder `validate` and `read` (the pack validator), then `register` (one write
//! of the library). The rights notice must be acknowledged first; nothing is read from the
//! folder before that. A bad song never blocks the others: it is listed as rejected, by its
//! position in the sorted list of song folders and its code, never by name or path.
//!
//! Cancellation is checked between song folders and again before the write, and is also what
//! a cancelled validation reports. A cancelled import writes nothing and is never listed as a
//! rejected song. The library is written once, at the end, by [`Library::add_all`]; a failure
//! of that write leaves the previous file as it was.
//!
//! The import folder is reached the same way as a pack folder (see the notes of
//! [`crate::pack`] on what is and is not covered): core screening, then the path is rebuilt
//! from its components, then a look without following links.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use reforgeon_core::{DataDirLayout, GameId, PathUse, screen_user_path};

use crate::error::{GhCode, GhError, PackRejection, Reason, RejectFile};
use crate::events::{ImportEvent, ImportStage, RejectedRef};
use crate::gate::SUPPORTED_GAMES;
use crate::library::{Library, SongId};
use crate::limits::{IMPORT_MAX_SCAN_ENTRIES, IMPORT_MAX_SONG_FOLDERS, LIBRARY_MAX_SONGS};
use crate::notice::require_accepted;
use crate::pack::{PackReport, PackStage, is_link, validate_pack_staged};

/// A song folder that was not imported. The folder name is not kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedSong {
	/// Place in the sorted list of song folders, from 1.
	pub position: usize,
	pub code: GhCode,
	/// Fixed reason text.
	pub reason: String,
}

/// What an import that ran to the end did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSummary {
	/// Song folders found.
	pub total: usize,
	pub added: Vec<SongId>,
	pub rejected: Vec<RejectedSong>,
}

impl ImportSummary {
	/// The rejected songs as the finished event lists them.
	#[must_use]
	pub fn rejected_refs(&self) -> Vec<RejectedRef> {
		self.rejected
			.iter()
			.map(|r| RejectedRef {
				position: r.position,
				code: r.code,
			})
			.collect()
	}
}

/// How an import ended. A cancellation is not an error and not a rejected song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportOutcome {
	Finished(ImportSummary),
	Cancelled,
}

fn folder_error(reason: Reason) -> GhError {
	PackRejection::new(RejectFile::Pack, reason).into()
}

/// Imports the song folders of `folder` into the library of `game`.
///
/// `sink` receives the events in order. Exactly one of `import.finished`, `import.cancelled`
/// and `import.failed` ends the run.
///
/// # Errors
/// `RF-GH-001` for another game; `RF-GH-005` before the notice is acknowledged;
/// `RF-GH-003` when the folder is not a plain folder, holds more than 2,000 song folders, or
/// the library has no room for them; `RF-GH-007` for a bad stored library or a failed write.
pub fn import(
	layout: &DataDirLayout,
	game: &GameId,
	folder: &Path,
	sink: &mut dyn FnMut(ImportEvent),
	cancel: &AtomicBool,
) -> Result<ImportOutcome, GhError> {
	let result = run(layout, game, folder, sink, cancel);
	match &result {
		Ok(ImportOutcome::Finished(summary)) => sink(ImportEvent::Finished {
			songs: summary.added.len(),
			rejected: summary.rejected_refs(),
		}),
		Ok(ImportOutcome::Cancelled) => sink(ImportEvent::Cancelled),
		Err(e) => sink(ImportEvent::Failed { code: e.code }),
	}
	result
}

/// The song folders of the import folder, sorted by name. Regular files are not song folders.
fn scan(folder: &Path) -> Result<Vec<PathBuf>, GhError> {
	let screened =
		screen_user_path(folder, PathUse::Read).map_err(|_| folder_error(Reason::FolderRefused))?;
	// As in the pack validator: only the rebuilt path is used, so that a trailing separator
	// cannot make the look follow a link.
	let root: PathBuf = screened.components().collect();
	let meta = fs::symlink_metadata(&root).map_err(|_| folder_error(Reason::ReadFailed))?;
	if is_link(&meta) {
		return Err(folder_error(Reason::Link));
	}
	if !meta.is_dir() {
		return Err(folder_error(Reason::NotAFolder));
	}
	let mut found: Vec<(OsString, PathBuf)> = Vec::new();
	let mut seen = 0usize;
	for item in fs::read_dir(&root).map_err(|_| folder_error(Reason::ReadFailed))? {
		let item = item.map_err(|_| folder_error(Reason::ReadFailed))?;
		seen += 1;
		if seen > IMPORT_MAX_SCAN_ENTRIES {
			return Err(too_many());
		}
		let path = item.path();
		let meta = fs::symlink_metadata(&path).map_err(|_| folder_error(Reason::ReadFailed))?;
		if meta.is_file() {
			continue;
		}
		found.push((item.file_name(), path));
		if found.len() > IMPORT_MAX_SONG_FOLDERS {
			return Err(too_many());
		}
	}
	found.sort_by(|a, b| a.0.cmp(&b.0));
	Ok(found.into_iter().map(|(_, path)| path).collect())
}

fn too_many() -> GhError {
	GhError::new(
		GhCode::PackRejected,
		"the import folder holds more song folders than allowed",
	)
}

fn run(
	layout: &DataDirLayout,
	game: &GameId,
	folder: &Path,
	sink: &mut dyn FnMut(ImportEvent),
	cancel: &AtomicBool,
) -> Result<ImportOutcome, GhError> {
	if !SUPPORTED_GAMES.contains(&game.as_str()) {
		return Err(GhError::new(
			GhCode::UnsupportedGame,
			"game is not supported by this extension",
		));
	}
	// Nothing is read from the folder before the notice is acknowledged.
	require_accepted(layout, game)?;
	if cancel.load(Ordering::SeqCst) {
		return Ok(ImportOutcome::Cancelled);
	}
	let candidates = scan(folder)?;
	let known: HashSet<String> = Library::open(layout, game)?
		.songs()
		.iter()
		.map(|s| s.fingerprint.clone())
		.collect();
	if known.len().saturating_add(candidates.len()) > LIBRARY_MAX_SONGS {
		return Err(GhError::new(
			GhCode::PackRejected,
			"the song library has no room for these song folders",
		));
	}
	let total = candidates.len();
	sink(ImportEvent::Started { total });
	sink(ImportEvent::Progress {
		stage: ImportStage::Scan,
		done: total,
		total,
	});

	let mut state = Collected {
		reports: Vec::new(),
		rejected: Vec::new(),
		seen: known,
	};
	let mut read_done = 0usize;
	for (index, path) in candidates.iter().enumerate() {
		if cancel.load(Ordering::SeqCst) {
			return Ok(ImportOutcome::Cancelled);
		}
		let mut validated = false;
		let result = validate_pack_staged(path, cancel, &mut |stage| match stage {
			PackStage::Validated => {
				validated = true;
				sink(ImportEvent::Progress {
					stage: ImportStage::Validate,
					done: index + 1,
					total,
				});
			}
			PackStage::Read => {
				read_done += 1;
				sink(ImportEvent::Progress {
					stage: ImportStage::Read,
					done: read_done,
					total,
				});
			}
		});
		match result {
			Ok(report) => state.take(index + 1, report),
			Err(rejection) if rejection.reason == Reason::Cancelled => {
				return Ok(ImportOutcome::Cancelled);
			}
			Err(rejection) => {
				if !validated {
					sink(ImportEvent::Progress {
						stage: ImportStage::Validate,
						done: index + 1,
						total,
					});
				}
				state.reject(index + 1, GhCode::PackRejected, rejection.to_string());
			}
		}
	}
	register(layout, game, total, state, sink, cancel)
}

/// What the loop gathered: the packs to add and the rejected songs.
struct Collected {
	reports: Vec<PackReport>,
	rejected: Vec<RejectedSong>,
	/// Fingerprints already in the library or already taken in this run.
	seen: HashSet<String>,
}

impl Collected {
	fn take(&mut self, position: usize, report: PackReport) {
		if self.seen.insert(report.fingerprint.clone()) {
			self.reports.push(report);
		} else {
			self.reject(
				position,
				GhCode::SongState,
				"the song is already in the library".to_owned(),
			);
		}
	}

	fn reject(&mut self, position: usize, code: GhCode, reason: String) {
		self.rejected.push(RejectedSong {
			position,
			code,
			reason,
		});
	}
}

/// The last stage: one write of the library for every accepted pack.
fn register(
	layout: &DataDirLayout,
	game: &GameId,
	total: usize,
	state: Collected,
	sink: &mut dyn FnMut(ImportEvent),
	cancel: &AtomicBool,
) -> Result<ImportOutcome, GhError> {
	let Collected {
		reports, rejected, ..
	} = state;
	let mut added = Vec::new();
	if !reports.is_empty() {
		if cancel.load(Ordering::SeqCst) {
			return Ok(ImportOutcome::Cancelled);
		}
		let count = reports.len();
		sink(ImportEvent::Progress {
			stage: ImportStage::Register,
			done: 0,
			total: count,
		});
		match Library::add_all(layout, game, &reports, cancel)? {
			None => return Ok(ImportOutcome::Cancelled),
			Some(ids) => added = ids,
		}
		sink(ImportEvent::Progress {
			stage: ImportStage::Register,
			done: count,
			total: count,
		});
	}
	Ok(ImportOutcome::Finished(ImportSummary {
		total,
		added,
		rejected,
	}))
}
