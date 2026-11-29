//! The gamepad seam (EPIC-013 D-9, D-16): a `Pad` trait that produces plain events, a fake
//! pad for tests, and the conversion of pad events into launcher actions. No gamepad crate is
//! used here; the real adapter is a second implementation of the same trait (TASK-263).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use super::action::{Action, PadButton, action_for_button};
use super::device::PadId;
use super::repeat::{Clock, Repeater, StickChange, StickState};

/// An axis of the sticks. Positive Y is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PadAxis {
	LeftX,
	LeftY,
	RightX,
	RightY,
}

/// What a pad reports. Plain values only: the polling thread sends these to the UI thread.
#[derive(Debug, Clone, PartialEq)]
pub enum PadEvent {
	Connected {
		id: PadId,
		/// The name the controller reports. Used in memory for the optional prompt guess and
		/// never logged or stored.
		name: String,
	},
	Disconnected {
		id: PadId,
	},
	Button {
		id: PadId,
		button: PadButton,
		pressed: bool,
	},
	Axis {
		id: PadId,
		axis: PadAxis,
		value: f32,
	},
}

/// A source of pad events. `poll` returns what happened since the last call and never blocks.
pub trait Pad {
	fn poll(&mut self) -> Vec<PadEvent>;
}

/// A pad that plays back the events a test pushes through its handle.
#[derive(Debug, Default)]
pub struct FakePad {
	queue: Arc<Mutex<VecDeque<PadEvent>>>,
}

/// The test side of a [`FakePad`]; cloneable and `Send`.
#[derive(Debug, Clone, Default)]
pub struct FakePadHandle {
	queue: Arc<Mutex<VecDeque<PadEvent>>>,
}

impl FakePad {
	/// A pad and the handle that feeds it.
	#[must_use]
	pub fn new() -> (Self, FakePadHandle) {
		let queue = Arc::new(Mutex::new(VecDeque::new()));
		(
			Self {
				queue: Arc::clone(&queue),
			},
			FakePadHandle { queue },
		)
	}
}

impl FakePadHandle {
	pub fn push(&self, event: PadEvent) {
		self.queue
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.push_back(event);
	}

	/// Presses and releases a button.
	pub fn tap(&self, id: PadId, button: PadButton) {
		self.push(PadEvent::Button {
			id,
			button,
			pressed: true,
		});
		self.push(PadEvent::Button {
			id,
			button,
			pressed: false,
		});
	}

	/// Events waiting to be polled.
	#[must_use]
	pub fn pending(&self) -> usize {
		self.queue
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.len()
	}
}

impl Pad for FakePad {
	fn poll(&mut self) -> Vec<PadEvent> {
		self.queue
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.drain(..)
			.collect()
	}
}

/// What the conversion tells the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PadOutput {
	/// Do this (a key press of the keyboard map is sent for it).
	Action(Action),
	/// A controller of this id was used: the prompts follow it.
	Used(PadId),
	/// The list of controllers changed. These never produce an action and never move the focus.
	Connected(PadId, String),
	Disconnected(PadId),
}

/// Turns pad events into actions, with repeat for held directions and thresholds for the left
/// stick.
#[derive(Debug)]
pub struct PadInput<C: Clock> {
	repeater: Repeater<C>,
	stick: StickState,
	stick_xy: (f32, f32),
}

impl<C: Clock> PadInput<C> {
	pub fn new(clock: C) -> Self {
		Self {
			repeater: Repeater::new(clock),
			stick: StickState::new(),
			stick_xy: (0.0, 0.0),
		}
	}

	fn press(&mut self, id: PadId, action: Action, out: &mut Vec<PadOutput>) {
		out.push(PadOutput::Used(id));
		out.extend(
			self.repeater
				.press(action)
				.into_iter()
				.map(PadOutput::Action),
		);
	}

	/// Handles one event.
	pub fn handle(&mut self, event: &PadEvent) -> Vec<PadOutput> {
		let mut out = Vec::new();
		match event {
			PadEvent::Connected { id, name } => out.push(PadOutput::Connected(*id, name.clone())),
			PadEvent::Disconnected { id } => {
				// Nothing is held any more.
				self.repeater.clear();
				self.stick = StickState::new();
				self.stick_xy = (0.0, 0.0);
				out.push(PadOutput::Disconnected(*id));
			}
			PadEvent::Button {
				id,
				button,
				pressed,
			} => {
				if let Some(action) = action_for_button(*button) {
					if *pressed {
						self.press(*id, action, &mut out);
					} else {
						self.repeater.release(action);
					}
				} else if *pressed {
					// A button the launcher does not use still shows that the pad is in use.
					out.push(PadOutput::Used(*id));
				}
			}
			PadEvent::Axis { id, axis, value } => {
				match axis {
					PadAxis::LeftX => self.stick_xy.0 = *value,
					PadAxis::LeftY => self.stick_xy.1 = *value,
					PadAxis::RightX | PadAxis::RightY => return out,
				}
				for change in self.stick.update(self.stick_xy.0, self.stick_xy.1) {
					match change {
						StickChange::Pressed(a) => self.press(*id, a, &mut out),
						StickChange::Released(a) => self.repeater.release(a),
					}
				}
			}
		}
		out
	}

	/// The repeats that are due now.
	pub fn tick(&mut self) -> Vec<PadOutput> {
		self.repeater
			.tick()
			.into_iter()
			.map(PadOutput::Action)
			.collect()
	}

	/// Forgets everything held (the window went inactive, navigation was turned off).
	pub fn reset(&mut self) {
		self.repeater.clear();
		self.stick = StickState::new();
		self.stick_xy = (0.0, 0.0);
	}
}
