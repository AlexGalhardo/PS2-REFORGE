//! The launcher flow with key events only, and its focus report (EPIC-013 TASK-253,
//! FR-INPUT-001). Library, detail, settings, build, launch and back. No pointer event is sent:
//! every step below is a key stroke through `dispatch_stroke`.

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use common::app::App;
use reforge_app::input::action::{Key, KeyStroke};
use reforge_app::input::dispatch::dispatch_stroke;
use reforge_app::router::FocusReport;
use reforge_app::ui::Route;

pub fn stroke(app: &App, s: KeyStroke, report: &mut FocusReport) {
	dispatch_stroke(slint::ComponentHandle::window(&app.window), s);
	app.settle();
	report.record(&app.window);
}

fn plain(key: Key) -> KeyStroke {
	KeyStroke::plain(key)
}

#[test]
fn the_whole_flow_with_keys_only_has_the_expected_focus_report() {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	app.add("SLUS_000.02", "two.iso");
	app.ui().set_focus_content(app.ui().get_focus_content() + 1);
	app.settle();
	let ui = app.ui();
	let mut report = FocusReport::new();
	report.record(&app.window);

	// Library: move in the grid, open the first game.
	stroke(&app, plain(Key::Right), &mut report);
	stroke(&app, plain(Key::Left), &mut report);
	stroke(&app, plain(Key::Enter), &mut report);
	assert_eq!(ui.get_route(), Route::Detail);
	assert_eq!(ui.get_game().serial, "SLUS-00001");

	// Detail: build with F5, wait for it, then walk the actions with Tab.
	stroke(&app, plain(Key::F5), &mut report);
	app.wait("the build", |a| a.ui().get_game().state == "built");
	app.wait("the job record", |a| a.ui().get_job().terminal);
	stroke(&app, plain(Key::Tab), &mut report);
	stroke(&app, plain(Key::Tab), &mut report);
	stroke(&app, plain(Key::Enter), &mut report);
	assert_eq!(
		ui.get_route(),
		Route::Settings,
		"Game settings opened with Enter"
	);
	assert!(ui.get_settings_per_game());

	// Settings: scroll with the keys, then Escape goes back to the library.
	stroke(&app, plain(Key::Down), &mut report);
	stroke(&app, plain(Key::Escape), &mut report);
	assert_eq!(ui.get_route(), Route::Library);

	// Launch: open the built game again and run it with Ctrl+Enter, then go back.
	stroke(&app, plain(Key::Enter), &mut report);
	assert_eq!(ui.get_route(), Route::Detail);
	assert!(ui.get_can_play());
	stroke(&app, KeyStroke::ctrl(Key::Enter), &mut report);
	app.wait("the run", |a| {
		a.ui().get_job().kind == "run" && a.ui().get_job().terminal
	});
	assert_eq!(ui.get_job().state, "succeeded");
	// The notice that the game closed is the top layer: the first Escape dismisses it.
	assert!(!ui.get_notice_title().is_empty());
	stroke(&app, plain(Key::Escape), &mut report);
	assert!(ui.get_notice_title().is_empty());
	assert_eq!(ui.get_route(), Route::Detail);
	stroke(&app, plain(Key::Escape), &mut report);
	assert_eq!(ui.get_route(), Route::Library);
	report.record(&app.window);

	let names: Vec<&str> = report.steps().iter().map(String::as_str).collect();
	assert_eq!(
		names,
		[
			"Game library",            // start: the grid
			"Game library",            // Right
			"Game library",            // Left
			"Build",   // Enter opens the detail; Play is disabled, so Build has the focus
			"Build",   // F5 builds
			"Analyse", // Tab
			"Game settings", // Tab
			"Settings", // Enter opens the per-game settings
			"Back to global settings", // Down moves to the first control
			"Game library", // Escape goes back to the library
			"Play",    // Enter opens the built game; Play has the focus
			"Play",    // Ctrl+Enter runs it
			"Play",    // Escape dismisses the notice (the top layer)
			"Game library", // Escape goes back
			"Game library", // the final report
		],
		"the focus report of the flow"
	);
}
