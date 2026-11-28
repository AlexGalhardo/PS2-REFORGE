//! Navigation of the shell with injected pad events (EPIC-013 TASK-264, D-3, D-6, D-7, D-16).
//! No controller is used: the events come from a `FakePad` through the real polling thread.

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use common::app::App;
use common::fake_engine::RunScript;
use reforge_app::input::action::PadButton;
use reforge_app::input::device::DeviceKind;
use reforge_app::input::pad::{FakePad, FakePadHandle, PadEvent};
use reforge_app::input::repeat::ManualClock;
use reforge_app::router::focus_name;
use reforge_app::ui::{ActiveDevice, Route};
use slint::ComponentHandle;
use slint::platform::WindowEvent;

struct Rig {
	app: App,
	pad: FakePadHandle,
	clock: Rc<ManualClock>,
}

fn rig(games: u32) -> Rig {
	let app = App::new(true, false);
	for i in 0..games {
		app.add(&format!("SLUS_001.{i:02}"), &format!("g{i}.iso"));
	}
	app.ui().set_focus_content(app.ui().get_focus_content() + 1);
	app.settle();
	let (fake, pad) = FakePad::new();
	let clock = Rc::new(ManualClock::new());
	app.ctl
		.attach_pad_with_clock(Box::new(fake), Box::new(Rc::clone(&clock)));
	Rig { app, pad, clock }
}

impl Rig {
	/// Waits until the polling thread took every pushed event, then applies them.
	fn deliver(&self) {
		let deadline = Instant::now() + Duration::from_secs(5);
		while self.pad.pending() > 0 && Instant::now() < deadline {
			std::thread::sleep(Duration::from_millis(5));
		}
		assert_eq!(self.pad.pending(), 0, "the polling thread took the events");
		// One more poll interval so the queue holds them, then apply.
		std::thread::sleep(Duration::from_millis(30));
		self.app.settle();
		self.app.settle();
	}

	fn tap(&self, button: PadButton) {
		self.pad.tap(1, button);
		self.deliver();
	}

	fn connect(&self) {
		self.pad.push(PadEvent::Connected {
			id: 1,
			name: "Fake Pad".into(),
		});
		self.deliver();
	}
}

#[test]
fn pad_events_navigate_the_library_exactly_as_keys_do() {
	let r = rig(6);
	r.connect();
	let ui = r.app.ui();
	assert_eq!(focus_name(&r.app.window), "Game library");
	r.tap(PadButton::DpadRight);
	assert_eq!(ui.get_cursor(), 1);
	r.tap(PadButton::DpadDown);
	assert!(ui.get_cursor() >= 2);
	r.tap(PadButton::DpadUp);
	r.tap(PadButton::Select);
	assert!(!ui.get_grid_view(), "Select toggles grid and list");
	r.tap(PadButton::Select);
	assert!(ui.get_grid_view());
	assert_eq!(r.app.ctl.last_device(), DeviceKind::Gamepad);
	assert_eq!(
		r.app
			.window
			.global::<ActiveDevice>()
			.get_prompts()
			.row_count(),
		5
	);

	r.tap(PadButton::South);
	assert_eq!(ui.get_route(), Route::Detail, "A opens the game");
	r.tap(PadButton::East);
	assert_eq!(ui.get_route(), Route::Library, "B goes back");
	r.tap(PadButton::RightShoulder);
	assert_eq!(ui.get_route(), Route::Jobs, "RB is the next section");
	r.tap(PadButton::LeftShoulder);
	assert_eq!(ui.get_route(), Route::Library);
	r.tap(PadButton::North);
	assert_eq!(
		focus_name(&r.app.window),
		"Search by name or serial",
		"Y searches"
	);
	// The synthetic keys sent for the pad never turned the prompts to the keyboard.
	assert_eq!(r.app.ctl.last_device(), DeviceKind::Gamepad);
}

use slint::Model;

#[test]
fn a_held_direction_repeats_and_a_release_stops_it() {
	let r = rig(20);
	r.connect();
	let ui = r.app.ui();
	r.pad.push(PadEvent::Button {
		id: 1,
		button: PadButton::DpadRight,
		pressed: true,
	});
	r.deliver();
	assert_eq!(ui.get_cursor(), 1, "fires at once");
	r.clock.advance(399);
	r.app.settle();
	assert_eq!(ui.get_cursor(), 1);
	r.clock.advance(1);
	r.app.settle();
	assert_eq!(ui.get_cursor(), 2, "then repeats after 400 ms");
	r.clock.advance(200);
	r.app.settle();
	assert_eq!(ui.get_cursor(), 4);
	r.pad.push(PadEvent::Button {
		id: 1,
		button: PadButton::DpadRight,
		pressed: false,
	});
	r.deliver();
	r.clock.advance(1000);
	r.app.settle();
	assert_eq!(ui.get_cursor(), 4, "released");
}

#[test]
fn the_pad_is_ignored_while_the_window_is_inactive() {
	let r = rig(6);
	r.connect();
	let ui = r.app.ui();
	let window = r.app.window.window();
	window.dispatch_event(WindowEvent::WindowActiveChanged(false));
	r.app.settle();
	assert!(!r.app.ctl.pad_navigation_active());
	let before = (ui.get_cursor(), ui.get_route(), focus_name(&r.app.window));
	r.tap(PadButton::DpadRight);
	r.tap(PadButton::South);
	r.tap(PadButton::RightShoulder);
	assert_eq!(
		(ui.get_cursor(), ui.get_route(), focus_name(&r.app.window)),
		before,
		"no action while another window is active"
	);
	assert_eq!(
		r.app.ctl.last_device(),
		DeviceKind::Keyboard,
		"and no prompt switch"
	);

	window.dispatch_event(WindowEvent::WindowActiveChanged(true));
	r.app.settle();
	assert!(r.app.ctl.pad_navigation_active());
	r.tap(PadButton::DpadRight);
	assert_eq!(
		ui.get_cursor(),
		1,
		"back to normal once the window is active again"
	);
}

#[test]
fn the_pad_is_ignored_while_a_game_runs() {
	let r = rig(1);
	r.connect();
	let ui = r.app.ui();
	ui.invoke_open_game("SLUS-00100".into());
	r.app.settle();
	ui.invoke_build_game();
	r.app
		.wait("the build", |a| a.ui().get_game().state == "built");
	r.app.wait("the job record", |a| a.ui().get_job().terminal);

	r.app.engine.set_run(RunScript::Gate);
	ui.invoke_play_game();
	r.app.engine.wait_in_operation();
	r.app
		.wait("the run to start", |a| a.ui().get_running_jobs() == 1);
	assert!(!r.app.ctl.pad_navigation_active(), "a game is running");
	let focus = focus_name(&r.app.window);
	r.tap(PadButton::East);
	r.tap(PadButton::South);
	r.tap(PadButton::DpadDown);
	assert_eq!(
		ui.get_route(),
		Route::Detail,
		"B did not leave the detail view"
	);
	assert_eq!(focus_name(&r.app.window), focus);
	assert!(!ui.get_remove_open());

	r.app.engine.open_gate();
	r.app
		.wait("the run to end", |a| a.ui().get_running_jobs() == 0);
	assert!(r.app.ctl.pad_navigation_active());
	r.app.ui().set_notice_title("".into());
	r.tap(PadButton::East);
	assert_eq!(
		ui.get_route(),
		Route::Library,
		"B works again once the game closed"
	);
}

#[test]
fn connecting_and_disconnecting_never_move_the_focus() {
	let r = rig(3);
	let focus = focus_name(&r.app.window);
	let cursor = r.app.ui().get_cursor();
	r.connect();
	assert_eq!(focus_name(&r.app.window), focus);
	assert_eq!(
		r.app.ctl.last_device(),
		DeviceKind::Keyboard,
		"connecting is not use"
	);
	r.tap(PadButton::Guide);
	assert_eq!(r.app.ctl.last_device(), DeviceKind::Gamepad);
	assert_eq!(focus_name(&r.app.window), focus);
	r.pad.push(PadEvent::Disconnected { id: 1 });
	r.deliver();
	assert_eq!(
		r.app.ctl.last_device(),
		DeviceKind::Keyboard,
		"prompts back to the keyboard"
	);
	assert_eq!(focus_name(&r.app.window), focus);
	assert_eq!(r.app.ui().get_cursor(), cursor);
	// A controller connected while the app is open works without a restart.
	r.connect();
	r.tap(PadButton::DpadRight);
	assert_eq!(r.app.ui().get_cursor(), cursor + 1);
}

#[test]
fn with_gamepad_navigation_off_no_action_is_produced() {
	let r = rig(3);
	r.connect();
	r.app.ctl.set_gamepad_navigation(false);
	assert!(!r.app.ctl.pad_navigation_active());
	let ui = r.app.ui();
	r.tap(PadButton::DpadRight);
	r.tap(PadButton::South);
	assert_eq!(ui.get_cursor(), 0);
	assert_eq!(ui.get_route(), Route::Library);
	r.app.ctl.set_gamepad_navigation(true);
	r.tap(PadButton::DpadRight);
	assert_eq!(ui.get_cursor(), 1);
}

#[test]
fn the_polling_thread_stops_with_the_window() {
	let r = rig(1);
	assert!(r.app.ctl.pad_running());
	let alive = r.app.ctl.pad_alive_flag().expect("a pad is attached");
	assert!(alive.load(Ordering::SeqCst));
	drop(r);
	assert!(
		!alive.load(Ordering::SeqCst),
		"no thread outlives the window"
	);
}

#[test]
fn every_region_of_every_screen_is_reached_by_dpad_edges_alone() {
	let r = rig(4);
	r.connect();
	let ui = r.app.ui();
	ui.invoke_open_game("SLUS-00100".into());
	r.app.settle();
	ui.invoke_analyze_game();
	r.app.wait("the analysis", |a| a.ui().get_job().terminal);

	let sidebar: BTreeSet<&str> = ["Library", "Jobs", "Engine", "Settings"].into();
	for route in [
		Route::Library,
		Route::Detail,
		Route::Jobs,
		Route::Engine,
		Route::Settings,
	] {
		if route == Route::Detail {
			ui.invoke_open_game("SLUS-00100".into());
		} else {
			ui.invoke_navigate(route);
		}
		r.app.settle();
		let mut visited = BTreeSet::new();
		visited.insert(focus_name(&r.app.window));
		let walk = [
			(PadButton::DpadLeft, 3),
			(PadButton::DpadRight, 3),
			(PadButton::DpadUp, 40),
			(PadButton::DpadDown, 80),
			(PadButton::DpadUp, 3),
		];
		for (button, times) in walk {
			for _ in 0..times {
				r.tap(button);
				visited.insert(focus_name(&r.app.window));
			}
		}
		assert!(
			visited.iter().any(|n| sidebar.contains(n.as_str())),
			"{route:?}: the sidebar was not reached: {visited:?}"
		);
		assert!(
			visited.contains("Open jobs"),
			"{route:?}: the jobs tray was not reached: {visited:?}"
		);
		if route == Route::Library {
			assert!(visited.contains("Game library"), "{visited:?}");
			assert!(
				visited.contains("Search by name or serial"),
				"the toolbar was not reached: {visited:?}"
			);
		}
		assert!(visited.len() >= 4, "{route:?}: {visited:?}");
		assert!(visited.iter().all(|n| !n.is_empty()), "{visited:?}");
	}
}

#[test]
fn the_toolbar_is_walked_with_left_and_right_and_left_with_down() {
	let r = rig(3);
	r.connect();
	r.tap(PadButton::DpadUp);
	assert_eq!(focus_name(&r.app.window), "Search by name or serial");
	let mut seen = Vec::new();
	for _ in 0..4 {
		r.tap(PadButton::DpadRight);
		seen.push(focus_name(&r.app.window));
	}
	assert!(seen.iter().any(|n| n == "Add disc"), "{seen:?}");
	assert!(seen.iter().any(|n| n.starts_with("Sort")), "{seen:?}");
	for _ in 0..4 {
		r.tap(PadButton::DpadLeft);
	}
	assert_eq!(focus_name(&r.app.window), "Search by name or serial");
	r.tap(PadButton::DpadDown);
	assert_eq!(
		focus_name(&r.app.window),
		"Game library",
		"Down leaves the field for the grid"
	);
}
