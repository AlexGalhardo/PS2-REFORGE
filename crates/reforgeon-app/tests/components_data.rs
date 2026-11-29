//! Components of part 2 in every state, and the dialog focus contract (EPIC-008 TASK-214).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design; emptiness checks read best as asserts"
)]

mod common;

use common::{find, init, one, press, settle};
use i_slint_backend_testing::AccessibleRole;
use reforgeon_app::ui::{Focus, Gallery, LogLine, StageRow};
use slint::platform::Key;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

fn stage(number: i32, name: &str, status: &str, tone: i32) -> StageRow {
	StageRow {
		number,
		name: SharedString::from(name),
		status: SharedString::from(status),
		glyph: SharedString::from("-"),
		tone,
		duration: SharedString::default(),
	}
}

#[test]
fn tiles_and_rows_carry_title_serial_state_and_selection() {
	init();
	let gallery = Gallery::new().expect("gallery");
	let items = find(&gallery, "Sample Game SLUS-00000, Built");
	let roles: Vec<_> = items
		.iter()
		.filter_map(i_slint_backend_testing::ElementHandle::accessible_role)
		.collect();
	assert_eq!(roles.len(), 3, "two tiles and one row of the sample game");
	assert!(roles.iter().all(|r| *r == AccessibleRole::ListItem));
	let selected: Vec<_> = items
		.iter()
		.map(|e| e.accessible_item_selected() == Some(true))
		.collect();
	assert_eq!(selected.iter().filter(|s| **s).count(), 1);
	let missing = find(&gallery, "Missing Game SLUS-00001, Imported");
	assert_eq!(missing.len(), 2);
	assert_eq!(
		missing
			.iter()
			.filter(|e| e.accessible_item_selected() == Some(true))
			.count(),
		1
	);
	let disabled = items
		.iter()
		.filter(|e| e.accessible_enabled() == Some(false))
		.count();
	assert_eq!(disabled, 1, "the disabled tile");
}

#[test]
fn stage_list_log_view_toast_and_prompt_render_their_data() {
	init();
	let gallery = Gallery::new().expect("gallery");
	assert_eq!(
		find(&gallery, "No log lines yet").len(),
		0,
		"text elements are not exposed"
	);
	gallery.set_stages(ModelRc::new(VecModel::from(vec![
		stage(1, "analyse", "ok", 2),
		stage(2, "lift", "failed", 3),
		stage(3, "emit", "pending", 0),
	])));
	gallery.set_lines(ModelRc::new(VecModel::from(vec![LogLine {
		text: SharedString::from("hello"),
		level: 0,
	}])));
	one(&gallery, "Build stages", AccessibleRole::List);
	assert_eq!(find(&gallery, "1 analyse: ok").len(), 1);
	assert_eq!(find(&gallery, "2 lift: failed").len(), 1);
	assert_eq!(find(&gallery, "3 emit: pending").len(), 1);
	one(&gallery, "Job log", AccessibleRole::List);
	assert_eq!(find(&gallery, "Esc Back").len(), 1);
	assert_eq!(find(&gallery, "Gallery toast info. Message").len(), 1);
	assert_eq!(find(&gallery, "Gallery toast danger. Message").len(), 1);
	assert_eq!(find(&gallery, "Dismiss").len(), 2);
}

#[test]
fn the_dialog_keeps_focus_inside_and_returns_it_to_the_opener() {
	init();
	let gallery = Gallery::new().expect("gallery");
	gallery.show().expect("show");
	let window = gallery.window();
	let focus = gallery.global::<Focus>();
	assert!(find(&gallery, "Gallery dialog").is_empty());

	one(&gallery, "Gallery open dialog", AccessibleRole::Button).invoke_accessible_default_action();
	settle();
	assert!(gallery.get_dialog_open());
	one(&gallery, "Gallery dialog", AccessibleRole::Groupbox);
	assert_eq!(
		focus.get_current(),
		"Gallery dialog cancel",
		"initial focus"
	);

	for _ in 0..4 {
		press(window, Key::Tab);
		let now = focus.get_current().to_string();
		assert!(
			now == "Gallery dialog confirm" || now == "Gallery dialog cancel",
			"focus left the dialog: {now}"
		);
	}

	press(window, Key::Escape);
	settle();
	assert!(!gallery.get_dialog_open(), "Escape closes the dialog");
	assert_eq!(
		focus.get_current(),
		"Gallery open dialog",
		"focus returns to the opener"
	);
}
