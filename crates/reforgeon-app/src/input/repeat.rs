//! Key repeat and stick handling as pure functions over an injected clock (EPIC-013 D-5), so
//! tests need no sleeping.

use std::cell::Cell;
use std::rc::Rc;

use super::action::Action;

/// A held direction repeats after this long.
pub const INITIAL_DELAY_MS: u64 = 400;
/// Then it repeats at this interval.
pub const REPEAT_INTERVAL_MS: u64 = 100;
/// A stick below this value counts as centred (applied before the thresholds).
pub const STICK_DEADZONE: f32 = 0.15;
/// A stick counts as a direction from this value.
pub const STICK_PRESS: f32 = 0.5;
/// And stops counting below this value (hysteresis).
pub const STICK_RELEASE: f32 = 0.3;
/// One tick yields at most this many repeats; a longer stall restarts the interval.
const MAX_CATCH_UP: usize = 5;

/// Milliseconds from an arbitrary start.
pub trait Clock {
	fn now_ms(&self) -> u64;
}

/// A clock that only moves when told to, for tests and for the pad flow tests.
#[derive(Debug, Default)]
pub struct ManualClock(Cell<u64>);

impl ManualClock {
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	pub fn advance(&self, ms: u64) {
		self.0.set(self.0.get() + ms);
	}

	pub fn set(&self, ms: u64) {
		self.0.set(ms);
	}
}

impl Clock for ManualClock {
	fn now_ms(&self) -> u64 {
		self.0.get()
	}
}

impl Clock for Box<dyn Clock> {
	fn now_ms(&self) -> u64 {
		(**self).now_ms()
	}
}

impl<C: Clock + ?Sized> Clock for Rc<C> {
	fn now_ms(&self) -> u64 {
		(**self).now_ms()
	}
}

/// The real clock: milliseconds since it was created.
#[derive(Debug, Clone, Copy)]
pub struct SystemClock(std::time::Instant);

impl SystemClock {
	#[must_use]
	pub fn new() -> Self {
		Self(std::time::Instant::now())
	}
}

impl Default for SystemClock {
	fn default() -> Self {
		Self::new()
	}
}

impl Clock for SystemClock {
	fn now_ms(&self) -> u64 {
		u64::try_from(self.0.elapsed().as_millis()).unwrap_or(u64::MAX)
	}
}

/// Repeats the one direction that is held.
#[derive(Debug)]
pub struct Repeater<C: Clock> {
	clock: C,
	held: Option<(Action, u64)>,
}

impl<C: Clock> Repeater<C> {
	pub fn new(clock: C) -> Self {
		Self { clock, held: None }
	}

	/// A button went down. The action fires at once; a direction then starts to repeat.
	pub fn press(&mut self, action: Action) -> Vec<Action> {
		if action.is_direction() {
			self.held = Some((action, self.clock.now_ms() + INITIAL_DELAY_MS));
		}
		vec![action]
	}

	/// A button went up; releasing the held direction stops the repeat.
	pub fn release(&mut self, action: Action) {
		if self.held.is_some_and(|(a, _)| a == action) {
			self.held = None;
		}
	}

	/// The repeats that are due now.
	pub fn tick(&mut self) -> Vec<Action> {
		let now = self.clock.now_ms();
		let Some((action, mut due)) = self.held else {
			return Vec::new();
		};
		let mut out = Vec::new();
		while due <= now && out.len() < MAX_CATCH_UP {
			out.push(action);
			due += REPEAT_INTERVAL_MS;
		}
		if due <= now {
			due = now + REPEAT_INTERVAL_MS;
		}
		self.held = Some((action, due));
		out
	}

	/// The direction that is held, if any.
	#[must_use]
	pub fn held(&self) -> Option<Action> {
		self.held.map(|(a, _)| a)
	}

	/// Forgets the held direction (the window lost focus, the device went away).
	pub fn clear(&mut self) {
		self.held = None;
	}
}

/// What a stick did between two readings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StickChange {
	Pressed(Action),
	Released(Action),
}

/// Turns the two axes of a stick into direction presses with hysteresis. Positive Y is up.
#[derive(Debug, Default)]
pub struct StickState {
	direction: Option<Action>,
}

fn deadzone(v: f32) -> f32 {
	if v.abs() < STICK_DEADZONE { 0.0 } else { v }
}

impl StickState {
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// The direction the stick is held in.
	#[must_use]
	pub fn direction(&self) -> Option<Action> {
		self.direction
	}

	/// The value of the stick along `action`, positive when it points that way.
	fn along(action: Action, x: f32, y: f32) -> f32 {
		match action {
			Action::Right => x,
			Action::Left => -x,
			Action::Up => y,
			_ => -y,
		}
	}

	pub fn update(&mut self, x: f32, y: f32) -> Vec<StickChange> {
		let (x, y) = (deadzone(x), deadzone(y));
		let strongest = if x.abs() >= y.abs() {
			(
				if x >= 0.0 {
					Action::Right
				} else {
					Action::Left
				},
				x.abs(),
			)
		} else {
			(if y >= 0.0 { Action::Up } else { Action::Down }, y.abs())
		};
		let mut out = Vec::new();
		if let Some(held) = self.direction {
			let still = Self::along(held, x, y);
			let switches = strongest.0 != held && strongest.1 >= STICK_PRESS && strongest.1 > still;
			if still >= STICK_RELEASE && !switches {
				return out;
			}
			self.direction = None;
			out.push(StickChange::Released(held));
		}
		if strongest.1 >= STICK_PRESS {
			self.direction = Some(strongest.0);
			out.push(StickChange::Pressed(strongest.0));
		}
		out
	}
}
