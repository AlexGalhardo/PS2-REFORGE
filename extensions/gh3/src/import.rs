//! Import flow (EPIC-020 D-10, D-12).
//!
//! A folder of song folders is imported in stages: `scan` (list the song folders), then for
//! each song folder `validate` and `read` (the pack validator), then `register` (one write
//! of the library). The rights notice must be acknowledged first; nothing is read from the
//! folder before that. A bad song never blocks the others: it is listed as rejected, by its
//! position in the sorted list of song folders and its code, never by name or path.
//!
//! What stops the whole import, and why: the notice, an unsupported game, an import folder
//! that is not a plain folder or whose path cannot be stored, more song folders than allowed
//! (a resource bound), a directory that cannot be listed (the list would not be complete), a
//! library that cannot be read, and a failed write (nothing is half written). Everything that
//! is about one song folder rejects that song only: an entry that cannot be looked at, a
//! link, a special file, a name that is not Unicode, a pack that fails validation, a song
//! whose fingerprint or id is taken, and a song that no longer fits the library file.
//!
//! Cancellation is checked between song folders and again before the write, and is also what
//! a cancelled validation reports. A cancelled import writes nothing and is never listed as a
//! rejected song. The library is written once, at the end, by [`Library::add_all`] under the
//! writer lock; the songs it adds are exactly the ones the result names.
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
use crate::library::{
	AddOutcome, Library, SizeTally, SongId, id_of_report, path_can_be_stored, weight_of_report,
};
use crate::limits::{
	IMPORT_MAX_SCAN_ENTRIES, IMPORT_MAX_SONG_FOLDERS, LIBRARY_MAX_BYTES, LIBRARY_MAX_SONGS,
};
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
/// `RF-GH-003` when the folder is not a plain folder or its path cannot be stored, holds more
/// than 2,000 song folders, or the library has no room for them; `RF-GH-007` for a bad stored
/// library or a failed write.
pub fn import(
	layout: &DataDirLayout,
	game: &GameId,
	folder: &Path,
	sink: &mut dyn FnMut(ImportEvent),
	cancel: &AtomicBool,
) -> Result<ImportOutcome, GhError> {
	import_with_limit(layout, game, folder, sink, cancel, LIBRARY_MAX_BYTES)
}

/// [`import`] with a chosen library byte limit (a crate-private test seam).
pub(crate) fn import_with_limit(
	layout: &DataDirLayout,
	game: &GameId,
	folder: &Path,
	sink: &mut dyn FnMut(ImportEvent),
	cancel: &AtomicBool,
	max_bytes: u64,
) -> Result<ImportOutcome, GhError> {
	let result = run(layout, game, folder, sink, cancel, max_bytes);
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

/// The song folders of the import folder, sorted by name. Regular files are not song
/// folders. An entry that cannot be looked at is a song folder that will be rejected.
fn scan(folder: &Path) -> Result<Vec<PathBuf>, GhError> {
	let screened =
		screen_user_path(folder, PathUse::Read).map_err(|_| folder_error(Reason::FolderRefused))?;
	// As in the pack validator: only the rebuilt path is used, so that a trailing separator
	// cannot make the look follow a link.
	let root: PathBuf = screened.components().collect();
	if !path_can_be_stored(&root) {
		return Err(GhError::new(
			GhCode::PackRejected,
			"the import folder path cannot be stored in the library",
		));
	}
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
		// An error of the listing itself means that the list may be incomplete: stop.
		let item = item.map_err(|_| folder_error(Reason::ReadFailed))?;
		seen += 1;
		if seen > IMPORT_MAX_SCAN_ENTRIES {
			return Err(too_many());
		}
		let path = item.path();
		// An entry that cannot be looked at is kept: the validator rejects that song alone.
		if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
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
	max_bytes: u64,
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
	let library = Library::open(layout, game)?;
	if library.songs().len().saturating_add(candidates.len()) > LIBRARY_MAX_SONGS {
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

	let mut state = Collected::new(&library, max_bytes);
	let mut read_done = 0usize;
	for (index, path) in candidates.iter().enumerate() {
		if cancel.load(Ordering::SeqCst) {
			return Ok(ImportOutcome::Cancelled);
		}
		let position = index + 1;
		// A path that the library could not store and load again rejects this song alone,
		// before anything in it is looked at.
		if !path_can_be_stored(path) {
			sink(ImportEvent::Progress {
				stage: ImportStage::Validate,
				done: position,
				total,
			});
			let why = PackRejection::new(RejectFile::Pack, Reason::BadName).to_string();
			state.reject(position, GhCode::PackRejected, why);
			continue;
		}
		let mut validated = false;
		let result = validate_pack_staged(path, cancel, &mut |stage| match stage {
			PackStage::Validated => {
				validated = true;
				sink(ImportEvent::Progress {
					stage: ImportStage::Validate,
					done: position,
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
			Ok(report) => state.take(position, report),
			Err(rejection) if rejection.reason == Reason::Cancelled => {
				return Ok(ImportOutcome::Cancelled);
			}
			Err(rejection) => {
				if !validated {
					sink(ImportEvent::Progress {
						stage: ImportStage::Validate,
						done: position,
						total,
					});
				}
				state.reject(position, GhCode::PackRejected, rejection.to_string());
			}
		}
	}
	register(layout, game, total, state, sink, cancel, max_bytes)
}

const ALREADY_TAKEN: &str = "the song, or its id, is already in the library";
const NO_ROOM: &str = "the song library has no room for this song";
const TOO_LARGE: &str = "the song library would be too large";

/// What the loop gathered: the packs to add, where they came from, and the rejected songs.
pub(crate) struct Collected {
	reports: Vec<PackReport>,
	/// Position of each report in the sorted list of song folders.
	positions: Vec<usize>,
	rejected: Vec<RejectedSong>,
	/// Fingerprints and ids already in the library or already taken in this run.
	prints: HashSet<String>,
	ids: HashSet<String>,
	tally: SizeTally,
	songs: usize,
	max_bytes: u64,
}

impl Collected {
	pub(crate) fn new(library: &Library, max_bytes: u64) -> Self {
		let songs = library.songs();
		Self {
			reports: Vec::new(),
			positions: Vec::new(),
			rejected: Vec::new(),
			prints: songs.iter().map(|s| s.fingerprint.clone()).collect(),
			ids: songs.iter().map(|s| s.id.clone()).collect(),
			tally: SizeTally::of(songs),
			songs: songs.len(),
			max_bytes,
		}
	}

	/// Keeps the pack, or rejects this position alone: its fingerprint or id is taken, or the
	/// library file would go over the limit with it.
	pub(crate) fn take(&mut self, position: usize, report: PackReport) {
		let (Ok(weight), Ok(id)) = (weight_of_report(&report), id_of_report(&report)) else {
			let why = PackRejection::new(RejectFile::Pack, Reason::BadName).to_string();
			self.reject(position, GhCode::PackRejected, why);
			return;
		};
		if self.prints.contains(&report.fingerprint) || self.ids.contains(id.as_str()) {
			self.reject(position, GhCode::SongState, ALREADY_TAKEN.to_owned());
		} else if self.songs >= LIBRARY_MAX_SONGS
			|| self.tally.total_with(Some(weight)) > self.max_bytes
		{
			self.reject(position, GhCode::PackRejected, TOO_LARGE.to_owned());
		} else {
			self.prints.insert(report.fingerprint.clone());
			self.ids.insert(id.as_str().to_owned());
			self.tally.add(weight);
			self.songs += 1;
			self.positions.push(position);
			self.reports.push(report);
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

/// The last stage: one write of the library for every accepted pack. What the write skips
/// under the lock (another writer took the id or the space) is rejected by position.
fn register(
	layout: &DataDirLayout,
	game: &GameId,
	total: usize,
	state: Collected,
	sink: &mut dyn FnMut(ImportEvent),
	cancel: &AtomicBool,
	max_bytes: u64,
) -> Result<ImportOutcome, GhError> {
	let Collected {
		reports,
		positions,
		mut rejected,
		..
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
		match Library::add_all_with_limit(layout, game, &reports, cancel, max_bytes)? {
			AddOutcome::Cancelled => return Ok(ImportOutcome::Cancelled),
			AddOutcome::Done {
				added: done,
				skipped,
			} => {
				added = done.into_iter().map(|(_, id)| id).collect();
				for (index, code) in skipped {
					let position = positions.get(index).copied().unwrap_or(0);
					let reason = if code == GhCode::SongState {
						ALREADY_TAKEN
					} else {
						NO_ROOM
					};
					rejected.push(RejectedSong {
						position,
						code,
						reason: reason.to_owned(),
					});
				}
			}
		}
		sink(ImportEvent::Progress {
			stage: ImportStage::Register,
			done: added.len(),
			total: count,
		});
	}
	rejected.sort_by_key(|r| r.position);
	Ok(ImportOutcome::Finished(ImportSummary {
		total,
		added,
		rejected,
	}))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::library::{encoded_len, tests::report};
	use crate::notice;

	const CHART: &str = "[Song]\n{\n  Resolution = 192\n  MusicStream = \"song.ogg\"\n}\n\
[SyncTrack]\n{\n  0 = B 120000\n}\n[ExpertSingle]\n{\n  0 = N 0 0\n}\n";

	fn data() -> (tempfile::TempDir, DataDirLayout, GameId) {
		let root = tempfile::tempdir().expect("data dir");
		let layout = DataDirLayout::new(root.path());
		layout.ensure_dirs().expect("layout");
		let game = GameId::new("SLUS-21672").expect("id");
		notice::accept(&layout, &game).expect("accepted");
		(root, layout, game)
	}

	fn song(root: &Path, name: &str, tag: &str, artist: Option<&str>) {
		let dir = root.join(name);
		fs::create_dir_all(&dir).expect("song folder");
		let extra = artist.map_or_else(String::new, |a| format!("artist = {a}\n"));
		let ini = format!("[song]\nname = Fixture {tag}\n{extra}");
		fs::write(dir.join("song.ini"), ini).expect("ini");
		fs::write(dir.join("notes.chart"), CHART).expect("chart");
		fs::write(dir.join("song.ogg"), format!("OggS-{tag}")).expect("audio");
	}

	fn run(
		layout: &DataDirLayout,
		game: &GameId,
		folder: &Path,
		max_bytes: u64,
		watch: &mut dyn FnMut(&ImportEvent),
	) -> ImportSummary {
		let outcome = import_with_limit(
			layout,
			game,
			folder,
			&mut |event| watch(&event),
			&AtomicBool::new(false),
			max_bytes,
		)
		.expect("no error");
		match outcome {
			ImportOutcome::Finished(summary) => summary,
			ImportOutcome::Cancelled => panic!("cancelled"),
		}
	}

	fn no_watch() -> impl FnMut(&ImportEvent) {
		|_| {}
	}

	/// The file size of the library after importing `names` of `folder`, with no limit.
	fn size_with(folder: &Path) -> u64 {
		let (_root, layout, game) = data();
		run(&layout, &game, folder, LIBRARY_MAX_BYTES, &mut no_watch());
		encoded_len(Library::open(&layout, &game).expect("open").songs())
	}

	#[test]
	fn a_later_song_with_the_same_id_is_rejected_alone_in_one_import() {
		let (root, layout, game) = data();
		let library = Library::open(&layout, &game).expect("open");
		let mut state = Collected::new(&library, LIBRARY_MAX_BYTES);
		state.take(1, report(root.path(), "abcdefabcdef", '1', None));
		state.take(2, report(root.path(), "abcdefabcdef", '2', None));
		state.take(3, report(root.path(), "123456123456", '3', None));
		assert_eq!(state.positions, [1, 3]);
		assert_eq!(state.rejected.len(), 1);
		assert_eq!(state.rejected[0].position, 2);
		assert_eq!(state.rejected[0].code, GhCode::SongState);
	}

	#[test]
	fn a_song_that_would_go_over_the_limit_is_rejected_alone_at_its_position() {
		let long = "y".repeat(100);
		let folder = tempfile::tempdir().expect("folder");
		song(folder.path(), "a", "one", None);
		song(folder.path(), "b", "two", None);
		song(folder.path(), "c", "big", Some(&long));
		song(folder.path(), "d", "four", None);
		// The library file of the three small songs is the limit, to the byte.
		let small = tempfile::tempdir().expect("small");
		for (name, tag) in [("a", "one"), ("b", "two"), ("d", "four")] {
			song(small.path(), name, tag, None);
		}
		let limit = size_with(small.path());
		let (_root, layout, game) = data();
		let summary = run(&layout, &game, folder.path(), limit, &mut no_watch());
		assert_eq!(summary.added.len(), 3);
		assert_eq!(summary.rejected.len(), 1);
		assert_eq!(summary.rejected[0].position, 3);
		assert_eq!(summary.rejected[0].code, GhCode::PackRejected);
		let songs = Library::open(&layout, &game)
			.expect("opens")
			.songs()
			.to_vec();
		assert_eq!(encoded_len(&songs), limit);

		// One byte less: the last small song no longer fits either.
		let (_root, layout, game) = data();
		let summary = run(&layout, &game, folder.path(), limit - 1, &mut no_watch());
		assert_eq!(summary.added.len(), 2);
		assert_eq!(
			summary
				.rejected
				.iter()
				.map(|r| r.position)
				.collect::<Vec<_>>(),
			[3, 4]
		);
	}

	#[test]
	fn another_writer_that_fills_the_space_before_the_save_rejects_the_songs_that_no_longer_fit() {
		let folder = tempfile::tempdir().expect("folder");
		for (name, tag) in [("a", "one"), ("b", "two"), ("c", "three")] {
			song(folder.path(), name, tag, None);
		}
		let limit = size_with(folder.path());
		let (root, layout, game) = data();
		let filler = report(root.path(), "fedcbafedcba", 'f', Some(&"z".repeat(100)));
		let filler_id = id_of_report(&filler).expect("id");
		let mut other_writer = |event: &ImportEvent| {
			// Just before the import writes, another writer takes space in the file.
			if matches!(
				event,
				ImportEvent::Progress {
					stage: ImportStage::Register,
					done: 0,
					..
				}
			) {
				let outcome = Library::add_all_with_limit(
					&layout,
					&game,
					std::slice::from_ref(&filler),
					&AtomicBool::new(false),
					limit,
				)
				.expect("the other writer");
				assert!(matches!(outcome, AddOutcome::Done { ref added, .. } if added.len() == 1));
			}
		};
		let summary = run(&layout, &game, folder.path(), limit, &mut other_writer);
		assert!(
			!summary.added.is_empty() && summary.added.len() < 3,
			"{summary:?}"
		);
		assert_eq!(summary.added.len() + summary.rejected.len(), 3);
		assert!(
			summary
				.rejected
				.iter()
				.all(|r| r.code == GhCode::PackRejected)
		);
		// The file holds the other writer's song and exactly the songs the result names.
		let library = Library::open(&layout, &game).expect("opens");
		let mut stored: Vec<&str> = library.songs().iter().map(|s| s.id.as_str()).collect();
		let mut named: Vec<&str> = summary.added.iter().map(SongId::as_str).collect();
		named.push(filler_id.as_str());
		stored.sort_unstable();
		named.sort_unstable();
		assert_eq!(stored, named);
		assert!(encoded_len(library.songs()) <= limit);
	}
}
