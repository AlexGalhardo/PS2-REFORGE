//! The selection and the copy of EPIC-025 `TASK-474` on a synthetic build: the exact list, the
//! caps, links and special entries, byte-exact copies, names, the marker, the 64 KiB steps and
//! the leftovers of earlier jobs. Every tree check uses the tests' own walk
//! (`tests/support/tree.rs`), never the code under test.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::path::Path;

use reforgeon_core::output::{
	COPY_CHUNK, Caps, MARKER_NAME, MAX_DEPTH, MAX_FILE_BYTES, MAX_FILES, MAX_FOLDERS,
	MAX_TOTAL_BYTES, RealOps, listed_files, plan_output, select, select_with,
};
use reforgeon_core::{CoreError, HasErrorCode, JobId};

#[path = "support/links.rs"]
#[allow(dead_code, reason = "shared with other test files")]
mod links;
#[path = "support/export_rig.rs"]
#[allow(dead_code, reason = "shared with the other export test file")]
mod rig;
#[path = "support/tree.rs"]
mod tree;

use rig::{Faulty, Free, Rig, exe, expected_paths, no_env, pattern, put};

fn paths(entries: &[tree::Entry]) -> Vec<String> {
	entries.iter().map(|e| e.path.clone()).collect()
}

fn assert_unsafe(err: &CoreError, detail: &str) {
	assert_eq!(err.code(), Some("RF-OUT-003"), "{err}");
	assert_eq!(err.exit_code(), 30);
	assert_eq!(err.detail(), Some(detail), "{err}");
}

// The list and the selection.

#[test]
fn the_list_is_the_one_recorded_by_the_smoke_check() {
	let list = listed_files();
	let names: Vec<(&str, bool)> = list.iter().map(|f| (f.path.as_str(), f.optional)).collect();
	let runner = format!("native/{}", exe("ps2run"));
	assert_eq!(
		names,
		[
			(runner.as_str(), false),
			("native/SDL2.dll", false),
			("native/dxcompiler.dll", true),
			("native/dxil.dll", true),
		]
	);
}

#[test]
fn the_default_caps_are_the_recorded_numbers_times_ten() {
	let caps = Caps::default();
	assert_eq!(caps.max_files, 10 * 8);
	assert_eq!(MAX_FILES, 80);
	// The smoke build had 7 folders; the cap is the number of the file cap, an assumption.
	assert_eq!(caps.max_folders, caps.max_files);
	assert_eq!(MAX_FOLDERS, 80);
	assert_eq!(caps.max_file_bytes, 10 * 22_274_872);
	assert_eq!(MAX_FILE_BYTES, 222_748_720);
	assert_eq!(caps.max_total_bytes, 10 * 47_197_462);
	assert_eq!(MAX_TOTAL_BYTES, 471_974_620);
	assert_eq!(caps.max_depth, 10 * 4);
	assert_eq!(MAX_DEPTH, 40);
}

#[test]
fn only_the_list_and_game_are_selected_and_parents_come_first() {
	let rig = Rig::new();
	let selection = select(&rig.build).expect("selects");
	let mut names: Vec<String> = selection
		.entries
		.iter()
		.map(|e| e.rel.to_string_lossy().replace('\u{5c}', "/"))
		.collect();
	for (i, name) in names.iter().enumerate() {
		if let Some((parent, _)) = name.rsplit_once('/') {
			assert!(
				names[..i].iter().any(|n| n == parent),
				"{name} before its parent"
			);
		}
	}
	names.sort();
	assert_eq!(names, expected_paths(true));
	assert_eq!(selection.files, 6);
	assert_eq!(selection.folders, 6);
	assert_eq!(selection.bytes, 300 + 200 + 70_000 + 100 + 150_000 + 1000);
	assert_eq!(selection.depth, 4);
}

#[test]
fn the_longest_relative_path_is_counted_in_utf16_units() {
	let rig = Rig::new();
	put(&rig.build.join("game").join("\u{1f600}.txt"), b"x");
	let selection = select(&rig.build).expect("selects");
	let deepest = "game/vu1-live/include/ps2/cpu.hpp";
	assert_eq!(selection.longest_relative, deepest.len());
	let rig = Rig::new();
	let short = rig.build.join("game");
	fs::remove_dir_all(short.join("vu1-live")).expect("remove");
	fs::remove_dir_all(short.join("empty")).expect("remove");
	put(&short.join("\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}.txt"), b"x");
	let selection = select(&rig.build).expect("selects");
	// "game/" is 5 units, 16 emoji are 32 units (two each, one char each), ".txt" is 4.
	assert_eq!(selection.longest_relative, 5 + 32 + 4);
}

// Required and optional files.

#[test]
fn a_build_without_the_optional_files_exports() {
	let rig = Rig::new();
	let native = rig.build.join("native");
	fs::remove_file(native.join("dxcompiler.dll")).expect("remove");
	fs::remove_file(native.join("dxil.dll")).expect("remove");
	let done = rig.export().expect("exports");
	let got = tree::snapshot(&done.final_dir);
	assert_eq!(paths(&got), expected_paths(false));
}

#[test]
fn a_missing_required_file_is_refused_and_nothing_is_created() {
	for missing in [
		format!("native/{}", exe("ps2run")),
		"native/SDL2.dll".to_owned(),
	] {
		let rig = Rig::new();
		fs::remove_file(rig.build.join(&missing)).expect("remove");
		let before = tree::snapshot(&rig.parent);
		let err = select(&rig.build).expect_err("refused");
		assert_unsafe(&err, "missing file");
		assert_eq!(tree::snapshot(&rig.parent), before);
	}
	let rig = Rig::new();
	fs::remove_dir_all(rig.build.join("game")).expect("remove");
	assert_unsafe(
		&select(&rig.build).expect_err("no game folder"),
		"missing file",
	);
	let rig = Rig::new();
	fs::remove_dir_all(rig.build.join("native")).expect("remove");
	assert_unsafe(
		&select(&rig.build).expect_err("no native folder"),
		"missing file",
	);
}

// Caps: exactly at each one passes, one above fails.

fn small(change: impl FnOnce(&mut Caps)) -> Caps {
	let mut caps = Caps::default();
	change(&mut caps);
	caps
}

#[test]
fn the_file_cap_holds_exactly_at_the_cap_and_one_above() {
	let rig = Rig::new();
	assert!(select_with(&rig.build, &small(|c| c.max_files = 6)).is_ok());
	let err = select_with(&rig.build, &small(|c| c.max_files = 5)).expect_err("one above");
	assert_unsafe(&err, "too many files");
}

#[test]
fn the_folder_cap_holds_exactly_at_the_cap_and_one_above() {
	let rig = Rig::new();
	assert!(select_with(&rig.build, &small(|c| c.max_folders = 6)).is_ok());
	let err = select_with(&rig.build, &small(|c| c.max_folders = 5)).expect_err("one above");
	assert_unsafe(&err, "too many files");
}

#[test]
fn the_total_cap_holds_exactly_at_the_cap_and_one_above() {
	let rig = Rig::new();
	let total = 300 + 200 + 70_000 + 100 + 150_000 + 1000;
	assert!(select_with(&rig.build, &small(|c| c.max_total_bytes = total)).is_ok());
	let err =
		select_with(&rig.build, &small(|c| c.max_total_bytes = total - 1)).expect_err("one above");
	assert_unsafe(&err, "too large");
}

#[test]
fn the_file_size_cap_holds_exactly_at_the_cap_and_one_above() {
	let rig = Rig::new();
	assert!(select_with(&rig.build, &small(|c| c.max_file_bytes = 150_000)).is_ok());
	let err =
		select_with(&rig.build, &small(|c| c.max_file_bytes = 149_999)).expect_err("one above");
	assert_unsafe(&err, "too large");
}

#[test]
fn the_depth_cap_holds_exactly_at_the_cap_and_one_above() {
	let rig = Rig::new();
	assert!(select_with(&rig.build, &small(|c| c.max_depth = 4)).is_ok());
	let err = select_with(&rig.build, &small(|c| c.max_depth = 3)).expect_err("one above");
	assert_unsafe(&err, "too deep");
}

#[test]
fn the_default_file_count_cap_holds_at_80_files_and_not_at_81() {
	let rig = Rig::new();
	// 4 files in native/ and 2 in game/ now: 74 more make 80.
	for n in 0..74 {
		put(&rig.build.join("game").join(format!("f{n}.bin")), b"x");
	}
	let ok = select(&rig.build).expect("exactly at the cap");
	assert_eq!(ok.files, 80);
	put(&rig.build.join("game").join("one-more.bin"), b"x");
	assert_unsafe(&select(&rig.build).expect_err("81 files"), "too many files");
}

#[test]
fn the_default_depth_cap_holds_at_40_folders_and_not_at_41() {
	let rig = Rig::new();
	let mut deep = rig.build.join("game");
	// `game` is folder 1; 39 more make a folder of depth 40.
	for _ in 0..39 {
		deep.push("d");
	}
	fs::create_dir_all(&deep).expect("create");
	let ok = select(&rig.build).expect("exactly at the cap");
	assert_eq!(ok.depth, 40);
	deep.push("d");
	fs::create_dir_all(&deep).expect("create");
	assert_unsafe(&select(&rig.build).expect_err("41 folders"), "too deep");
}

#[test]
fn a_huge_listing_stops_at_the_caps_instead_of_being_read_to_the_end() {
	let rig = Rig::new();
	let flood = rig.build.join("game").join("flood");
	fs::create_dir_all(&flood).expect("create");
	for n in 0..200 {
		fs::write(flood.join(format!("{n}")), b"").expect("write");
	}
	assert_unsafe(&select(&rig.build).expect_err("flood"), "too many files");
}

// Links and special entries are refused and never followed.

fn link_dir(target: &Path, link: &Path) -> bool {
	links::link_made_or_skip(links::try_dir_link_quoted(target, link))
}

#[test]
fn a_link_or_junction_in_game_native_or_the_list_is_refused() {
	let rig = Rig::new();
	let outside = rig.tmp.path().join("outside");
	put(&outside.join("secret.txt"), b"outside");
	if link_dir(&outside, &rig.build.join("game").join("jump")) {
		assert_unsafe(
			&select(&rig.build).expect_err("a folder link in game"),
			"link",
		);
	}
	let rig = Rig::new();
	fs::remove_dir_all(rig.build.join("game")).expect("remove");
	if link_dir(&outside, &rig.build.join("game")) {
		assert_unsafe(&select(&rig.build).expect_err("game is a link"), "link");
	}
	let rig = Rig::new();
	fs::remove_dir_all(rig.build.join("native")).expect("remove");
	if link_dir(&outside, &rig.build.join("native")) {
		assert_unsafe(&select(&rig.build).expect_err("native is a link"), "link");
	}
	let rig = Rig::new();
	let sdl = rig.build.join("native").join("SDL2.dll");
	fs::remove_file(&sdl).expect("remove");
	let target = rig.tmp.path().join("real-sdl");
	put(&target, b"real");
	if links::link_made_or_skip(links::try_file_symlink(&target, &sdl)) {
		assert_unsafe(
			&select(&rig.build).expect_err("a listed file is a link"),
			"link",
		);
	}
	let rig = Rig::new();
	if links::link_made_or_skip(links::try_file_symlink(
		&rig.tmp.path().join("secret-build").join("build.log"),
		&rig.build.join("game").join("a-link"),
	)) {
		assert_unsafe(&select(&rig.build).expect_err("a file link"), "link");
	}
}

#[test]
fn a_folder_where_a_file_is_listed_is_a_special_entry() {
	let rig = Rig::new();
	let sdl = rig.build.join("native").join("SDL2.dll");
	fs::remove_file(&sdl).expect("remove");
	fs::create_dir(&sdl).expect("a folder instead of a file");
	assert_unsafe(
		&select(&rig.build).expect_err("not a file"),
		"special entry",
	);
}

#[test]
fn nothing_is_written_when_the_selection_is_refused() {
	let rig = Rig::new();
	fs::remove_file(rig.build.join("native").join("SDL2.dll")).expect("remove");
	let before = tree::snapshot(&rig.parent);
	assert!(select(&rig.build).is_err());
	assert_eq!(tree::snapshot(&rig.parent), before);
}

// The copy: byte exact, nothing else, the build untouched.

#[test]
fn the_export_is_byte_for_byte_the_chosen_files_and_the_build_is_unchanged() {
	let rig = Rig::new();
	let build_before = tree::snapshot(&rig.build);
	let done = rig.export().expect("exports");
	assert_eq!(done.files, 6);
	assert_eq!(done.bytes, 300 + 200 + 70_000 + 100 + 150_000 + 1000);
	let got = tree::snapshot(&done.final_dir);
	assert_eq!(paths(&got), expected_paths(true));
	// Each file equals the same relative file of the build, by name, size and SHA-256.
	for entry in got.iter().filter(|e| e.kind == "file") {
		let source = build_before
			.iter()
			.find(|b| b.path == entry.path)
			.expect("the file exists in the build");
		assert_eq!(
			(entry.size, &entry.sha256),
			(source.size, &source.sha256),
			"{}",
			entry.path
		);
	}
	assert_eq!(
		tree::snapshot(&rig.build),
		build_before,
		"the build is never changed"
	);
	// Nothing else is in the chosen folder: no staging folder, no marker.
	assert_eq!(
		paths(&tree::snapshot(&rig.parent))
			.iter()
			.filter(|p| !p.starts_with("SLUS-00000/"))
			.cloned()
			.collect::<Vec<_>>(),
		["SLUS-00000"]
	);
	assert!(!done.final_dir.join(MARKER_NAME).exists());
	assert!(done.warnings.is_empty() && done.leftovers.is_empty());
}

#[test]
fn nothing_outside_the_list_is_copied() {
	let rig = Rig::new();
	let done = rig.export().expect("exports");
	for decoy in ["generated", "saves", "build.log", "build-manifest.json"] {
		assert!(!done.final_dir.join(decoy).exists(), "{decoy}");
	}
	for decoy in ["test_prog.exe", "CMakeFiles"] {
		assert!(
			!done.final_dir.join("native").join(decoy).exists(),
			"{decoy}"
		);
	}
}

#[test]
fn a_second_export_is_a_numbered_folder_and_leaves_the_first_alone() {
	let rig = Rig::new();
	let first = rig.export().expect("first");
	put(&first.final_dir.join("saves").join("card.ps2"), b"my saves");
	let before = tree::snapshot(&first.final_dir);
	let again = Rig {
		job: JobId::new(),
		..rig
	};
	let second = again.export().expect("second");
	assert_eq!(first.name, "SLUS-00000");
	assert_eq!(second.name, "SLUS-00000 (2)");
	assert_eq!(tree::snapshot(&first.final_dir), before);
}

#[test]
fn an_existing_empty_folder_of_the_planned_name_is_not_replaced() {
	// On Linux and macOS `rename` would replace an empty folder; the exact-path check does not.
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	assert_eq!(target.name, "SLUS-00000");
	fs::create_dir(rig.parent.join("SLUS-00000")).expect("a folder created meanwhile");
	let done = rig
		.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| false)
		.expect("exports under the next number");
	assert_eq!(done.name, "SLUS-00000 (2)");
	assert!(
		rig.parent
			.join("SLUS-00000")
			.read_dir()
			.expect("list")
			.next()
			.is_none()
	);
}

#[test]
fn an_existing_file_or_link_of_the_planned_name_is_not_replaced() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	put(&rig.parent.join("SLUS-00000"), b"mine");
	let done = rig
		.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| false)
		.expect("exports under the next number");
	assert_eq!(done.name, "SLUS-00000 (2)");
	assert_eq!(
		fs::read(rig.parent.join("SLUS-00000")).expect("read"),
		b"mine"
	);
}

#[cfg(target_os = "macos")]
#[test]
fn a_name_the_file_system_reads_as_the_same_is_taken() {
	// On a case-insensitive volume the Unicode long s folds to `s`. Where the volume does not
	// fold it, the test has nothing to show and says so.
	let rig = Rig::new();
	fs::create_dir(rig.parent.join("\u{17f}LUS-00000")).expect("create");
	if fs::symlink_metadata(rig.parent.join("SLUS-00000")).is_err() {
		eprintln!("skipped: this volume does not fold the long s");
		return;
	}
	let (selection, target) = rig.prepare();
	assert_eq!(target.name, "SLUS-00000 (2)");
	let done = rig
		.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| false)
		.expect("exports");
	assert_eq!(done.name, "SLUS-00000 (2)");
}

// Marker, steps and memory.

#[test]
fn the_marker_is_the_first_file_and_names_the_job() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let ops = Faulty::new();
	let seen_marker = std::rc::Rc::new(std::cell::RefCell::new(None::<Vec<u8>>));
	let probe = std::rc::Rc::clone(&seen_marker);
	let staging = rig.staging();
	let ops = Faulty {
		on_read: Some(std::rc::Rc::new(move |n, _| {
			if n == 1 {
				*probe.borrow_mut() = fs::read(staging.join(MARKER_NAME)).ok();
			}
		})),
		..ops
	};
	rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false)
		.expect("exports");
	let first = ops
		.counts
		.borrow()
		.created
		.first()
		.cloned()
		.expect("a file was created");
	assert_eq!(first, rig.staging().join(MARKER_NAME));
	assert_eq!(
		seen_marker.borrow().as_deref(),
		Some(rig.job.as_str().as_bytes()),
		"the marker holds the job id while the copy runs"
	);
	assert!(!rig.staging().exists());
}

#[test]
fn files_are_read_in_steps_of_at_most_64_kib() {
	let rig = Rig::new();
	put(
		&rig.build.join("game").join("big.bin"),
		&pattern(3 * COPY_CHUNK + 5, 9),
	);
	let (selection, target) = rig.prepare();
	let ops = Faulty::new();
	rig.export_with(&ops, &selection, &target, &Free::plenty(), &|| false)
		.expect("exports");
	assert_eq!(ops.counts.borrow().max_read_ask, COPY_CHUNK);
	assert_eq!(COPY_CHUNK, 64 * 1024);
}

#[test]
fn the_cancel_flag_is_asked_at_every_step() {
	let rig = Rig::new();
	let (selection, target) = rig.prepare();
	let asked = std::cell::Cell::new(0_u32);
	rig.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| {
		asked.set(asked.get() + 1);
		false
	})
	.expect("exports");
	// At least: the start, the entries, one per 64 KiB chunk of the big files, the rename.
	let chunks = 70_000_u32.div_ceil(65_536) + 150_000_u32.div_ceil(65_536);
	assert!(asked.get() > 1 + 12 + chunks, "{}", asked.get());
}

// Leftovers of earlier jobs.

fn staging_of(rig: &Rig, job: &JobId) -> std::path::PathBuf {
	rig.parent.join(format!("reforgeon-part-{job}"))
}

#[test]
fn a_marked_leftover_is_reported_by_name_and_never_deleted() {
	let rig = Rig::new();
	let old = JobId::new();
	let old_dir = staging_of(&rig, &old);
	put(&old_dir.join(MARKER_NAME), old.as_str().as_bytes());
	put(&old_dir.join("native").join("half.bin"), b"half");
	let before = tree::snapshot(&old_dir);
	let done = rig.export().expect("exports");
	assert_eq!(done.leftovers, [format!("reforgeon-part-{old}")]);
	assert_eq!(tree::snapshot(&old_dir), before, "never deleted or changed");
}

#[test]
fn a_folder_with_the_name_and_no_marker_is_ignored_and_never_deleted() {
	let rig = Rig::new();
	let old = JobId::new();
	let old_dir = staging_of(&rig, &old);
	put(&old_dir.join("mine.txt"), b"mine");
	let before = tree::snapshot(&old_dir);
	let done = rig.export().expect("exports");
	assert_eq!(done.leftovers, Vec::<String>::new());
	assert_eq!(tree::snapshot(&old_dir), before);
}

#[test]
fn a_marker_that_is_a_link_or_a_folder_is_not_a_leftover() {
	let rig = Rig::new();
	let old = JobId::new();
	let old_dir = staging_of(&rig, &old);
	fs::create_dir_all(old_dir.join(MARKER_NAME)).expect("a folder named like the marker");
	let done = rig.export().expect("exports");
	assert_eq!(done.leftovers, Vec::<String>::new());
}

#[test]
fn a_leftover_is_reported_only_when_its_marker_names_the_job_of_its_name() {
	let rig = Rig::new();
	let (one, two) = (JobId::new(), JobId::new());
	put(
		&staging_of(&rig, &one).join(MARKER_NAME),
		two.as_str().as_bytes(),
	);
	put(&staging_of(&rig, &two).join(MARKER_NAME), b"");
	for name in ["my private text", "job-123", ""] {
		put(
			&rig.parent
				.join(format!("reforgeon-part-{name}"))
				.join(MARKER_NAME),
			name.as_bytes(),
		);
	}
	let done = rig.export().expect("exports");
	assert_eq!(done.leftovers, Vec::<String>::new());
}

#[test]
fn the_debug_text_of_a_chosen_entry_holds_no_name() {
	let rig = Rig::new();
	put(&rig.build.join("game").join("secret-title.bin"), b"x");
	let selection = select(&rig.build).expect("selects");
	let text = format!("{:?}", selection.entries);
	assert!(
		!text.contains("secret") && !text.contains("tables"),
		"{text}"
	);
}

// Planning is separate from copying and creates nothing.

#[test]
fn planning_after_selecting_creates_nothing() {
	let rig = Rig::new();
	let before = tree::snapshot(&rig.parent);
	let selection = select(&rig.build).expect("selects");
	let target =
		plan_output(&rig.parent, &rig.id, selection.longest_relative, &no_env).expect("plans");
	assert_eq!(target.name, "SLUS-00000");
	assert_eq!(tree::snapshot(&rig.parent), before);
}
