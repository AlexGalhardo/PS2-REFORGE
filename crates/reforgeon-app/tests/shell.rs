//! Shell, navigation, layers and focus regions (EPIC-008 TASK-217, AC-10).
//!
//! Spike result recorded here (testing backend of Slint 1.19.1):
//! - it can send key events (`Window::dispatch_event`), find elements by accessible label and
//!   role, read accessible state and invoke the default action;
//! - it cannot query which element has the focus. The components therefore report the focus
//!   owner to the `Focus` global, which these tests read;
//! - it cannot show a drawn focus ring or real layout pixels: those are covered by the manual
//!   screenshots, not claimed by a test;
//! - Slint applies the operating-system animation setting to its own animations by itself but
//!   exposes no value to read, so only `--reduced-motion` and `REFORGEON_REDUCED_MOTION` can be
//!   tested (NFR-A11Y-004 stays partly open).

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod common;

use common::app::App;
use common::{find, press, press_text};
use reforgeon_app::ui::{Focus, Route};
use slint::ComponentHandle;
use slint::platform::Key;

fn focus(app: &App) -> String {
	app.window.global::<Focus>().get_current().to_string()
}

fn press_with_control(app: &App, text: &str) {
	use slint::platform::WindowEvent;
	let w = app.window.window();
	w.dispatch_event(WindowEvent::KeyPressed {
		text: Key::Control.into(),
	});
	press_text(w, text);
	w.dispatch_event(WindowEvent::KeyReleased {
		text: Key::Control.into(),
	});
	app.settle();
}

#[test]
fn f6_visits_every_region_in_order_and_ctrl_digits_switch_section() {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	app.settle();
	let w = app.window.window();
	// The grid takes the focus once there is something in it.
	app.ui().set_focus_content(app.ui().get_focus_content() + 1);
	app.settle();
	assert_eq!(focus(&app), "Game library");
	let mut seen = Vec::new();
	for _ in 0..4 {
		press(w, Key::F6);
		app.settle();
		seen.push(focus(&app));
	}
	assert_eq!(
		seen,
		vec![
			"Open jobs".to_owned(),
			"Library".to_owned(),
			"Search by name or serial".to_owned(),
			"Game library".to_owned(),
		],
		"content, then tray, sidebar, toolbar, content again"
	);

	press_with_control(&app, "2");
	assert_eq!(app.ui().get_route(), Route::Jobs);
	press_with_control(&app, "3");
	assert_eq!(app.ui().get_route(), Route::Engine);
	press_with_control(&app, "4");
	assert_eq!(app.ui().get_route(), Route::Settings);
	press_with_control(&app, "1");
	assert_eq!(app.ui().get_route(), Route::Library);
}

#[test]
fn escape_goes_back_and_never_leaves_the_application() {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	let w = app.window.window();
	app.ui().invoke_open_game("SLUS-00001".into());
	app.settle();
	assert_eq!(app.ui().get_route(), Route::Detail);
	press(w, Key::Escape);
	app.settle();
	assert_eq!(app.ui().get_route(), Route::Library);
	press(w, Key::Escape);
	press(w, Key::Escape);
	app.settle();
	assert_eq!(app.ui().get_route(), Route::Library);
	assert!(w.is_visible(), "Escape never closes the window");
}

#[test]
fn escape_closes_the_top_layer_first() {
	let app = App::new(true, false);
	let w = app.window.window();
	app.ui().invoke_add_disc();
	app.settle();
	assert!(app.ui().get_import_open());
	assert_eq!(focus(&app), "Path to the disc image", "initial focus");
	press(w, Key::Escape);
	app.settle();
	assert!(!app.ui().get_import_open());
	assert!(w.is_visible());
	assert_eq!(app.ui().get_route(), Route::Library);
}

#[test]
fn a_problem_found_at_open_is_shown_as_a_banner() {
	common::init();
	let dir = common::TempDir::new("banner");
	let data = dir.path().join("data");
	std::fs::create_dir_all(&data).expect("data dir");
	// An index written by a newer version: the core opens and reports it.
	std::fs::write(
		data.join("library.json"),
		r#"{"schema_version": 999, "updated_at": "2026-01-01T00:00:00Z", "games": []}"#,
	)
	.expect("index");
	let core = reforgeon_core::Core::open(reforgeon_core::CoreOptions {
		data_dir: data,
		offline: false,
	})
	.expect("open");
	assert!(core.open_report().index_error.is_some());
	let window = reforgeon_app::ui::AppWindow::new().expect("window");
	let _ctl = reforgeon_app::controller::Controller::new(
		&window,
		std::sync::Arc::new(reforgeon_app::backend::CoreBackend::new(core)),
		false,
	);
	let banner = window.global::<reforgeon_app::ui::Ui>().get_banner();
	assert!(banner.contains("RF-"), "{banner}");
	assert_eq!(find(&window, banner.as_str()).len(), 1);
}
