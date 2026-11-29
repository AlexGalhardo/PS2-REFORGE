//! The built-in file browser (EPIC-025 TASK-485). Everything here uses made-up folders: a fake
//! reader that the test controls, or a new scratch folder.

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod common;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::TempDir;
use common::fake_browser::{Call, FakeReader, Manual};
use reforgeon_app::browser::{
	Browser, CAP, Entry, FsReader, Mode, Phase, ReadError, Reader, ThreadExecutor,
};

struct Rig {
	browser: Browser,
	reader: Arc<FakeReader>,
	jobs: Manual,
	root: PathBuf,
	_dir: TempDir,
}

fn rig(places: &[&str]) -> Rig {
	let dir = TempDir::new("browser-root");
	let root = dir.0.clone();
	let reader = FakeReader::new();
	let jobs = Manual::default();
	let places: Vec<PathBuf> = places.iter().map(|p| root.join(p)).collect();
	reader.places_exist(&places);
	let browser = Browser::new(reader.clone(), Box::new(jobs.clone()), places);
	Rig {
		browser,
		reader,
		jobs,
		root,
		_dir: dir,
	}
}

impl Rig {
	fn at(&self, rel: &str) -> PathBuf {
		rel.split('/')
			.fold(self.root.clone(), |p, part| p.join(part))
	}

	/// Runs the waiting read and applies its answer.
	fn step(&mut self) -> Option<String> {
		assert!(self.jobs.run_next(), "a read was waiting");
		self.browser.poll()
	}

	fn names(&self) -> Vec<String> {
		self.browser.rows().iter().map(|r| r.name.clone()).collect()
	}
}

fn text(p: &Path) -> String {
	p.to_str().expect("text").to_owned()
}

#[test]
fn browser_starts_in_the_folder_of_the_typed_path_and_falls_back_to_its_parent() {
	let mut r = rig(&[]);
	r.reader.folder(&r.at("games"), &["a/", "b.iso", "c.txt"]);
	r.browser.open(Mode::File, &text(&r.at("games")));
	assert_eq!(r.browser.phase(), Phase::Loading);
	assert!(r.browser.rows().is_empty());
	r.step();
	assert_eq!(r.browser.phase(), Phase::Ready);
	assert_eq!(
		r.names(),
		["a", "b.iso", "c.txt"],
		"folders first, then files"
	);
	assert_eq!(r.reader.calls(), [Call::List(r.at("games"))]);

	// A path to a file (or to a folder that is gone) starts in the folder that holds it.
	let mut r = rig(&[]);
	r.reader.folder(&r.at("games"), &["x.iso"]);
	r.browser.open(Mode::File, &text(&r.at("games/x.iso")));
	r.step();
	assert_eq!(r.names(), ["x.iso"]);
	assert_eq!(
		r.reader.calls(),
		[Call::List(r.at("games/x.iso")), Call::List(r.at("games"))],
		"the typed path first, then its parent"
	);
}

#[test]
fn browser_without_a_usable_path_starts_from_the_safe_places_and_up_returns_to_them() {
	let mut r = rig(&["Downloads", "Documents"]);
	r.reader.folder(&r.at("Downloads"), &["d.iso"]);
	r.browser.open(Mode::File, "");
	r.step();
	assert_eq!(r.browser.phase(), Phase::Ready);
	assert_eq!(
		r.names(),
		["Downloads", "Documents"],
		"the places that exist, in order"
	);
	assert!(r.browser.path_text().is_empty());
	assert!(
		!r.reader.calls().iter().any(|c| matches!(c, Call::List(_))),
		"no folder is read to show the places"
	);
	r.browser.enter(0);
	r.step();
	assert_eq!(r.names(), ["d.iso"]);
	// The parent of a place is not known to be safe: Up goes back to the places.
	r.browser.up();
	assert_eq!(r.browser.phase(), Phase::Loading);
	r.step();
	assert_eq!(r.names(), ["Downloads", "Documents"]);
}

#[test]
fn browser_screens_a_typed_path_before_any_read() {
	let mut r = rig(&[]);
	r.browser.open(Mode::File, "relative\\folder");
	assert_eq!(r.jobs.pending(), 1, "the places are asked for instead");
	r.jobs.run_all();
	r.browser.poll();
	assert_eq!(
		r.browser.phase(),
		Phase::Empty,
		"a relative path is ignored"
	);
	r.browser.go("relative\\folder");
	assert_eq!(r.browser.phase(), Phase::Refused);
	assert!(r.reader.calls().iter().all(|c| *c == Call::Folders));
}

#[cfg(windows)]
#[test]
fn browser_makes_no_file_access_for_a_unc_device_or_verbatim_form() {
	for typed in [
		r"\\server\share\games",
		r"\\?\UNC\server\share",
		r"\\.\COM1",
		r"\??\C:\games",
		r"C:\games\CON",
		r"C:\games\a:b",
		r"C:\games\what?",
	] {
		let mut r = rig(&[]);
		r.browser.go(typed);
		assert_eq!(r.browser.phase(), Phase::Refused, "{typed}");
		assert_eq!(r.jobs.pending(), 0, "{typed}: nothing was queued");
		assert!(r.reader.calls().is_empty(), "{typed}: nothing was read");
		// The start path goes through the same screening: a refused form never reaches a read.
		let mut r = rig(&[]);
		r.browser.open(Mode::File, typed);
		r.jobs.run_all();
		assert!(
			r.reader.calls().iter().all(|c| *c == Call::Folders),
			"{typed}: {:?}",
			r.reader.calls()
		);
	}
}

#[cfg(windows)]
#[test]
fn browser_screens_the_folder_it_enters_and_the_file_it_returns() {
	let mut r = rig(&[]);
	r.reader.folder(&r.at("d"), &["CON/", "ok/", "x.iso"]);
	r.browser.open(Mode::File, &text(&r.at("d")));
	r.step();
	assert_eq!(r.names(), ["CON", "ok", "x.iso"]);
	let before = r.reader.calls().len();
	r.browser.enter(0);
	assert_eq!(
		r.browser.phase(),
		Phase::Refused,
		"a device name is refused"
	);
	assert_eq!(r.jobs.pending(), 0);
	assert_eq!(r.reader.calls().len(), before);
}

#[test]
fn browser_ignores_an_older_answer_and_keeps_the_waiting_reads_bounded() {
	let mut r = rig(&[]);
	r.reader.folder(&r.at("a"), &["one/"]);
	r.reader.folder(&r.at("b"), &["two/"]);
	r.reader.folder(&r.at("c"), &["three/"]);
	r.browser.open(Mode::File, &text(&r.at("a")));
	assert_eq!(r.jobs.pending(), 1);
	// The user moves on three times while the first read has not answered.
	r.browser.go(&text(&r.at("b")));
	r.browser.go(&text(&r.at("b")));
	r.browser.go(&text(&r.at("c")));
	assert_eq!(r.jobs.pending(), 1, "one read runs and one waits at most");
	// The older read finishes: its answer is dropped, and the newest one is started.
	assert!(r.jobs.run_next());
	assert!(r.browser.poll().is_none());
	assert_eq!(
		r.browser.phase(),
		Phase::Loading,
		"still waiting for the newest"
	);
	assert!(r.names().is_empty(), "the old answer was not shown");
	assert_eq!(r.jobs.pending(), 1);
	r.step();
	assert_eq!(r.names(), ["three"]);
	assert_eq!(r.browser.path_text(), text(&r.at("c")));
	assert_eq!(r.jobs.pending(), 0);
}

#[test]
fn browser_closing_while_a_folder_loads_ignores_its_answer() {
	let mut r = rig(&[]);
	r.reader.folder(&r.at("a"), &["one/"]);
	r.browser.open(Mode::File, &text(&r.at("a")));
	r.browser.close();
	assert!(!r.browser.is_open());
	assert!(r.jobs.run_next());
	assert!(r.browser.poll().is_none());
	assert!(!r.browser.is_open(), "the answer did not reopen it");
	assert!(r.browser.rows().is_empty());
	// Opening again starts clean and shows only its own answer.
	r.reader.folder(&r.at("b"), &["two/"]);
	r.browser.open(Mode::File, &text(&r.at("b")));
	r.step();
	assert_eq!(r.names(), ["two"]);
}

#[test]
fn browser_reports_a_folder_that_is_missing_or_cannot_be_read() {
	for (why, phase) in [
		(ReadError::Missing, Phase::Missing),
		(ReadError::Unreadable, Phase::Unreadable),
		(ReadError::NotAllowed, Phase::Unreadable),
	] {
		let mut r = rig(&[]);
		r.reader.folder(&r.at("up"), &["x/"]);
		r.reader.fail(&r.at("up/x"), why);
		r.browser.open(Mode::File, &text(&r.at("up")));
		r.step();
		r.browser.enter(0);
		r.step();
		assert_eq!(r.browser.phase(), phase, "{why:?}");
		assert_eq!(r.names(), ["x"], "the list of the parent stays");
		assert_eq!(r.browser.path_text(), text(&r.at("up")));
	}
}

#[test]
fn browser_marks_an_empty_and_a_cut_list() {
	let mut r = rig(&[]);
	r.reader.folder(&r.at("e"), &[]);
	r.browser.open(Mode::File, &text(&r.at("e")));
	r.step();
	assert_eq!(r.browser.phase(), Phase::Empty);
	r.reader.entries(
		&r.at("c"),
		vec![Entry {
			name: "a.iso".into(),
			folder: false,
		}],
		true,
	);
	r.browser.go(&text(&r.at("c")));
	r.step();
	assert_eq!(r.browser.phase(), Phase::Cut);
	assert_eq!(r.names(), ["a.iso"]);
}

#[test]
fn browser_moves_inside_the_list_and_never_leaves_it() {
	let mut r = rig(&[]);
	r.reader.folder(&r.at("d"), &["a/", "b.iso", "c.iso"]);
	r.browser.open(Mode::File, &text(&r.at("d")));
	r.step();
	assert_eq!(r.browser.selected(), 0);
	r.browser.move_by(1);
	r.browser.move_by(1);
	r.browser.move_by(5);
	assert_eq!(r.browser.selected(), 2, "stops at the last entry");
	r.browser.move_by(-9);
	assert_eq!(r.browser.selected(), 0, "stops at the first entry");
}

#[test]
fn browser_returns_a_file_only_after_it_is_checked_again() {
	let mut r = rig(&[]);
	r.reader.folder(&r.at("d"), &["a.iso", "b.iso"]);
	r.browser.open(Mode::File, &text(&r.at("d")));
	r.step();
	r.browser.move_by(1);
	r.browser.choose();
	assert_eq!(r.browser.phase(), Phase::Loading, "the check is a read");
	let chosen = r.step();
	assert_eq!(chosen, Some(text(&r.at("d/b.iso"))));
	assert!(!r.browser.is_open(), "choosing closes the layer");
	assert_eq!(
		r.reader.calls().last(),
		Some(&Call::Verify(r.at("d/b.iso")))
	);

	// The file went away, or became a link, between the listing and the choice.
	let mut r = rig(&[]);
	r.reader.folder(&r.at("d"), &["a.iso"]);
	r.reader
		.fail_verify(&r.at("d/a.iso"), ReadError::NotAllowed);
	r.browser.open(Mode::File, &text(&r.at("d")));
	r.step();
	r.browser.enter(0);
	assert_eq!(r.step(), None);
	assert_eq!(r.browser.phase(), Phase::Changed);
	assert!(r.browser.is_open());
}

#[test]
fn browser_a_folder_is_entered_with_enter_and_a_file_is_chosen() {
	let mut r = rig(&[]);
	r.reader.folder(&r.at("d"), &["sub/", "x.iso"]);
	r.reader.folder(&r.at("d/sub"), &["y.chd"]);
	r.browser.open(Mode::File, &text(&r.at("d")));
	r.step();
	r.browser.enter(0);
	r.step();
	assert_eq!(r.names(), ["y.chd"]);
	assert_eq!(r.browser.path_text(), text(&r.at("d/sub")));
	r.browser.up();
	r.step();
	assert_eq!(r.names(), ["sub", "x.iso"]);
	assert_eq!(r.browser.path_text(), text(&r.at("d")));
}

#[test]
fn browser_folder_mode_chooses_the_current_folder_after_checking_it_again() {
	let mut r = rig(&[]);
	r.reader.folder(&r.at("d"), &["sub/"]);
	r.browser.open(Mode::Folder, &text(&r.at("d")));
	r.step();
	r.browser.choose();
	assert_eq!(r.step(), Some(text(&r.at("d"))));
	assert_eq!(r.reader.calls().last(), Some(&Call::Verify(r.at("d"))));
}

#[test]
fn browser_refuses_a_chosen_path_that_has_no_exact_text() {
	let mut r = rig(&[]);
	#[cfg(windows)]
	let odd: OsString = {
		use std::os::windows::ffi::OsStringExt;
		OsString::from_wide(&[u16::from(b'a'), 0xD800, u16::from(b'.'), 0x69, 0x73, 0x6F])
	};
	#[cfg(unix)]
	let odd: OsString = {
		use std::os::unix::ffi::OsStringExt;
		OsString::from_vec(vec![b'a', 0xFF, b'.', b'i', b's', b'o'])
	};
	r.reader.entries(
		&r.at("d"),
		vec![Entry {
			name: odd,
			folder: false,
		}],
		false,
	);
	r.browser.open(Mode::File, &text(&r.at("d")));
	r.step();
	assert!(
		r.names()[0].contains('\u{FFFD}'),
		"shown with a replacement character: {:?}",
		r.names()
	);
	r.browser.enter(0);
	assert_eq!(
		r.jobs.pending(),
		0,
		"nothing is read and nothing is returned"
	);
	assert_eq!(r.browser.phase(), Phase::NoText);
	assert!(r.browser.is_open());
}

#[test]
fn browser_shows_hostile_characters_as_safe_text_and_returns_the_exact_name() {
	let mut r = rig(&[]);
	let hostile = "x\u{202E}osi.iso\u{200B}\u{7}\n";
	r.reader.entries(
		&r.at("d"),
		vec![Entry {
			name: hostile.into(),
			folder: false,
		}],
		false,
	);
	r.browser.open(Mode::File, &text(&r.at("d")));
	r.step();
	let shown = &r.names()[0];
	assert!(
		!shown
			.chars()
			.any(|c| c.is_control() || matches!(c, '\u{202E}' | '\u{200B}')),
		"{shown:?}"
	);
	r.browser.enter(0);
	let chosen = r.step().expect("exact name returned");
	assert!(
		chosen.ends_with(hostile),
		"the path is the real name, not the shown one"
	);
}

#[test]
fn browser_typed_text_that_is_only_the_shown_path_is_not_taken_as_a_new_path() {
	let mut r = rig(&[]);
	r.reader.folder(&r.at("d"), &["a.iso"]);
	r.browser.open(Mode::File, &text(&r.at("d")));
	r.step();
	let shown = r.browser.path_text().to_owned();
	r.browser.go(&shown);
	assert_eq!(r.jobs.pending(), 1, "the same folder is read again");
	r.step();
	assert_eq!(r.names(), ["a.iso"]);
}

// ---- the real reader on made-up folders ---------------------------------------------------

fn real() -> Arc<dyn Reader> {
	Arc::new(FsReader)
}

fn names_of(entries: &[Entry]) -> Vec<String> {
	entries
		.iter()
		.map(|e| e.name.to_string_lossy().into_owned())
		.collect()
}

fn no_cancel() -> std::sync::atomic::AtomicBool {
	std::sync::atomic::AtomicBool::new(false)
}

#[test]
fn browser_real_reader_shows_only_folders_and_disc_images_in_any_letter_case() {
	let dir = TempDir::new("browser-real");
	let root = &dir.0;
	for f in [
		"a.ISO",
		"b.Chd",
		"c.iso.txt",
		"d.bin",
		"noext",
		"\u{fc}n\u{ef}.iso",
		"\u{65e5}\u{672c}.CHD",
	] {
		fs::write(root.join(f), b"x").expect("file");
	}
	fs::create_dir(root.join("zeta")).expect("dir");
	fs::create_dir(root.join("\u{c9}clair")).expect("dir");
	let listing = real().list(root, Mode::File, &no_cancel()).expect("listed");
	assert!(!listing.cut);
	let want = [
		"zeta",
		"\u{c9}clair",
		"a.ISO",
		"b.Chd",
		"\u{fc}n\u{ef}.iso",
		"\u{65e5}\u{672c}.CHD",
	];
	assert_eq!(
		names_of(&listing.entries),
		want,
		"folders first, then images; sorted without regard to case"
	);
	let only = real()
		.list(root, Mode::Folder, &no_cancel())
		.expect("listed");
	assert!(only.entries.iter().all(|e| e.folder));
	assert_eq!(only.entries.len(), 2);
}

#[test]
fn browser_real_reader_lists_in_one_order_and_cuts_at_the_limit() {
	let dir = TempDir::new("browser-cap");
	let root = &dir.0;
	// Created in reverse order, so the file system order cannot be the list order.
	for i in (0..CAP + 3).rev() {
		fs::write(root.join(format!("g{i:05}.iso")), b"").expect("file");
	}
	let listing = real().list(root, Mode::File, &no_cancel()).expect("listed");
	assert!(listing.cut, "the user is told that the list is cut");
	assert_eq!(listing.entries.len(), CAP);
	let names = names_of(&listing.entries);
	assert_eq!(names[0], "g00000.iso");
	assert_eq!(names[CAP - 1], format!("g{:05}.iso", CAP - 1));
	let again = real().list(root, Mode::File, &no_cancel()).expect("listed");
	assert_eq!(names_of(&again.entries), names, "the same list every time");
}

#[test]
fn browser_real_reader_stops_reading_when_it_is_told_to() {
	let dir = TempDir::new("browser-cancel");
	for i in 0..10 {
		fs::write(dir.0.join(format!("f{i}.iso")), b"").expect("file");
	}
	let cancelled = std::sync::atomic::AtomicBool::new(true);
	let listing = real().list(&dir.0, Mode::File, &cancelled);
	assert!(
		listing.is_err() || listing.expect("ok").entries.len() < 10,
		"a cancelled read gives up"
	);
}

#[test]
fn browser_real_reader_reports_a_removed_folder_and_a_file_instead_of_a_folder() {
	let dir = TempDir::new("browser-gone");
	let gone = dir.0.join("gone");
	fs::create_dir(&gone).expect("dir");
	fs::remove_dir(&gone).expect("remove");
	assert_eq!(
		real().list(&gone, Mode::File, &no_cancel()).err(),
		Some(ReadError::Missing)
	);
	let file = dir.0.join("f.iso");
	fs::write(&file, b"x").expect("file");
	assert!(real().list(&file, Mode::File, &no_cancel()).is_err());
	assert_eq!(real().verify(&file, Mode::File), Ok(()));
	assert_eq!(
		real().verify(&dir.0, Mode::File),
		Err(ReadError::NotAllowed),
		"a folder is not a disc image"
	);
	fs::remove_file(&file).expect("remove");
	assert_eq!(real().verify(&file, Mode::File), Err(ReadError::Missing));
	let text = dir.0.join("t.txt");
	fs::write(&text, b"x").expect("file");
	assert_eq!(
		real().verify(&text, Mode::File),
		Err(ReadError::NotAllowed),
		"only .iso and .chd"
	);
	assert_eq!(real().verify(&dir.0, Mode::Folder), Ok(()));
}

#[test]
fn browser_real_reader_hides_links_and_never_follows_them() {
	let dir = TempDir::new("browser-links");
	let root = &dir.0;
	let target_dir = root.join("target-dir");
	fs::create_dir(&target_dir).expect("dir");
	fs::write(target_dir.join("inner.iso"), b"x").expect("file");
	let target_file = root.join("target.iso");
	fs::write(&target_file, b"x").expect("file");
	let link_dir = root.join("link-dir");
	let link_file = root.join("link.iso");
	let (dir_link, file_link) = make_links(&target_dir, &link_dir, &target_file, &link_file);
	if !dir_link {
		eprintln!("NOT RUN: no folder link could be made, so hiding one is untested");
	}
	if !file_link {
		eprintln!("NOT RUN: no file link could be made, so hiding one is untested");
	}
	let names = names_of(
		&real()
			.list(root, Mode::File, &no_cancel())
			.expect("listed")
			.entries,
	);
	assert_eq!(names, ["target-dir", "target.iso"], "{names:?}");
	if dir_link {
		assert!(real().list(&link_dir, Mode::File, &no_cancel()).is_err());
		assert!(real().verify(&link_dir, Mode::Folder).is_err());
		assert!(real().folders(&[link_dir]).is_empty());
	}
	if file_link {
		assert!(real().verify(&link_file, Mode::File).is_err());
	}
}

/// Which links could be made: a folder link, a file link.
#[cfg(unix)]
fn make_links(
	target_dir: &Path,
	link_dir: &Path,
	target_file: &Path,
	link_file: &Path,
) -> (bool, bool) {
	(
		std::os::unix::fs::symlink(target_dir, link_dir).is_ok(),
		std::os::unix::fs::symlink(target_file, link_file).is_ok(),
	)
}

#[cfg(windows)]
fn make_links(
	target_dir: &Path,
	link_dir: &Path,
	target_file: &Path,
	link_file: &Path,
) -> (bool, bool) {
	// A junction needs no privilege; a symbolic link may need one.
	let junction = std::process::Command::new("cmd")
		.args(["/C", "mklink", "/J"])
		.arg(link_dir)
		.arg(target_dir)
		.output()
		.is_ok_and(|o| o.status.success());
	let file = std::os::windows::fs::symlink_file(target_file, link_file).is_ok();
	(junction, file)
}

#[test]
fn browser_real_threads_answer_and_the_layer_closes_without_waiting() {
	let dir = TempDir::new("browser-thread");
	fs::write(dir.0.join("a.iso"), b"x").expect("file");
	let mut browser = Browser::new(real(), Box::new(ThreadExecutor::new()), Vec::new());
	browser.open(Mode::File, dir.0.to_str().expect("text"));
	assert_eq!(browser.phase(), Phase::Loading);
	// The window thread did not read: nothing is listed until the answer is polled.
	assert!(browser.rows().is_empty());
	let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
	while browser.phase() == Phase::Loading && std::time::Instant::now() < deadline {
		browser.poll();
		std::thread::yield_now();
	}
	assert_eq!(browser.phase(), Phase::Ready);
	browser.close();
	drop(browser);
}
