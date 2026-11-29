//! The built-in file browser (EPIC-025 TASK-485). Everything here uses made-up folders: a fake
//! reader that the test controls, or a new scratch folder.

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::TempDir;
use common::fake_browser::{Call, FakeReader, Manual};
use reforgeon_app::browser::{
	Browser, CAP, Entry, Executor, FsReader, Mode, Phase, ReadError, Reader, ThreadExecutor,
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

/// A link above the folder is followed by the system like a link at its end, so it is refused
/// too, for the list, the last check and the start places.
#[test]
fn browser_real_reader_refuses_a_path_that_goes_through_a_link() {
	let dir = TempDir::new("browser-through-link");
	let target = dir.0.join("target");
	let inside = target.join("inside").join("deep");
	fs::create_dir_all(&inside).expect("dirs");
	fs::write(inside.join("a.iso"), b"x").expect("file");
	let link = dir.0.join("link");
	let (made, _) = make_links(
		&target,
		&link,
		&inside.join("a.iso"),
		&dir.0.join("file-link.iso"),
	);
	if !made {
		eprintln!("NOT RUN: no folder link could be made");
		return;
	}
	assert!(
		real().list(&inside, Mode::File, &no_cancel()).is_ok(),
		"without a link"
	);
	let below = link.join("inside");
	let mut followed = Vec::new();
	if real().list(&below, Mode::File, &no_cancel()).is_ok() {
		followed.push("list");
	}
	if real()
		.list(&below.join("deep"), Mode::File, &no_cancel())
		.is_ok()
	{
		followed.push("list, deeper");
	}
	if real()
		.verify(&below.join("deep").join("a.iso"), Mode::File)
		.is_ok()
	{
		followed.push("verify a file");
	}
	if real().verify(&below, Mode::Folder).is_ok() {
		followed.push("verify a folder");
	}
	if !real().folders(&[below]).is_empty() {
		followed.push("start places");
	}
	assert_eq!(followed, Vec::<&str>::new());
}

/// A cloud file whose content is elsewhere needs a cloud program. Its offline attribute does not:
/// `attrib` sets it on a file of this test, and nothing opens or downloads anything.
#[cfg(windows)]
#[test]
fn browser_real_reader_hides_a_file_whose_content_is_elsewhere() {
	let dir = TempDir::new("browser-offline");
	let here = dir.0.join("here.iso");
	let elsewhere = dir.0.join("elsewhere.iso");
	for file in [&here, &elsewhere] {
		fs::write(file, b"x").expect("file");
	}
	let windows = PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot"));
	let marked = std::process::Command::new(windows.join("System32").join("attrib.exe"))
		.arg("+O")
		.arg(&elsewhere)
		.status()
		.is_ok_and(|s| s.success());
	let attributes = {
		use std::os::windows::fs::MetadataExt;
		fs::symlink_metadata(&elsewhere)
			.expect("facts")
			.file_attributes()
	};
	assert!(marked && attributes & 0x1000 != 0, "{attributes:#x}");
	let listing = real()
		.list(&dir.0, Mode::File, &no_cancel())
		.expect("listed");
	assert_eq!(names_of(&listing.entries), ["here.iso"]);
	assert!(real().verify(&here, Mode::File).is_ok());
	assert_eq!(
		real().verify(&elsewhere, Mode::File),
		Err(ReadError::NotAllowed)
	);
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

#[cfg(windows)]
#[test]
fn browser_lists_the_root_of_a_drive_and_up_from_a_first_level_folder_reaches_it() {
	let drive = PathBuf::from(r"C:\");
	let mut r = rig(&[]);
	r.reader.folder(&drive, &["Games/"]);
	r.reader.folder(&drive.join("Games"), &["a.iso"]);
	r.browser.open(Mode::File, r"C:\Games");
	r.step();
	assert_eq!(r.names(), ["a.iso"]);
	r.browser.up();
	r.step();
	assert_eq!(r.browser.phase(), Phase::Ready, "the parent is the drive");
	assert_eq!(r.names(), ["Games"]);
	// A drive typed by itself works, and a network, device or verbatim form still does not.
	let mut r = rig(&[]);
	r.reader.folder(&drive, &["Games/"]);
	r.browser.open(Mode::File, r"C:\");
	r.step();
	assert_eq!(r.names(), ["Games"]);
	assert_eq!(r.reader.calls(), [Call::List(drive)]);
	for refused in [r"\\server\share\", r"\\?\C:\", r"\\.\C:\"] {
		let mut r = rig(&[]);
		r.browser.open(Mode::File, refused);
		r.jobs.run_all();
		r.browser.poll();
		assert!(
			!r.reader.calls().iter().any(|c| matches!(c, Call::List(_))),
			"{refused}: no read"
		);
	}
}

#[test]
fn browser_the_end_of_the_program_never_waits_for_a_read_that_is_stuck() {
	let exec = ThreadExecutor::new();
	let (release, parked) = std::sync::mpsc::channel::<()>();
	let (started_tx, started) = std::sync::mpsc::channel::<()>();
	exec.run(Box::new(move || {
		let _ = started_tx.send(());
		let _ = parked.recv();
	}));
	started
		.recv_timeout(std::time::Duration::from_secs(10))
		.expect("the read started");
	let (done_tx, done) = std::sync::mpsc::channel::<()>();
	std::thread::spawn(move || {
		drop(exec);
		let _ = done_tx.send(());
	});
	let ended = done.recv_timeout(std::time::Duration::from_secs(2)).is_ok();
	drop(release);
	assert!(ended, "dropping the worker waited for a stuck read");
}

// ---- the import dialog and the browser, in the real window -------------------------------

mod flow {
	#![allow(
		clippy::expect_used,
		clippy::assert_is_empty,
		reason = "test helpers fail loudly by design"
	)]

	use std::fs;
	use std::path::Path;
	use std::sync::Arc;

	use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole};
	use reforgeon_app::browser::{FsReader, ThreadExecutor};
	use reforgeon_app::input::action::{Action, PadButton};
	use reforgeon_app::input::dispatch::dispatch_action;
	use reforgeon_app::router::focus_name;
	use reforgeon_app::ui::{BrowserPhase, ImportPhase, Metrics, Motion, Palette, ThemeMode};
	use slint::platform::Key;
	use slint::{ComponentHandle, Model};

	use crate::common::app::{App, iso_bytes};
	use crate::common::fake_engine::RunScript;
	use crate::common::pad_rig::rig;
	use crate::common::{find, one, press};

	fn rows(app: &App) -> Vec<(String, bool)> {
		app.ui()
			.get_browser_rows()
			.iter()
			.map(|r| (r.name.to_string(), r.folder))
			.collect()
	}

	/// The real reader and the real worker thread, as the application runs them.
	fn real_browser(app: &App) {
		app.ctl.set_browser(
			Arc::new(FsReader),
			Box::new(ThreadExecutor::new()),
			Vec::new(),
		);
	}

	fn open_chooser(app: &App, typed: &str) {
		app.ui().invoke_add_disc();
		app.settle();
		app.ui().set_import_path(typed.into());
		app.settle();
		one(&app.window, "Choose a disc", AccessibleRole::Button)
			.invoke_accessible_default_action();
		app.settle();
		assert!(app.ui().get_browser_open());
	}

	fn shelf(app: &App) -> std::path::PathBuf {
		let shelf = app.dir.path().join("shelf");
		fs::create_dir_all(shelf.join("games")).expect("dir");
		fs::create_dir_all(shelf.join("other")).expect("dir");
		fs::write(shelf.join("notes.txt"), b"not a disc").expect("file");
		fs::write(
			shelf.join("games").join("\u{fc}n\u{ef}.iso"),
			iso_bytes("SLUS_000.07"),
		)
		.expect("image");
		shelf
	}

	fn text(p: &Path) -> String {
		p.to_str().expect("text").to_owned()
	}

	/// A name can hold characters that change how it reads. The field shows the safe form, and
	/// the core still gets the exact path, for the first check, a new check and Add.
	#[test]
	fn browser_a_chosen_path_is_shown_safely_and_the_core_gets_the_exact_one() {
		let app = App::new(true, false);
		real_browser(&app);
		let shelf = app.dir.path().join("shelf");
		fs::create_dir_all(&shelf).expect("dir");
		let image = shelf.join("a\u{202E}b\u{200B}c.iso");
		fs::write(&image, iso_bytes("SLUS_000.07")).expect("image");
		open_chooser(&app, &text(&shelf));
		app.wait("the folder", |a| rows(a).len() == 1);
		press(app.window.window(), Key::Return);
		app.wait("the check", |a| {
			a.ui().get_import_phase() == ImportPhase::Ready
		});
		let shown = app.ui().get_import_path();
		assert_eq!(app.faults.identified(), std::slice::from_ref(&image));
		assert!(
			!shown.contains(['\u{202E}', '\u{200B}']),
			"the field shows {shown:?}"
		);
		assert!(shown.ends_with("abc.iso"), "{shown:?}");
		app.ui().invoke_import_check(shown.clone());
		app.wait("the second check", |a| {
			a.faults.identified().len() == 2 && a.ui().get_import_phase() == ImportPhase::Ready
		});
		assert_eq!(app.faults.identified(), [image.clone(), image.clone()]);
		// While the dialog is open, another text is a typed path, never the chosen file.
		let typed = shelf.join("typed.iso");
		app.ui().invoke_import_check(text(&typed).into());
		app.wait("the typed path is checked", |a| {
			a.ui().get_import_phase() == ImportPhase::Error
		});
		assert_eq!(app.faults.identified().last(), Some(&typed));
		// The shown text stands for the chosen file again.
		app.ui().invoke_import_check(shown.clone());
		app.wait("the chosen file is checked again", |a| {
			a.ui().get_import_phase() == ImportPhase::Ready
		});
		assert_eq!(app.faults.identified().last(), Some(&image));
		let checks = app.faults.identified().len();
		app.ui().invoke_import_add();
		app.wait("the disc is added", |a| {
			a.ui().get_import_phase() == ImportPhase::Done
		});
		assert_eq!(
			app.faults.identified().len(),
			checks,
			"Add made no new check"
		);
		// The chosen file is forgotten when the dialog closes.
		app.ui().invoke_import_cancel();
		app.ui().invoke_add_disc();
		app.settle();
		app.ui().invoke_import_check(shown.clone());
		app.settle();
		assert_eq!(
			app.faults.identified().last().map(|p| text(p)).as_deref(),
			Some(shown.as_str())
		);
	}

	#[test]
	fn browser_a_disc_is_chosen_by_keys_and_check_and_add_work_as_before() {
		let app = App::new(true, false);
		real_browser(&app);
		let shelf = shelf(&app);
		let image = shelf.join("games").join("\u{fc}n\u{ef}.iso");
		open_chooser(&app, &text(&shelf));
		app.wait("the first folder", |a| rows(a).len() == 2);
		assert_eq!(
			rows(&app),
			[("games".to_owned(), true), ("other".to_owned(), true)],
			"only folders and disc images"
		);
		assert_eq!(app.ui().get_browser_phase(), BrowserPhase::Ready);
		assert_eq!(app.ui().get_browser_path(), text(&shelf).as_str());
		assert_eq!(focus_name(&app.window), "Files and folders");
		press(app.window.window(), Key::Return);
		app.wait("the games folder", |a| {
			rows(a) == [("\u{fc}n\u{ef}.iso".to_owned(), false)]
		});
		assert!(
			app.faults.identified().is_empty(),
			"nothing was checked yet"
		);
		press(app.window.window(), Key::Return);
		app.wait("the check", |a| {
			a.ui().get_import_phase() == ImportPhase::Ready
		});
		assert!(!app.ui().get_browser_open(), "choosing closes the browser");
		assert!(app.ui().get_import_open());
		assert_eq!(app.ui().get_import_path(), text(&image).as_str());
		assert_eq!(
			app.faults.identified(),
			std::slice::from_ref(&image),
			"exactly that path was checked, once"
		);
		assert_eq!(
			focus_name(&app.window),
			"Choose a disc",
			"the focus returns to the button that opened the browser"
		);
		assert_eq!(app.ui().get_total_count(), 0, "choosing adds nothing");
		// Check and Add still work as before.
		let check = one(&app.window, "Check", AccessibleRole::Button);
		assert_eq!(check.accessible_enabled(), Some(true));
		check.invoke_accessible_default_action();
		app.wait("the second check", |a| a.faults.identified().len() == 2);
		app.wait("ready again", |a| {
			a.ui().get_import_phase() == ImportPhase::Ready
		});
		one(&app.window, "Add to library", AccessibleRole::Button)
			.invoke_accessible_default_action();
		app.wait("added", |a| a.ui().get_import_phase() == ImportPhase::Done);
		assert_eq!(app.ui().get_total_count(), 1);
		assert_eq!(
			fs::read(&image).expect("bytes"),
			iso_bytes("SLUS_000.07"),
			"the image is not changed"
		);
	}

	#[test]
	fn browser_cancel_keeps_the_typed_path_and_closes_only_the_top_layer() {
		let app = App::new(true, false);
		let here = app.dir.path().join("here");
		app.browser_reader.folder(&here, &["a.iso"]);
		let typed = format!("  \"{}\"  ", text(&here));
		open_chooser(&app, &typed);
		app.browser_jobs.run_all();
		app.settle();
		assert_eq!(rows(&app), [("a.iso".to_owned(), false)]);
		assert!(dispatch_action(app.window.window(), Action::Back));
		app.settle();
		assert!(!app.ui().get_browser_open());
		assert!(app.ui().get_import_open(), "the import dialog stays");
		assert_eq!(
			app.ui().get_import_path(),
			typed.as_str(),
			"the typed text is as it was, spaces and quotes too"
		);
		assert_eq!(focus_name(&app.window), "Choose a disc");
		assert!(app.faults.identified().is_empty());
		assert!(dispatch_action(app.window.window(), Action::Back));
		app.settle();
		assert!(!app.ui().get_import_open());
	}

	#[test]
	fn browser_a_file_that_changed_is_refused_and_the_layer_says_so() {
		let app = App::new(true, false);
		real_browser(&app);
		let shelf = shelf(&app);
		let gone = shelf.join("gone.iso");
		fs::write(&gone, iso_bytes("SLUS_000.08")).expect("image");
		open_chooser(&app, &text(&shelf));
		app.wait("the list", |a| rows(a).len() == 3);
		assert_eq!(rows(&app)[2].0, "gone.iso");
		app.ui().invoke_browser_select(2);
		app.settle();
		fs::remove_file(&gone).expect("remove");
		press(app.window.window(), Key::Return);
		app.wait("the answer", |a| {
			a.ui().get_browser_phase() == BrowserPhase::Changed
		});
		assert!(
			app.ui().get_browser_open(),
			"the user can choose another one"
		);
		assert!(app.faults.identified().is_empty());
		assert_eq!(app.ui().get_import_path(), text(&shelf).as_str());
	}

	#[test]
	fn browser_a_bad_image_shows_the_error_of_the_core_check() {
		let app = App::new(true, false);
		real_browser(&app);
		let shelf = app.dir.path().join("bad");
		fs::create_dir_all(&shelf).expect("dir");
		fs::write(shelf.join("bad.iso"), b"this is not a disc image").expect("file");
		open_chooser(&app, &text(&shelf));
		app.wait("the list", |a| rows(a).len() == 1);
		press(app.window.window(), Key::Return);
		app.wait("the error", |a| {
			a.ui().get_import_phase() == ImportPhase::Error
		});
		assert!(app.ui().get_import_open());
		assert!(!app.ui().get_import_code().is_empty());
		assert_eq!(app.ui().get_total_count(), 0);
		assert_eq!(
			one(&app.window, "Add to library", AccessibleRole::Button).accessible_enabled(),
			Some(false)
		);
	}

	#[test]
	fn browser_the_dialog_for_a_missing_image_of_a_game_can_choose_a_new_one() {
		let app = App::new(true, false);
		real_browser(&app);
		let old = app.add("SLUS_000.01", "one.iso");
		let new = old.with_file_name("two.iso");
		fs::write(&new, iso_bytes("SLUS_000.01")).expect("image");
		fs::remove_file(&old).expect("remove");
		app.ui().invoke_open_game("SLUS-00001".into());
		app.settle();
		one(&app.window, "Add the image again", AccessibleRole::Button)
			.invoke_accessible_default_action();
		app.settle();
		assert!(app.ui().get_import_open());
		assert_eq!(app.ui().get_import_path(), text(&old).as_str());
		one(&app.window, "Choose a disc", AccessibleRole::Button)
			.invoke_accessible_default_action();
		app.settle();
		// The old image is gone, so the browser starts in the folder that held it.
		app.wait("the list", |a| rows(a) == [("two.iso".to_owned(), false)]);
		press(app.window.window(), Key::Return);
		app.wait("the check", |a| {
			a.ui().get_import_phase() == ImportPhase::Ready
		});
		assert_eq!(app.faults.identified(), [new]);
	}

	#[test]
	fn browser_a_typed_forbidden_path_causes_no_read_in_the_window() {
		let app = App::new(true, false);
		open_chooser(&app, "relative\\folder");
		app.ui().invoke_browser_go("relative\\folder".into());
		app.settle();
		assert_eq!(app.ui().get_browser_phase(), BrowserPhase::Refused);
		let before = app.browser_reader.calls().len();
		for typed in [r"\\server\share\x", r"\\.\COM1", r"\\?\UNC\a\b"] {
			app.ui().invoke_browser_go(typed.into());
			app.settle();
			if cfg!(windows) {
				assert_eq!(
					app.ui().get_browser_phase(),
					BrowserPhase::Refused,
					"{typed}"
				);
			}
		}
		if cfg!(windows) {
			assert_eq!(app.browser_reader.calls().len(), before, "no file access");
		}
	}

	#[test]
	fn browser_every_control_has_a_name_and_the_list_and_its_states_are_readable() {
		let app = App::new(true, false);
		let root = app.dir.path().join("named");
		app.browser_reader.folder(&root, &["Dir/", "a.iso"]);
		open_chooser(&app, &text(&root));
		// While the folder is read the state is announced and the list is empty.
		let status = find(&app.window, "Reading the folder.");
		assert_eq!(status.len(), 1);
		assert_eq!(
			status[0].accessible_live_region(),
			Some(AccessibleLiveness::Polite)
		);
		app.browser_jobs.run_all();
		app.settle();
		one(&app.window, "Files and folders", AccessibleRole::List);
		let dir = one(&app.window, "Dir, Folder", AccessibleRole::ListItem);
		let disc = one(&app.window, "a.iso, Disc image", AccessibleRole::ListItem);
		assert_eq!(dir.accessible_item_selected(), Some(true));
		assert_eq!(disc.accessible_item_selected(), Some(false));
		press(app.window.window(), Key::DownArrow);
		app.settle();
		assert_eq!(disc.accessible_item_selected(), Some(true));
		for name in ["Go to folder", "Parent folder", "Choose"] {
			one(&app.window, name, AccessibleRole::Button);
		}
		assert_eq!(
			find(&app.window, "Cancel").len(),
			2,
			"the import dialog and the browser each have one"
		);
		one(&app.window, "Folder", AccessibleRole::TextInput);
		// The empty state is announced too.
		app.browser_reader.folder(&root.join("none"), &[]);
		app.ui()
			.invoke_browser_go(text(&root.join("none")).as_str().into());
		app.settle();
		app.browser_jobs.run_all();
		app.settle();
		assert_eq!(app.ui().get_browser_phase(), BrowserPhase::Empty);
		assert_eq!(
			find(&app.window, "Nothing to choose in this folder.").len(),
			1
		);
	}

	fn shown(name: &str) -> String {
		reforgeon_app::view::text::sanitize(name, reforgeon_app::view::text::MAX_TITLE)
	}

	#[test]
	fn browser_fits_every_theme_the_smallest_window_long_names_and_reduced_motion() {
		for reduced in [false, true] {
			let app = App::new(true, reduced);
			assert_eq!(app.window.global::<Motion>().get_reduced(), reduced);
			let root = app.dir.path().join("wide");
			let long = format!("{}.iso", "very long name ".repeat(12));
			app.browser_reader.folder(&root, &["a/", long.as_str()]);
			open_chooser(&app, &text(&root));
			app.browser_jobs.run_all();
			app.settle();
			let metrics = app.window.global::<Metrics>();
			let width = metrics.get_size_sidebar_width() + metrics.get_size_tile_width() * 2.0;
			let height = metrics.get_size_tile_height() + metrics.get_size_toolbar_height() * 2.0;
			app.window
				.window()
				.set_size(slint::LogicalSize::new(width, height));
			for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::HighContrast] {
				app.window.global::<Palette>().set_mode(mode);
				app.settle();
				for name in ["Choose", "Cancel", "Parent folder", "Go to folder"] {
					// The import dialog under the browser has a Cancel of its own.
					for b in find(&app.window, name) {
						let (pos, size) = (b.absolute_position(), b.size());
						assert!(
							pos.x >= 0.0 && pos.x + size.width <= width + 0.5,
							"{name} {mode:?}: {} + {} over {width}",
							pos.x,
							size.width
						);
						assert!(
							pos.y >= 0.0 && pos.y + size.height <= height + 0.5,
							"{name} {mode:?} {reduced}: {} + {} over {height}",
							pos.y,
							size.height
						);
					}
				}
				let item = find(&app.window, &format!("{}, Disc image", shown(&long)));
				assert_eq!(item.len(), 1, "the long name is one row");
				let right = item[0].absolute_position().x + item[0].size().width;
				assert!(right <= width + 0.5, "the row stays in the window");
			}
		}
	}

	#[test]
	fn browser_the_pad_moves_enters_goes_up_and_closes_only_the_top_layer() {
		let r = rig(0);
		r.connect();
		let app = &r.app;
		let root = app.dir.path().join("pad");
		app.browser_reader.folder(&root, &["a/", "b.iso"]);
		app.browser_reader.folder(&root.join("a"), &["c.iso"]);
		open_chooser(app, &text(&root));
		app.browser_jobs.run_all();
		app.settle();
		assert_eq!(app.ui().get_browser_selected(), 0);
		r.tap(PadButton::DpadDown);
		assert_eq!(app.ui().get_browser_selected(), 1);
		r.tap(PadButton::DpadUp);
		assert_eq!(app.ui().get_browser_selected(), 0);
		r.tap(PadButton::South);
		app.browser_jobs.run_all();
		app.settle();
		assert_eq!(rows(app), [("c.iso".to_owned(), false)]);
		r.tap(PadButton::DpadLeft);
		app.browser_jobs.run_all();
		app.settle();
		assert_eq!(rows(app).len(), 2, "back in the parent folder");
		// Down at the end of the list leaves it: a pad reaches Choose and Cancel.
		r.tap(PadButton::DpadDown);
		r.tap(PadButton::DpadDown);
		assert_eq!(focus_name(&app.window), "Choose");
		r.tap(PadButton::DpadDown);
		assert_eq!(focus_name(&app.window), "Cancel");
		r.tap(PadButton::East);
		assert!(!app.ui().get_browser_open());
		assert!(app.ui().get_import_open(), "Back closed only the top layer");
		r.tap(PadButton::East);
		assert!(!app.ui().get_import_open());
	}

	#[test]
	fn browser_the_pad_is_ignored_while_a_game_runs() {
		let r = rig(1);
		r.connect();
		let app = &r.app;
		let ui = app.ui();
		ui.invoke_open_game("SLUS-00100".into());
		app.settle();
		ui.invoke_build_game();
		app.wait("the build", |a| a.ui().get_game().state == "built");
		app.wait("the job record", |a| a.ui().get_job().terminal);
		app.engine.set_run(RunScript::Gate);
		ui.invoke_play_game();
		app.engine.wait_in_operation();
		app.wait("the run to start", |a| a.ui().get_running_jobs() == 1);
		let root = app.dir.path().join("busy");
		app.browser_reader.folder(&root, &["a.iso", "b.iso"]);
		ui.invoke_add_disc();
		app.settle();
		ui.set_import_path(text(&root).as_str().into());
		ui.invoke_choose_disc();
		app.settle();
		app.browser_jobs.run_all();
		app.settle();
		r.tap(PadButton::DpadDown);
		r.tap(PadButton::East);
		assert_eq!(
			ui.get_browser_selected(),
			0,
			"the pad did not move the list"
		);
		assert!(ui.get_browser_open(), "the pad did not close the layer");
		app.engine.open_gate();
		app.wait("the run to end", |a| a.ui().get_running_jobs() == 0);
	}

	#[test]
	fn browser_a_layer_closed_while_a_folder_loads_gets_no_answer_back() {
		let app = App::new(true, false);
		let root = app.dir.path().join("slow");
		app.browser_reader.folder(&root, &["a.iso"]);
		open_chooser(&app, &text(&root));
		assert_eq!(app.ui().get_browser_phase(), BrowserPhase::Loading);
		assert!(dispatch_action(app.window.window(), Action::Back));
		app.settle();
		assert!(app.browser_jobs.run_next(), "the read was still waiting");
		app.settle();
		assert!(!app.ui().get_browser_open());
		assert!(rows(&app).is_empty());
		assert!(app.ui().get_import_open());
	}

	#[test]
	fn browser_the_folder_field_follows_the_folder_even_after_the_user_typed_in_it() {
		let app = App::new(true, false);
		let root = app.dir.path().join("follow");
		app.browser_reader.folder(&root, &["a/", "b.iso"]);
		app.browser_reader.folder(&root.join("a"), &["c.iso"]);
		open_chooser(&app, &text(&root));
		app.browser_jobs.run_all();
		app.settle();
		let field = one(&app.window, "Folder", AccessibleRole::TextInput);
		assert_eq!(
			field.accessible_value().as_deref(),
			Some(text(&root).as_str())
		);
		// Up, three times, from the list: Parent folder, Go to folder, the field.
		for _ in 0..3 {
			press(app.window.window(), Key::UpArrow);
			app.settle();
		}
		assert_eq!(focus_name(&app.window), "Folder");
		crate::common::type_text(app.window.window(), "x");
		app.settle();
		app.ui().invoke_browser_activate(0);
		app.settle();
		app.browser_jobs.run_all();
		app.settle();
		assert_eq!(
			field.accessible_value().as_deref(),
			Some(text(&root.join("a")).as_str()),
			"the field shows the folder that is open, not what was typed before"
		);
	}

	/// A drive letter can be a network drive, so the text does not call a drive local.
	#[test]
	fn browser_the_refused_text_does_not_say_that_a_drive_is_local() {
		let app = App::new(true, false);
		open_chooser(&app, "");
		app.browser_jobs.run_all();
		app.settle();
		app.ui().invoke_browser_go("relative".into());
		app.settle();
		assert_eq!(app.ui().get_browser_phase(), BrowserPhase::Refused);
		let shown: Vec<_> = [
			"That path cannot be used. Type the full path of a folder on a drive of this computer.",
			"That path cannot be used. Type the full path of a folder.",
		]
		.into_iter()
		.filter(|text| !find(&app.window, text).is_empty())
		.collect();
		assert_eq!(
			shown,
			["That path cannot be used. Type the full path of a folder."]
		);
	}

	#[test]
	fn browser_the_folder_field_tells_how_to_reach_another_drive() {
		let app = App::new(true, false);
		open_chooser(&app, "");
		app.browser_jobs.run_all();
		app.settle();
		let field = one(&app.window, "Folder", AccessibleRole::TextInput);
		assert_eq!(
			field.accessible_placeholder_text().as_deref(),
			Some("Type a folder path to look in another drive")
		);
	}
}
