//! The components of the simple build flow (EPIC-030 TASK-603): states, keyboard, pad, names,
//! long text, the smallest window, every theme and reduced motion, on the `Gallery` window.

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod common;

use common::{find, init, one, press};
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole, ElementHandle};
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

/// The kind of every drawn icon inside `item`, in tree order. An icon carries the name of its
/// kind as its accessible id (not announced), because a headless test cannot see the shape.
fn icons(item: &ElementHandle) -> Vec<String> {
	item.query_descendants()
		.match_type_name("Icon")
		.find_all()
		.iter()
		.map(|i| {
			assert_eq!(
				i.accessible_role(),
				Some(AccessibleRole::None),
				"an icon is decorative"
			);
			assert!((i.size().width - 16.0).abs() < 0.01 && (i.size().height - 16.0).abs() < 0.01);
			i.accessible_id()
				.map_or_else(String::new, |s| s.to_string())
		})
		.collect()
}

fn texts_in(item: &ElementHandle) -> usize {
	item.query_descendants()
		.match_type_name("Text")
		.find_all()
		.len()
}

#[test]
fn components_every_new_icon_kind_exists_and_is_decorative() {
	let g = gallery();
	let all: Vec<String> = ElementHandle::find_by_element_type_name(&g, "Icon")
		.map(|i| {
			i.accessible_id()
				.map_or_else(String::new, |s| s.to_string())
		})
		.collect();
	for kind in [
		"home",
		"details",
		"console",
		"download",
		"check",
		"cross",
		"info",
		"warning",
		"running",
		"waiting",
		"radio-on",
		"radio-off",
		"chevron-right",
		"chevron-down",
		"chevron-left",
	] {
		assert!(all.iter().any(|k| k == kind), "no icon of kind {kind}");
	}
	for i in ElementHandle::find_by_element_type_name(&g, "Icon") {
		assert_eq!(i.accessible_role(), Some(AccessibleRole::None));
	}
}

#[test]
fn components_large_button_uses_the_large_control_height_and_padding() {
	let g = gallery();
	let large = one(&g, "Gallery large", AccessibleRole::Button);
	let normal = one(&g, "Gallery primary", AccessibleRole::Button);
	let metrics = g.global::<Metrics>();
	assert!((large.size().height - metrics.get_size_control_height_lg()).abs() < 0.01);
	assert!((normal.size().height - metrics.get_size_control_height()).abs() < 0.01);
	// The large button has `space-6` on each side of its text, the normal one `space-3`: with the
	// room they need, the difference in extra width is two times the step between them.
	let room = |label: &str| {
		let b = one(&g, label, AccessibleRole::Button);
		let t = b
			.query_descendants()
			.match_type_name("Text")
			.find_first()
			.expect("label");
		b.size().width - t.size().width
	};
	let extra = room("Gallery large fit") - room("Gallery normal fit");
	let want = (metrics.get_space_6() - metrics.get_space_3()) * 2.0;
	assert!((extra - want).abs() < 0.5, "{extra} against {want}");
}

#[test]
fn components_console_badge_has_two_sizes_a_drawn_glyph_and_always_the_full_name() {
	let g = gallery();
	let ps2: Vec<ElementHandle> = find(&g, "PlayStation 2")
		.into_iter()
		.filter(|e| e.accessible_role() == Some(AccessibleRole::Text))
		.collect();
	// The badge of the tile and of the row, then the two of the gallery (md, sm), in tree order.
	assert_eq!(ps2.len(), 4);
	let md = &ps2[2];
	let sm = &ps2[3];
	assert!(
		md.size().width > sm.size().width,
		"md shows the full name, sm the short one"
	);
	assert_eq!(icons(md), vec!["console"]);
	assert_eq!(icons(sm), vec!["console"]);
	let psp = find(&g, "PlayStation Portable");
	assert!(psp.len() >= 2, "both sizes are read as the full name");
}

#[test]
fn components_notice_names_its_kind_with_an_icon_and_announces_politely_but_danger_loudly() {
	let g = gallery();
	for (kind, icon, live) in [
		("info", "info", AccessibleLiveness::Polite),
		("success", "check", AccessibleLiveness::Polite),
		("warning", "warning", AccessibleLiveness::Polite),
		("danger", "cross", AccessibleLiveness::Assertive),
	] {
		let n = one(
			&g,
			&format!("Gallery notice {kind}. Message"),
			AccessibleRole::Text,
		);
		assert_eq!(n.accessible_live_region(), Some(live), "{kind}");
		assert_eq!(icons(&n), vec![icon], "{kind}");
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
fn components_disclosure_expands_with_keyboard_and_pad_reports_it_and_draws_a_chevron() {
	let g = gallery();
	let d = one(&g, "Gallery disclosure", AccessibleRole::Button);
	assert_eq!(d.accessible_expandable(), Some(true));
	assert_eq!(d.accessible_expanded(), Some(false));
	assert_eq!(icons(&d), vec!["chevron-right"]);
	assert!(find(&g, "Gallery disclosure body").is_empty());
	assert!(reach(&g, "Gallery disclosure"));
	accept(&g);
	assert_eq!(d.accessible_expanded(), Some(true));
	assert_eq!(icons(&d), vec!["chevron-down"]);
	assert_eq!(g.get_toggles(), 1, "toggled fired once");
	assert_eq!(find(&g, "Gallery disclosure body").len(), 1);
	press(g.window(), SlintKey::Return);
	assert_eq!(d.accessible_expanded(), Some(false));
	assert_eq!(g.get_toggles(), 2, "and once more");
	assert!(find(&g, "Gallery disclosure body").is_empty());
}

#[test]
fn components_disclosure_disabled_never_toggles_and_is_skipped() {
	let g = gallery();
	let off = one(&g, "Gallery disabled disclosure", AccessibleRole::Button);
	assert_eq!(off.accessible_enabled(), Some(false));
	let before = g.get_toggles();
	off.invoke_accessible_default_action();
	assert_eq!(off.accessible_expanded(), Some(false));
	assert_eq!(g.get_toggles(), before);
	for _ in 0..80 {
		dispatch_stroke(g.window(), KeyStroke::plain(Key::Tab));
		assert_ne!(
			g.global::<Focus>().get_current(),
			"Gallery disabled disclosure"
		);
	}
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
	assert_eq!(icons(&a), vec!["radio-on"]);
	assert_eq!(icons(&b), vec!["radio-off"]);
	assert_eq!(icons(&gone), vec!["radio-off"]);
	assert_eq!(
		gone.accessible_description().as_deref(),
		Some("Not available yet"),
		"when it is not available the description is the detail"
	);
	assert!(a.accessible_description().is_none_or(|d| d.is_empty()));
	assert!(reach(&g, "Gallery target b"));
	accept(&g);
	assert_eq!(b.accessible_checked(), Some(true));
	assert_eq!(a.accessible_checked(), Some(false));
	assert_eq!(icons(&b), vec!["radio-on"]);
	assert_eq!(icons(&a), vec!["radio-off"]);
	gone.invoke_accessible_default_action();
	assert_ne!(
		g.get_target(),
		3,
		"picked never fires for an unavailable option"
	);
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
fn components_drop_zone_states_show_their_icon_and_texts_and_it_acts_by_keyboard_and_pad() {
	let g = gallery();
	let idle = one(&g, "Gallery drop idle", AccessibleRole::Button);
	assert_eq!(idle.accessible_enabled(), Some(true));
	assert_eq!(icons(&idle), vec!["download"]);
	assert_eq!(texts_in(&idle), 3, "title, sub line and hint");
	assert_eq!(
		idle.accessible_live_region(),
		Some(AccessibleLiveness::Off),
		"a quiet zone is not a live region"
	);
	let over = one(&g, "Gallery drop over", AccessibleRole::Button);
	assert_eq!(
		over.accessible_description().as_deref(),
		Some("Release to add")
	);
	assert_eq!(
		texts_in(&over),
		1,
		"drag over shows the one sentence, no sub line and no hint"
	);
	assert_eq!(
		over.accessible_live_region(),
		Some(AccessibleLiveness::Polite)
	);
	let wrong = one(&g, "Gallery drop wrong", AccessibleRole::Button);
	assert_eq!(
		wrong.accessible_description().as_deref(),
		Some("This file type is not supported")
	);
	assert_eq!(icons(&wrong), vec!["cross"]);
	assert_eq!(texts_in(&wrong), 2, "the two sentences");
	assert_eq!(
		wrong.accessible_live_region(),
		Some(AccessibleLiveness::Polite)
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
fn components_path_field_has_a_name_a_state_an_error_line_and_a_choose_button() {
	let g = gallery();
	let field = one(&g, "Gallery path", AccessibleRole::TextInput);
	assert_eq!(field.accessible_enabled(), Some(true));
	assert_eq!(
		field.accessible_placeholder_text().as_deref(),
		Some("No folder chosen yet")
	);
	let filled = one(&g, "Gallery path filled", AccessibleRole::TextInput);
	assert_eq!(filled.accessible_value().as_deref(), Some("Gallery folder"));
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
	let errors: Vec<String> = ElementHandle::find_by_element_type_name(&g, "PathField")
		.flat_map(|f| icons(&f))
		.collect();
	assert_eq!(
		errors,
		vec!["cross"],
		"only the field in error draws the cross"
	);
	let off = one(&g, "Gallery path disabled", AccessibleRole::TextInput);
	assert_eq!(off.accessible_enabled(), Some(false));
	let choose = find(&g, "Choose folder");
	assert_eq!(choose.len(), 5, "one Choose folder button in each field");
	assert!(
		find(&g, "Gallery stale message").is_empty(),
		"a message is shown only in the error state"
	);
	assert_eq!(
		choose
			.iter()
			.filter(|b| b.accessible_enabled() == Some(false))
			.count(),
		1,
		"the disabled field has a disabled button"
	);
	let before = g.get_clicks();
	assert!(reach(&g, "Choose folder"));
	accept(&g);
	assert_eq!(g.get_clicks(), before + 1, "Choose acts by the pad");
}

#[test]
fn components_path_field_reports_accepted_on_enter() {
	let g = gallery();
	assert!(reach(&g, "Gallery path"));
	press(g.window(), SlintKey::Return);
	assert_eq!(g.get_accepts(), 1, "Enter accepts the path");
}

#[test]
fn components_long_text_never_leaves_the_window_at_the_smallest_size() {
	let g = gallery();
	let metrics = g.global::<Metrics>();
	let width = metrics.get_size_sidebar_width() + metrics.get_size_tile_width() * 2.0;
	let height = metrics.get_size_tile_height() + metrics.get_size_toolbar_height() * 2.0;
	g.window().set_size(slint::LogicalSize::new(width, height));
	for label in [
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
		AccessibleRole::Text,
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
			"PlayStation 2",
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
