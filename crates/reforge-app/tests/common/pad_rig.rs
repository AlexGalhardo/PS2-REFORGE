//! A fake pad on the real polling thread, with a clock that only moves when told to.
#![allow(
	clippy::expect_used,
	dead_code,
	reason = "test helpers fail loudly by design"
)]

use std::rc::Rc;
use std::time::{Duration, Instant};

use reforge_app::input::action::PadButton;
use reforge_app::input::pad::{FakePad, FakePadHandle, PadEvent};
use reforge_app::input::repeat::ManualClock;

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
		let deadline = Instant::now() + Duration::from_secs(5);
		while self.pad.pending() > 0 && Instant::now() < deadline {
			std::thread::sleep(Duration::from_millis(5));
		}
		assert_eq!(self.pad.pending(), 0, "the polling thread took the events");
		// One more poll interval so the queue holds them, then apply.
		std::thread::sleep(Duration::from_millis(30));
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
