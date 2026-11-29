//! The import flow (TASK-418). Every pack is built here from made-up bytes.

mod support;

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use reforgeon_core::{DataDirLayout, GameId};
use reforgeon_gh3::events::{ImportEvent, ImportStage};
use reforgeon_gh3::ext_data::ensure_ext_dir;
use reforgeon_gh3::import::{ImportOutcome, ImportSummary, import};
use reforgeon_gh3::library::Library;
use reforgeon_gh3::limits::{IMPORT_MAX_SONG_FOLDERS, LIBRARY_MAX_SONGS};
use reforgeon_gh3::notice;
use reforgeon_gh3::{GhCode, GhError};
use serde_json::{Value, json};
use support::{block_writes_to, game, layout, put, snapshot, write_pack};

struct Run {
	outcome: Result<ImportOutcome, GhError>,
	events: Vec<ImportEvent>,
}

fn data() -> (tempfile::TempDir, DataDirLayout, GameId) {
	let root = tempfile::tempdir().expect("data dir");
	let layout = layout(root.path());
	(root, layout, game())
}

fn accepted() -> (tempfile::TempDir, DataDirLayout, GameId) {
	let (root, layout, game) = data();
	notice::accept(&layout, &game).expect("accepted");
	(root, layout, game)
}

/// A song folder `name` holding a valid synthetic pack; `tag` makes it differ from others.
fn song(root: &Path, name: &str, tag: &str) {
	let dir = root.join(name);
	write_pack(&dir);
	put(
		&dir,
		"song.ini",
		format!("[song]\nname = Fixture {tag}\n").as_bytes(),
	);
	put(&dir, "song.ogg", format!("OggS\x00\x02{tag}").as_bytes());
}

fn songs_json(layout: &DataDirLayout, game: &GameId) -> std::path::PathBuf {
	layout
		.game_dir(game)
		.join("extensions")
		.join("gh3")
		.join("songs.json")
}

fn run_with(
	layout: &DataDirLayout,
	game: &GameId,
	folder: &Path,
	cancel: &AtomicBool,
	mut watch: impl FnMut(&ImportEvent),
) -> Run {
	let mut events = Vec::new();
	let outcome = import(
		layout,
		game,
		folder,
		&mut |event| {
			watch(&event);
			events.push(event);
		},
		cancel,
	);
	Run { outcome, events }
}

fn run(layout: &DataDirLayout, game: &GameId, folder: &Path) -> Run {
	run_with(layout, game, folder, &AtomicBool::new(false), |_| {})
}

fn finished(run: Run) -> (ImportSummary, Vec<ImportEvent>) {
	match run.outcome.expect("no error") {
		ImportOutcome::Finished(summary) => (summary, run.events),
		ImportOutcome::Cancelled => panic!("cancelled"),
	}
}

fn error(run: &Run) -> &GhError {
	run.outcome.as_ref().expect_err("an error")
}

#[test]
fn three_valid_songs_and_one_invalid_import_three_and_report_the_fourth() {
	let (_root, layout, game) = accepted();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a-first", "one");
	fs::create_dir(folder.path().join("b-broken")).expect("folder");
	put(
		&folder.path().join("b-broken"),
		"song.ini",
		b"[song]\nname = Broken\n",
	);
	song(folder.path(), "c-third", "three");
	song(folder.path(), "d-fourth", "four");
	put(folder.path(), "stray-file.txt", b"not a song folder");
	let before = snapshot(folder.path());

	let (summary, events) = finished(run(&layout, &game, folder.path()));
	assert_eq!(summary.total, 4);
	assert_eq!(summary.added.len(), 3);
	assert_eq!(summary.rejected.len(), 1);
	assert_eq!(
		summary.rejected[0].position, 2,
		"the second folder in sorted order"
	);
	assert_eq!(summary.rejected[0].code, GhCode::PackRejected);
	assert_eq!(
		Library::open(&layout, &game).expect("open").songs().len(),
		3
	);
	assert_eq!(
		snapshot(folder.path()),
		before,
		"the user's folder is unchanged"
	);
	assert_eq!(
		events.last(),
		Some(&ImportEvent::Finished {
			songs: 3,
			rejected: summary.rejected_refs()
		})
	);
}

#[test]
fn progress_arrives_in_order_with_monotone_counts() {
	let (_root, layout, game) = accepted();
	let folder = tempfile::tempdir().expect("folder");
	for (n, name) in ["a", "b", "c"].into_iter().enumerate() {
		song(folder.path(), name, &format!("t{n}"));
	}
	let (_summary, events) = finished(run(&layout, &game, folder.path()));
	assert_eq!(events.first(), Some(&ImportEvent::Started { total: 3 }));
	let mut last_rank = 0;
	let mut last_done = std::collections::HashMap::new();
	let mut saw = Vec::new();
	for event in &events {
		if let ImportEvent::Progress { stage, done, total } = event {
			let rank = match stage {
				ImportStage::Scan => 0,
				ImportStage::Validate | ImportStage::Read => 1,
				ImportStage::Register => 2,
			};
			assert!(rank >= last_rank, "stages arrive in order: {events:?}");
			last_rank = rank;
			let before = last_done.insert(stage.as_str(), *done).unwrap_or(0);
			assert!(*done >= before, "counts never go back: {events:?}");
			assert!(done <= total);
			saw.push(stage.as_str());
		}
	}
	for stage in ["scan", "validate", "read", "register"] {
		assert!(saw.contains(&stage), "no {stage} progress: {saw:?}");
	}
	assert_eq!(last_done["validate"], 3);
	assert_eq!(last_done["read"], 3);
}

#[test]
fn the_notice_gate_comes_first_and_reads_nothing_from_the_folder() {
	let (_root, layout, game) = data();
	let missing = layout.root().join("no-such-folder-at-all");
	let result = run(&layout, &game, &missing);
	assert_eq!(error(&result).code, GhCode::NoticeNotAccepted);
	assert_eq!(
		result.events,
		[ImportEvent::Failed {
			code: GhCode::NoticeNotAccepted
		}]
	);
	assert!(!songs_json(&layout, &game).exists());
	notice::accept(&layout, &game).expect("accepted");
	let after = run(&layout, &game, &missing);
	assert_eq!(error(&after).code, GhCode::PackRejected);
}

#[test]
fn an_unsupported_game_is_refused_first() {
	let (_root, layout, _game) = accepted();
	let other = GameId::new("SLUS-20000").expect("id");
	let folder = tempfile::tempdir().expect("folder");
	assert_eq!(
		error(&run(&layout, &other, folder.path())).code,
		GhCode::UnsupportedGame
	);
}

#[test]
fn too_many_song_folders_are_refused_before_any_pack_is_read() {
	let (_root, layout, game) = accepted();
	let folder = tempfile::tempdir().expect("folder");
	for n in 0..=IMPORT_MAX_SONG_FOLDERS {
		fs::create_dir(folder.path().join(format!("f{n:04}"))).expect("folder");
	}
	let result = run(&layout, &game, folder.path());
	assert_eq!(error(&result).code, GhCode::PackRejected);
	assert!(
		!result.events.iter().any(|e| matches!(
			e,
			ImportEvent::Progress {
				stage: ImportStage::Validate,
				..
			}
		)),
		"no pack was looked at"
	);
	assert!(!songs_json(&layout, &game).exists());
}

fn write_library_of(layout: &DataDirLayout, game: &GameId, count: usize) {
	let dir = ensure_ext_dir(layout, game).expect("dir");
	let path = dir.to_string_lossy().into_owned();
	let songs: Vec<Value> = (0..count)
		.map(|n| {
			let fingerprint = format!("{n:012x}{}", "0".repeat(52));
			json!({
				"id": format!("s-{}", &fingerprint[..12]), "fingerprint": fingerprint,
				"path": path, "added_at": "2026-01-01T00:00:00Z", "name": format!("Song {n}"),
				"artist": null, "album": null, "genre": null, "year": null, "charter": null,
				"length_ms": null, "delay_ms": null, "chart_file": "notes.chart",
				"total_bytes": 10, "image_count": 0, "audio": [],
			})
		})
		.collect();
	let file = json!({"schema_version": 1, "updated_at": "2026-01-01T00:00:00Z", "songs": songs});
	fs::write(
		dir.join("songs.json"),
		serde_json::to_vec(&file).expect("json"),
	)
	.expect("write");
}

#[test]
fn more_folders_than_the_library_has_room_for_are_refused_before_any_pack_is_read() {
	let (_root, layout, game) = accepted();
	write_library_of(&layout, &game, LIBRARY_MAX_SONGS - 1);
	let before = fs::read(songs_json(&layout, &game)).expect("read");
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a", "one");
	song(folder.path(), "b", "two");
	let result = run(&layout, &game, folder.path());
	assert_eq!(error(&result).code, GhCode::PackRejected);
	assert!(!result.events.iter().any(|e| matches!(
		e,
		ImportEvent::Progress {
			stage: ImportStage::Validate,
			..
		}
	)));
	assert_eq!(fs::read(songs_json(&layout, &game)).expect("read"), before);
}

#[test]
fn a_song_already_in_the_library_is_rejected_with_rf_gh_004() {
	let (_root, layout, game) = accepted();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a", "one");
	song(folder.path(), "b", "two");
	let (first, _) = finished(run(&layout, &game, folder.path()));
	assert_eq!(first.added.len(), 2);
	let bytes = fs::read(songs_json(&layout, &game)).expect("read");
	let (second, _) = finished(run(&layout, &game, folder.path()));
	assert_eq!(second.added.len(), 0);
	assert_eq!(second.rejected.len(), 2);
	assert!(second.rejected.iter().all(|r| r.code == GhCode::SongState));
	assert_eq!(fs::read(songs_json(&layout, &game)).expect("read"), bytes);

	// The same pack twice in one folder is added once.
	let (_root, layout, game) = accepted();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a", "same");
	song(folder.path(), "b", "same");
	let (summary, _) = finished(run(&layout, &game, folder.path()));
	assert_eq!(summary.added.len(), 1);
	assert_eq!(summary.rejected.len(), 1);
	assert_eq!(summary.rejected[0].code, GhCode::SongState);
}

#[test]
fn cancellation_midway_leaves_the_library_byte_identical() {
	let (_root, layout, game) = accepted();
	let first = tempfile::tempdir().expect("folder");
	song(first.path(), "keep", "keep");
	finished(run(&layout, &game, first.path()));
	let path = songs_json(&layout, &game);
	let bytes = fs::read(&path).expect("read");
	let snap = snapshot(layout.root());

	let folder = tempfile::tempdir().expect("folder");
	for (n, name) in ["a", "b", "c", "d"].into_iter().enumerate() {
		song(folder.path(), name, &format!("new{n}"));
	}
	let cancel = AtomicBool::new(false);
	let mut seen_validate = 0;
	let result = run_with(&layout, &game, folder.path(), &cancel, |event| {
		if matches!(
			event,
			ImportEvent::Progress {
				stage: ImportStage::Validate,
				..
			}
		) {
			seen_validate += 1;
			if seen_validate == 2 {
				cancel.store(true, Ordering::SeqCst);
			}
		}
	});
	assert_eq!(result.outcome.expect("no error"), ImportOutcome::Cancelled);
	assert_eq!(result.events.last(), Some(&ImportEvent::Cancelled));
	assert!(
		!result
			.events
			.iter()
			.any(|e| matches!(e, ImportEvent::Finished { .. } | ImportEvent::Failed { .. }))
	);
	assert_eq!(fs::read(&path).expect("read"), bytes);
	assert_eq!(
		snapshot(layout.root()),
		snap,
		"nothing else was written either"
	);
}

#[test]
fn a_cancel_before_the_start_and_one_before_the_write_write_nothing() {
	let (_root, layout, game) = accepted();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a", "one");
	let snap = snapshot(layout.root());
	let result = run_with(
		&layout,
		&game,
		folder.path(),
		&AtomicBool::new(true),
		|_| {},
	);
	assert_eq!(result.outcome.expect("no error"), ImportOutcome::Cancelled);
	assert_eq!(snapshot(layout.root()), snap);

	let cancel = AtomicBool::new(false);
	let result = run_with(&layout, &game, folder.path(), &cancel, |event| {
		if matches!(
			event,
			ImportEvent::Progress {
				stage: ImportStage::Read,
				..
			}
		) {
			cancel.store(true, Ordering::SeqCst);
		}
	});
	assert_eq!(result.outcome.expect("no error"), ImportOutcome::Cancelled);
	assert!(!songs_json(&layout, &game).exists());
}

#[test]
fn a_cancelled_check_is_a_cancellation_and_never_a_rejected_song() {
	let (_root, layout, game) = accepted();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a", "one");
	let cancel = AtomicBool::new(false);
	let result = run_with(&layout, &game, folder.path(), &cancel, |event| {
		// Cancel while the first pack is being read, inside the validator.
		if matches!(
			event,
			ImportEvent::Progress {
				stage: ImportStage::Validate,
				..
			}
		) {
			cancel.store(true, Ordering::SeqCst);
		}
	});
	let outcome = result.outcome.expect("no error");
	assert_eq!(outcome, ImportOutcome::Cancelled);
	assert!(
		!result
			.events
			.iter()
			.any(|e| matches!(e, ImportEvent::Finished { .. }))
	);
}

#[test]
fn a_failed_final_write_leaves_the_previous_library() {
	let (_root, layout, game) = accepted();
	let first = tempfile::tempdir().expect("folder");
	song(first.path(), "keep", "keep");
	finished(run(&layout, &game, first.path()));
	let path = songs_json(&layout, &game);
	let bytes = fs::read(&path).expect("read");
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a", "new");
	let Some(block) = block_writes_to(&path) else {
		eprintln!("skipped: this platform or user cannot make the write fail");
		return;
	};
	let result = run(&layout, &game, folder.path());
	drop(block);
	assert_eq!(error(&result).code, GhCode::InvalidValue);
	assert_eq!(
		result.events.last(),
		Some(&ImportEvent::Failed {
			code: GhCode::InvalidValue
		})
	);
	assert_eq!(fs::read(&path).expect("read"), bytes);
	assert_eq!(
		Library::open(&layout, &game).expect("open").songs().len(),
		1
	);
}

#[test]
fn events_and_summary_hold_no_path_name_or_content() {
	let (_root, layout, game) = accepted();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "SENTINEL-FOLDER-ONE", "SENTINEL-TITLE");
	fs::create_dir(folder.path().join("SENTINEL-FOLDER-BAD")).expect("folder");
	put(
		&folder.path().join("SENTINEL-FOLDER-BAD"),
		"SENTINEL-FILE.ogg",
		b"SENTINEL-CONTENT",
	);
	let result = run(&layout, &game, folder.path());
	let (summary, events) = finished(result);
	let mut text = format!("{summary:?}");
	for event in &events {
		let line = event.to_json_line();
		let parsed: Value = serde_json::from_str(&line).expect("one JSON object");
		assert!(
			parsed["event"]
				.as_str()
				.expect("event")
				.starts_with("import.")
		);
		text.push_str(&line);
	}
	let root = folder.path().to_string_lossy().into_owned();
	let leaf = folder
		.path()
		.file_name()
		.expect("leaf")
		.to_string_lossy()
		.into_owned();
	for forbidden in ["SENTINEL", root.as_str(), leaf.as_str(), "Fixture"] {
		assert!(!text.contains(forbidden), "{forbidden} found in {text}");
	}
	assert!(!text.contains('\\') && !text.contains(":/"), "{text}");
}

#[test]
fn the_json_lines_have_their_documented_shape() {
	let started = ImportEvent::Started { total: 4 }.to_json_line();
	assert_eq!(
		serde_json::from_str::<Value>(&started).expect("json"),
		json!({"event": "import.started", "schema_version": 1, "total": 4})
	);
	let progress = ImportEvent::Progress {
		stage: ImportStage::Validate,
		done: 1,
		total: 4,
	}
	.to_json_line();
	assert_eq!(
		serde_json::from_str::<Value>(&progress).expect("json")["stage"],
		"validate"
	);
	let failed = ImportEvent::Failed {
		code: GhCode::NoticeNotAccepted,
	}
	.to_json_line();
	let value: Value = serde_json::from_str(&failed).expect("json");
	assert_eq!(value["code"], "RF-GH-005");
	assert_eq!(value["message"], GhCode::NoticeNotAccepted.message());
	assert!(!failed.contains('\n'));
	assert_eq!(
		serde_json::from_str::<Value>(&ImportEvent::Cancelled.to_json_line()).expect("json")["event"],
		"import.cancelled"
	);
}

#[test]
fn a_file_or_a_missing_folder_as_the_import_folder_is_refused() {
	let (_root, layout, game) = accepted();
	let folder = tempfile::tempdir().expect("folder");
	put(folder.path(), "a-file.txt", b"x");
	assert_eq!(
		error(&run(&layout, &game, &folder.path().join("a-file.txt"))).code,
		GhCode::PackRejected
	);
}

fn assert_import_root_link_refused(link: &Path, layout: &DataDirLayout, game: &GameId) {
	let base = link.to_string_lossy().into_owned();
	let sep = std::path::MAIN_SEPARATOR;
	for typed in [
		base.clone(),
		format!("{base}{sep}"),
		format!("{base}{sep}."),
	] {
		let result = run(layout, game, Path::new(&typed));
		assert_eq!(
			error(&result).code,
			GhCode::PackRejected,
			"typed as {typed:?}"
		);
		assert!(!songs_json(layout, game).exists());
	}
}

#[cfg(windows)]
#[test]
fn a_junction_as_the_import_folder_is_refused_with_or_without_a_trailing_separator() {
	let (_root, layout, game) = accepted();
	let target = tempfile::tempdir().expect("target");
	song(target.path(), "a", "one");
	let outside = tempfile::tempdir().expect("outside");
	let link = outside.path().join("jlink");
	if support::link_made_or_skip(support::junction(target.path(), &link)) {
		assert_import_root_link_refused(&link, &layout, &game);
	}
}

#[cfg(unix)]
#[test]
fn a_symlink_as_the_import_folder_is_refused_with_or_without_a_trailing_separator() {
	let (_root, layout, game) = accepted();
	let target = tempfile::tempdir().expect("target");
	song(target.path(), "a", "one");
	let outside = tempfile::tempdir().expect("outside");
	let link = outside.path().join("link");
	if support::link_made_or_skip(
		std::os::unix::fs::symlink(target.path(), &link).map_err(|e| e.to_string()),
	) {
		assert_import_root_link_refused(&link, &layout, &game);
	}
}

#[test]
fn a_link_among_the_song_folders_is_a_rejected_song_and_not_followed() {
	let (_root, layout, game) = accepted();
	let target = tempfile::tempdir().expect("target");
	song(target.path(), "real", "linked");
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "b-good", "good");
	#[cfg(windows)]
	let made = support::junction(&target.path().join("real"), &folder.path().join("a-link"));
	#[cfg(unix)]
	let made = std::os::unix::fs::symlink(target.path().join("real"), folder.path().join("a-link"))
		.map_err(|e| e.to_string());
	if !support::link_made_or_skip(made) {
		return;
	}
	let (summary, _) = finished(run(&layout, &game, folder.path()));
	assert_eq!(summary.added.len(), 1);
	assert_eq!(summary.rejected.len(), 1);
	assert_eq!(summary.rejected[0].position, 1);
}

fn pack_fingerprint(dir: &Path) -> String {
	reforgeon_gh3::validate_pack(dir, &AtomicBool::new(false))
		.expect("valid pack")
		.fingerprint
}

#[test]
fn a_song_whose_id_collides_with_a_saved_song_is_rejected_and_the_library_stays_readable() {
	let (_root, layout, game) = accepted();
	let folder = tempfile::tempdir().expect("folder");
	song(folder.path(), "a-clash", "clash");
	song(folder.path(), "b-fine", "fine");
	let fingerprint = pack_fingerprint(&folder.path().join("a-clash"));
	// A saved song with the same first 12 digits and another fingerprint.
	let other = format!("{}{}", &fingerprint[..12], "f".repeat(52));
	assert_ne!(other, fingerprint);
	let ext = ensure_ext_dir(&layout, &game).expect("dir");
	support::write_records(
		&layout,
		&game,
		&[support::record_json(
			&other,
			"Saved",
			&ext.to_string_lossy(),
		)],
	);
	let (summary, _) = finished(run(&layout, &game, folder.path()));
	assert_eq!(summary.added.len(), 1, "only the other song is added");
	assert_eq!(summary.rejected.len(), 1);
	assert_eq!(summary.rejected[0].position, 1);
	assert_eq!(summary.rejected[0].code, GhCode::SongState);
	let library = Library::open(&layout, &game).expect("the library still opens");
	assert_eq!(library.songs().len(), 2);
}

#[cfg(windows)]
fn unpaired_surrogate_name() -> std::ffi::OsString {
	use std::os::windows::ffi::OsStringExt;
	std::ffi::OsString::from_wide(&[0x0061, 0xD800, 0x0062])
}

#[cfg(unix)]
fn unpaired_surrogate_name() -> std::ffi::OsString {
	use std::os::unix::ffi::OsStringExt;
	std::ffi::OsString::from_vec(vec![b'a', 0xFF, 0xFE, b'b'])
}

#[test]
fn a_song_folder_whose_name_is_not_unicode_is_rejected_alone() {
	let (_root, layout, game) = accepted();
	let folder = tempfile::tempdir().expect("folder");
	let odd = folder.path().join(unpaired_surrogate_name());
	if let Err(why) = fs::create_dir(&odd) {
		eprintln!("skipped: this file system refuses a name that is not Unicode: {why}");
		return;
	}
	write_pack(&odd);
	song(folder.path(), "b-normal", "normal");
	let result = run(&layout, &game, folder.path());
	let (summary, events) = finished(result);
	assert_eq!(summary.added.len(), 1, "the normal pack is imported");
	assert_eq!(summary.rejected.len(), 1);
	assert_eq!(summary.rejected[0].code, GhCode::PackRejected);
	assert_eq!(summary.rejected[0].position, 1);
	let text = format!("{summary:?}{events:?}");
	assert!(
		!text.contains('\u{FFFD}') && !text.contains("d800"),
		"{text}"
	);
	assert_eq!(
		Library::open(&layout, &game).expect("opens").songs().len(),
		1
	);
}
