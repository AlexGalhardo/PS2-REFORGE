//! Analyse and build jobs, progress, cancel and failure through the real core and the fake
//! engine (EPIC-008 TASK-221, FR-RECOMP-009, AC-8).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use common::app::App;
use common::fake_engine::BuildScript;
use common::{find, one, press};
use i_slint_backend_testing::AccessibleRole;
use reforgeon_app::ui::Route;
use reforgeon_core::{EventBody, StageStatus};
use slint::platform::Key;
use slint::{ComponentHandle, Model};

fn game_app() -> App {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	app.ui().invoke_open_game("SLUS-00001".into());
	app.settle();
	app
}

fn job_ended(app: &App) -> bool {
	app.ui().get_has_job() && app.ui().get_job().terminal
}

fn stage_words(app: &App) -> Vec<String> {
	app.ui()
		.get_stages()
		.iter()
		.map(|s| s.status.to_string())
		.collect()
}

#[test]
fn a_build_shows_six_stage_pairs_in_order_then_built() {
	let app = game_app();
	let events = app.backend.subscribe_for_test();
	app.ui().invoke_build_game();
	app.wait("the build to end", job_ended);

	assert_eq!(app.ui().get_job().state, "succeeded");
	assert_eq!(stage_words(&app), vec!["ok"; 6]);
	assert!(app.ui().get_job_is_build());
	assert_eq!(app.ui().get_job().kind, "build");
	assert_eq!(app.ui().get_game().state, "built");
	assert_eq!(app.ui().get_game().level, 3);
	assert_eq!(app.ui().get_build_label(), "Build again");
	assert!(app.ui().get_can_play());

	let mut pairs = Vec::new();
	while let Some(e) = events.try_recv() {
		if let EventBody::BuildStage { stage, status, .. } = e.body {
			pairs.push((stage, status));
		}
	}
	let want: Vec<(u8, StageStatus)> = (1..=6)
		.flat_map(|n| [(n, StageStatus::Started), (n, StageStatus::Ok)])
		.collect();
	assert_eq!(pairs, want, "six started and ok pairs in order");
}

#[test]
fn a_stage_three_failure_shows_its_code_and_the_game_is_build_failed() {
	let app = game_app();
	app.engine.set_build(BuildScript::FailAtStage(3));
	app.ui().invoke_build_game();
	app.wait("the failure", job_ended);
	assert_eq!(app.ui().get_job().state, "failed");
	assert_eq!(
		stage_words(&app),
		vec!["ok", "ok", "failed", "pending", "pending", "pending"]
	);
	assert_eq!(app.ui().get_job_error_code(), "RF-ENGINE-004");
	assert!(!app.ui().get_job_error_message().is_empty());
	assert!(app.ui().get_job_error_hint().contains("exit code"));
	assert_eq!(app.ui().get_game().state, "build-failed");
	assert!(app.ui().get_detail_error().contains("RF-ENGINE-004"));
	assert!(app.ui().get_notice_danger());
}

#[test]
fn cancel_ends_the_job_as_cancelled_and_the_core_sets_the_game_state() {
	let app = game_app();
	app.engine.set_build(BuildScript::WaitForCancel);
	app.ui().invoke_build_game();
	app.wait("the build to run", |a| a.ui().get_running_jobs() == 1);
	app.engine.wait_in_operation();
	assert!(app.ui().get_tray_busy());
	assert!(app.ui().get_tray_text().contains("build"));
	assert!(!app.ui().get_job().terminal);
	assert!(!app.ui().get_can_build(), "busy");
	app.ui().invoke_navigate(Route::Jobs);
	app.settle();
	assert_eq!(
		one(&app.window, "Cancel job", AccessibleRole::Button).accessible_enabled(),
		Some(true)
	);

	app.ui().invoke_cancel_job();
	app.wait("the job to end", job_ended);
	assert_eq!(
		app.ui().get_job().state,
		"cancelled",
		"never shown as failed"
	);
	assert_eq!(app.ui().get_job_error_code(), "");
	// SDD-000 section 3.2: a cancelled build with no earlier success is build-failed.
	assert_eq!(app.ui().get_game().state, "build-failed");
	assert_eq!(app.ui().get_running_jobs(), 0);
	assert_eq!(
		one(&app.window, "Cancel job", AccessibleRole::Button).accessible_enabled(),
		Some(false),
		"a terminal job cannot be cancelled"
	);
}

#[test]
fn cancelling_a_rebuild_returns_the_game_to_built() {
	let app = game_app();
	app.ui().invoke_build_game();
	app.wait("the first build", job_ended);
	assert_eq!(app.ui().get_game().state, "built");
	app.engine.set_build(BuildScript::WaitForCancel);
	app.ui().invoke_build_game();
	app.engine.wait_in_operation();
	app.wait("the rebuild to run", |a| a.ui().get_running_jobs() == 1);
	app.ui().invoke_cancel_job();
	app.wait("the rebuild to end", |a| {
		a.ui().get_running_jobs() == 0 && job_ended(a)
	});
	assert_eq!(app.ui().get_job().state, "cancelled");
	assert_eq!(app.ui().get_game().state, "built", "the previous state");
	assert!(app.ui().get_can_play());
}

#[test]
fn analyse_runs_as_a_job_and_raises_the_level() {
	let app = game_app();
	app.ui().invoke_analyze_game();
	app.wait("the analysis to end", job_ended);
	assert_eq!(app.ui().get_job().kind, "analyze");
	assert_eq!(app.ui().get_job().state, "succeeded");
	assert!(!app.ui().get_job_is_build());
	assert_eq!(app.ui().get_game().level, 2);
	assert_eq!(app.ui().get_game().state, "imported");
}

#[test]
fn the_jobs_page_lists_jobs_and_the_arrows_move_the_selection() {
	let app = game_app();
	app.ui().invoke_analyze_game();
	app.wait("the analysis to end", job_ended);
	app.ui().invoke_build_game();
	app.wait("the build to end", |a| {
		a.ui().get_job().kind == "build" && job_ended(a)
	});
	app.ui().invoke_navigate(Route::Jobs);
	app.settle();
	assert_eq!(
		app.ui().get_jobs().row_count(),
		3,
		"the add, the analysis and the build"
	);
	assert_eq!(app.ui().get_selected_index(), 0, "newest first");
	let focus = app.window.global::<reforgeon_app::ui::Focus>();
	assert_eq!(focus.get_current(), "Jobs of this session");
	press(app.window.window(), Key::DownArrow);
	app.settle();
	assert_eq!(app.ui().get_selected_index(), 1);
	assert_eq!(app.ui().get_job().kind, "analyze");
	assert!(!find(&app.window, "analyze SLUS-00001 (succeeded)").is_empty());
}

#[test]
fn closing_with_a_running_job_asks_first_and_never_stops_it_silently() {
	use slint::platform::WindowEvent;
	let app = game_app();
	app.engine.set_build(BuildScript::WaitForCancel);
	app.ui().invoke_build_game();
	app.engine.wait_in_operation();
	app.wait("the build to run", |a| a.ui().get_running_jobs() == 1);
	app.window
		.window()
		.dispatch_event(WindowEvent::CloseRequested);
	app.settle();
	assert!(app.ui().get_close_open(), "the window asks");
	assert!(app.window.window().is_visible(), "and stays open");
	assert_eq!(app.ctl.running_jobs(), 1, "nothing was stopped");

	app.ui().invoke_close_confirmed();
	app.wait("the job to end", |a| a.ctl.running_jobs() == 0);
	app.settle();
	assert!(
		!app.window.window().is_visible(),
		"closed once every job ended"
	);
}
