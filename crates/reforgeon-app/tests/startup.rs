//! Visible start-up errors (EPIC-040 TASK-842).
//!
//! `main` only calls `startup::report`, so the mapping from a failure to its exit code, code and
//! text is tested here through the library. The window is tested with the headless backend. What
//! a person sees on a double click is a manual check (TASK-852).

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod common;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::app::App;
use common::{find, press, settle};
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole, ElementHandle};
use reforgeon_app::args;
use reforgeon_app::router;
use reforgeon_app::startup::{self, Failure};
use reforgeon_app::ui::{AppWindow, Metrics, Palette, StartupWindow, ThemeMode, Ui};
use reforgeon_core::{Core, CoreOptions};
use slint::ComponentHandle;
use slint::platform::Key;

const ALL: [Failure; 8] = [
	Failure::Usage,
	Failure::Core {
		code: Some("RF-IO-006"),
	},
	Failure::Core { code: None },
	Failure::Window,
	Failure::EventLoop,
	Failure::RemovedVariables {
		data_dir: true,
		offline: false,
	},
	Failure::RemovedVariables {
		data_dir: false,
		offline: true,
	},
	Failure::RemovedVariables {
		data_dir: true,
		offline: true,
	},
];

#[test]
fn startup_each_early_exit_keeps_its_exit_code() {
	let codes: Vec<u8> = ALL.iter().map(|f| startup::report(f).exit_code).collect();
	assert_eq!(codes, vec![2, 1, 1, 1, 1, 2, 2, 2]);
}

#[test]
fn startup_a_code_is_shown_only_where_one_exists() {
	assert_eq!(startup::report(&ALL[0]).code, None, "usage has no code");
	assert_eq!(startup::report(&ALL[1]).code, Some("RF-IO-006"));
	assert_eq!(startup::report(&ALL[2]).code, None);
	assert_eq!(startup::report(&ALL[3]).code, None, "window has no code");
	assert_eq!(startup::report(&ALL[4]).code, None);
	for removed in &ALL[5..] {
		assert_eq!(startup::report(removed).code, Some("RF-CFG-002"));
		assert!(startup::report(removed).shown().contains("RF-CFG-002"));
	}
	let with = startup::report(&ALL[1]);
	assert!(with.shown().contains("RF-IO-006"), "{}", with.shown());
	let without = startup::report(&ALL[0]);
	assert!(!without.shown().contains("RF-"), "{}", without.shown());
}

#[test]
fn startup_the_text_holds_no_path_and_no_detail() {
	for f in &ALL {
		let r = startup::report(f);
		for bad in [char::from(92), '/', ':'] {
			assert!(!r.text.contains(bad), "{f:?} shows {bad:?}: {}", r.text);
		}
		assert!(r.code.is_none_or(|c| c.starts_with("RF-")));
		assert!(r.text.len() > 20, "{f:?} has no sentence");
		assert!(r.text.ends_with('.'), "{f:?}: {}", r.text);
	}
	// The reports are fixed sentences chosen by the failure: the same failure always gives the
	// same text, so an error's detail or an argument can never reach it.
	assert_eq!(startup::report(&ALL[1]), startup::report(&ALL[1]));
}

#[test]
fn startup_a_path_in_an_argument_or_an_error_detail_never_reaches_the_text() {
	// An argument: dropping a file on the program makes its path an argument.
	let arg = "C:/Users/someone/secret-game.iso".to_owned();
	let usage = args::parse([arg], |k| {
		(k == "REFORGEON_DATA_DIR").then(|| "d".to_owned())
	})
	.expect_err("a file is not an option");
	assert!(
		usage.to_string().contains("secret-game"),
		"the error holds the path"
	);
	let report = startup::report(&Failure::from_usage(&usage));
	assert!(
		!report.shown().contains("secret-game"),
		"{}",
		report.shown()
	);
	// An error detail: the data directory is a file, so the core's error names it.
	let dir = scratch("detail");
	let file = dir.path().join("secret-folder-name");
	std::fs::write(&file, "x").expect("write");
	let core = Core::open(CoreOptions {
		data_dir: file,
		offline: false,
	})
	.err()
	.expect("a file cannot be a data directory");
	// This core error does not repeat the path today; the report must stay free of it if one does.
	assert_ne!(core.to_string(), "");
	let report = startup::report(&Failure::from_core(&core));
	assert!(
		!report.shown().contains("secret-folder-name"),
		"{}",
		report.shown()
	);
	assert!(report.code.is_some(), "a core error keeps its code");
}

#[test]
fn startup_the_joined_warnings_appear_once_in_the_notice_slot() {
	common::init();
	let window = AppWindow::new().expect("window");
	let text = startup::join_notice(&["one".to_owned(), "two".to_owned()], Some("three"));
	startup::show_notice(&window, text.as_deref().expect("text"));
	startup::show_notice(&window, text.as_deref().expect("text"));
	let ui = window.global::<Ui>();
	assert_eq!(
		ui.get_notice_message().as_str(),
		"One.
Two.
Three."
	);
	assert_eq!(ui.get_notice_title().as_str(), "Start-up");
	assert!(!ui.get_notice_danger());
}

#[test]
fn startup_the_warnings_become_one_notice() {
	assert_eq!(startup::join_notice(&[], None), None);
	let one = startup::join_notice(&["a b".to_owned()], None);
	assert_eq!(one.as_deref(), Some("A b."));
	let both = startup::join_notice(&["a b".to_owned(), "c d.".to_owned()], Some("m (n)"));
	assert_eq!(both.as_deref(), Some("A b.\nC d.\nM (n)."));
}

#[test]
fn startup_the_notice_reads_as_sentences() {
	// The core's notices are lower case clauses; the notice shows them as sentences.
	let kept = startup::join_notice(
		&[],
		Some(
			"warning: another program is using the old data directory, so it was not renamed; the old directory keeps being used",
		),
	);
	assert_eq!(
		kept.as_deref(),
		Some(
			"Another program is using the old data directory, so it was not renamed; the old directory keeps being used."
		)
	);
}

// ---- the longest start-up notice ------------------------------------------------------------
//
// The texts below are those of `Migration::notice` and `KeptReason::as_str` in
// `reforgeon-core/src/data_dir.rs` as they are with the engine reset of EPIC-028 TASK-568 (commit
// 26cc20f), and of `env_fallback::warning_for` with `REMOVED_IN` 0.8.0. They are copied here as
// test data so that the longest message a start can show is measured against the box.
// `startup_the_pinned_notice_texts_match_the_core` fails when the core's text drifts from them.

const MIGRATED: &str =
	"the data directory was renamed to reforgeon (nothing was copied or deleted)";
const ENGINES_RESET: &str = "; the engine must be prepared again before the next build (run 'reforgeon engine prepare', which replaces the engine folder), and games built before may have to be built again";
const PATHS_PENDING: &str =
	"; some stored paths could not be updated yet and are tried again at the next start";
const ENGINES_PENDING: &str = "; an engine could not be marked as not prepared and is tried again at the next start, so do not build before that";
const KEPT_REASONS: [&str; 6] = [
	"the old data directory is a link, so it was not renamed",
	"the new data directory name is a link, so nothing was renamed",
	"the old data directory cannot be written, so it was not renamed",
	"another program is using the old data directory, so it was not renamed",
	"an engine folder in the old data directory is a link or cannot be read, so nothing was renamed",
	"the old data directory could not be renamed",
];
/// Sample launch warnings for the joiner of notices. No launch warning exists today (the old
/// variable names are no longer read), but the joiner stays general and its layout is measured
/// with sentences of the length that the last ones had.
const OLD_VARIABLES: [(&str, &str); 3] = [
	("REFORGE_DATA_DIR", "REFORGEON_DATA_DIR"),
	("REFORGE_REDUCED_MOTION", "REFORGEON_REDUCED_MOTION"),
	("REFORGE_OFFLINE", "REFORGEON_OFFLINE"),
];

fn old_variable_warning((old, new): (&str, &str)) -> String {
	format!(
		"the environment variable {old} is deprecated; use {new} instead (the old name is removed in version 0.8.0)"
	)
}

fn migrated(reset: bool, paths: bool, pending: bool) -> String {
	let mut text = MIGRATED.to_owned();
	if reset {
		text.push_str(ENGINES_RESET);
	}
	if paths {
		text.push_str(PATHS_PENDING);
	}
	if pending {
		text.push_str(ENGINES_PENDING);
	}
	text
}

/// Every notice the core can give, each with no, one, two and three old variable names.
fn every_notice() -> Vec<(String, Vec<String>, Option<String>)> {
	let mut migrations: Vec<String> = Vec::new();
	for bits in 0..8_u8 {
		migrations.push(migrated(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0));
	}
	for reason in KEPT_REASONS {
		migrations.push(format!(
			"warning: {reason}; the old directory keeps being used"
		));
	}
	let warnings: Vec<String> = OLD_VARIABLES
		.iter()
		.copied()
		.map(old_variable_warning)
		.collect();
	let mut all = Vec::new();
	for migration in migrations.iter().map(|m| Some(m.clone())).chain([None]) {
		for count in 0..=3 {
			let w = warnings[..count].to_vec();
			if w.is_empty() && migration.is_none() {
				continue;
			}
			let label = format!("{count} old names, {migration:?}");
			all.push((label, w, migration.clone()));
		}
	}
	all
}

fn longest_notice() -> (Vec<String>, String, String) {
	let warnings: Vec<String> = OLD_VARIABLES
		.iter()
		.copied()
		.map(old_variable_warning)
		.collect();
	let migration = migrated(true, true, true);
	let text = startup::join_notice(&warnings, Some(&migration)).expect("text");
	(warnings, migration, text)
}

/// The smallest window the launcher allows (`min-width` and `min-height` of `AppWindow`).
fn smallest_window(app: &App) -> (f32, f32) {
	let m = app.window.global::<Metrics>();
	(
		m.get_size_sidebar_width() + m.get_size_tile_width() * 2.0,
		m.get_size_tile_height() + m.get_size_toolbar_height() * 2.0,
	)
}

/// What a person can read of the notice in a window of this size.
struct Fit {
	/// The box is inside the window.
	inside: bool,
	/// The lowest line of the message is inside the part of the box that shows it.
	fits: bool,
	/// The message needs the keyboard to be read to the end.
	scrolls: bool,
	box_top: f64,
	box_bottom: f64,
	window_height: f64,
}

fn bottom(e: &ElementHandle) -> f64 {
	f64::from(e.absolute_position().y) + f64::from(e.size().height)
}

fn the_message(toast: &ElementHandle) -> ElementHandle {
	// The message is the text inside the part of the box that shows it.
	the_view(toast)
		.query_descendants()
		.match_type_name("Text")
		.find_first()
		.expect("the message")
}

fn the_view(toast: &ElementHandle) -> ElementHandle {
	toast
		.query_descendants()
		.match_type_name("Flickable")
		.find_first()
		.expect("the part of the box that shows the message")
}

fn find_toast(app: &App) -> ElementHandle {
	let toasts: Vec<ElementHandle> =
		ElementHandle::find_by_element_type_name(&app.window, "Toast").collect();
	assert_eq!(toasts.len(), 1, "one notice");
	toasts.into_iter().next().expect("one")
}

fn measure(app: &App, notice: &str, size: (f32, f32)) -> Fit {
	app.window
		.window()
		.set_size(slint::LogicalSize::new(size.0, size.1));
	app.window.global::<Ui>().set_notice_title("".into());
	startup::show_notice(&app.window, notice);
	settle();
	let toast = find_toast(app);
	let (message, view) = (the_message(&toast), the_view(&toast));
	let window_height = f64::from(app.window.window().size().height);
	Fit {
		inside: f64::from(toast.absolute_position().y) >= 0.0 && bottom(&toast) <= window_height,
		fits: bottom(&message) <= bottom(&view) + 0.5,
		scrolls: bottom(&message) > bottom(&view) + 0.5,
		box_top: f64::from(toast.absolute_position().y),
		box_bottom: bottom(&toast),
		window_height,
	}
}

/// Reads the notice to the end with the keyboard only: Tab to the text, then Down. Returns the
/// number of Down presses, and checks that one more Down moves the focus on (no trap).
fn read_to_the_end(app: &App) -> usize {
	let window = app.window.window();
	let mut tabs = 0;
	while router::focus_name(&app.window) != "Notice text" {
		press(window, Key::Tab);
		settle();
		tabs += 1;
		assert!(tabs < 80, "Tab never reaches the notice text");
	}
	let toast = find_toast(app);
	let (message, view) = (the_message(&toast), the_view(&toast));
	let mut downs = 0;
	while bottom(&message) > bottom(&view) + 0.5 {
		press(window, Key::DownArrow);
		settle();
		downs += 1;
		assert!(downs < 400, "the text never reaches its end");
		assert_eq!(
			router::focus_name(&app.window),
			"Notice text",
			"the focus stayed"
		);
	}
	press(window, Key::DownArrow);
	settle();
	assert_ne!(
		router::focus_name(&app.window),
		"Notice text",
		"an arrow at the end of the text moves the focus on"
	);
	downs
}

#[test]
fn startup_the_longest_notice_is_readable_in_the_smallest_window() {
	let (_, _, text) = longest_notice();
	let app = App::new(true, false);
	let size = smallest_window(&app);
	let fit = measure(&app, &text, size);
	println!(
		"longest notice: {} characters, window {size:?}: box {}..{} in {}, scrolls: {}",
		text.chars().count(),
		fit.box_top,
		fit.box_bottom,
		fit.window_height,
		fit.scrolls
	);
	assert!(fit.inside, "the box leaves the window");
	assert!(fit.fits || fit.scrolls);
	if fit.scrolls {
		let downs = read_to_the_end(&app);
		println!("read to the end with {downs} Down presses");
		// Escape still closes it, from the text as from anywhere.
		let ui = app.window.global::<Ui>();
		assert!(!ui.get_notice_title().is_empty());
		press(app.window.window(), Key::Escape);
		settle();
		assert!(ui.get_notice_title().is_empty(), "Escape closes the notice");
	}
}

#[test]
fn startup_every_notice_is_readable_in_the_smallest_window_and_in_the_usual_one() {
	let app = App::new(true, false);
	let small = smallest_window(&app);
	let mut scrolled = 0;
	for (label, warnings, migration) in every_notice() {
		let text = startup::join_notice(&warnings, migration.as_deref()).expect("text");
		for size in [small, (1280.0, 720.0)] {
			let fit = measure(&app, &text, size);
			assert!(
				fit.inside,
				"{label} in {size:?}: box {}..{} in a window of {}",
				fit.box_top, fit.box_bottom, fit.window_height
			);
			if fit.scrolls {
				scrolled += 1;
				read_to_the_end(&app);
			} else {
				assert!(fit.fits, "{label} in {size:?}: the text is cut");
			}
		}
	}
	println!("{scrolled} cases needed the keyboard to be read to the end");
}

#[test]
fn startup_a_notice_that_fits_adds_no_focus_stop() {
	let app = App::new(true, false);
	let fit = measure(&app, "Short.", (1280.0, 720.0));
	assert!(fit.fits && !fit.scrolls);
	let window = app.window.window();
	for _ in 0..80 {
		press(window, Key::Tab);
		settle();
		assert_ne!(router::focus_name(&app.window), "Notice text");
	}
}

#[test]
fn startup_a_short_notice_keeps_the_box_it_always_had() {
	let app = App::new(true, false);
	app.window.show().expect("show");
	startup::show_notice(&app.window, "Short.");
	settle();
	let metrics = app.window.global::<Metrics>();
	let expected = metrics.get_size_toolbar_height() + metrics.get_space_8();
	let toasts: Vec<ElementHandle> =
		ElementHandle::find_by_element_type_name(&app.window, "Toast").collect();
	assert_eq!(toasts.len(), 1);
	assert!((toasts[0].size().height - expected).abs() < 0.5);
}

#[test]
fn startup_the_notice_does_not_replace_an_error_that_is_already_shown() {
	common::init();
	let window = AppWindow::new().expect("window");
	let ui = window.global::<Ui>();
	ui.set_notice_title("RF-LIB-003".into());
	ui.set_notice_message("The library could not be listed.".into());
	ui.set_notice_danger(true);
	startup::show_notice(&window, "A warning of the launch.");
	assert_eq!(ui.get_notice_title().as_str(), "RF-LIB-003");
	assert!(ui.get_notice_danger(), "an error stays an error");
	let message = ui.get_notice_message();
	assert!(
		message.contains("The library could not be listed."),
		"{message}"
	);
	assert!(message.contains("A warning of the launch."), "{message}");
}

#[test]
fn startup_the_texts_say_what_to_do_next() {
	let say = |f: &Failure| startup::report(f).text;
	assert!(say(&Failure::Window).contains("graphics driver"));
	assert!(say(&Failure::EventLoop).contains("graphics driver"));
	assert!(
		say(&Failure::Core {
			code: Some("RF-IO-003")
		})
		.contains("free space")
	);
	assert!(say(&Failure::Usage).contains("without a file"));
}

#[test]
fn startup_the_window_shows_the_message_and_closes_from_the_keyboard() {
	common::init();
	let report = startup::report(&ALL[1]);
	let window = StartupWindow::new().expect("window");
	startup::fill(&window, &report, "light");
	window.show().expect("show");
	settle();
	assert_eq!(find(&window, report.text).len(), 1, "the sentence is read");
	assert_eq!(find(&window, "Error code: RF-IO-006").len(), 1);
	let button = find(&window, "Close");
	assert_eq!(button.len(), 1);
	assert_eq!(button[0].accessible_role(), Some(AccessibleRole::Button));
	let closed = std::rc::Rc::new(std::cell::Cell::new(0));
	let seen = closed.clone();
	window.on_closed(move || seen.set(seen.get() + 1));
	press(window.window(), Key::Escape);
	settle();
	assert_eq!(closed.get(), 1, "Escape closes");
	// The button has the focus when the window opens: Enter closes it.
	press(window.window(), Key::Return);
	settle();
	assert_eq!(closed.get(), 2, "Enter closes");
}

#[test]
fn startup_the_window_follows_every_theme() {
	common::init();
	let window = StartupWindow::new().expect("window");
	let report = startup::report(&ALL[0]);
	for (name, mode) in [
		("light", ThemeMode::Light),
		("dark", ThemeMode::Dark),
		("high-contrast", ThemeMode::HighContrast),
	] {
		startup::fill(&window, &report, name);
		settle();
		assert_eq!(window.global::<Palette>().get_mode(), mode, "{name}");
	}
}

fn scratch(tag: &str) -> common::TempDir {
	common::TempDir::new(tag)
}

#[test]
fn startup_the_fallback_file_has_a_fixed_name_and_only_the_text() {
	let dir = scratch("fallback");
	let report = startup::report(&ALL[3]);
	let path = startup::write_fallback(dir.path(), &report).expect("write");
	assert_eq!(
		path.file_name().and_then(|n| n.to_str()),
		Some(startup::FALLBACK_NAME)
	);
	assert_eq!(
		std::fs::read_to_string(&path).expect("read"),
		report.shown()
	);
	// A second failure replaces the file: there is still nothing else in it.
	let again = startup::write_fallback(dir.path(), &startup::report(&ALL[1])).expect("write");
	assert_eq!(
		std::fs::read_to_string(again).expect("read"),
		startup::report(&ALL[1]).shown()
	);
}

#[cfg(unix)]
#[test]
fn startup_the_fallback_file_does_not_follow_a_link() {
	let dir = scratch("link");
	let victim = dir.path().join("victim.txt");
	std::fs::write(&victim, "keep").expect("write");
	std::os::unix::fs::symlink(&victim, dir.path().join(startup::FALLBACK_NAME)).expect("link");
	startup::write_fallback(dir.path(), &startup::report(&ALL[3])).expect("write");
	assert_eq!(std::fs::read_to_string(&victim).expect("read"), "keep");
}

#[test]
fn startup_version_prints_and_opens_no_window() {
	let dir = scratch("version");
	let mut child = Command::new(env!("CARGO_BIN_EXE_reforgeon-app"))
		.arg("--version")
		.env("LOCALAPPDATA", dir.path())
		.env("HOME", dir.path())
		.env("XDG_DATA_HOME", dir.path())
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.expect("spawn");
	let end = Instant::now() + Duration::from_secs(30);
	let status = loop {
		if let Some(s) = child.try_wait().expect("wait") {
			break s;
		}
		assert!(
			Instant::now() < end,
			"--version did not exit: a window may have opened"
		);
		std::thread::sleep(Duration::from_millis(20));
	};
	let out = child.wait_with_output().expect("output");
	assert!(status.success());
	let text = String::from_utf8_lossy(&out.stdout);
	assert_eq!(text.trim(), reforgeon_app::args::version_line());
	assert_eq!(
		std::fs::read_dir(Path::new(dir.path()))
			.expect("dir")
			.count(),
		0,
		"--version must not create anything in the data directory"
	);
}

/// A name in the temporary directory's own path, to prove that no output repeats it.
const SECRET: &str = "secret-user-name";

/// What a failed start writes to stderr and whether it left the file, when no window opens.
fn announce_without_a_window(dir: &Path, failure: &Failure) -> String {
	let mut err = Vec::new();
	startup::announce_with(&startup::report(failure), &mut err, dir, |_| false);
	String::from_utf8(err).expect("text")
}

#[test]
fn startup_stderr_holds_the_report_and_nothing_else() {
	let dir = scratch(SECRET);
	for failure in &ALL {
		let report = startup::report(failure);
		let expected = format!("reforgeon-app: {}", report.shown());
		assert_eq!(announce_without_a_window(dir.path(), failure), expected);
		// A report that was shown in a window is on stderr too, and is not saved.
		std::fs::remove_file(dir.path().join(startup::FALLBACK_NAME)).expect("saved");
		let mut err = Vec::new();
		startup::announce_with(&report, &mut err, dir.path(), |_| true);
		assert_eq!(String::from_utf8(err).expect("text"), expected);
		assert!(!dir.path().join(startup::FALLBACK_NAME).exists());
	}
}

#[test]
fn startup_a_failed_save_prints_no_system_error_and_no_path() {
	let dir = scratch(SECRET);
	// A directory in the place of the file cannot be replaced.
	let obstacle = dir.path().join(startup::FALLBACK_NAME);
	std::fs::create_dir(&obstacle).expect("obstacle");
	let err = announce_without_a_window(dir.path(), &Failure::Window);
	assert!(
		err.ends_with(
			"reforgeon-app: the start-up error could not be shown in a window or saved\n"
		),
		"{err}"
	);
	for bad in [SECRET, "os error", "(", "\\"] {
		assert!(!err.contains(bad), "{bad:?} in {err}");
	}
	assert!(obstacle.is_dir(), "left alone");
	let names: Vec<_> = std::fs::read_dir(dir.path())
		.expect("list")
		.map(|e| e.expect("entry").file_name())
		.collect();
	assert_eq!(names, [startup::FALLBACK_NAME], "no other file is left");
}

/// An output that always fails, like a closed pipe.
struct Broken;

impl std::io::Write for Broken {
	fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
		Err(std::io::ErrorKind::BrokenPipe.into())
	}
	fn flush(&mut self) -> std::io::Result<()> {
		Err(std::io::ErrorKind::BrokenPipe.into())
	}
}

#[test]
fn startup_a_broken_stderr_does_not_stop_the_window_or_the_file() {
	assert!(!startup::say(&mut Broken, "x"), "a lost line is reported");
	let dir = scratch("broken");
	let report = startup::report(&Failure::Window);
	let mut shown = false;
	startup::announce_with(&report, &mut Broken, dir.path(), |_| {
		shown = true;
		false
	});
	assert!(shown, "the window is tried");
	assert!(dir.path().join(startup::FALLBACK_NAME).is_file());
}

#[test]
fn startup_main_prints_only_through_the_functions_that_cannot_panic_or_leak() {
	let root = Path::new(env!("CARGO_MANIFEST_DIR"));
	for file in ["src/main.rs", "src/startup.rs"] {
		let source = std::fs::read_to_string(root.join(file)).expect("read");
		for bad in ["println!(", "print!(", "dbg!(", "env::args()"] {
			assert!(!source.contains(bad), "{file} uses {bad}");
		}
	}
	let main = std::fs::read_to_string(root.join("src/main.rs")).expect("read");
	assert!(!main.contains("{e}"), "main prints the text of an error");
}

#[test]
fn startup_an_argument_that_is_not_unicode_is_a_usage_error() {
	#[cfg(windows)]
	let bad = {
		use std::os::windows::ffi::OsStringExt;
		std::ffi::OsString::from_wide(&[0x61, 0xD800])
	};
	#[cfg(unix)]
	let bad = {
		use std::os::unix::ffi::OsStringExt;
		std::ffi::OsString::from_vec(vec![b'a', 0xFF])
	};
	assert_eq!(
		args::to_text(["--offline".into()]).expect("text"),
		["--offline"]
	);
	let error = args::to_text(["--version".into(), bad]).expect_err("not text");
	assert_eq!(error.to_string(), "an argument is not valid Unicode");
}

#[test]
fn startup_version_with_a_closed_output_fails_without_a_panic() {
	let dir = scratch("closed-output");
	let (reader, writer) = std::io::pipe().expect("pipe");
	drop(reader);
	let out = Command::new(env!("CARGO_BIN_EXE_reforgeon-app"))
		.arg("--version")
		.env("LOCALAPPDATA", dir.path())
		.env("HOME", dir.path())
		.env("XDG_DATA_HOME", dir.path())
		.stdin(Stdio::null())
		.stdout(writer)
		.stderr(Stdio::piped())
		.output()
		.expect("run");
	assert_eq!(String::from_utf8_lossy(&out.stderr), "");
	assert_eq!(out.status.code(), Some(1));
	assert_eq!(std::fs::read_dir(dir.path()).expect("dir").count(), 0);
}

#[test]
fn startup_two_starts_that_fail_together_both_save_a_whole_report() {
	const STARTS: usize = 8;
	let dir = scratch("together");
	let reports = [startup::report(&ALL[0]), startup::report(&ALL[1])];
	for round in 0..50 {
		let barrier = std::sync::Barrier::new(STARTS);
		std::thread::scope(|scope| {
			for i in 0..STARTS {
				let (barrier, dir, report) = (&barrier, dir.path(), &reports[i % 2]);
				scope.spawn(move || {
					barrier.wait();
					let saved = startup::write_fallback(dir, report);
					assert!(saved.is_ok(), "round {round}: {:?}", saved.err());
				});
			}
		});
		let names: Vec<_> = std::fs::read_dir(dir.path())
			.expect("list")
			.map(|e| e.expect("entry").file_name())
			.collect();
		assert_eq!(names, [startup::FALLBACK_NAME], "round {round}");
		let text = std::fs::read_to_string(dir.path().join(startup::FALLBACK_NAME)).expect("read");
		assert!(reports.iter().any(|r| r.shown() == text), "{text:?}");
	}
}

/// A directory junction on Windows (it needs no privilege). `target` may be missing.
#[cfg(windows)]
fn junction(target: &Path, link: &Path) {
	let root = std::env::var_os("SystemRoot").expect("SystemRoot");
	let status = Command::new(Path::new(&root).join("System32").join("cmd.exe"))
		.args(["/C", "mklink", "/J"])
		.arg(link)
		.arg(target)
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.status()
		.expect("cmd.exe");
	assert!(status.success(), "mklink /J failed");
}

#[cfg(windows)]
#[test]
fn startup_the_fallback_file_does_not_follow_a_junction() {
	let dir = scratch("junction");
	let target = dir.path().join("target");
	std::fs::create_dir(&target).expect("target");
	std::fs::write(target.join("keep.txt"), "keep").expect("write");
	let link = dir.path().join(startup::FALLBACK_NAME);
	let report = startup::report(&ALL[3]);
	junction(&target, &link);
	// Whether the junction is replaced or refused, its target stays as it was.
	let _ = startup::write_fallback(dir.path(), &report);
	let names: Vec<_> = std::fs::read_dir(&target)
		.expect("list")
		.map(|e| e.expect("entry").file_name())
		.collect();
	assert_eq!(names, ["keep.txt"]);
	if std::fs::symlink_metadata(&link).is_ok_and(|m| m.file_type().is_symlink()) {
		std::fs::remove_dir(&link).expect("remove only the junction");
	} else {
		std::fs::remove_file(&link).expect("the saved report");
	}
	// The same for a junction in the place of the new file, also one that leads nowhere: the
	// creation refuses it and makes nothing at its target.
	let missing = dir.path().join("missing");
	for to in [&target, &missing] {
		junction(to, &link);
		assert!(startup::create_fallback(&link, &report).is_err());
		std::fs::remove_dir(&link).expect("remove only the junction");
	}
	assert!(!missing.exists());
	assert_eq!(
		std::fs::read_to_string(target.join("keep.txt")).expect("read"),
		"keep"
	);
}

/// Needs the right to create symbolic links: developer mode, or an administrator (as in CI).
#[cfg(windows)]
#[test]
fn startup_the_fallback_file_does_not_follow_a_windows_file_link() {
	let dir = scratch("file-link");
	let victim = dir.path().join("victim.txt");
	let missing = dir.path().join("missing.txt");
	let link = dir.path().join(startup::FALLBACK_NAME);
	let report = startup::report(&ALL[3]);
	std::fs::write(&victim, "keep").expect("write");
	if let Err(e) = std::os::windows::fs::symlink_file(&victim, &link) {
		eprintln!("skipped: cannot create a file link here: {:?}", e.kind());
		assert!(
			std::env::var_os("CI").is_none(),
			"this test must run under CI"
		);
		return;
	}
	startup::write_fallback(dir.path(), &report).expect("the link is replaced");
	assert!(
		!std::fs::symlink_metadata(&link)
			.expect("file")
			.file_type()
			.is_symlink()
	);
	std::fs::remove_file(&link).expect("the saved report");
	for to in [&victim, &missing] {
		std::os::windows::fs::symlink_file(to, &link).expect("link");
		assert!(startup::create_fallback(&link, &report).is_err());
		std::fs::remove_file(&link).expect("remove only the link");
	}
	assert!(!missing.exists(), "nothing is created through the link");
	assert_eq!(std::fs::read_to_string(&victim).expect("read"), "keep");
}

// ---- the pinned texts and the core ---------------------------------------------------------

/// The text of every string literal in `source`, with `\"` and `\` resolved.
fn literals(source: &str) -> Vec<String> {
	let mut out = Vec::new();
	let mut chars = source.chars().peekable();
	while let Some(c) = chars.next() {
		if c != '"' {
			continue;
		}
		let mut text = String::new();
		while let Some(c) = chars.next() {
			match c {
				'"' => break,
				c if c == char::from(92) => {
					if let Some(next) = chars.next() {
						text.push(next);
					}
				}
				c => text.push(c),
			}
		}
		out.push(text);
	}
	out
}

fn between<'a>(source: &'a str, from: &str, to: &str) -> &'a str {
	let start = source
		.find(from)
		.expect("the start marker is still in the core source");
	let rest = &source[start..];
	&rest[..rest
		.find(to)
		.expect("the end marker is still in the core source")]
}

/// The texts above are copies of the core's. When the core adds a clause, changes a word or
/// this fails, and the pinned texts (and the measurement that uses them)
/// must be updated. It reads the core's source because the notice is built from string literals
/// inside functions that are not reachable otherwise.
#[test]
fn startup_the_pinned_notice_texts_match_the_core() {
	let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../reforgeon-core/src");
	let data_dir = std::fs::read_to_string(core.join("data_dir.rs")).expect("read data_dir.rs");
	// Every text the pinned pieces can make, in the order the core writes them: the core may keep a
	// clause in a literal of its own or inside a longer one.
	let corpus = every_notice()
		.into_iter()
		.filter_map(|(_, _, migration)| migration)
		.chain(KEPT_REASONS.iter().map(|r| (*r).to_owned()))
		.collect::<Vec<_>>()
		.join(
			"
",
		);
	let regions = [
		between(
			&data_dir,
			"pub fn notice(&self) -> Option<String> {",
			"/// Why the old directory was not renamed.",
		),
		between(
			&data_dir,
			"pub fn as_str(&self) -> &'static str {",
			"/// The directory to use and what the migration did.",
		),
	];
	let mut checked = 0;
	for region in regions {
		for literal in literals(region) {
			for part in literal.split("{}").filter(|p| !p.is_empty()) {
				checked += 1;
				assert!(
					corpus.contains(part),
					"the core says {part:?}, which the pinned notice texts do not: update them"
				);
			}
		}
	}
	assert!(checked >= 8, "the scan found only {checked} pieces of text");
}

#[test]
fn startup_the_start_up_notice_is_assertive_and_other_notices_stay_polite() {
	// After the migration the notice says to prepare the engine again before the next build:
	// it must not be missed, although the design announces an info toast politely.
	let app = App::new(true, false);
	app.window.show().expect("show");
	startup::show_notice(&app.window, "The engine must be prepared again.");
	settle();
	assert_eq!(
		find_toast(&app).accessible_live_region(),
		Some(AccessibleLiveness::Assertive),
		"the start-up notice interrupts"
	);
	let ui = app.window.global::<Ui>();
	ui.set_notice_title("Scan finished".into());
	ui.set_notice_message("The library folders were scanned.".into());
	ui.set_notice_danger(false);
	settle();
	assert_eq!(
		find_toast(&app).accessible_live_region(),
		Some(AccessibleLiveness::Polite),
		"a confirmation does not interrupt"
	);
	ui.set_notice_danger(true);
	settle();
	assert_eq!(
		find_toast(&app).accessible_live_region(),
		Some(AccessibleLiveness::Assertive),
		"an error does"
	);
}

// ---- the removed variables (EPIC-028, D-134, D-135, D-136, D-052) -------------------------

fn set<'a>(names: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
	move |key| names.contains(&key)
}

#[test]
fn startup_a_removed_variable_stops_the_start_and_names_what_to_do() {
	assert_eq!(startup::check_removed(&set(&[])), Ok(()));
	// The new names and the two ignored old names never stop the start.
	let fine = set(&[
		"REFORGEON_DATA_DIR",
		"REFORGEON_OFFLINE",
		"REFORGE_LOG",
		"REFORGE_REDUCED_MOTION",
	]);
	assert_eq!(startup::check_removed(&fine), Ok(()));
	let cases = [
		(
			&["REFORGE_OFFLINE"][..],
			"REFORGE_OFFLINE",
			"REFORGEON_OFFLINE",
		),
		(
			&["REFORGE_DATA_DIR"],
			"REFORGE_DATA_DIR",
			"REFORGEON_DATA_DIR",
		),
		// The new name does not cancel the old one.
		(
			&["REFORGEON_OFFLINE", "REFORGE_OFFLINE"],
			"REFORGE_OFFLINE",
			"REFORGEON_OFFLINE",
		),
	];
	for (names, old, new) in cases {
		let failure = startup::check_removed(&set(names)).expect_err("stops");
		let report = startup::report(&failure);
		assert_eq!(report.exit_code, 2, "{names:?}");
		assert_eq!(report.code, Some("RF-CFG-002"));
		for word in [old, new, "no longer reads", "Remove"] {
			assert!(report.text.contains(word), "{names:?}: {}", report.text);
		}
	}
	let both =
		startup::check_removed(&set(&["REFORGE_OFFLINE", "REFORGE_DATA_DIR"])).expect_err("stops");
	let text = startup::report(&both).text;
	for name in [
		"REFORGE_DATA_DIR",
		"REFORGE_OFFLINE",
		"REFORGEON_DATA_DIR",
		"REFORGEON_OFFLINE",
	] {
		assert!(text.contains(name), "{text}");
	}
}

#[test]
fn startup_a_removed_variable_is_checked_before_anything_is_chosen_opened_or_migrated() {
	let root = Path::new(env!("CARGO_MANIFEST_DIR"));
	let main = std::fs::read_to_string(root.join("src/main.rs")).expect("read");
	let at = |needle: &str| {
		main.find(needle)
			.unwrap_or_else(|| panic!("main.rs no longer contains {needle}"))
	};
	let version = at("args::is_version_request(");
	let check = at("startup::check_removed(");
	// `--version` opens nothing and still works with a removed variable set.
	assert!(version < check, "the version request comes first");
	for later in [
		"args::parse(",
		"data_dir::migrate(",
		"Core::open(",
		"AppWindow::new(",
	] {
		assert!(check < at(later), "the check must come before {later}");
	}
	assert!(
		main.contains("removed_env::is_set_in_process"),
		"the check must read the process environment in a way that sees any value"
	);
}
