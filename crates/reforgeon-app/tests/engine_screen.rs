//! The engine screen (EPIC-008 TASK-223, FR-DIST-002 is reserved: no Prepare button).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use std::fs;

use common::app::App;
use common::{find, one};
use i_slint_backend_testing::AccessibleRole;
use reforgeon_app::ui::{Focus, Route};
use slint::ComponentHandle;

fn open_engine(app: &App) {
	app.ui().invoke_navigate(Route::Engine);
	app.settle();
}

#[test]
fn a_prepared_fake_engine_shows_its_reference_and_state() {
	let app = App::new(true, false);
	open_engine(&app);
	assert!(app.ui().get_engine_pinned());
	assert_eq!(app.ui().get_engine_state(), "prepared");
	assert_eq!(app.ui().get_engine_tone(), 2);
	assert!(app.ui().get_engine_ref().contains("a1b2c3d4e5f6"));
	assert!(app.ui().get_engine_tools_ok());
	assert_eq!(app.ui().get_status_engine(), "Engine: prepared");
	assert!(
		find(&app.window, "Prepare").is_empty(),
		"no Prepare button before the consent dialog"
	);
}

#[test]
fn an_engine_not_yet_prepared_says_so() {
	let app = App::new(false, false);
	open_engine(&app);
	assert_eq!(app.ui().get_engine_state(), "not-prepared");
	assert_eq!(app.ui().get_engine_tone(), 0);
}

#[test]
fn with_no_pinned_engine_the_screen_explains_it_and_offers_no_prepare() {
	let app = App::unpinned();
	open_engine(&app);
	assert!(!app.ui().get_engine_pinned());
	assert_eq!(app.ui().get_engine_problem_code(), "RF-ENGINE-008");
	assert!(!app.ui().get_engine_problem().is_empty());
	assert_eq!(app.ui().get_status_engine(), "Engine: not pinned");
	assert!(find(&app.window, "Prepare").is_empty());
	assert!(find(&app.window, "Prepare the engine").is_empty());
	// Analysis and the library still work without an engine.
	app.add("SLUS_000.01", "one.iso");
	assert_eq!(app.ui().get_total_count(), 1);
}

#[test]
fn the_download_switch_writes_config_toml_through_the_store() {
	let app = App::new(true, false);
	open_engine(&app);
	let switch = one(
		&app.window,
		"Allow toolchain download",
		AccessibleRole::Switch,
	);
	let was = app.ui().get_allow_download();
	switch.invoke_accessible_default_action();
	app.settle();
	assert_eq!(app.ui().get_allow_download(), !was);
	let config =
		fs::read_to_string(app.dir.path().join("data").join("config.toml")).expect("config.toml");
	assert!(config.contains("allow_toolchain_download"), "{config}");
	assert!(
		config.contains(if was { "false" } else { "true" }),
		"{config}"
	);
	assert_eq!(
		app.window.global::<Focus>().get_current(),
		"Allow toolchain download",
		"initial focus on the engine screen"
	);
}

#[test]
fn offline_mode_is_shown_and_comes_from_the_flag() {
	let app = App::custom(true, false, true, true);
	open_engine(&app);
	assert!(app.ui().get_offline());
	assert_eq!(app.ui().get_status_network(), "Network: offline");
	let online = App::new(true, false);
	assert!(!online.ui().get_offline());
	assert_ne!(online.ui().get_status_network(), "Network: offline");
}

#[test]
fn an_engine_status_that_cannot_be_read_is_not_called_not_pinned() {
	let app = App::new(true, false);
	app.faults.fail_next_engine_status(
		reforgeon_core::ErrorCode::IO_GENERIC,
		"read stored file: other",
	);
	open_engine(&app);
	let ui = app.ui();
	assert!(!ui.get_engine_pinned());
	assert!(ui.get_engine_unreadable());
	assert_eq!(ui.get_engine_problem_code(), "RF-IO-001");
	assert_eq!(ui.get_status_engine(), "Engine: cannot be read");
	assert!(find(&app.window, "Prepare").is_empty());

	// The next good read puts the real state back.
	app.ctl.refresh();
	open_engine(&app);
	assert!(!ui.get_engine_unreadable());
	assert_eq!(ui.get_status_engine(), "Engine: prepared");
}

#[test]
fn an_engine_that_is_not_pinned_still_says_so() {
	let app = App::unpinned();
	open_engine(&app);
	assert!(!app.ui().get_engine_unreadable());
	assert_eq!(app.ui().get_status_engine(), "Engine: not pinned");
}
