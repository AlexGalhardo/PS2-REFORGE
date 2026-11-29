//! Key repeat and stick thresholds over an injected clock (EPIC-013 TASK-251).

#![allow(
	clippy::assert_is_empty,
	reason = "emptiness checks read best as asserts"
)]

use std::rc::Rc;

use reforgeon_app::input::action::Action;
use reforgeon_app::input::repeat::{
	INITIAL_DELAY_MS, ManualClock, REPEAT_INTERVAL_MS, Repeater, STICK_DEADZONE, STICK_PRESS,
	STICK_RELEASE, StickChange, StickState,
};

fn repeater() -> (Rc<ManualClock>, Repeater<Rc<ManualClock>>) {
	let clock = Rc::new(ManualClock::new());
	(Rc::clone(&clock), Repeater::new(clock))
}

#[test]
fn the_constants_are_the_ones_of_the_plan() {
	assert_eq!(INITIAL_DELAY_MS, 400);
	assert_eq!(REPEAT_INTERVAL_MS, 100);
	assert!((STICK_DEADZONE - 0.15).abs() < f32::EPSILON);
	assert!((STICK_PRESS - 0.5).abs() < f32::EPSILON);
	assert!((STICK_RELEASE - 0.3).abs() < f32::EPSILON);
}

#[test]
fn a_held_direction_fires_once_then_repeats_after_400_ms_every_100_ms() {
	let (clock, mut r) = repeater();
	assert_eq!(r.press(Action::Down), vec![Action::Down], "fires at once");
	// (time since the press in ms, repeats expected at that time)
	let table = [
		(0, 0),
		(100, 0),
		(399, 0),
		(400, 1),
		(450, 0),
		(500, 1),
		(599, 0),
		(600, 1),
		(700, 1),
	];
	let mut at = 0;
	for (time, expected) in table {
		clock.advance(time - at);
		at = time;
		assert_eq!(r.tick().len(), expected, "at {time} ms");
	}
}

#[test]
fn releasing_stops_the_repeat_and_a_new_direction_replaces_the_old() {
	let (clock, mut r) = repeater();
	r.press(Action::Left);
	clock.advance(450);
	assert_eq!(r.tick(), vec![Action::Left]);
	r.release(Action::Right);
	assert_eq!(
		r.held(),
		Some(Action::Left),
		"another button changes nothing"
	);
	r.release(Action::Left);
	assert_eq!(r.held(), None);
	clock.advance(1000);
	assert!(r.tick().is_empty());

	r.press(Action::Left);
	clock.advance(100);
	assert_eq!(r.press(Action::Up), vec![Action::Up]);
	clock.advance(399);
	assert!(
		r.tick().is_empty(),
		"the delay restarts with the new direction"
	);
	clock.advance(1);
	assert_eq!(r.tick(), vec![Action::Up]);
}

#[test]
fn only_directions_repeat() {
	let (clock, mut r) = repeater();
	assert_eq!(r.press(Action::Accept), vec![Action::Accept]);
	assert_eq!(r.held(), None);
	clock.advance(2000);
	assert!(r.tick().is_empty());
}

#[test]
fn a_long_stall_yields_a_bounded_burst_and_restarts_the_interval() {
	let (clock, mut r) = repeater();
	r.press(Action::Right);
	clock.advance(10_000);
	assert_eq!(r.tick().len(), 5);
	assert!(r.tick().is_empty());
	clock.advance(99);
	assert!(r.tick().is_empty());
	clock.advance(1);
	assert_eq!(r.tick().len(), 1);
}

#[test]
fn clearing_forgets_the_held_direction() {
	let (clock, mut r) = repeater();
	r.press(Action::Up);
	r.clear();
	clock.advance(1000);
	assert!(r.tick().is_empty());
}

#[test]
fn a_stick_triggers_above_half_and_not_at_0_4() {
	let mut s = StickState::new();
	assert!(s.update(0.4, 0.0).is_empty(), "0.4 does not trigger");
	assert_eq!(
		s.update(0.6, 0.0),
		vec![StickChange::Pressed(Action::Right)]
	);
	assert_eq!(s.direction(), Some(Action::Right));
}

#[test]
fn hysteresis_holds_between_0_3_and_0_5_and_releases_below_0_3() {
	let mut s = StickState::new();
	s.update(0.7, 0.0);
	assert!(s.update(0.45, 0.0).is_empty(), "still held at 0.45");
	assert!(s.update(0.31, 0.0).is_empty(), "still held at 0.31");
	assert_eq!(
		s.update(0.29, 0.0),
		vec![StickChange::Released(Action::Right)]
	);
	assert!(
		s.update(0.45, 0.0).is_empty(),
		"back at 0.45 it is not pressed again"
	);
	assert_eq!(
		s.update(0.5, 0.0),
		vec![StickChange::Pressed(Action::Right)]
	);
}

#[test]
fn the_deadzone_is_applied_before_the_thresholds() {
	let mut s = StickState::new();
	assert!(s.update(0.14, 0.14).is_empty());
	s.update(0.9, 0.0);
	// 0.29 is above the deadzone and below the release threshold: released.
	assert_eq!(
		s.update(0.29, 0.0),
		vec![StickChange::Released(Action::Right)]
	);
	// Inside the deadzone it is centred whatever the other axis says.
	assert!(s.update(0.1, 0.1).is_empty());
}

#[test]
fn up_is_positive_y_and_the_four_directions_work() {
	for (x, y, d) in [
		(0.0, 0.8, Action::Up),
		(0.0, -0.8, Action::Down),
		(-0.8, 0.0, Action::Left),
		(0.8, 0.0, Action::Right),
	] {
		let mut s = StickState::new();
		assert_eq!(s.update(x, y), vec![StickChange::Pressed(d)], "{d:?}");
		assert_eq!(s.update(0.0, 0.0), vec![StickChange::Released(d)]);
	}
}

#[test]
fn a_diagonal_picks_the_stronger_axis_and_switches_when_the_other_one_wins() {
	let mut s = StickState::new();
	assert_eq!(
		s.update(0.7, 0.6),
		vec![StickChange::Pressed(Action::Right)]
	);
	assert!(
		s.update(0.7, 0.55).is_empty(),
		"stays on Right while it is the stronger"
	);
	assert_eq!(
		s.update(0.3, 0.9),
		vec![
			StickChange::Released(Action::Right),
			StickChange::Pressed(Action::Up)
		]
	);
}
