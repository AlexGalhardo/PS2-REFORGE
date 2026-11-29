//! Synthetic key dispatch (EPIC-013 TASK-252, D-1, D-2): an action sent to the window does what
//! the same key on a keyboard does, for every action that has a key.

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use common::app::App;
use common::press;
use reforgeon_app::input::action::{Action, synthetic_key};
use reforgeon_app::input::dispatch::dispatch_action;
use reforgeon_app::ui::{Focus, Route};
use slint::ComponentHandle;
use slint::platform::Key;

fn library(n: u32) -> App {
	let app = App::new(true, false);
	for i in 0..n {
		app.add(&format!("SLUS_001.{i:02}"), &format!("g{i}.iso"));
	}
	app.ui().set_focus_content(app.ui().get_focus_content() + 1);
	app.settle();
	app
}

fn focus(app: &App) -> String {
	app.window.global::<Focus>().get_current().to_string()
}

fn send(app: &App, action: Action) {
	assert!(
		dispatch_action(app.window.window(), action),
		"{action:?} has a key"
	);
	app.settle();
}

#[test]
fn a_synthetic_down_moves_the_grid_exactly_as_the_real_key_does() {
	let real = library(6);
	let synthetic = library(6);
	press(real.window.window(), Key::DownArrow);
	real.settle();
	send(&synthetic, Action::Down);
	assert_eq!(real.ui().get_cursor(), synthetic.ui().get_cursor());
	assert!(synthetic.ui().get_cursor() >= 1);
	assert_eq!(focus(&real), focus(&synthetic));
	assert_eq!(focus(&synthetic), "Game library");

	press(real.window.window(), Key::RightArrow);
	send(&synthetic, Action::Right);
	real.settle();
	assert_eq!(real.ui().get_cursor(), synthetic.ui().get_cursor());
}

#[test]
fn every_action_with_a_key_has_its_effect_in_the_window() {
	let app = library(8);
	let ui = app.ui();

	// Directions, Home-less: Right then Left returns.
	send(&app, Action::Right);
	let moved = ui.get_cursor();
	assert!(moved <= 1);
	send(&app, Action::Left);
	assert_eq!(ui.get_cursor(), 0);

	// Page keys move by a page, never past the ends.
	send(&app, Action::PageDown);
	assert!(ui.get_cursor() >= 1);
	send(&app, Action::PageUp);
	assert_eq!(ui.get_cursor(), 0);

	// ToggleView, Search.
	assert!(ui.get_grid_view());
	send(&app, Action::ToggleView);
	assert!(!ui.get_grid_view());
	send(&app, Action::ToggleView);
	assert!(ui.get_grid_view());
	send(&app, Action::Search);
	assert_eq!(focus(&app), "Search by name or serial");

	// RegionNext cycles the regions as F6 does: toolbar to content.
	send(&app, Action::RegionNext);
	assert_eq!(focus(&app), "Game library");
	send(&app, Action::RegionNext);
	assert_eq!(focus(&app), "Open jobs");

	// Sections: Ctrl+Tab and Ctrl+Shift+Tab.
	assert_eq!(ui.get_route(), Route::Library);
	send(&app, Action::SectionNext);
	assert_eq!(ui.get_route(), Route::Jobs);
	send(&app, Action::SectionNext);
	assert_eq!(ui.get_route(), Route::Engine);
	send(&app, Action::SectionPrev);
	assert_eq!(ui.get_route(), Route::Jobs);
	send(&app, Action::SectionPrev);
	send(&app, Action::SectionPrev);
	assert_eq!(ui.get_route(), Route::Settings, "the sections wrap round");
	send(&app, Action::SectionNext);
	assert_eq!(ui.get_route(), Route::Library);

	// Accept opens the game, Back returns.
	app.ui().set_focus_content(ui.get_focus_content() + 1);
	app.settle();
	send(&app, Action::Accept);
	assert_eq!(ui.get_route(), Route::Detail);
	send(&app, Action::Back);
	assert_eq!(ui.get_route(), Route::Library);
}

#[test]
fn build_and_run_have_their_keys_on_the_detail_view() {
	let app = library(1);
	let ui = app.ui();
	ui.invoke_open_game("SLUS-00100".into());
	app.settle();
	assert!(ui.get_can_build());
	send(&app, Action::Build);
	app.wait("the build to start and end", |a| {
		a.ui().get_has_job() && a.ui().get_job().terminal
	});
	assert_eq!(ui.get_job().kind, "build", "F5 builds");
	assert_eq!(ui.get_game().state, "built");

	assert!(ui.get_can_play(), "{}", ui.get_play_reason());
	send(&app, Action::Run);
	app.wait("the run", |a| {
		a.ui().get_job().kind == "run" && a.ui().get_job().terminal
	});
	assert_eq!(ui.get_job().kind, "run", "Ctrl+Enter runs");
}

#[test]
fn menu_has_no_key_and_changes_nothing() {
	let app = library(2);
	assert_eq!(synthetic_key(Action::Menu), None);
	assert!(!dispatch_action(app.window.window(), Action::Menu));
	assert_eq!(app.ui().get_route(), Route::Library);
}
