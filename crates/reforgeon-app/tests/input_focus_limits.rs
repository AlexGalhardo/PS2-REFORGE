//! The two limits of the first delivery of EPIC-013, now closed: the settings list keeps the
//! focused control on screen, and a focused text field still reports that the window went to
//! the background (D-6).

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod common;

use common::app::App;
use common::pad_rig::rig;
use common::press;
use i_slint_backend_testing::AccessibleRole;
use reforgeon_app::input::action::PadButton;
use reforgeon_app::router::focus_name;
use reforgeon_app::ui::{Focus, Metrics, Route};
use slint::ComponentHandle;
use slint::platform::{Key, WindowEvent};

/// Where the focused control is now, from the element tree (the `Focus` global keeps the place
/// it had when it took the focus, before the screen scrolled).
fn on_screen(app: &App, name: &str) -> Option<(f32, f32, f32)> {
	let element = common::find(&app.window, name)
		.into_iter()
		.find(|e| e.size().height > 0.0 && e.accessible_role() != Some(AccessibleRole::Text))?;
	let metrics = app.window.global::<Metrics>();
	// The sidebar and the jobs tray are other regions, not part of the scrolling list.
	if element.absolute_position().x < metrics.get_size_sidebar_width() || name == "Open jobs" {
		return None;
	}
	let top = element.absolute_position().y;
	let bottom = top + element.size().height;
	#[allow(clippy::cast_precision_loss)]
	let window = app.window.window().size().height as f32;
	// The jobs tray is the bottom strip of the window.
	Some((top, bottom, window - metrics.get_size_toolbar_height()))
}

#[test]
fn tabbing_through_the_settings_never_leaves_the_focus_off_screen() {
	let app = App::new(true, false);
	app.ui().invoke_navigate(Route::Settings);
	app.settle();
	let w = app.window.window();
	let mut names = Vec::new();
	for step in 0..40 {
		press(w, Key::Tab);
		app.settle();
		let name = focus_name(&app.window);
		let focus = app.window.global::<Focus>();
		if focus.get_focus_x() <= 0.0 {
			continue;
		}
		let Some((top, bottom, limit)) = on_screen(&app, &name) else {
			continue;
		};
		assert!(
			top >= 0.0 && bottom <= limit + 0.5,
			"step {step}: {name:?} is off screen ({top}..{bottom} of {limit})"
		);
		names.push(name);
	}
	assert!(
		names.iter().any(|n| n == "Language"),
		"the walk reached the lower part of the list: {names:?}"
	);
}

#[test]
fn the_pad_moves_through_the_settings_and_the_focus_stays_visible() {
	let r = rig(0);
	r.connect();
	r.app.ui().invoke_navigate(Route::Settings);
	r.app.settle();
	for step in 0..40 {
		r.tap(PadButton::DpadDown);
		let focus = r.app.window.global::<Focus>();
		if focus.get_focus_x() <= 0.0 {
			continue;
		}
		let name = focus_name(&r.app.window);
		let Some((top, bottom, limit)) = on_screen(&r.app, &name) else {
			continue;
		};
		assert!(
			top >= 0.0 && bottom <= limit + 0.5,
			"step {step}: {name:?} is off screen ({top}..{bottom} of {limit})"
		);
	}
}

#[test]
fn a_focused_text_field_reports_that_the_window_lost_focus() {
	let app = App::new(true, false);
	app.ui().set_focus_toolbar(app.ui().get_focus_toolbar() + 1);
	app.settle();
	assert_eq!(focus_name(&app.window), "Search by name or serial");
	let focus = app.window.global::<Focus>();
	assert!(focus.get_window_active());
	let w = app.window.window();

	w.dispatch_event(WindowEvent::WindowActiveChanged(false));
	app.settle();
	assert!(!focus.get_window_active(), "the field reported the loss");
	assert!(!app.ctl.pad_navigation_active());

	w.dispatch_event(WindowEvent::WindowActiveChanged(true));
	app.settle();
	assert!(focus.get_window_active(), "and the return");
	assert!(app.ctl.pad_navigation_active());
}

#[test]
fn leaving_a_text_field_for_another_control_is_not_a_lost_window() {
	let app = App::new(true, false);
	app.ui().set_focus_toolbar(app.ui().get_focus_toolbar() + 1);
	app.settle();
	let focus = app.window.global::<Focus>();
	let w = app.window.window();
	for _ in 0..6 {
		press(w, Key::Tab);
		app.settle();
		assert!(
			focus.get_window_active(),
			"moving to {:?} kept the window active",
			focus_name(&app.window)
		);
	}
}

#[test]
fn pad_actions_never_type_into_a_focused_text_field() {
	let r = rig(2);
	r.connect();
	r.app
		.ui()
		.set_focus_toolbar(r.app.ui().get_focus_toolbar() + 1);
	r.app.settle();
	assert_eq!(focus_name(&r.app.window), "Search by name or serial");
	let grid = r.app.ui().get_grid_view();
	r.tap(PadButton::Select);
	r.tap(PadButton::North);
	r.tap(PadButton::West);
	assert_eq!(
		r.app.ui().get_query(),
		"",
		"Select, Search and Build are not characters"
	);
	assert_ne!(
		r.app.ui().get_grid_view(),
		grid,
		"Select still toggled the view"
	);
}
