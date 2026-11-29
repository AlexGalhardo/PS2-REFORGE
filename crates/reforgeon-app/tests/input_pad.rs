//! The pad seam, the fake pad and the event-to-action conversion (EPIC-013 TASK-262).

#![allow(
	clippy::assert_is_empty,
	reason = "emptiness checks read best as asserts"
)]

use std::rc::Rc;

use reforgeon_app::input::action::{Action, PAD_MAP, PadButton};
use reforgeon_app::input::pad::{FakePad, Pad, PadAxis, PadEvent, PadInput, PadOutput};
use reforgeon_app::input::repeat::ManualClock;

fn input() -> (Rc<ManualClock>, PadInput<Rc<ManualClock>>) {
	let clock = Rc::new(ManualClock::new());
	(Rc::clone(&clock), PadInput::new(clock))
}

fn button(id: u32, button: PadButton, pressed: bool) -> PadEvent {
	PadEvent::Button {
		id,
		button,
		pressed,
	}
}

fn actions(out: &[PadOutput]) -> Vec<Action> {
	out.iter()
		.filter_map(|o| match o {
			PadOutput::Action(a) => Some(*a),
			_ => None,
		})
		.collect()
}

#[test]
fn the_fake_pad_plays_back_what_was_pushed_in_order_and_then_is_empty() {
	let (mut pad, handle) = FakePad::new();
	assert!(pad.poll().is_empty());
	handle.push(PadEvent::Connected {
		id: 1,
		name: "Fake".into(),
	});
	handle.tap(1, PadButton::South);
	assert_eq!(handle.pending(), 3);
	let events = pad.poll();
	assert_eq!(events.len(), 3);
	assert!(matches!(events[0], PadEvent::Connected { id: 1, .. }));
	assert_eq!(events[1], button(1, PadButton::South, true));
	assert_eq!(events[2], button(1, PadButton::South, false));
	assert!(pad.poll().is_empty());
	// The trait is object safe: the polling thread holds a boxed pad.
	let boxed: Box<dyn Pad + Send> = Box::new(FakePad::new().0);
	drop(boxed);
}

#[test]
fn every_mapped_button_yields_its_action_with_the_pad_marked_as_used() {
	for (b, a) in PAD_MAP {
		let (_, mut conv) = input();
		let out = conv.handle(&button(4, b, true));
		assert_eq!(out.first(), Some(&PadOutput::Used(4)), "{b:?}");
		assert_eq!(actions(&out), vec![a], "{b:?}");
		assert!(
			conv.handle(&button(4, b, false)).is_empty(),
			"release is silent"
		);
	}
	// Thumb clicks and Guide mark use but do nothing.
	for b in [
		PadButton::LeftThumb,
		PadButton::RightThumb,
		PadButton::Guide,
	] {
		let (_, mut conv) = input();
		assert_eq!(conv.handle(&button(4, b, true)), vec![PadOutput::Used(4)]);
	}
}

#[test]
fn a_script_of_events_yields_the_expected_actions_with_timing() {
	let (clock, mut conv) = input();
	let mut log: Vec<(u64, Action)> = Vec::new();
	let mut record = |t: u64, out: Vec<PadOutput>| {
		for a in actions(&out) {
			log.push((t, a));
		}
	};
	record(0, conv.handle(&button(1, PadButton::DpadDown, true)));
	for t in [100, 300, 399] {
		clock.set(t);
		record(t, conv.tick());
	}
	for t in [400, 500, 600] {
		clock.set(t);
		record(t, conv.tick());
	}
	clock.set(650);
	record(650, conv.handle(&button(1, PadButton::DpadDown, false)));
	clock.set(900);
	record(900, conv.tick());
	clock.set(1000);
	record(1000, conv.handle(&button(1, PadButton::South, true)));
	record(1010, conv.handle(&button(1, PadButton::South, false)));
	assert_eq!(
		log,
		vec![
			(0, Action::Down),
			(400, Action::Down),
			(500, Action::Down),
			(600, Action::Down),
			(1000, Action::Accept),
		]
	);
}

#[test]
fn the_left_stick_navigates_like_the_dpad_with_hysteresis() {
	let (clock, mut conv) = input();
	let axis = |axis, value| PadEvent::Axis { id: 2, axis, value };
	assert!(actions(&conv.handle(&axis(PadAxis::LeftX, 0.4))).is_empty());
	let out = conv.handle(&axis(PadAxis::LeftX, 0.6));
	assert_eq!(actions(&out), vec![Action::Right]);
	assert_eq!(
		out[0],
		PadOutput::Used(2),
		"moving the stick marks the pad as used"
	);
	assert!(
		conv.handle(&axis(PadAxis::LeftX, 0.4)).is_empty(),
		"held through 0.4"
	);
	clock.set(450);
	assert_eq!(actions(&conv.tick()), vec![Action::Right], "and it repeats");
	conv.handle(&axis(PadAxis::LeftX, 0.2));
	clock.set(2000);
	assert!(conv.tick().is_empty(), "released below 0.3");
	// Up is positive Y.
	assert_eq!(
		actions(&conv.handle(&axis(PadAxis::LeftY, 0.9))),
		vec![Action::Up]
	);
	// Drift inside the deadzone and the right stick never act.
	let (_, mut quiet) = input();
	assert!(quiet.handle(&axis(PadAxis::LeftX, 0.1)).is_empty());
	assert!(quiet.handle(&axis(PadAxis::RightX, 1.0)).is_empty());
}

#[test]
fn connect_and_disconnect_change_the_device_list_and_produce_no_action() {
	let (clock, mut conv) = input();
	let out = conv.handle(&PadEvent::Connected {
		id: 9,
		name: "Pad".into(),
	});
	assert_eq!(out, vec![PadOutput::Connected(9, "Pad".into())]);
	conv.handle(&button(9, PadButton::DpadLeft, true));
	let out = conv.handle(&PadEvent::Disconnected { id: 9 });
	assert_eq!(out, vec![PadOutput::Disconnected(9)]);
	clock.set(5000);
	assert!(
		conv.tick().is_empty(),
		"a held direction does not repeat after the pad is gone"
	);
}

#[test]
fn reset_forgets_what_is_held() {
	let (clock, mut conv) = input();
	conv.handle(&button(1, PadButton::DpadUp, true));
	conv.reset();
	clock.set(3000);
	assert!(conv.tick().is_empty());
}
