//! No focus trap: every registered layer closes with the Back action and gives the focus back
//! (EPIC-013 TASK-254, FR-INPUT-003).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use common::app::App;
use reforgeon_app::input::action::Action;
use reforgeon_app::input::dispatch::dispatch_action;
use reforgeon_app::router::{LAYERS, LayerSpec, focus_name, open_layer};
use reforgeon_app::ui::Route;
use slint::ComponentHandle;

fn app_with_games() -> App {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	app.add("SLUS_000.02", "two.iso");
	app.ui().set_focus_content(app.ui().get_focus_content() + 1);
	app.settle();
	app
}

fn go_to(app: &App, route: Route) {
	if route == Route::Detail {
		app.ui().invoke_open_game("SLUS-00001".into());
	} else {
		app.ui().invoke_navigate(route);
	}
	app.settle();
}

/// Opens the layer, checks its initial focus, closes it with the Back action and checks that
/// the focus is back and no layer is left open.
fn check_layer(app: &App, spec: &LayerSpec) -> Result<(), String> {
	go_to(app, spec.route);
	if (spec.is_open)(&app.ui()) {
		return Err(format!("{} is open before it was opened", spec.id));
	}
	(spec.open)(&app.ui());
	app.settle();
	if !(spec.is_open)(&app.ui()) {
		return Err(format!("{} did not open", spec.id));
	}
	let initial = focus_name(&app.window);
	if initial != spec.initial_focus {
		return Err(format!("{}: initial focus {initial:?}", spec.id));
	}
	if !dispatch_action(app.window.window(), Action::Back) {
		return Err("Back has no key".to_owned());
	}
	app.settle();
	if (spec.is_open)(&app.ui()) {
		return Err(format!(
			"{} did not close with Back (a focus trap)",
			spec.id
		));
	}
	// A layer that opens above another leaves that one open, and Back closes it next.
	if open_layer(&app.ui()).map(|l| l.id) != spec.below {
		return Err("another layer is still open".to_owned());
	}
	let back = focus_name(&app.window);
	if back != spec.returns_focus_to {
		return Err(format!("{}: focus returned to {back:?}", spec.id));
	}
	if spec.below.is_some() {
		if !dispatch_action(app.window.window(), Action::Back) {
			return Err("Back has no key".to_owned());
		}
		app.settle();
		if open_layer(&app.ui()).is_some() {
			return Err("the layer below did not close with Back".to_owned());
		}
	}
	Ok(())
}

#[test]
fn every_registered_layer_closes_with_back_and_returns_the_focus() {
	let app = app_with_games();
	for spec in &LAYERS {
		if let Err(why) = check_layer(&app, spec) {
			panic!("{why}");
		}
	}
}

#[test]
fn a_layer_that_does_not_close_fails_the_check() {
	let app = app_with_games();
	// A registered layer whose state never turns off stands for a dialog with no close route.
	let stuck = LayerSpec {
		is_open: |_| true,
		..LAYERS[0]
	};
	let err = check_layer(&app, &stuck).expect_err("the check must notice");
	assert!(
		err.contains("before it was opened") || err.contains("trap"),
		"{err}"
	);

	// A layer that never opens is noticed too.
	let never = LayerSpec {
		open: |_| {},
		..LAYERS[0]
	};
	let err = check_layer(&app, &never).expect_err("the check must notice");
	assert!(err.contains("did not open"), "{err}");

	// Wrong initial focus is noticed.
	let wrong = LayerSpec {
		initial_focus: "Nothing",
		..LAYERS[1]
	};
	assert!(check_layer(&app, &wrong).is_err());
}

#[test]
fn the_registry_names_every_layer_the_window_instantiates() {
	let text = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/app.slint"))
		.expect("app.slint");
	let in_window: BTreeSet<String> = text
		.lines()
		.filter_map(|l| {
			let l = l.trim();
			let rest = l.strip_prefix("if Ui.")?;
			let (prop, tail) = rest.split_once(": ")?;
			(prop.ends_with("-open") && tail.ends_with("Dialog { }")).then(|| prop.to_owned())
		})
		.collect();
	assert!(!in_window.is_empty());
	let registered: BTreeSet<String> = LAYERS.iter().map(|l| l.id.to_owned()).collect();
	assert_eq!(
		in_window, registered,
		"a dialog of app.slint is missing from router::LAYERS (or the other way round)"
	);
	let ids: BTreeSet<_> = LAYERS.iter().map(|l| l.id).collect();
	assert_eq!(ids.len(), LAYERS.len(), "no id twice");
}

#[test]
fn tab_stays_inside_an_open_layer_and_back_still_closes_it() {
	let app = app_with_games();
	for spec in &LAYERS {
		go_to(&app, spec.route);
		(spec.open)(&app.ui());
		app.settle();
		let mut seen = BTreeSet::new();
		for _ in 0..8 {
			common::press(app.window.window(), slint::platform::Key::Tab);
			app.settle();
			seen.insert(focus_name(&app.window));
		}
		assert!(
			seen.iter().all(|n| !n.is_empty()),
			"{}: unnamed stop in {seen:?}",
			spec.id
		);
		assert!(seen.len() >= 2, "{}: {seen:?}", spec.id);
		assert!(dispatch_action(app.window.window(), Action::Back));
		app.settle();
		assert!(!(spec.is_open)(&app.ui()), "{} stayed open", spec.id);
	}
}
