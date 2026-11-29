//! The event pump (EPIC-008 D-8, D-9). One thread owns the `Subscription`, moves plain data to
//! the UI thread through a channel and ends with the bridge. Slint objects never cross threads:
//! the UI thread drains the channel with a timer (or, in tests, by calling `drain`).
//!
//! Deviation from D-9: the hand-over uses a channel drained on the UI thread instead of
//! `upgrade_in_event_loop`, so the same code runs under the headless test backend.
//!
//! The channel is bounded: when the UI thread falls behind, the pump stops reading, the core's
//! bounded subscription fills and the bus marks it lagging, so a noisy job can never grow the
//! application's memory without limit.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use reforgeon_core::{Event, Subscription};

const POLL: Duration = Duration::from_millis(25);
/// Messages held between the pump and the UI thread; four times the bus's default capacity.
pub const CHANNEL_CAPACITY: usize = 1024;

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
		let (tx, rx) = sync_channel(CHANNEL_CAPACITY);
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
	tx: &SyncSender<Msg>,
	stop: &AtomicBool,
) {
	while !stop.load(Ordering::SeqCst) {
		if let Some(event) = subscription.recv_timeout(POLL) {
			if !forward(tx, Msg::Event(event), stop) {
				return;
			}
			continue;
		}
		if subscription.is_lagging() {
			// Queued events first, so lifecycle order is kept; then a fresh subscription and a
			// request to read the library again.
			while let Some(event) = subscription.try_recv() {
				if !forward(tx, Msg::Event(event), stop) {
					return;
				}
			}
			subscription = resubscribe();
			if !forward(tx, Msg::Lagged, stop) {
				return;
			}
		}
	}
}

/// Waits for room in the channel, checking `stop` so a shutdown never hangs on a full channel.
/// False when the pump must end.
fn forward(tx: &SyncSender<Msg>, mut msg: Msg, stop: &AtomicBool) -> bool {
	loop {
		match tx.try_send(msg) {
			Ok(()) => return true,
			Err(TrySendError::Disconnected(_)) => return false,
			Err(TrySendError::Full(back)) => {
				if stop.load(Ordering::SeqCst) {
					return false;
				}
				msg = back;
				thread::sleep(POLL);
			}
		}
	}
}
