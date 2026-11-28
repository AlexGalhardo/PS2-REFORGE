//! The event pump (EPIC-008 D-8, D-9). One thread owns the `Subscription`, moves plain data to
//! the UI thread through a channel and ends with the bridge. Slint objects never cross threads:
//! the UI thread drains the channel with a timer (or, in tests, by calling `drain`).
//!
//! Deviation from D-9: the hand-over uses a channel drained on the UI thread instead of
//! `upgrade_in_event_loop`, so the same code runs under the headless test backend.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use reforge_core::{Event, Subscription};

const POLL: Duration = Duration::from_millis(25);

/// What the UI thread receives.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
	Event(Event),
	/// The subscription lost an event; the library must be read again (events are hints).
	Lagged,
}

/// Owns the pump thread.
pub struct Bridge {
	stop: Arc<AtomicBool>,
	done: Arc<AtomicBool>,
	rx: Receiver<Msg>,
	thread: Option<JoinHandle<()>>,
}

impl Bridge {
	/// Starts pumping `subscription`. `resubscribe` is called after a lag, because the core
	/// never clears the flag of a lagging subscription.
	pub fn start<F>(subscription: Subscription, resubscribe: F) -> Self
	where
		F: Fn() -> Subscription + Send + 'static,
	{
		let stop = Arc::new(AtomicBool::new(false));
		let done = Arc::new(AtomicBool::new(false));
		let (tx, rx) = channel();
		let thread = {
			let (stop, done) = (Arc::clone(&stop), Arc::clone(&done));
			thread::spawn(move || {
				pump(subscription, &resubscribe, &tx, &stop);
				done.store(true, Ordering::SeqCst);
			})
		};
		Self {
			stop,
			done,
			rx,
			thread: Some(thread),
		}
	}

	/// Everything that arrived since the last call, in order.
	#[must_use]
	pub fn drain(&self) -> Vec<Msg> {
		self.rx.try_iter().collect()
	}

	/// False once the pump thread has ended.
	#[must_use]
	pub fn is_running(&self) -> bool {
		!self.done.load(Ordering::SeqCst)
	}

	/// Signals the thread, waits for it and drops its subscription.
	pub fn shutdown(&mut self) {
		self.stop.store(true, Ordering::SeqCst);
		if let Some(thread) = self.thread.take() {
			// A panicking pump has nothing left to report; the join only waits for the end.
			let _ = thread.join();
		}
	}
}

impl Drop for Bridge {
	fn drop(&mut self) {
		self.shutdown();
	}
}

fn pump<F: Fn() -> Subscription>(
	mut subscription: Subscription,
	resubscribe: &F,
	tx: &Sender<Msg>,
	stop: &AtomicBool,
) {
	while !stop.load(Ordering::SeqCst) {
		if let Some(event) = subscription.recv_timeout(POLL) {
			if tx.send(Msg::Event(event)).is_err() {
				return;
			}
			continue;
		}
		if subscription.is_lagging() {
			// Queued events first, so lifecycle order is kept; then a fresh subscription and a
			// request to read the library again.
			while let Some(event) = subscription.try_recv() {
				if tx.send(Msg::Event(event)).is_err() {
					return;
				}
			}
			subscription = resubscribe();
			if tx.send(Msg::Lagged).is_err() {
				return;
			}
		}
	}
}
