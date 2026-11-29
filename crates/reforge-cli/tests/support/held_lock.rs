//! Holds the game lock of the rig's game on another thread, as a running game would.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use crate::harness::{GAME, Rig};

/// Holds the lock until dropped.
pub struct Held {
	release: Option<std::sync::mpsc::Sender<()>>,
	thread: Option<std::thread::JoinHandle<()>>,
}

impl Held {
	pub fn new(rig: &Rig) -> Self {
		let (release, wait) = std::sync::mpsc::channel::<()>();
		let (held_tx, held_rx) = std::sync::mpsc::channel::<()>();
		let data = rig.data();
		let thread = std::thread::spawn(move || {
			let layout = reforgeon_core::DataDirLayout::new(data);
			let id = reforgeon_core::GameId::new(GAME).expect("id");
			let _guard = reforgeon_core::LockManager::new(&layout)
				.acquire(&reforgeon_core::LockName::Game(id))
				.expect("hold the game lock");
			held_tx.send(()).expect("announce");
			let _ = wait.recv();
		});
		held_rx.recv().expect("the lock is held");
		Self {
			release: Some(release),
			thread: Some(thread),
		}
	}
}

impl Drop for Held {
	fn drop(&mut self) {
		drop(self.release.take());
		if let Some(t) = self.thread.take() {
			let _ = t.join();
		}
	}
}
