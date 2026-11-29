//! The polling thread of the pad (EPIC-013 D-16): it only produces `PadEvent` values into a
//! bounded queue (64 events, the oldest dropped) and sleeps between polls (at most 125 polls
//! per second). It is signalled to stop and joined when the window closes.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::pad::{Pad, PadEvent};

/// The queue between the polling thread and the UI thread holds at most this many events.
pub const QUEUE_CAPACITY: usize = 64;
/// Time between two polls: 125 polls per second at most.
pub const POLL_INTERVAL: Duration = Duration::from_millis(8);

/// A bounded queue that drops its oldest event when it is full.
#[derive(Debug, Default)]
pub struct EventQueue {
	events: Mutex<VecDeque<PadEvent>>,
	dropped: AtomicUsize,
}

impl EventQueue {
	pub fn push(&self, event: PadEvent) {
		let mut q = self.events.lock().unwrap_or_else(PoisonError::into_inner);
		if q.len() == QUEUE_CAPACITY {
			q.pop_front();
			self.dropped.fetch_add(1, Ordering::Relaxed);
		}
		q.push_back(event);
	}

	/// Everything queued, oldest first.
	pub fn drain(&self) -> Vec<PadEvent> {
		self.events
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.drain(..)
			.collect()
	}

	/// Events that were dropped because the UI thread did not keep up.
	#[must_use]
	pub fn dropped(&self) -> usize {
		self.dropped.load(Ordering::Relaxed)
	}
}

/// Owns the polling thread.
pub struct PadThread {
	stop: Arc<AtomicBool>,
	alive: Arc<AtomicBool>,
	/// Completed polls: the events of a poll are in the queue before this grows.
	polls: Arc<AtomicUsize>,
	queue: Arc<EventQueue>,
	thread: Option<JoinHandle<()>>,
}

impl PadThread {
	/// Starts polling `pad`.
	#[must_use]
	pub fn start(mut pad: Box<dyn Pad + Send>) -> Self {
		let stop = Arc::new(AtomicBool::new(false));
		let alive = Arc::new(AtomicBool::new(true));
		let queue = Arc::new(EventQueue::default());
		let polls = Arc::new(AtomicUsize::new(0));
		let thread = {
			let (stop, alive, queue, polls) = (
				Arc::clone(&stop),
				Arc::clone(&alive),
				Arc::clone(&queue),
				Arc::clone(&polls),
			);
			thread::spawn(move || {
				while !stop.load(Ordering::SeqCst) {
					for event in pad.poll() {
						queue.push(event);
					}
					polls.fetch_add(1, Ordering::SeqCst);
					thread::sleep(POLL_INTERVAL);
				}
				alive.store(false, Ordering::SeqCst);
			})
		};
		Self {
			stop,
			alive,
			polls,
			queue,
			thread: Some(thread),
		}
	}

	/// The events that arrived since the last call.
	#[must_use]
	pub fn drain(&self) -> Vec<PadEvent> {
		self.queue.drain()
	}

	#[must_use]
	pub fn queue(&self) -> &Arc<EventQueue> {
		&self.queue
	}

	/// False once the thread has ended.
	#[must_use]
	pub fn is_running(&self) -> bool {
		self.alive.load(Ordering::SeqCst)
	}

	/// How many polls have finished. A test that pushed events into the pad waits for this to
	/// grow, which is exact where a sleep would only be a guess on a slow machine.
	#[must_use]
	pub fn polls(&self) -> usize {
		self.polls.load(Ordering::SeqCst)
	}

	/// A flag that turns false when the thread ends, for tests that outlive the thread.
	#[must_use]
	pub fn alive_flag(&self) -> Arc<AtomicBool> {
		Arc::clone(&self.alive)
	}

	/// Signals the thread and waits for it.
	pub fn shutdown(&mut self) {
		self.stop.store(true, Ordering::SeqCst);
		if let Some(thread) = self.thread.take() {
			// A panicking poll leaves nothing to report; the join only waits for the end.
			let _ = thread.join();
		}
	}
}

impl Drop for PadThread {
	fn drop(&mut self) {
		self.shutdown();
	}
}
