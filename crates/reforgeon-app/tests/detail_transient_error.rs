//! BUG-014: a failed read of a game's library entry is not "the game is gone". The detail view stays,
//! the failure is shown, and the next good read clears it; only a game that is really not in the
//! library takes the user back to the library. The failing read is queued on the real backend
//! (`common::faulty_backend`), so everything else runs on the real core with the fake engine.

mod common;

use common::app::App;
use reforgeon_app::backend::Backend;
use reforgeon_app::input::action::{Key, KeyStroke};
use reforgeon_app::input::dispatch::dispatch_stroke;
use reforgeon_app::ui::Route;
use reforgeon_core::{ErrorCode, GameId, RemoveScope};

/// The error `read_regular_capped` returns on Unix when `library.json` is replaced between its
/// `lstat` and its `open` (the identity of the file differs): an error about a file, not about the game.
const FILE_REPLACED: &str = "stored file is corrupt: not a regular file";

fn app_in_detail() -> App {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	app.ui().invoke_open_game("SLUS-00001".into());
	app.settle();
	assert_eq!(app.ui().get_route(), Route::Detail);
	assert_eq!(app.ui().get_game().serial, "SLUS-00001");
	app
}

fn escape(app: &App) {
	dispatch_stroke(
		slint::ComponentHandle::window(&app.window),
		KeyStroke::plain(Key::Escape),
	);
	app.settle();
}

#[test]
fn a_failed_read_of_the_game_keeps_the_detail_view_and_says_so() {
	let app = app_in_detail();
	app.faults
		.fail_next_get(ErrorCode::LIB_STORED_FILE, FILE_REPLACED);

	app.ctl.refresh();
	app.settle();

	assert_eq!(app.faults.pending(), 0, "the failing read was made");
	let ui = app.ui();
	assert_eq!(ui.get_route(), Route::Detail, "the user keeps their place");
	assert_eq!(ui.get_game().serial, "SLUS-00001");
	let shown = ui.get_detail_error().to_string();
	assert!(
		shown.contains("RF-LIB-003"),
		"the failure is shown, never silent: {shown:?}"
	);

	app.ctl.refresh();
	app.settle();
	assert_eq!(ui.get_route(), Route::Detail);
	assert_eq!(
		ui.get_detail_error().to_string(),
		"",
		"the next good read clears it"
	);
}

#[test]
fn one_escape_after_a_failed_read_still_only_closes_the_notice() {
	// The sequence of `the_whole_flow_with_keys_only_has_the_expected_focus_report`: a run has
	// ended, the notice that the game closed is open, and a refresh fails while it is.
	let app = app_in_detail();
	let ui = app.ui();
	ui.invoke_build_game();
	app.wait("the build", |a| a.ui().get_game().state == "built");
	app.wait("the build record", |a| a.ui().get_job().terminal);
	ui.invoke_play_game();
	app.wait("the run", |a| {
		a.ui().get_job().kind == "run" && a.ui().get_job().terminal
	});
	assert!(!ui.get_notice_title().is_empty());

	app.faults
		.fail_next_get(ErrorCode::LIB_STORED_FILE, FILE_REPLACED);
	app.ctl.refresh();
	app.settle();
	assert_eq!(app.faults.pending(), 0);
	assert_eq!(ui.get_route(), Route::Detail);

	escape(&app);
	assert!(ui.get_notice_title().is_empty());
	assert_eq!(
		ui.get_route(),
		Route::Detail,
		"the first Escape closes the notice only"
	);
	escape(&app);
	assert_eq!(ui.get_route(), Route::Library, "the second one leaves");
}

#[test]
fn a_game_that_is_really_gone_still_leaves_the_detail_view() {
	let app = app_in_detail();
	let id = GameId::new("SLUS-00001").expect("id");
	app.backend
		.library_remove(&id, RemoveScope::Entry)
		.expect("removed elsewhere");

	app.ctl.refresh();
	app.settle();

	assert_eq!(app.ui().get_route(), Route::Library);
}

#[test]
fn a_not_found_answer_leaves_the_detail_view_too() {
	let app = app_in_detail();
	app.faults
		.fail_next_get(ErrorCode::LIB_NOT_FOUND, "the game is not in the library");

	app.ctl.refresh();
	app.settle();

	assert_eq!(app.faults.pending(), 0);
	assert_eq!(app.ui().get_route(), Route::Library);
}

// ---- the view shows the game it was asked for, and nothing that would act on another one ----

/// Opens the game and looks at the view at once: a later event may read the entry again and
/// clear the line, which is the behaviour, but not what these tests look at.
fn open(app: &App, id: &str) {
	app.ui().invoke_open_game(id.into());
}

#[test]
fn opening_a_game_whose_read_fails_never_shows_the_game_seen_before() {
	let app = app_in_detail();
	app.add("SLUS_000.02", "two.iso");
	app.ui().invoke_navigate(Route::Library);
	app.settle();
	app.faults
		.fail_next_get(ErrorCode::LIB_STORED_FILE, FILE_REPLACED);

	open(&app, "SLUS-00002");

	let ui = app.ui();
	assert_eq!(
		ui.get_route(),
		Route::Detail,
		"the user is in the view they asked for"
	);
	assert_eq!(
		ui.get_game().id,
		"SLUS-00002",
		"the view must not show the game that was open before"
	);
	assert!(ui.get_detail_error().contains("RF-LIB-003"));
	assert!(
		!ui.get_can_build() && !ui.get_can_analyze() && !ui.get_can_play(),
		"no action on data that could not be read"
	);
	assert!(!ui.get_play_reason().is_empty(), "the person is told why");

	app.ctl.refresh();
	app.settle();
	assert_eq!(ui.get_game().serial, "SLUS-00002");
	assert_eq!(ui.get_detail_error().to_string(), "");
	assert!(
		ui.get_can_build(),
		"the next good read gives the actions back"
	);
}

#[test]
fn a_first_read_that_fails_still_names_the_game_and_offers_no_action() {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	app.faults
		.fail_next_get(ErrorCode::LIB_STORED_FILE, FILE_REPLACED);

	open(&app, "SLUS-00001");

	let ui = app.ui();
	assert_eq!(ui.get_route(), Route::Detail);
	assert_eq!(ui.get_game().id, "SLUS-00001");
	assert!(ui.get_detail_error().contains("RF-LIB-003"));
	assert!(!ui.get_can_build() && !ui.get_can_analyze() && !ui.get_can_play());
}

#[test]
fn the_actions_are_off_while_the_read_fails_and_back_after_a_good_read() {
	let app = app_in_detail();
	assert!(app.ui().get_can_build());
	app.faults
		.fail_next_get(ErrorCode::LIB_STORED_FILE, FILE_REPLACED);
	app.ctl.refresh();
	app.settle();
	let ui = app.ui();
	assert!(!ui.get_can_build() && !ui.get_can_analyze() && !ui.get_can_play());
	app.ctl.refresh();
	app.settle();
	assert!(ui.get_can_build() && ui.get_can_analyze());
}

#[test]
fn a_failed_read_does_not_hide_the_error_of_a_job() {
	let app = app_in_detail();
	// Playing a game that was never built fails at once; its error stays in the line.
	app.ui().invoke_play_game();
	app.settle();
	let ui = app.ui();
	let job_error = ui.get_detail_error().to_string();
	assert!(!job_error.is_empty(), "the run was refused with an error");

	app.faults
		.fail_next_get(ErrorCode::LIB_STORED_FILE, FILE_REPLACED);
	app.ctl.refresh();
	app.settle();
	let both = ui.get_detail_error().to_string();
	assert!(
		both.contains(&job_error),
		"the job's error is still there: {both:?}"
	);
	assert!(both.contains("RF-LIB-003"), "{both:?}");

	app.ctl.refresh();
	app.settle();
	assert_eq!(ui.get_detail_error().to_string(), job_error);
}

#[test]
fn opening_a_game_that_is_gone_stays_in_the_library_and_says_so() {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	app.faults
		.fail_next_get(ErrorCode::LIB_NOT_FOUND, "the game is not in the library");

	open(&app, "SLUS-00001");

	let ui = app.ui();
	assert_eq!(ui.get_route(), Route::Library, "there is no view to show");
	assert!(
		!ui.get_notice_title().is_empty(),
		"the click is not ignored in silence"
	);
	assert!(!ui.get_notice_danger());
}

#[test]
fn the_error_line_is_announced_like_other_errors() {
	let source = std::fs::read_to_string(
		std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/screens/detail.slint"),
	)
	.expect("read");
	let at = source
		.find("text: Ui.detail-error;")
		.expect("the error line");
	let line = &source[at..source[at..].find('}').map_or(source.len(), |e| at + e)];
	assert!(
		line.contains("accessible-live-region: assertive;"),
		"the line needs the live region of a notice"
	);
}

#[test]
fn the_error_line_holds_no_detail_that_could_name_a_path() {
	let app = app_in_detail();
	app.faults.fail_next_get_with_detail(
		ErrorCode::LIB_STORED_FILE,
		FILE_REPLACED,
		"C:/Users/someone/AppData/secret-folder/library.json",
	);
	app.ctl.refresh();
	app.settle();
	let shown = app.ui().get_detail_error().to_string();
	assert!(shown.contains("RF-LIB-003"), "{shown:?}");
	assert!(
		!shown.contains("someone") && !shown.contains("secret-folder"),
		"{shown:?}"
	);
	assert!(!shown.contains("Users"), "{shown:?}");
}
