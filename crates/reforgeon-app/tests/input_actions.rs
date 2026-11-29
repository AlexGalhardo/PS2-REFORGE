//! The action set, the keyboard map and the pad map (EPIC-013 TASK-250).

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use reforgeon_app::input::action::{
	Action, Key, KeyStroke, PAD_MAP, PadButton, action_for_button, synthetic_key,
};
use reforgeon_app::input::keyboard::{KEY_MAP, action_for_key, section_for_key};

#[test]
fn every_keyboard_shortcut_maps_to_its_action() {
	let table = [
		(KeyStroke::plain(Key::Up), Action::Up),
		(KeyStroke::plain(Key::Down), Action::Down),
		(KeyStroke::plain(Key::Left), Action::Left),
		(KeyStroke::plain(Key::Right), Action::Right),
		(KeyStroke::plain(Key::Enter), Action::Accept),
		(KeyStroke::plain(Key::Space), Action::Accept),
		(KeyStroke::plain(Key::Escape), Action::Back),
		(KeyStroke::ctrl(Key::Enter), Action::Run),
		(KeyStroke::plain(Key::F5), Action::Build),
		(KeyStroke::plain(Key::F6), Action::RegionNext),
		(KeyStroke::plain(Key::Char('/')), Action::Search),
		(KeyStroke::ctrl(Key::Char('f')), Action::Search),
		(KeyStroke::plain(Key::Char('g')), Action::ToggleView),
		(KeyStroke::ctrl(Key::Tab), Action::SectionNext),
		(KeyStroke::ctrl_shift(Key::Tab), Action::SectionPrev),
		(KeyStroke::ctrl(Key::Backtab), Action::SectionPrev),
		(KeyStroke::plain(Key::PageUp), Action::PageUp),
		(KeyStroke::plain(Key::PageDown), Action::PageDown),
	];
	assert_eq!(table.len(), KEY_MAP.len(), "the table covers the whole map");
	for (stroke, action) in table {
		assert_eq!(action_for_key(stroke), Some(action), "{stroke:?}");
	}
}

#[test]
fn ctrl_one_to_four_jump_to_a_section() {
	for (c, n) in [('1', 0), ('2', 1), ('3', 2), ('4', 3)] {
		assert_eq!(section_for_key(KeyStroke::ctrl(Key::Char(c))), Some(n));
		assert_eq!(action_for_key(KeyStroke::ctrl(Key::Char(c))), None);
	}
	assert_eq!(section_for_key(KeyStroke::ctrl(Key::Char('5'))), None);
	assert_eq!(section_for_key(KeyStroke::plain(Key::Char('1'))), None);
}

#[test]
fn unmapped_keys_map_to_none() {
	for stroke in [
		KeyStroke::plain(Key::Char('x')),
		KeyStroke::plain(Key::Tab),
		KeyStroke::plain(Key::Backtab),
		KeyStroke::ctrl(Key::Char('g')),
		KeyStroke::ctrl(Key::Escape),
		KeyStroke::plain(Key::Char('F')),
		KeyStroke::ctrl_shift(Key::Enter),
	] {
		assert_eq!(action_for_key(stroke), None, "{stroke:?}");
	}
}

#[test]
fn neither_table_has_a_duplicate_source() {
	let strokes: HashSet<_> = KEY_MAP.iter().map(|(s, _)| *s).collect();
	assert_eq!(strokes.len(), KEY_MAP.len());
	let buttons: HashSet<_> = PAD_MAP.iter().map(|(b, _)| *b).collect();
	assert_eq!(buttons.len(), PAD_MAP.len());
}

#[test]
fn the_pad_map_is_the_one_of_the_design() {
	let expected = [
		(PadButton::DpadUp, Action::Up),
		(PadButton::DpadDown, Action::Down),
		(PadButton::DpadLeft, Action::Left),
		(PadButton::DpadRight, Action::Right),
		(PadButton::South, Action::Accept),
		(PadButton::East, Action::Back),
		(PadButton::West, Action::Build),
		(PadButton::North, Action::Search),
		(PadButton::LeftShoulder, Action::SectionPrev),
		(PadButton::RightShoulder, Action::SectionNext),
		(PadButton::LeftTrigger, Action::PageUp),
		(PadButton::RightTrigger, Action::PageDown),
		(PadButton::Select, Action::ToggleView),
		(PadButton::Start, Action::Menu),
	];
	for (button, action) in expected {
		assert_eq!(action_for_button(button), Some(action), "{button:?}");
	}
	for button in [
		PadButton::LeftThumb,
		PadButton::RightThumb,
		PadButton::Guide,
	] {
		assert_eq!(action_for_button(button), None, "{button:?}");
	}
	assert_eq!(PadButton::ALL.len(), 17);
}

/// The gamepad column of "Common input mapping" in docs/design/launcher-models.md, row by row.
#[test]
fn the_pad_map_equals_the_common_input_mapping_of_the_design() {
	let doc = fs::read_to_string(
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/launcher-models.md"),
	)
	.expect("the design document");
	let section = doc
		.split("### Common input mapping")
		.nth(1)
		.expect("the section")
		.split("Gamepad mapping is implemented")
		.next()
		.expect("the table");
	let gamepad = |action: &str| -> String {
		let row = section
			.lines()
			.find(|l| l.starts_with(&format!("| {action} |")))
			.unwrap_or_else(|| unreachable!("a row for {action}"));
		row.split('|')
			.nth(3)
			.expect("gamepad column")
			.trim()
			.to_owned()
	};
	assert_eq!(gamepad("Activate"), "A");
	assert_eq!(action_for_button(PadButton::South), Some(Action::Accept));
	assert_eq!(gamepad("Back or close"), "B");
	assert_eq!(action_for_button(PadButton::East), Some(Action::Back));
	assert_eq!(gamepad("Search"), "Y");
	assert_eq!(action_for_button(PadButton::North), Some(Action::Search));
	assert_eq!(gamepad("Build or rebuild"), "X");
	assert_eq!(action_for_button(PadButton::West), Some(Action::Build));
	assert_eq!(gamepad("Switch section"), "LB / RB");
	assert_eq!(
		action_for_button(PadButton::LeftShoulder),
		Some(Action::SectionPrev)
	);
	assert_eq!(
		action_for_button(PadButton::RightShoulder),
		Some(Action::SectionNext)
	);
	assert!(gamepad("Grid or list").starts_with("View"));
	assert_eq!(
		action_for_button(PadButton::Select),
		Some(Action::ToggleView)
	);
	assert_eq!(gamepad("Move focus"), "D-pad or left stick");
}

#[test]
fn every_action_has_the_synthetic_key_of_the_keyboard() {
	for action in Action::ALL {
		match synthetic_key(action) {
			Some(stroke) => assert_eq!(
				action_for_key(stroke),
				Some(action),
				"{action:?} produces {stroke:?}, which the keyboard map does not read back"
			),
			None => assert_eq!(action, Action::Menu, "only Menu has no key"),
		}
	}
	assert_eq!(
		synthetic_key(Action::Accept),
		Some(KeyStroke::plain(Key::Enter))
	);
	assert_eq!(
		synthetic_key(Action::Back),
		Some(KeyStroke::plain(Key::Escape))
	);
	assert_eq!(
		synthetic_key(Action::Build),
		Some(KeyStroke::plain(Key::F5))
	);
	assert_eq!(
		synthetic_key(Action::RegionNext),
		Some(KeyStroke::plain(Key::F6))
	);
	assert_eq!(
		synthetic_key(Action::Run),
		Some(KeyStroke::ctrl(Key::Enter))
	);
	assert_eq!(
		synthetic_key(Action::Search),
		Some(KeyStroke::plain(Key::Char('/')))
	);
	assert_eq!(
		synthetic_key(Action::ToggleView),
		Some(KeyStroke::plain(Key::Char('g')))
	);
	assert_eq!(
		synthetic_key(Action::SectionNext),
		Some(KeyStroke::ctrl(Key::Tab))
	);
	assert_eq!(
		synthetic_key(Action::SectionPrev),
		Some(KeyStroke::ctrl_shift(Key::Tab))
	);
}

#[test]
fn only_directions_repeat_and_names_are_unique() {
	let names: HashSet<_> = Action::ALL.iter().map(|a| a.name()).collect();
	assert_eq!(names.len(), Action::ALL.len());
	let directions: Vec<_> = Action::ALL.iter().filter(|a| a.is_direction()).collect();
	assert_eq!(directions.len(), 4);
}
