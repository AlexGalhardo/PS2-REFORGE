//! Prompts follow the device in use (EPIC-013 TASK-255, FR-INPUT-005, FR-INPUT-006, D-8, D-18).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use common::app::App;
use common::{find, press};
use reforgeon_app::input::action::Action;
use reforgeon_app::input::device::{
	DeviceKind, LabelSet, PadFamily, PromptStyle, action_word, bar_prompts, control_label,
};
use reforgeon_app::router::focus_name;
use reforgeon_app::ui::{ActiveDevice, DeviceKind as UiDevice};
use slint::platform::Key;
use slint::{ComponentHandle, Model};

fn prompts(app: &App) -> Vec<(String, String)> {
	app.window
		.global::<ActiveDevice>()
		.get_prompts()
		.iter()
		.map(|p| (p.control.to_string(), p.text.to_string()))
		.collect()
}

fn device(app: &App) -> UiDevice {
	app.window.global::<ActiveDevice>().get_kind()
}

fn names(app: &App) -> Vec<String> {
	prompts(app).into_iter().map(|(c, _)| c).collect()
}

#[test]
fn keys_show_keyboard_prompts_a_pad_shows_pad_prompts_and_keys_bring_the_keyboard_back() {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	assert_eq!(
		device(&app),
		UiDevice::Keyboard,
		"the keyboard is the default"
	);
	assert_eq!(
		names(&app),
		["Enter", "Esc", "/", "F5", "Ctrl+Tab"],
		"keyboard names"
	);
	assert_eq!(app.window.global::<ActiveDevice>().get_name(), "Keyboard");

	// Connecting a pad changes neither the device nor the focus.
	let before = focus_name(&app.window);
	app.ctl.pad_connected(7, "Some Controller");
	app.settle();
	assert_eq!(device(&app), UiDevice::Keyboard);
	assert_eq!(focus_name(&app.window), before);

	// Using it switches the prompts to the neutral set, the default.
	app.ctl.pad_used(7);
	app.settle();
	assert_eq!(device(&app), UiDevice::Gamepad);
	assert_eq!(app.window.global::<ActiveDevice>().get_name(), "Gamepad");
	assert_eq!(names(&app), ["A", "B", "Y", "X", "LB / RB"]);
	assert_eq!(app.ctl.last_device(), DeviceKind::Gamepad);

	// A real key brings the keyboard prompts back.
	press(app.window.window(), Key::DownArrow);
	app.settle();
	assert_eq!(device(&app), UiDevice::Keyboard);
	assert_eq!(names(&app)[0], "Enter");
}

#[test]
fn the_style_setting_forces_the_names_and_the_default_is_generic() {
	let app = App::new(true, false);
	app.ctl.pad_connected(1, "Anything");
	app.ctl.pad_used(1);
	app.settle();
	assert_eq!(names(&app)[0], "A", "generic by default");

	app.ctl.set_prompt_style(PromptStyle::PlayStation);
	app.settle();
	assert_eq!(
		names(&app),
		["Cross", "Circle", "Triangle", "Square", "L1 / R1"]
	);
	app.ctl.set_prompt_style(PromptStyle::Xbox);
	app.settle();
	assert_eq!(names(&app), ["A", "B", "Y", "X", "LB / RB"]);
	app.ctl.set_prompt_style(PromptStyle::Keyboard);
	app.settle();
	assert_eq!(
		names(&app)[0],
		"Enter",
		"forced keyboard names even with a pad in use"
	);
	app.ctl.set_prompt_style(PromptStyle::Generic);
	app.settle();
	assert_eq!(names(&app)[0], "A");
	assert_eq!(PromptStyle::default(), PromptStyle::Generic);
}

#[test]
fn auto_guesses_the_family_from_the_name_and_says_so() {
	let app = App::new(true, false);
	app.ctl.set_prompt_style(PromptStyle::Auto);
	for (name, first, third) in [
		("Xbox Wireless Controller", "A", "Y"),
		("DualSense Wireless Controller", "Cross", "Triangle"),
		("USB Gamepad 1234", "A", "Y"),
	] {
		app.ctl.pad_connected(3, name);
		app.ctl.pad_used(3);
		app.settle();
		let n = names(&app);
		assert_eq!((n[0].as_str(), n[2].as_str()), (first, third), "{name}");
		assert!(
			app.window
				.global::<ActiveDevice>()
				.get_note()
				.contains("guessed"),
			"auto is labelled as a guess"
		);
	}
	// Not in auto: no note.
	app.ctl.set_prompt_style(PromptStyle::Generic);
	assert_eq!(app.window.global::<ActiveDevice>().get_note(), "");
	assert_eq!(
		PadFamily::guess("Wireless Controller"),
		PadFamily::PlayStation
	);
	assert_eq!(PadFamily::guess("Xbox 360 Controller"), PadFamily::Xbox);
	assert_eq!(PadFamily::guess(""), PadFamily::Generic);
}

#[test]
fn disconnecting_the_last_used_pad_returns_to_the_keyboard_and_keeps_the_focus() {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	app.ui().set_focus_content(app.ui().get_focus_content() + 1);
	app.settle();
	app.ctl.pad_connected(1, "First");
	app.ctl.pad_connected(2, "Second");
	app.ctl.pad_used(2);
	app.settle();
	let focus = focus_name(&app.window);
	assert_eq!(focus, "Game library");

	app.ctl.pad_disconnected(1);
	app.settle();
	assert_eq!(device(&app), UiDevice::Gamepad, "another pad was in use");
	app.ctl.pad_disconnected(2);
	app.settle();
	assert_eq!(
		device(&app),
		UiDevice::Keyboard,
		"the last-used pad went away"
	);
	assert_eq!(
		focus_name(&app.window),
		focus,
		"hot-plug never moves the focus"
	);
	// A pad that is not connected cannot be used.
	app.ctl.pad_used(2);
	assert_eq!(device(&app), UiDevice::Keyboard);
}

#[test]
fn no_prompt_is_a_glyph_alone_and_each_has_an_accessible_name() {
	let sets = [
		LabelSet::Keyboard,
		LabelSet::Generic,
		LabelSet::Xbox,
		LabelSet::PlayStation,
	];
	for set in sets {
		let bar = bar_prompts(set);
		assert_eq!(bar.len(), 5, "{set:?}");
		for p in &bar {
			assert!(
				!p.control.trim().is_empty() && !p.text.trim().is_empty(),
				"{p:?}"
			);
			// Plain text names: no drawn symbol and no logo, only ASCII.
			assert!(p.control.is_ascii() && p.text.is_ascii(), "{p:?}");
		}
		for action in Action::ALL {
			if let Some(label) = control_label(set, action) {
				assert!(label.is_ascii() && !label.is_empty());
				assert!(!action_word(action).is_empty());
			}
		}
	}
	let app = App::new(true, false);
	for (control, text) in prompts(&app) {
		let found = find(&app.window, &format!("{control} {text}"));
		assert!(!found.is_empty(), "no accessible name for {control} {text}");
	}
}

#[test]
fn the_style_names_parse_and_unknown_ones_do_not() {
	for (text, style) in [
		("generic", PromptStyle::Generic),
		("auto", PromptStyle::Auto),
		("keyboard", PromptStyle::Keyboard),
		("xbox", PromptStyle::Xbox),
		("playstation", PromptStyle::PlayStation),
	] {
		assert_eq!(PromptStyle::parse(text), Some(style));
	}
	assert_eq!(PromptStyle::parse("nintendo"), None);
	assert_eq!(PromptStyle::parse(""), None);
}
