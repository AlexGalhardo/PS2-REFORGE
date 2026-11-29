//! The launcher flow with injected pad events only, and the dialogs closed with the pad back
//! action (EPIC-013 TASK-265, FR-INPUT-002, FR-INPUT-003). No controller is used.

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use common::pad_rig::{Rig, rig};
use reforgeon_app::input::action::PadButton;
use reforgeon_app::router::{FocusReport, LAYERS, focus_name, open_layer};
use reforgeon_app::ui::Route;

fn step(r: &Rig, button: PadButton, report: &mut FocusReport) {
	r.tap(button);
	report.record(&r.app.window);
}

#[test]
fn the_whole_flow_with_pad_events_has_the_same_focus_report_as_the_keyboard() {
	let r = rig(2);
	r.connect();
	let ui = r.app.ui();
	let mut report = FocusReport::new();
	report.record(&r.app.window);

	step(&r, PadButton::DpadRight, &mut report);
	step(&r, PadButton::DpadLeft, &mut report);
	step(&r, PadButton::South, &mut report);
	assert_eq!(ui.get_route(), Route::Detail);

	step(&r, PadButton::West, &mut report);
	r.app
		.wait("the build", |a| a.ui().get_game().state == "built");
	r.app.wait("the job record", |a| a.ui().get_job().terminal);
	step(&r, PadButton::DpadDown, &mut report);
	step(&r, PadButton::DpadDown, &mut report);
	step(&r, PadButton::South, &mut report);
	assert_eq!(ui.get_route(), Route::Settings);
	assert!(ui.get_settings_per_game());

	step(&r, PadButton::DpadDown, &mut report);
	step(&r, PadButton::East, &mut report);
	assert_eq!(ui.get_route(), Route::Library);

	step(&r, PadButton::South, &mut report);
	assert_eq!(ui.get_route(), Route::Detail);
	assert!(ui.get_can_play());
	step(&r, PadButton::South, &mut report);
	r.app.wait("the run", |a| {
		a.ui().get_job().kind == "run" && a.ui().get_job().terminal
	});
	assert!(!ui.get_notice_title().is_empty());
	step(&r, PadButton::East, &mut report);
	assert!(ui.get_notice_title().is_empty());
	step(&r, PadButton::East, &mut report);
	assert_eq!(ui.get_route(), Route::Library);
	report.record(&r.app.window);

	let names: Vec<&str> = report.steps().iter().map(String::as_str).collect();
	assert_eq!(names, common::flow::FOCUS_REPORT);
}

#[test]
fn every_dialog_closes_with_the_pad_back_action_and_returns_the_focus() {
	let r = rig(2);
	r.connect();
	let ui = r.app.ui();
	for spec in &LAYERS {
		if spec.route == Route::Detail {
			ui.invoke_open_game("SLUS-00100".into());
		} else {
			ui.invoke_navigate(spec.route);
		}
		r.app.settle();
		assert!(!(spec.is_open)(&ui), "{} open before", spec.id);
		(spec.open)(&ui);
		r.app.settle();
		assert!((spec.is_open)(&ui), "{} did not open", spec.id);
		assert_eq!(focus_name(&r.app.window), spec.initial_focus, "{}", spec.id);
		r.tap(PadButton::East);
		assert!(
			!(spec.is_open)(&ui),
			"{}: B did not close it (a focus trap)",
			spec.id
		);
		// A layer that opens above another leaves that one open, and B closes it next.
		assert_eq!(
			open_layer(&ui).map(|l| l.id),
			spec.below,
			"{}: a layer is left",
			spec.id
		);
		assert_eq!(
			focus_name(&r.app.window),
			spec.returns_focus_to,
			"{}",
			spec.id
		);
		if spec.below.is_some() {
			r.tap(PadButton::East);
			assert!(
				open_layer(&ui).is_none(),
				"{}: the layer below is left",
				spec.id
			);
		}
	}
}
