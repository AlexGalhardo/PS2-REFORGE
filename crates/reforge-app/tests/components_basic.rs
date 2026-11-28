//! Components of part 1 in every state: found by accessible name and role (EPIC-008 TASK-213).

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod common;

use common::{find, init, one, press};
use i_slint_backend_testing::AccessibleRole;
use reforge_app::ui::{Focus, Gallery, Palette, ThemeMode};
use slint::ComponentHandle;
use slint::platform::Key;

#[test]
fn buttons_have_name_role_state_and_act() {
	init();
	let gallery = Gallery::new().expect("gallery");
	for label in [
		"Gallery primary",
		"Gallery secondary",
		"Gallery ghost",
		"Gallery danger",
	] {
		let b = one(&gallery, label, AccessibleRole::Button);
		assert_eq!(b.accessible_enabled(), Some(true), "{label}");
	}
	let disabled = one(&gallery, "Gallery disabled", AccessibleRole::Button);
	assert_eq!(disabled.accessible_enabled(), Some(false));
	one(&gallery, "Gallery primary", AccessibleRole::Button).invoke_accessible_default_action();
	one(&gallery, "Gallery danger", AccessibleRole::Button).invoke_accessible_default_action();
	disabled.invoke_accessible_default_action();
	assert_eq!(gallery.get_clicks(), 2, "a disabled button never clicks");
}

#[test]
fn toggles_report_checked_and_switch() {
	init();
	let gallery = Gallery::new().expect("gallery");
	let off = one(&gallery, "Gallery toggle off", AccessibleRole::Switch);
	let on = one(&gallery, "Gallery toggle on", AccessibleRole::Switch);
	let disabled = one(&gallery, "Gallery toggle disabled", AccessibleRole::Switch);
	assert_eq!(off.accessible_checked(), Some(false));
	assert_eq!(on.accessible_checked(), Some(true));
	assert_eq!(disabled.accessible_enabled(), Some(false));
	off.invoke_accessible_default_action();
	assert_eq!(off.accessible_checked(), Some(true));
	disabled.invoke_accessible_default_action();
	assert_eq!(disabled.accessible_checked(), Some(false));
}

#[test]
fn tags_badges_nav_tabs_search_and_progress_are_named() {
	init();
	let gallery = Gallery::new().expect("gallery");
	for tag in ["neutral", "info", "success", "warning", "danger"] {
		one(&gallery, tag, AccessibleRole::Text);
	}
	let names = [
		"C0 Unknown",
		"C1 Disc identified",
		"C2 Executable analysed",
		"C3 Recompiled",
		"C4 Boots",
		"C5 Menus work",
		"C6 Gameplay started",
		"C7 Gameplay stable",
		"C8 Campaign completed",
		"C9 Full compatibility",
	];
	for (i, name) in names.iter().enumerate() {
		let found = find(&gallery, name);
		let want = if i == 3 || i == 9 { 2 } else { 1 };
		assert_eq!(found.len(), want, "{name}");
	}
	let nav = one(&gallery, "Gallery nav selected", AccessibleRole::Tab);
	assert_eq!(nav.accessible_item_selected(), Some(true));
	assert_eq!(
		one(&gallery, "Gallery nav", AccessibleRole::Tab).accessible_item_selected(),
		Some(false)
	);
	assert_eq!(
		one(&gallery, "Gallery nav disabled", AccessibleRole::Tab).accessible_enabled(),
		Some(false)
	);
	assert_eq!(
		one(&gallery, "Gallery tab selected", AccessibleRole::Tab).accessible_item_selected(),
		Some(true)
	);
	let search = one(&gallery, "Gallery search", AccessibleRole::TextInput);
	assert_eq!(
		search.accessible_placeholder_text().as_deref(),
		Some("Gallery search")
	);
	assert_eq!(
		one(
			&gallery,
			"Gallery search disabled",
			AccessibleRole::TextInput
		)
		.accessible_enabled(),
		Some(false)
	);
	assert_eq!(find(&gallery, "Progress").len(), 1);
	assert_eq!(find(&gallery, "Working").len(), 1);
}

#[test]
fn tab_visits_enabled_controls_only_and_reports_focus() {
	init();
	let gallery = Gallery::new().expect("gallery");
	gallery.show().expect("show");
	let window = gallery.window();
	let focus = gallery.global::<Focus>();
	let mut seen: Vec<String> = Vec::new();
	for _ in 0..40 {
		press(window, Key::Tab);
		let now = focus.get_current().to_string();
		if seen.first() == Some(&now) {
			break;
		}
		seen.push(now);
	}
	for wanted in [
		"Gallery primary",
		"Gallery toggle off",
		"Gallery tab selected",
	] {
		assert!(
			seen.iter().any(|s| s == wanted),
			"{wanted} not reached: {seen:?}"
		);
	}
	for disabled in [
		"Gallery disabled",
		"Gallery toggle disabled",
		"Gallery nav disabled",
		"Gallery tab disabled",
	] {
		assert!(
			!seen.iter().any(|s| s == disabled),
			"{disabled} took focus: {seen:?}"
		);
	}
}

#[test]
fn keyboard_activates_the_focused_button() {
	init();
	let gallery = Gallery::new().expect("gallery");
	gallery.show().expect("show");
	let window = gallery.window();
	press(window, Key::Tab);
	assert_eq!(gallery.global::<Focus>().get_current(), "Gallery primary");
	press(window, Key::Return);
	assert_eq!(gallery.get_clicks(), 1);
}

#[test]
fn all_three_palette_modes_resolve_distinct_colours() {
	init();
	let gallery = Gallery::new().expect("gallery");
	let palette = gallery.global::<Palette>();
	palette.set_mode(ThemeMode::Light);
	let light = palette.get_bg_base();
	palette.set_mode(ThemeMode::Dark);
	let dark = palette.get_bg_base();
	palette.set_mode(ThemeMode::HighContrast);
	let high = palette.get_bg_base();
	assert_ne!(light, dark);
	assert_ne!(dark, high);
	assert_ne!(light, high);
}
