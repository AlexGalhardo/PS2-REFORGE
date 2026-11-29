//! The components of the simple build flow (EPIC-030 TASK-603): states, keyboard, pad, names,
//! long text, the smallest window, every theme and reduced motion, on the `Gallery` window.

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod common;

use common::{find, init, one, press};
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole};
use reforgeon_app::input::action::{Action, Key, KeyStroke, PadButton, action_for_button};
use reforgeon_app::input::dispatch::{dispatch_action, dispatch_stroke};
use reforgeon_app::ui::{Focus, Gallery, Metrics, Motion, Palette, ThemeMode};
use slint::ComponentHandle;
use slint::platform::Key as SlintKey;

fn gallery() -> Gallery {
	init();
	let g = Gallery::new().expect("gallery");
	g.show().expect("show");
	g
}

/// Tab until the focus reports `name`; the pad sends the same Tab for its shoulder and stick.
fn reach(g: &Gallery, name: &str) -> bool {
	for _ in 0..80 {
		dispatch_stroke(g.window(), KeyStroke::plain(Key::Tab));
		if g.global::<Focus>().get_current() == name {
			return true;
		}
	}
	false
}

fn accept(g: &Gallery) {
	assert_eq!(
		action_for_button(PadButton::South),
		Some(Action::Accept),
		"the pad's confirm is Accept"
	);
	assert!(dispatch_action(g.window(), Action::Accept));
}

#[test]
fn components_large_button_uses_the_large_control_height() {
	let g = gallery();
	let large = one(&g, "Gallery large", AccessibleRole::Button);
	let normal = one(&g, "Gallery primary", AccessibleRole::Button);
	let metrics = g.global::<Metrics>();
	assert!((large.size().height - metrics.get_size_control_height_lg()).abs() < 0.01);
	assert!((normal.size().height - metrics.get_size_control_height()).abs() < 0.01);
}

#[test]
fn components_console_badge_is_named_text() {
	let g = gallery();
	one(&g, "Gallery console", AccessibleRole::Text);
}

#[test]
fn components_console_badge_says_its_full_name_when_it_shows_the_short_one() {
	// design: label is the full name in both sizes (launcher-reforgeon.md 7.4)
	let g = gallery();
	let named = one(&g, "Gallery console full name", AccessibleRole::Text);
	assert!(named.size().width > 0.0);
	assert!(
		find(&g, "Gallery console short").is_empty(),
		"the short text is what is drawn, the full name is what is read"
	);
}

#[test]
fn components_notice_names_its_kind_and_announces_politely_but_danger_loudly() {
	let g = gallery();
	for (kind, live) in [
		("info", AccessibleLiveness::Polite),
		("success", AccessibleLiveness::Polite),
		("warning", AccessibleLiveness::Polite),
		("danger", AccessibleLiveness::Assertive),
	] {
		let n = one(
			&g,
			&format!("Gallery notice {kind}. Message"),
			AccessibleRole::Groupbox,
		);
		assert_eq!(n.accessible_live_region(), Some(live), "{kind}");
	}
}

#[test]
fn components_toast_is_polite_except_danger_and_still_announces_the_info_notice() {
	let g = gallery();
	let info = one(&g, "Gallery toast info. Message", AccessibleRole::Groupbox);
	assert_eq!(
		info.accessible_live_region(),
		Some(AccessibleLiveness::Polite)
	);
	let danger = one(
		&g,
		"Gallery toast danger. Message",
		AccessibleRole::Groupbox,
	);
	assert_eq!(
		danger.accessible_live_region(),
		Some(AccessibleLiveness::Assertive)
	);
}

#[test]
fn components_disclosure_expands_with_keyboard_and_pad_and_reports_it() {
	let g = gallery();
	let d = one(&g, "Gallery disclosure", AccessibleRole::Button);
	assert_eq!(d.accessible_expandable(), Some(true));
	assert_eq!(d.accessible_expanded(), Some(false));
	assert!(find(&g, "Gallery disclosure body").is_empty());
	assert!(reach(&g, "Gallery disclosure"));
	accept(&g);
	assert_eq!(d.accessible_expanded(), Some(true));
	assert_eq!(find(&g, "Gallery disclosure body").len(), 1);
	press(g.window(), SlintKey::Return);
	assert_eq!(d.accessible_expanded(), Some(false));
	assert!(find(&g, "Gallery disclosure body").is_empty());
}

#[test]
fn components_target_option_is_a_radio_that_selects_and_skips_when_unavailable() {
	let g = gallery();
	let a = one(&g, "Gallery target a", AccessibleRole::RadioButton);
	let b = one(&g, "Gallery target b", AccessibleRole::RadioButton);
	let gone = one(&g, "Gallery target gone", AccessibleRole::RadioButton);
	assert_eq!(a.accessible_checkable(), Some(true));
	assert_eq!(a.accessible_checked(), Some(true));
	assert_eq!(b.accessible_checked(), Some(false));
	assert_eq!(gone.accessible_enabled(), Some(false));
	assert!(reach(&g, "Gallery target b"));
	accept(&g);
	assert_eq!(b.accessible_checked(), Some(true));
	assert_eq!(a.accessible_checked(), Some(false));
	gone.invoke_accessible_default_action();
	assert_eq!(
		gone.accessible_checked(),
		Some(false),
		"unavailable stays off"
	);
	for _ in 0..80 {
		dispatch_stroke(g.window(), KeyStroke::plain(Key::Tab));
		assert_ne!(g.global::<Focus>().get_current(), "Gallery target gone");
	}
}

#[test]
fn components_drop_zone_states_are_named_and_it_acts_by_keyboard_and_pad() {
	let g = gallery();
	let idle = one(&g, "Gallery drop idle", AccessibleRole::Button);
	assert_eq!(idle.accessible_enabled(), Some(true));
	let over = one(&g, "Gallery drop over", AccessibleRole::Button);
	assert_eq!(
		over.accessible_description().as_deref(),
		Some("Release to add")
	);
	let wrong = one(&g, "Gallery drop wrong", AccessibleRole::Button);
	assert_eq!(
		wrong.accessible_description().as_deref(),
		Some("This file type is not supported")
	);
	let off = one(&g, "Gallery drop disabled", AccessibleRole::Button);
	assert_eq!(off.accessible_enabled(), Some(false));
	let before = g.get_clicks();
	assert!(reach(&g, "Gallery drop idle"));
	accept(&g);
	assert_eq!(g.get_clicks(), before + 1);
	off.invoke_accessible_default_action();
	assert_eq!(g.get_clicks(), before + 1, "a disabled zone never acts");
	for _ in 0..80 {
		dispatch_stroke(g.window(), KeyStroke::plain(Key::Tab));
		assert_ne!(g.global::<Focus>().get_current(), "Gallery drop disabled");
	}
}

#[test]
fn components_path_field_has_a_name_an_error_line_and_a_choose_button() {
	let g = gallery();
	let field = one(&g, "Gallery path", AccessibleRole::TextInput);
	assert_eq!(field.accessible_enabled(), Some(true));
	let bad = one(&g, "Gallery path error", AccessibleRole::TextInput);
	assert_eq!(
		bad.accessible_description().as_deref(),
		Some("That folder cannot be used")
	);
	let line = find(&g, "That folder cannot be used");
	assert!(
		line.iter()
			.any(|e| e.accessible_live_region() == Some(AccessibleLiveness::Polite)),
		"the error line is a live region"
	);
	assert_eq!(
		one(&g, "Gallery path disabled", AccessibleRole::TextInput).accessible_enabled(),
		Some(false)
	);
	let before = g.get_clicks();
	assert!(reach(&g, "Gallery choose"));
	accept(&g);
	assert_eq!(g.get_clicks(), before + 1, "Choose acts by the pad");
}

#[test]
fn components_long_text_never_leaves_the_window_at_the_smallest_size() {
	let g = gallery();
	let metrics = g.global::<Metrics>();
	let width = metrics.get_size_sidebar_width() + metrics.get_size_tile_width() * 2.0;
	let height = metrics.get_size_tile_height() + metrics.get_size_toolbar_height() * 2.0;
	g.window().set_size(slint::LogicalSize::new(width, height));
	for label in [
		"Gallery long console with a name that is far too long for one chip",
		"Gallery long target with a name that is far too long for the width of the window",
		"Gallery long drop with a title that is far too long for the width of the window",
		"Gallery long disclosure with a title that is far too long for the width of the window",
	] {
		let e = find(&g, label);
		assert_eq!(e.len(), 1, "{label}");
		let x = e[0].absolute_position().x;
		assert!(
			x + e[0].size().width <= width + 0.5,
			"{label}: {x} + {} over {width}",
			e[0].size().width
		);
	}
	let n = one(
		&g,
		"Gallery long notice. A very long message that has to wrap or elide inside the notice instead of running out of it",
		AccessibleRole::Groupbox,
	);
	assert!(n.absolute_position().x + n.size().width <= width + 0.5);
}

#[test]
fn components_every_theme_and_reduced_motion_keep_them_working() {
	let g = gallery();
	for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::HighContrast] {
		g.global::<Palette>().set_mode(mode);
		for label in [
			"Gallery drop idle",
			"Gallery target a",
			"Gallery disclosure",
			"Gallery console",
		] {
			assert!(!find(&g, label).is_empty(), "{label} under {mode:?}");
		}
	}
	g.global::<Motion>().set_reduced(true);
	let d = one(&g, "Gallery disclosure", AccessibleRole::Button);
	d.invoke_accessible_default_action();
	assert_eq!(
		d.accessible_expanded(),
		Some(true),
		"no animation is needed to change state"
	);
	assert_eq!(find(&g, "Gallery disclosure body").len(), 1);
}
