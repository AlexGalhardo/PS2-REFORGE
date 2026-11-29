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
		remove_dir_fails: Some(ErrorKind::PermissionDenied),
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

// Removal: only what this job made is ever removed, one entry at a time.

const OTHER_JOB: &str = "job-01ARZ3NDEKTSV4RRFFQ69G5FAV";

/// Runs `change` at the last cancel check before the rename and then cancels.
fn cancel_after(rig: &Rig, change: &dyn Fn()) -> ExportFailure {
	let (selection, target) = rig.prepare();
	let last = last_step();
	let asked = Cell::new(0_u32);
	fails(
		rig.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| {
			asked.set(asked.get() + 1);
			if asked.get() == last {
				change();
			}
			asked.get() >= last
		}),
	)
}

fn assert_left(rig: &Rig, failure: &ExportFailure) {
	assert_eq!(
		failure.left_behind,
		Some(format!("reforgeon-part-{}", rig.job))
	);
	assert_private(failure, rig);
}

#[test]
fn a_folder_that_took_the_staging_name_is_never_removed() {
	// Empty, with an empty marker, with a part of this job's marker, or with another job's.
	let mut removed = Vec::new();
	for marker in [None, Some(""), Some("job-"), Some(OTHER_JOB)] {
		let rig = Rig::new();
		let staging = rig.staging();
		let moved = rig.tmp.path().join("moved");
		let failure = cancel_after(&rig, &|| {
			fs::rename(&staging, &moved).expect("move our staging folder");
			fs::create_dir(&staging).expect("a folder of someone else");
			if let Some(text) = marker {
				fs::write(staging.join(MARKER_NAME), text).expect("their marker");
			}
		});
		assert_eq!(failure.error, CoreError::Cancelled);
		if !staging.is_dir() {
			removed.push(marker);
			continue;
		}
		assert_eq!(
			staging.join(MARKER_NAME).exists(),
			marker.is_some(),
			"{marker:?}"
		);
		assert_left(&rig, &failure);
	}
	assert_eq!(removed, Vec::<Option<&str>>::new());
}

#[cfg(unix)]
#[test]
fn an_empty_folder_that_replaced_a_folder_of_the_staging_is_kept() {
	let rig = Rig::new();
	let folder = rig.staging().join("game").join("empty");
	let failure = cancel_after(&rig, &|| {
		// Ours stays elsewhere, so its inode cannot be used again.
		fs::rename(&folder, rig.tmp.path().join("moved")).expect("move");
		fs::create_dir(&folder).expect("a folder of the user");
	});
	assert!(folder.is_dir());
	assert_left(&rig, &failure);
}

#[test]
fn a_marker_that_someone_else_made_first_is_not_removed() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let ops = Faulty {
		on_create_file: Some(Rc::new(|n, path| {
			if n == 1 {
				fs::write(path, OTHER_JOB).expect("their marker");
			}
		})),
		..Faulty::new()
	};
	let failure = fails(rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false));
	assert_eq!(
		fs::read(rig.staging().join(MARKER_NAME)).expect("their marker is still there"),
		OTHER_JOB.as_bytes()
	);
	assert_left(&rig, &failure);
}

#[test]
fn a_file_or_folder_that_someone_put_into_the_staging_folder_is_kept() {
	for place in ["", "native", "game/empty"] {
		let rig = Rig::new();
		let folder = rig.staging().join(place);
		let failure = cancel_after(&rig, &|| {
			fs::write(folder.join("mine.txt"), b"mine").expect("a file of the user");
			fs::create_dir(folder.join("mine")).expect("a folder of the user");
		});
		assert_eq!(
			fs::read(folder.join("mine.txt")).expect(place),
			b"mine",
			"{place:?}"
		);
		assert!(folder.join("mine").is_dir(), "{place:?}");
		assert_left(&rig, &failure);
		assert_eq!(
			fs::read(rig.staging().join(MARKER_NAME)).expect("the marker stays with it"),
			rig.job.as_str().as_bytes()
		);
	}
}

#[test]
fn a_copied_file_that_someone_replaced_or_changed_is_kept() {
	let mut lost = Vec::new();
	for replace in [true, false] {
		let rig = Rig::new();
		let file = rig.staging().join("native").join("SDL2.dll");
		let failure = cancel_after(&rig, &|| {
			if replace {
				fs::remove_file(&file).expect("remove");
			}
			fs::write(&file, b"mine").expect("write");
		});
		if !file.exists() {
			lost.push(replace);
			continue;
		}
		assert_eq!(fs::read(&file).expect("kept"), b"mine", "{replace}");
		assert_left(&rig, &failure);
	}
	assert_eq!(lost, Vec::<bool>::new());
}

#[test]
fn a_link_inside_the_staging_folder_is_kept_and_nothing_behind_it_is_removed() {
	let rig = Rig::new();
	let native = rig.staging().join("native");
	// The very files that this job made, so that only the link tells the two apart.
	let moved = rig.tmp.path().join("moved");
	let linked = Cell::new(false);
	let failure = cancel_after(&rig, &|| {
		fs::rename(&native, &moved).expect("move");
		linked.set(links::link_made_or_skip(links::try_dir_link_quoted(
			&moved, &native,
		)));
	});
	if !linked.get() {
		return;
	}
	assert!(
		fs::symlink_metadata(&native).is_ok(),
		"the link was removed"
	);
	assert_eq!(tree::snapshot(&moved).len(), 4, "a file behind the link");
	assert_left(&rig, &failure);
}

#[test]
fn nothing_is_written_through_a_link_that_takes_a_folder_of_the_staging() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let game = rig.staging().join("game");
	let outside = rig.tmp.path().join("outside");
	put(&outside.join("keep.txt"), b"keep");
	let before = tree::snapshot(&outside);
	let linked = Cell::new(false);
	let result = rig.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| {
		if !linked.get() && game.is_dir() {
			fs::remove_dir(&game).expect("still empty");
			linked.set(true);
			let made = links::try_dir_link_quoted(&outside, &game);
			linked.set(links::link_made_or_skip(made));
		}
		false
	});
	if !linked.get() {
		return;
	}
	assert_eq!(tree::snapshot(&outside), before, "written through the link");
	assert_left(&rig, &fails(result));
}

#[test]
fn a_staging_name_that_exists_is_refused_and_left_alone() {
	for kind in ["empty", "marker", "file"] {
		let rig = Rig::new();
		let (selection, target) = rig.prepare();
		match kind {
			"file" => put(&rig.staging(), b"mine"),
			"marker" => put(
				&rig.staging().join(MARKER_NAME),
				rig.job.as_str().as_bytes(),
			),
			_ => fs::create_dir(rig.staging()).expect("create"),
		}
		let before = tree::snapshot(&rig.parent);
		let failure =
			fails(rig.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| false));
		assert_eq!(failure.error.detail(), Some("name taken"), "{kind}");
		assert_eq!(failure.left_behind, None, "this job left nothing: {kind}");
		assert_eq!(tree::snapshot(&rig.parent), before, "{kind}");
	}
}

#[test]
fn a_staging_folder_reached_through_a_new_link_is_left_and_named() {
	let rig = Rig::new();
	let moved = rig.tmp.path().join("moved");
	let parent = rig.parent.clone();
	let linked = Cell::new(false);
	let failure = cancel_after(&rig, &|| {
		fs::rename(&parent, &moved).expect("move the chosen folder");
		linked.set(links::link_made_or_skip(links::try_dir_link_quoted(
			&moved, &parent,
		)));
	});
	if linked.get() {
		assert_left(&rig, &failure);
		assert!(
			moved
				.join(format!("reforgeon-part-{}", rig.job))
				.join(MARKER_NAME)
				.exists()
		);
	}
}

// Every try of the rename checks everything again.

fn busy_once(hook: impl Fn(usize) + 'static) -> Faulty {
	Faulty {
		on_pause: Some(Rc::new(hook)),
		..Faulty::failing(At::RenameFirst(1), ErrorKind::PermissionDenied)
	}
}

#[test]
fn a_marker_that_changes_while_the_rename_waits_stops_it() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let marker = rig.staging().join(MARKER_NAME);
	let ops = busy_once(move |_| fs::write(&marker, OTHER_JOB).expect("rewrite"));
	let result = rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false);
	assert_eq!(ops.counts.borrow().rename, 1, "renamed without a new check");
	assert_left(&rig, &fails(result));
}

#[test]
fn a_chosen_folder_that_becomes_a_link_while_the_rename_waits_stops_it() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let moved = rig.tmp.path().join("moved");
	let parent = rig.parent.clone();
	let linked = Rc::new(Cell::new(false));
	let seen = Rc::clone(&linked);
	let ops = busy_once(move |_| {
		fs::rename(&parent, &moved).expect("move the chosen folder");
		seen.set(links::link_made_or_skip(links::try_dir_link_quoted(
			&moved, &parent,
		)));
	});
	let result = rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false);
	if linked.get() {
		assert_eq!(ops.counts.borrow().rename, 1, "renamed without a new check");
		assert_eq!(fails(result).error.detail(), Some("link"));
	}
}

#[test]
fn a_cancel_while_the_rename_waits_stops_it() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let stop = Rc::new(Cell::new(false));
	let set = Rc::clone(&stop);
	let ops = busy_once(move |_| set.set(true));
	let result = rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| stop.get());
	assert_eq!(ops.counts.borrow().rename, 1);
	let failure = fails(result);
	assert_eq!(failure.error, CoreError::Cancelled);
	assert_eq!(failure.left_behind, None);
	assert_eq!(tree::snapshot(&rig.parent), before);
}

#[test]
fn a_marker_that_changes_with_the_first_collision_stops_the_second_name() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let ops = Faulty {
		on_rename: Some(Rc::new(|n, from, to| {
			if n == 1 {
				take_name(to);
				fs::write(from.join(MARKER_NAME), OTHER_JOB).expect("rewrite");
			}
		})),
		..Faulty::new()
	};
	let result = rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false);
	assert_eq!(ops.counts.borrow().rename, 1, "renamed without a new check");
	assert_left(&rig, &fails(result));
}

/// Lets an entry of each kind take the final name after the last look at it, and returns the
/// kinds that the rename replaced.
fn replaced_at_the_last_moment(kinds: &[&'static str]) -> Vec<&'static str> {
	let mut replaced = Vec::new();
	for &kind in kinds {
		let rig = Rig::new();
		let (selection, target) = rig.prepare();
		let outside = rig.tmp.path().join("outside");
		fs::create_dir(&outside).expect("create");
		let ready = Rc::new(Cell::new(true));
		let seen = Rc::clone(&ready);
		let ops = Faulty {
			on_rename: Some(Rc::new(move |n, _from, to| {
				if n > 1 {
					return;
				}
				match kind {
					"empty folder" => fs::create_dir(to).expect("create"),
					"full folder" => take_name(to),
					"empty file" => fs::write(to, b"").expect("write"),
					"full file" => fs::write(to, b"mine").expect("write"),
					_ => {
						let made = links::try_dir_link_quoted(&outside, to);
						seen.set(links::link_made_or_skip(made));
						if kind == "broken link" {
							fs::remove_dir(&outside).expect("break the link");
						}
					}
				}
			})),
			..Faulty::new()
		};
		let done = rig
			.export_with(&ops, &selection, &target, &Free::plenty(), &|| false)
			.expect(kind);
		if !ready.get() {
			continue;
		}
		let taken = rig.parent.join("SLUS-00000");
		let meta = fs::symlink_metadata(&taken).expect(kind);
		let kept = match kind {
			"empty folder" | "full folder" => meta.is_dir() && !taken.join("native").exists(),
			"empty file" | "full file" => meta.is_file(),
			_ => meta.file_type().is_symlink(),
		};
		assert_eq!(done.name == "SLUS-00000 (2)", kept, "{kind}");
		if !kept {
			replaced.push(kind);
		}
	}
	replaced
}

#[test]
fn a_link_or_a_full_folder_that_takes_the_name_at_the_last_moment_is_not_replaced() {
	let kinds = ["full folder", "link", "broken link"];
	assert_eq!(replaced_at_the_last_moment(&kinds), Vec::<&str>::new());
}

#[cfg(not(windows))]
#[test]
fn only_an_empty_folder_is_replaced_at_the_last_moment() {
	let kinds = ["empty folder", "empty file", "full file"];
	assert_eq!(replaced_at_the_last_moment(&kinds), ["empty folder"]);
}

/// This is not accepted: the plan says that the rename fails for each of these. It records what
/// `std::fs::rename` does on NTFS until the maintainers decide. A fix must change this test.
#[cfg(windows)]
#[test]
fn open_decision_windows_replaces_a_file_or_an_empty_folder_at_the_last_moment() {
	let kinds = ["empty folder", "empty file", "full file"];
	assert_eq!(replaced_at_the_last_moment(&kinds), kinds);
}

#[test]
fn a_file_that_replaced_the_marker_after_the_rename_is_kept() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let ops = Faulty {
		after_rename: Some(Rc::new(|_, _, to| {
			let marker = to.join(MARKER_NAME);
			fs::remove_file(&marker).expect("remove");
			fs::write(&marker, b"mine").expect("write");
		})),
		..Faulty::new()
	};
	let done = rig
		.export_with(&ops, &selection, &target, &Free::plenty(), &|| false)
		.expect("the folder is complete");
	assert_eq!(
		fs::read(done.final_dir.join(MARKER_NAME)).expect("kept"),
		b"mine"
	);
	assert_eq!(done.warnings.len(), 1);
}

#[cfg(unix)]
#[test]
fn a_name_that_cannot_be_looked_at_is_not_free() {
	use std::os::unix::fs::PermissionsExt;
	let rig = Rig::new();
	let mode = |m| fs::set_permissions(&rig.parent, fs::Permissions::from_mode(m)).expect("chmod");
	// The folder can be listed, but nothing in it can be looked at.
	mode(0o400);
	let blocked = fs::symlink_metadata(rig.parent.join("x"))
		.is_err_and(|e| e.kind() == ErrorKind::PermissionDenied);
	let name = reforgeon_core::output::choose_name(&rig.parent, &rig.id);
	mode(0o700);
	// Root ignores the mode: the failure cannot be made then.
	if blocked {
		assert_eq!(name.expect_err("not free").code(), Some("RF-IO-002"));
	}
}

// A source that changes: grows, shrinks, is rewritten in place or is replaced.

/// A file with the size and the time of `like`, and other bytes.
fn twin(like: &Path, at: &Path) {
	let old = fs::metadata(like).expect("metadata");
	let size = usize::try_from(old.len()).expect("size");
	put(at, &rig::pattern(size, 99));
	fs::OpenOptions::new()
		.write(true)
		.open(at)
		.expect("open")
		.set_modified(old.modified().expect("time"))
		.expect("set the time");
}

#[test]
fn a_source_folder_replaced_by_a_link_is_never_read() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let folder = rig.build.join("game").join("vu1-live").join("include");
	let outside = rig.tmp.path().join("outside");
	twin(
		&folder.join("ps2").join("cpu.hpp"),
		&outside.join("ps2").join("cpu.hpp"),
	);
	fs::rename(&folder, rig.tmp.path().join("moved")).expect("move");
	if !links::link_made_or_skip(links::try_dir_link_quoted(&outside, &folder)) {
		return;
	}
	let result = rig.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| false);
	assert_changed(&rig, &fails(result), &before);
}

#[test]
fn a_source_file_replaced_by_a_link_is_never_read() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let file = rig.build.join("game").join("tables.bin");
	let outside = rig.tmp.path().join("outside.bin");
	twin(&file, &outside);
	fs::remove_file(&file).expect("remove");
	if !links::link_made_or_skip(links::try_file_symlink(&outside, &file)) {
		return;
	}
	let result = rig.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| false);
	assert_changed(&rig, &fails(result), &before);
}

#[cfg(unix)]
#[test]
fn a_socket_in_the_build_is_a_special_entry() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let path = rig.build.join("game").join("s");
	let _socket = std::os::unix::net::UnixListener::bind(path).expect("a socket");
	let error = reforgeon_core::output::select(&rig.build).expect_err("refused");
	assert_eq!(error.code(), Some("RF-OUT-003"));
	assert_eq!(tree::snapshot(&rig.parent), before);
}

/// Opening a FIFO for reading waits for a writer, so a plain open would never return.
#[cfg(unix)]
#[test]
fn a_source_file_replaced_by_a_fifo_does_not_block_the_export() {
	let (done, wait) = std::sync::mpsc::channel();
	std::thread::spawn(move || {
		let rig = Rig::new();
		let (selection, target) = rig.prepare();
		let file = rig.build.join("game").join("tables.bin");
		fs::remove_file(&file).expect("remove");
		let made = std::process::Command::new("mkfifo").arg(&file).status();
		assert!(made.expect("run mkfifo").success());
		let result = rig.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| false);
		let _ = done.send(fails(result).error.code());
	});
	let code = wait.recv_timeout(Duration::from_secs(20));
	assert_eq!(code.expect("the export returned"), Some("RF-OUT-003"));
}

/// The size and the time are put back, so only the open file itself can show or stop this.
#[test]
fn a_source_rewritten_in_place_during_the_copy_is_stopped_or_noticed() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let source = rig.build.join("game").join("tables.bin");
	let copy = rig.staging().join("game").join("tables.bin");
	let tried = Cell::new(false);
	let changed = Cell::new(false);
	let result = rig.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| {
		if !tried.get() && copy.exists() {
			tried.set(true);
			let modified = fs::metadata(&source).and_then(|m| m.modified());
			if let Ok(mut file) = fs::OpenOptions::new().write(true).open(&source) {
				use std::io::Write;
				file.write_all(&rig::pattern(150_000, 50)).expect("rewrite");
				file.set_modified(modified.expect("time")).expect("time");
				changed.set(true);
			}
		}
		false
	});
	assert!(tried.get());
	if changed.get() {
		assert_changed(&rig, &fails(result), &before);
	} else {
		result.expect("nobody could change the file");
	}
}

#[test]
fn a_file_that_ends_early_is_rf_out_003_even_when_nothing_else_changed() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let (selection, target) = rig.prepare();
	let ops = Faulty {
		end_at_read: Some(1),
		..Faulty::new()
	};
	let failure = fails(rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false));
	assert_changed(&rig, &failure, &before);
}

#[test]
fn an_interrupted_read_is_tried_again() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let ops = Faulty::failing(At::Read(3), ErrorKind::Interrupted);
	rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false)
		.expect("exports");
}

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
