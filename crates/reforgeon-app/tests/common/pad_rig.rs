//! A fake pad on the real polling thread, with a clock that only moves when told to.
#![allow(
	clippy::expect_used,
	dead_code,
	reason = "test helpers fail loudly by design"
)]

use std::rc::Rc;
use std::time::{Duration, Instant};

use reforgeon_app::input::action::PadButton;
use reforgeon_app::input::pad::{FakePad, FakePadHandle, PadEvent};
use reforgeon_app::input::repeat::ManualClock;

use super::app::App;

pub struct Rig {
	pub app: App,
	pub pad: FakePadHandle,
	pub clock: Rc<ManualClock>,
}

pub fn rig(games: u32) -> Rig {
	let app = App::new(true, false);
	for i in 0..games {
		app.add(&format!("SLUS_001.{i:02}"), &format!("g{i}.iso"));
	}
	app.ui().set_focus_content(app.ui().get_focus_content() + 1);
	app.settle();
	let (fake, pad) = FakePad::new();
	let clock = Rc::new(ManualClock::new());
	app.ctl
		.attach_pad_with_clock(Box::new(fake), Box::new(Rc::clone(&clock)));
	Rig { app, pad, clock }
}

impl Rig {
	/// Waits until the polling thread took every pushed event, then applies them.
	pub fn deliver(&self) {
		// The deadline only ends a test that would otherwise hang; the waits are on conditions.
		let deadline = Instant::now() + Duration::from_secs(30);
		while self.pad.pending() > 0 && Instant::now() < deadline {
			std::thread::sleep(Duration::from_millis(2));
		}
		assert_eq!(self.pad.pending(), 0, "the polling thread took the events");
		// The poll that took them may still be pushing them into the queue; every poll that
		// finishes after this point has them in. One finished poll is therefore enough.
		let seen = self.app.ctl.pad_polls();
		while self.app.ctl.pad_polls() <= seen && Instant::now() < deadline {
			std::thread::sleep(Duration::from_millis(2));
		}
		assert!(
			self.app.ctl.pad_polls() > seen,
			"a poll finished after the events"
		);
		self.app.settle();
		self.app.settle();
	}

	pub fn tap(&self, button: PadButton) {
		self.pad.tap(1, button);
		self.deliver();
	}

	pub fn connect(&self) {
		self.pad.push(PadEvent::Connected {
			id: 1,
			name: "Fake Pad".into(),
		});
		self.deliver();
	}
}
