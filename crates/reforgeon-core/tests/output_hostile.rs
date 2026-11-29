//! The hostile rows of the matrix of EPIC-025 plan 6.3 that belong to `TASK-474`: cancel,
//! injected faults, the rename and its retries, names taken at the last moment, a staging folder
//! or a chosen folder replaced, a source that changes, space and path length. After every
//! failure the chosen folder is compared with its starting tree by the tests' own walk.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::cell::Cell;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use reforgeon_core::output::{ExportFailure, MARKER_NAME, RENAME_RETRIES, RENAME_WAIT, RealOps};
use reforgeon_core::{CoreError, HasErrorCode};

#[path = "support/links.rs"]
#[allow(dead_code, reason = "shared with other test files")]
mod links;
#[path = "support/export_rig.rs"]
#[allow(dead_code, reason = "shared with the other export test file")]
mod rig;
#[path = "support/tree.rs"]
mod tree;

use rig::{At, Faulty, Free, Rig, assert_private, put};

fn fails(result: Result<reforgeon_core::output::Exported, ExportFailure>) -> ExportFailure {
	result.expect_err("the export must fail")
}

/// How the first export of a fresh rig counts its calls, to size the loops below.
fn dry_run() -> (u32, rig::Counts) {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let ops = Faulty::new();
	let asked = Cell::new(0_u32);
	rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| {
		asked.set(asked.get() + 1);
		false
	})
	.expect("a clean export");
	let counts = Rc::try_unwrap(ops.counts)
		.expect("no other owner")
		.into_inner();
	(asked.get(), counts)
}

// Cancel: before the first write, at every step and chunk, and between the last write and the
// rename. The chosen folder equals its starting tree each time and no staging folder is left.

#[test]
fn a_cancel_before_the_first_write_creates_nothing() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let ops = Faulty::new();
	let failure = fails(rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| true));
	assert_eq!(failure.error, CoreError::Cancelled);
	assert_eq!(failure.left_behind, None);
	assert_eq!(
		ops.counts.borrow().create_dir,
		0,
		"not even the staging folder"
	);
	assert_eq!(tree::snapshot(&rig.parent), before);
}

#[test]
fn a_cancel_at_every_step_leaves_the_chosen_folder_as_it_was() {
	let (steps, _) = dry_run();
	assert!(steps > 20, "the build has several 64 KiB chunks: {steps}");
	for stop in 1..=steps {
		let rig = Rig::new();
		let before = tree::snapshot(&rig.parent);
		let build_before = tree::snapshot(&rig.build);
		let (selection, target) = rig.prepare();
		let asked = Cell::new(0_u32);
		let failure =
			fails(
				rig.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| {
					asked.set(asked.get() + 1);
					asked.get() >= stop
				}),
			);
		assert_eq!(failure.error, CoreError::Cancelled, "stop {stop}");
		assert_eq!(failure.left_behind, None, "stop {stop}");
		assert_eq!(
			tree::snapshot(&rig.parent),
			before,
			"stop {stop} of {steps}"
		);
		assert_eq!(tree::snapshot(&rig.build), build_before, "stop {stop}");
	}
}

// Faults: each injected failure gives its mapped code and leaves the chosen folder as it was.

fn expected_for_write(kind: ErrorKind) -> (&'static str, Option<&'static str>) {
	match kind {
		ErrorKind::PermissionDenied => ("RF-IO-002", None),
		ErrorKind::StorageFull => ("RF-IO-003", None),
		ErrorKind::FileTooLarge => ("RF-OUT-001", Some("drive cannot hold the files")),
		_ => ("RF-IO-001", None),
	}
}

const KINDS: [ErrorKind; 4] = [
	ErrorKind::PermissionDenied,
	ErrorKind::StorageFull,
	ErrorKind::FileTooLarge,
	ErrorKind::Other,
];

fn run_fault(at: At, kind: ErrorKind) -> (Rig, ExportFailure, Vec<tree::Entry>) {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let ops = Faulty::failing(at, kind);
	let failure = fails(rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false));
	(rig, failure, before)
}

#[test]
fn a_failure_at_each_create_write_and_sync_gives_its_code_and_leaves_nothing() {
	let (_, counts) = dry_run();
	let mut points = Vec::new();
	points.extend((1..=counts.create_dir).map(At::CreateDir));
	points.extend((1..=counts.create_file).map(At::CreateFile));
	points.extend((1..=counts.write).map(At::Write));
	points.extend((1..=counts.finish).map(At::Finish));
	assert!(points.len() > 30, "{}", points.len());
	for at in points {
		for kind in KINDS {
			let (rig, failure, before) = run_fault(at, kind);
			let (want, detail) = expected_for_write(kind);
			assert_eq!(
				failure.error.code(),
				Some(want),
				"{at:?} {kind:?}: {}",
				failure.error
			);
			assert_eq!(failure.error.exit_code(), 30, "{at:?} {kind:?}");
			assert_eq!(failure.error.detail(), detail, "{at:?} {kind:?}");
			assert_eq!(failure.left_behind, None, "{at:?} {kind:?}");
			assert_eq!(tree::snapshot(&rig.parent), before, "{at:?} {kind:?}");
			assert_private(&failure, &rig);
		}
	}
}

#[test]
fn a_failure_at_each_read_gives_its_code_and_leaves_nothing() {
	let (_, counts) = dry_run();
	assert!(counts.read > 8, "{}", counts.read);
	for n in 1..=counts.read {
		for kind in KINDS {
			let (rig, failure, before) = run_fault(At::Read(n), kind);
			// A read has no drive that "cannot hold" anything: it maps as every I/O error.
			let want = match kind {
				ErrorKind::PermissionDenied => "RF-IO-002",
				ErrorKind::StorageFull => "RF-IO-003",
				_ => "RF-IO-001",
			};
			assert_eq!(failure.error.code(), Some(want), "read {n} {kind:?}");
			assert_eq!(failure.left_behind, None);
			assert_eq!(tree::snapshot(&rig.parent), before, "read {n} {kind:?}");
			assert_private(&failure, &rig);
		}
	}
}

#[test]
fn a_chosen_folder_that_cannot_be_written_is_rf_io_002_and_nothing_is_created() {
	// The staging `create_dir` is the only write probe; no probe file is written.
	let (rig, failure, before) = run_fault(At::CreateDir(1), ErrorKind::PermissionDenied);
	assert_eq!(failure.error.code(), Some("RF-IO-002"));
	assert_eq!(failure.left_behind, None);
	assert_eq!(tree::snapshot(&rig.parent), before);
}

#[test]
fn a_failed_marker_leaves_no_staging_folder() {
	let (rig, failure, before) = run_fault(At::CreateFile(1), ErrorKind::StorageFull);
	assert_eq!(failure.error.code(), Some("RF-IO-003"));
	assert_eq!(failure.left_behind, None);
	assert_eq!(tree::snapshot(&rig.parent), before);
}

#[test]
fn a_staging_folder_that_cannot_be_removed_is_named_and_nothing_else_is_left() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let ops = Faulty {
		remove_tree_fails: Some(ErrorKind::PermissionDenied),
		..Faulty::failing(At::Write(3), ErrorKind::StorageFull)
	};
	let failure = fails(rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false));
	assert_eq!(
		failure.error.code(),
		Some("RF-IO-003"),
		"the first error stays"
	);
	let name = failure
		.left_behind
		.clone()
		.expect("the staging folder is named");
	assert_eq!(name, format!("reforgeon-part-{}", rig.job));
	assert!(!name.contains(['/', '\u{5c}']), "a name, never a path");
	let left: Vec<String> = tree::snapshot(&rig.parent)
		.iter()
		.filter(|e| !e.path.starts_with(&format!("{name}/")))
		.map(|e| e.path.clone())
		.collect();
	assert_eq!(
		left,
		std::slice::from_ref(&name),
		"only the staging folder remains"
	);
	assert_private(&failure, &rig);
}

#[test]
fn a_marker_that_cannot_be_removed_from_the_finished_folder_is_a_warning() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let ops = Faulty {
		remove_file_fails: Some(ErrorKind::PermissionDenied),
		..Faulty::new()
	};
	let done = rig
		.export_with(&ops, &selection, &target, &Free::plenty(), &|| false)
		.expect("the folder is complete");
	assert_eq!(done.warnings.len(), 1);
	assert!(done.final_dir.join(MARKER_NAME).exists());
	assert!(!done.warnings[0].contains(rig.tmp.path().to_string_lossy().as_ref()));
}

// The rename.

#[test]
fn a_rename_that_fails_twice_and_then_works_waits_twice_without_sleeping() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let ops = Faulty::failing(At::RenameFirst(2), ErrorKind::PermissionDenied);
	let done = rig
		.export_with(&ops, &selection, &target, &Free::plenty(), &|| false)
		.expect("the third try works");
	assert_eq!(done.name, "SLUS-00000");
	let counts = ops.counts.borrow();
	assert_eq!(counts.rename, 3);
	assert_eq!(counts.pauses, [RENAME_WAIT, RENAME_WAIT]);
	assert_eq!(RENAME_WAIT, Duration::from_millis(400));
}

#[test]
fn a_rename_that_always_fails_is_tried_six_times_then_rf_io_002_and_the_staging_is_removed() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let ops = Faulty::failing(At::RenameAlways, ErrorKind::PermissionDenied);
	let failure = fails(rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false));
	assert_eq!(failure.error.code(), Some("RF-IO-002"));
	assert_eq!(failure.left_behind, None);
	let counts = ops.counts.borrow();
	assert_eq!(counts.rename, 1 + RENAME_RETRIES);
	assert_eq!(counts.pauses.len(), 5);
	assert_eq!(tree::snapshot(&rig.parent), before);
	assert_private(&failure, &rig);
}

#[test]
fn a_rename_that_fails_for_another_reason_is_not_retried() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let ops = Faulty::failing(At::RenameAlways, ErrorKind::StorageFull);
	let failure = fails(rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false));
	assert_eq!(failure.error.code(), Some("RF-IO-003"));
	assert_eq!(ops.counts.borrow().rename, 1);
	assert_eq!(ops.counts.borrow().pauses.len(), 0);
	assert_eq!(tree::snapshot(&rig.parent), before);
}

/// Creates a non-empty folder where the staging folder is going, so that the rename fails on
/// every system (an empty folder would be replaced on Linux and macOS).
fn take_name(to: &Path) {
	put(&to.join("mine.txt"), b"created by someone else");
}

#[test]
fn a_name_created_between_the_check_and_the_rename_gives_the_next_number_once() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let ops = Faulty {
		on_rename: Some(Rc::new(|n, _from, to| {
			if n == 1 {
				take_name(to);
			}
		})),
		..Faulty::new()
	};
	let done = rig
		.export_with(&ops, &selection, &target, &Free::plenty(), &|| false)
		.expect("exports under the next number");
	assert_eq!(done.name, "SLUS-00000 (2)");
	assert_eq!(
		fs::read(rig.parent.join("SLUS-00000").join("mine.txt")).expect("read"),
		b"created by someone else",
		"the entry made by someone else is unchanged"
	);
	assert!(
		ops.counts.borrow().pauses.is_empty(),
		"a taken name is not a busy file"
	);
}

#[test]
fn a_second_collision_is_rf_out_001_name_taken_and_nothing_is_replaced() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let ops = Faulty {
		on_rename: Some(Rc::new(|n, _from, to| {
			if n <= 2 {
				take_name(to);
			}
		})),
		..Faulty::new()
	};
	let failure = fails(rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false));
	assert_eq!(failure.error.code(), Some("RF-OUT-001"));
	assert_eq!(failure.error.detail(), Some("name taken"));
	assert_eq!(failure.left_behind, None);
	let names: Vec<String> = tree::snapshot(&rig.parent)
		.iter()
		.filter(|e| !e.path.contains('/'))
		.map(|e| e.path.clone())
		.collect();
	assert_eq!(
		names,
		["SLUS-00000", "SLUS-00000 (2)"],
		"only the two entries of the other program"
	);
	assert_private(&failure, &rig);
}

// A staging folder or the chosen folder replaced just before the rename. The mutation runs from
// the cancel flag, which is asked one last time right before the checks.

fn last_step() -> u32 {
	dry_run().0
}

fn export_changing_at_last_step(
	rig: &Rig,
	change: &dyn Fn(),
) -> Result<reforgeon_core::output::Exported, ExportFailure> {
	let (selection, target) = rig.prepare();
	let last = last_step();
	let asked = Cell::new(0_u32);
	rig.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| {
		asked.set(asked.get() + 1);
		if asked.get() == last {
			change();
		}
		false
	})
}

#[test]
fn a_staging_folder_replaced_by_a_link_is_not_followed_or_removed() {
	let rig = Rig::new();
	let outside = rig.tmp.path().join("outside");
	put(&outside.join("keep.txt"), b"keep");
	let outside_before = tree::snapshot(&outside);
	let staging = rig.staging();
	let linked = Cell::new(false);
	let failure = fails(export_changing_at_last_step(&rig, &|| {
		fs::remove_dir_all(&staging).expect("remove our own staging folder");
		linked.set(links::link_made_or_skip(links::try_dir_link_quoted(
			&outside, &staging,
		)));
	}));
	if !linked.get() {
		return;
	}
	assert_eq!(failure.error.code(), Some("RF-OUT-001"));
	assert_eq!(failure.error.detail(), Some("link"));
	assert_eq!(
		failure.left_behind,
		Some(format!("reforgeon-part-{}", rig.job))
	);
	assert_eq!(
		tree::snapshot(&outside),
		outside_before,
		"the target of the link is untouched"
	);
	assert!(
		fs::symlink_metadata(&staging).is_ok(),
		"the link itself is not removed"
	);
	assert_private(&failure, &rig);
}

#[test]
fn a_marker_of_another_job_is_not_removed_with_the_folder() {
	let rig = Rig::new();
	let staging = rig.staging();
	let failure = fails(export_changing_at_last_step(&rig, &|| {
		fs::write(staging.join(MARKER_NAME), b"job-01ARZ3NDEKTSV4RRFFQ69G5FAV").expect("rewrite");
	}));
	assert_eq!(failure.error.code(), Some("RF-OUT-001"));
	assert_eq!(
		failure.left_behind,
		Some(format!("reforgeon-part-{}", rig.job))
	);
	assert!(
		staging.join("game").join("tables.bin").exists(),
		"the folder is left whole"
	);
}

#[test]
fn a_missing_marker_keeps_a_folder_that_holds_files() {
	let rig = Rig::new();
	let staging = rig.staging();
	let failure = fails(export_changing_at_last_step(&rig, &|| {
		fs::remove_file(staging.join(MARKER_NAME)).expect("remove the marker");
	}));
	assert_eq!(failure.error.code(), Some("RF-OUT-001"));
	assert_eq!(
		failure.left_behind,
		Some(format!("reforgeon-part-{}", rig.job))
	);
	assert!(staging.join("native").exists());
}

#[test]
fn a_chosen_folder_replaced_by_a_link_is_refused_before_the_rename() {
	let rig = Rig::new();
	let moved = rig.tmp.path().join("moved");
	let parent = rig.parent.clone();
	let linked = Cell::new(false);
	let failure = fails(export_changing_at_last_step(&rig, &|| {
		fs::rename(&parent, &moved).expect("move the chosen folder");
		linked.set(links::link_made_or_skip(links::try_dir_link_quoted(
			&moved, &parent,
		)));
	}));
	if !linked.get() {
		return;
	}
	assert_eq!(failure.error.code(), Some("RF-OUT-001"));
	assert_eq!(failure.error.detail(), Some("link"));
	let names: Vec<String> = tree::snapshot(&moved)
		.iter()
		.filter(|e| !e.path.contains('/'))
		.map(|e| e.path.clone())
		.collect();
	assert!(
		names.iter().all(|n| !n.starts_with("SLUS-")),
		"no folder was made: {names:?}"
	);
	assert_private(&failure, &rig);
}

// A source that changes: grows, shrinks, is rewritten in place or is replaced.

fn changing_on_first_read_of(name: &'static str, change: impl Fn(&Path) + 'static) -> Faulty {
	let done = Cell::new(false);
	Faulty {
		on_read: Some(Rc::new(move |_, path| {
			if path.file_name().is_some_and(|f| f == name) && !done.replace(true) {
				change(path);
			}
		})),
		..Faulty::new()
	}
}

fn assert_changed(rig: &Rig, failure: &ExportFailure, before: &[tree::Entry]) {
	assert_eq!(
		failure.error.code(),
		Some("RF-OUT-003"),
		"{}",
		failure.error
	);
	assert_eq!(failure.error.detail(), Some("changed while copied"));
	assert_eq!(failure.left_behind, None);
	assert_eq!(
		tree::snapshot(&rig.parent),
		before,
		"the staging folder is removed"
	);
	assert_private(failure, rig);
}

#[test]
fn a_file_that_grows_while_it_is_copied_is_rf_out_003() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let ops = changing_on_first_read_of("tables.bin", |path| {
		use std::io::Write;
		let mut file = fs::OpenOptions::new()
			.append(true)
			.open(path)
			.expect("open");
		file.write_all(b"more").expect("append");
	});
	let failure = fails(rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false));
	assert_changed(&rig, &failure, &before);
	// The marker, the four native files (5 chunks) and two chunks of `tables.bin`: the chunk
	// that holds the extra bytes is not written.
	assert_eq!(ops.counts.borrow().write, 1 + 1 + 1 + 2 + 1 + 2);
}

#[test]
fn a_file_that_shrinks_while_it_is_copied_is_rf_out_003() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let ops = changing_on_first_read_of("tables.bin", |path| {
		fs::OpenOptions::new()
			.write(true)
			.open(path)
			.expect("open")
			.set_len(10)
			.expect("truncate");
	});
	let failure = fails(rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false));
	assert_changed(&rig, &failure, &before);
}

#[test]
fn a_file_rewritten_in_place_after_the_last_byte_is_noticed_by_its_time() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let reads = Cell::new(0_u32);
	let ops = Faulty {
		on_read: Some(Rc::new(move |_, path| {
			if path.file_name().is_some_and(|f| f == "cpu.hpp") {
				reads.set(reads.get() + 1);
				// The second read is the one that sees the end of the 1,000 bytes.
				if reads.get() == 2 {
					let file = fs::OpenOptions::new().write(true).open(path).expect("open");
					file.set_modified(SystemTime::now() + Duration::from_hours(24))
						.expect("set the time");
				}
			}
		})),
		..Faulty::new()
	};
	let failure = fails(rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false));
	assert_changed(&rig, &failure, &before);
}

fn replace_with_same_size(path: &Path, shift: Option<Duration>) {
	let old = fs::metadata(path).expect("metadata");
	let modified = old.modified().expect("time");
	let size = usize::try_from(old.len()).expect("size");
	fs::remove_file(path).expect("remove");
	fs::write(path, rig::pattern(size, 77)).expect("rewrite");
	let when = shift.map_or(modified, |d| modified + d);
	fs::OpenOptions::new()
		.write(true)
		.open(path)
		.expect("open")
		.set_modified(when)
		.expect("set the time");
}

#[test]
fn a_file_replaced_after_it_was_chosen_is_rf_out_003() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	replace_with_same_size(
		&rig.build.join("game").join("tables.bin"),
		Some(Duration::from_secs(3)),
	);
	let ops = Faulty::new();
	let failure = fails(rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false));
	assert_changed(&rig, &failure, &before);
	// It is seen when the file is opened: no copy of it was even started.
	let started = ops
		.counts
		.borrow()
		.created
		.iter()
		.any(|p| p.ends_with("tables.bin"));
	assert!(
		!started,
		"the replaced file was copied before the change was seen"
	);
}

#[test]
fn a_file_deleted_after_it_was_chosen_is_rf_out_003() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	fs::remove_file(rig.build.join("game").join("tables.bin")).expect("remove");
	let failure = fails(rig.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| false));
	assert_changed(&rig, &failure, &before);
}

#[cfg(windows)]
#[test]
fn known_limit_a_replacement_with_the_same_size_and_time_is_not_noticed_on_windows() {
	// The standard library offers no stable file identity on Windows, so a replacement that
	// keeps both size and modification time cannot be told from the chosen file. This test
	// records the limit; it is not a promise.
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	replace_with_same_size(&rig.build.join("game").join("tables.bin"), None);
	rig.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| false)
		.expect("not noticed");
}

// Space: one volume, the bytes to copy only.

#[test]
fn a_shortfall_of_one_byte_is_rf_io_003_before_anything_is_created() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let bytes = selection.bytes;
	let needed = bytes + bytes.div_ceil(32);
	let probe = Free::exactly(needed - 1);
	let ops = Faulty::new();
	let failure = fails(rig.export_with(&ops, &selection, &target, &probe, &|| false));
	assert_eq!(failure.error.code(), Some("RF-IO-003"));
	assert_eq!(ops.counts.borrow().create_dir, 0);
	assert_eq!(tree::snapshot(&rig.parent), before);
	assert_eq!(
		probe.asked.borrow().as_slice(),
		std::slice::from_ref(&target.folder),
		"the resolved folder"
	);
	assert_private(&failure, &rig);
	let exact = Free::exactly(needed);
	rig.export_with(&RealOps, &selection, &target, &exact, &|| false)
		.expect("an exact fit passes");
}

#[test]
fn unknown_free_space_does_not_stop_the_export() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let unknown = Free {
		bytes: None,
		asked: std::cell::RefCell::default(),
	};
	rig.export_with(&RealOps, &selection, &target, &unknown, &|| false)
		.expect("exports");
}

// Path length: the staging path is longer than the final one, and both are checked.

#[cfg(windows)]
#[test]
fn a_staging_path_over_240_characters_is_refused_even_when_the_final_path_fits() {
	use reforgeon_core::output::{ExportInput, export_tree_with};

	let rig = Rig::new();
	let (selection, _) = rig.prepare();
	let longest = selection.longest_relative;
	// The final path `<folder>\SLUS-00000` plus a separator and the longest relative path is
	// exactly 240 UTF-16 units; the staging name is 34 units longer.
	let want_folder_units = 240 - longest - 1 - "SLUS-00000".len() - 1;
	let mut folder = rig.tmp.path().join("long");
	fs::create_dir_all(&folder).expect("create");
	let mut units = folder.to_string_lossy().encode_utf16().count();
	assert!(
		units < want_folder_units,
		"the scratch folder is short enough: {units}"
	);
	let fill = want_folder_units - units - 1;
	folder.push("a".repeat(fill));
	fs::create_dir_all(&folder).expect("create");
	units = folder.to_string_lossy().encode_utf16().count();
	assert_eq!(units, want_folder_units);
	let target = reforgeon_core::output::plan_output(&folder, &rig.id, longest, &rig::no_env)
		.expect("the final path fits exactly");
	let before = tree::snapshot(&folder);
	let ops = Faulty::new();
	let input = ExportInput {
		target: &target,
		selection: &selection,
		id: &rig.id,
		job: &rig.job,
	};
	let failure = fails(export_tree_with(&ops, &input, &Free::plenty(), &|| false));
	assert_eq!(failure.error.code(), Some("RF-OUT-002"));
	assert_eq!(ops.counts.borrow().create_dir, 0, "nothing was created");
	assert_eq!(tree::snapshot(&folder), before);
}

// Privacy of the results that succeed.

#[test]
fn a_finished_export_holds_no_path_in_its_debug_text() {
	let rig = Rig::new();
	let done = rig.export().expect("exports");
	let text = format!("{done:?}");
	assert!(!text.contains("secret") && !text.contains(rig.tmp.path().to_string_lossy().as_ref()));
	let (selection, target) = rig.prepare();
	for text in [format!("{selection:?}"), format!("{target:?}")] {
		assert!(!text.contains("secret"), "{text}");
	}
}
