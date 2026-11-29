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
