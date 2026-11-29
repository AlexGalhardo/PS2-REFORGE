//! The event bus: bounded channels per subscriber.
//!
//! `job.progress` is limited to ten events per second per job and may be dropped for a slow
//! subscriber; so may `job.log`. Every other event is a lifecycle event and is never dropped
//! silently: the producer blocks for a bounded time, then the subscriber is marked lagging.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::events::{Event, EventBody};

/// Queue length of a subscriber unless chosen otherwise.
pub const DEFAULT_CAPACITY: usize = 256;
/// How long a producer waits for a full subscriber before marking it lagging.
pub const DEFAULT_BLOCK_TIMEOUT: Duration = Duration::from_millis(500);
/// Minimum spacing of `job.progress` events of one job (ten per second).
pub const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

const RETRY_PAUSE: Duration = Duration::from_millis(1);

struct Subscriber {
	tx: SyncSender<Event>,
	lagging: Arc<AtomicBool>,
}

struct Inner {
	subscribers: Vec<Arc<Subscriber>>,
	last_progress: HashMap<String, Instant>,
}

/// Fans events out to subscribers. Cloning shares the same bus.
#[derive(Clone)]
pub struct EventBus {
	inner: Arc<Mutex<Inner>>,
	block_timeout: Duration,
	progress_interval: Duration,
}

impl Default for EventBus {
	fn default() -> Self {
		Self::new()
	}
}

/// The receiving end.
pub struct Subscription {
	rx: Receiver<Event>,
	lagging: Arc<AtomicBool>,
}

impl Subscription {
	/// Waits for the next event; `None` when the bus is gone.
	#[must_use]
	pub fn recv(&self) -> Option<Event> {
		self.rx.recv().ok()
	}

	/// Waits up to `timeout`; `None` on timeout or when the bus is gone.
	#[must_use]
	pub fn recv_timeout(&self, timeout: Duration) -> Option<Event> {
		self.rx.recv_timeout(timeout).ok()
	}

	/// The next event if one is queued.
	#[must_use]
	pub fn try_recv(&self) -> Option<Event> {
		self.rx.try_recv().ok()
	}

	/// True once a lifecycle event could not be delivered in time to this subscriber.
	#[must_use]
	pub fn is_lagging(&self) -> bool {
		self.lagging.load(Ordering::Relaxed)
	}
}

impl EventBus {
	#[must_use]
	pub fn new() -> Self {
		Self::with_limits(DEFAULT_BLOCK_TIMEOUT, PROGRESS_INTERVAL)
	}

	/// A bus with chosen blocking time and progress spacing, for tests and tuning.
	#[must_use]
	pub fn with_limits(block_timeout: Duration, progress_interval: Duration) -> Self {
		Self {
			inner: Arc::new(Mutex::new(Inner {
				subscribers: Vec::new(),
				last_progress: HashMap::new(),
			})),
			block_timeout,
			progress_interval,
		}
	}

	#[must_use]
	pub fn subscribe(&self) -> Subscription {
		self.subscribe_with_capacity(DEFAULT_CAPACITY)
	}

	/// A subscriber whose queue holds `capacity` events (at least one).
	#[must_use]
	pub fn subscribe_with_capacity(&self, capacity: usize) -> Subscription {
		let (tx, rx) = sync_channel(capacity.max(1));
		let lagging = Arc::new(AtomicBool::new(false));
		let subscriber = Arc::new(Subscriber {
			tx,
			lagging: Arc::clone(&lagging),
		});
		self.lock().subscribers.push(subscriber);
		Subscription { rx, lagging }
	}

	fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
		// A panic elsewhere cannot leave the maps in an invalid state.
		self.inner.lock().unwrap_or_else(PoisonError::into_inner)
	}

	/// Delivers `event` to every subscriber, honouring the rules in the module docs.
	pub fn publish(&self, event: &Event) {
		let targets = {
			let mut inner = self.lock();
			if let EventBody::JobProgress { .. } = event.body {
				let key = event.job_id.clone().unwrap_or_default();
				let now = Instant::now();
				let due = inner
					.last_progress
					.get(&key)
					.is_none_or(|last| now.duration_since(*last) >= self.progress_interval);
				if !due {
					return;
				}
				inner.last_progress.insert(key, now);
			} else if event.body.is_terminal()
				&& let Some(job) = &event.job_id
			{
				inner.last_progress.remove(job);
			}
			inner.subscribers.clone()
		};

		let droppable = matches!(
			event.body,
			EventBody::JobProgress { .. } | EventBody::JobLog { .. }
		);
		let mut dead: Vec<Arc<Subscriber>> = Vec::new();
		for subscriber in &targets {
			let delivered = if droppable {
				!matches!(
					subscriber.tx.try_send(event.clone()),
					Err(TrySendError::Disconnected(_))
				)
			} else {
				self.send_lifecycle(subscriber, event)
			};
			if !delivered {
				dead.push(Arc::clone(subscriber));
			}
		}
		if !dead.is_empty() {
			self.lock()
				.subscribers
				.retain(|s| !dead.iter().any(|d| Arc::ptr_eq(s, d)));
		}
	}

	/// Returns false when the subscriber has gone away.
	fn send_lifecycle(&self, subscriber: &Subscriber, event: &Event) -> bool {
		if subscriber.lagging.load(Ordering::Relaxed) {
			// A lagging subscriber still gets events when there is room, but never stalls the producer again.
			return !matches!(
				subscriber.tx.try_send(event.clone()),
				Err(TrySendError::Disconnected(_))
			);
		}
		let deadline = Instant::now() + self.block_timeout;
		let mut pending = event.clone();
		loop {
			match subscriber.tx.try_send(pending) {
				Ok(()) => return true,
				Err(TrySendError::Disconnected(_)) => return false,
				Err(TrySendError::Full(back)) => {
					if Instant::now() >= deadline {
						subscriber.lagging.store(true, Ordering::Relaxed);
						return true;
					}
					pending = back;
					thread::sleep(RETRY_PAUSE);
				}
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::events::{FinishState, LogLevel, LogSource};
	use crate::state::JobKind;

	fn ev(job: &str, body: EventBody) -> Event {
		Event::new(Some(job.to_owned()), None, body)
	}

	fn started(job: &str) -> Event {
		ev(
			job,
			EventBody::JobStarted {
				kind: JobKind::Build,
				args: serde_json::json!({}),
			},
		)
	}

	fn finished(job: &str) -> Event {
		ev(
			job,
			EventBody::JobFinished {
				state: FinishState::Succeeded,
				duration_ms: 1,
				result: None,
			},
		)
	}

	fn progress(job: &str, n: u64) -> Event {
		ev(
			job,
			EventBody::JobProgress {
				percent: None,
				message: String::new(),
				current: Some(n),
				total: None,
			},
		)
	}

	fn names(events: &[Event]) -> Vec<&'static str> {
		events.iter().map(|e| e.body.name()).collect()
	}

	fn drain(sub: &Subscription) -> Vec<Event> {
		std::iter::from_fn(|| sub.try_recv()).collect()
	}

	#[test]
	fn every_subscriber_gets_every_event_in_order() {
		let bus = EventBus::new();
		let (a, b) = (bus.subscribe(), bus.subscribe());
		bus.publish(&started("job-1"));
		bus.publish(&ev(
			"job-1",
			EventBody::JobLog {
				level: LogLevel::Info,
				message: "m".into(),
				source: LogSource::Reforgeon,
			},
		));
		bus.publish(&finished("job-1"));
		for sub in [&a, &b] {
			assert_eq!(
				names(&drain(sub)),
				["job.started", "job.log", "job.finished"]
			);
		}
		assert!(a.recv_timeout(Duration::from_millis(5)).is_none());
	}

	#[test]
	fn progress_is_limited_to_ten_per_second_per_job() {
		let bus = EventBus::new();
		let sub = bus.subscribe();
		let started_at = Instant::now();
		for n in 0..2000 {
			bus.publish(&progress("job-1", n));
			bus.publish(&progress("job-2", n));
		}
		let elapsed_ms = u64::try_from(started_at.elapsed().as_millis()).unwrap_or(u64::MAX);
		let got = drain(&sub);
		let per_job = |job: &str| {
			got.iter()
				.filter(|e| e.job_id.as_deref() == Some(job))
				.count()
		};
		let ceiling = usize::try_from(elapsed_ms / 100 + 1).unwrap_or(usize::MAX);
		for job in ["job-1", "job-2"] {
			assert!(per_job(job) >= 1, "each job gets its first progress event");
			assert!(
				per_job(job) <= ceiling,
				"{job}: {} > {ceiling}",
				per_job(job)
			);
		}
		assert!(got.len() < 4000);
	}

	#[test]
	fn a_finished_job_starts_a_fresh_progress_window() {
		let bus = EventBus::new();
		let sub = bus.subscribe();
		bus.publish(&progress("job-1", 1));
		bus.publish(&progress("job-1", 2));
		bus.publish(&finished("job-1"));
		bus.publish(&progress("job-1", 3));
		let kinds = names(&drain(&sub));
		assert_eq!(kinds, ["job.progress", "job.finished", "job.progress"]);
	}

	#[test]
	fn a_slow_subscriber_never_loses_lifecycle_events() {
		let bus = EventBus::with_limits(Duration::from_secs(5), Duration::ZERO);
		let sub = bus.subscribe_with_capacity(2);
		let consumer = thread::spawn(move || {
			thread::sleep(Duration::from_millis(30));
			let mut seen = Vec::new();
			while let Some(event) = sub.recv_timeout(Duration::from_millis(300)) {
				thread::sleep(Duration::from_millis(2));
				let last = event.body.is_terminal();
				seen.push(event);
				if last {
					break;
				}
			}
			(seen, sub.is_lagging())
		});
		bus.publish(&started("job-1"));
		for n in 0..200 {
			bus.publish(&progress("job-1", n));
		}
		bus.publish(&finished("job-1"));
		let (seen, lagging) = consumer.join().expect("consumer");
		let kinds = names(&seen);
		assert_eq!(kinds.first(), Some(&"job.started"));
		assert_eq!(kinds.last(), Some(&"job.finished"));
		assert!(!lagging);
		assert!(
			seen.len() < 202,
			"some progress events were dropped for the slow subscriber"
		);
	}

	#[test]
	fn a_stuck_subscriber_is_marked_lagging_and_does_not_stall_the_producer() {
		let bus = EventBus::with_limits(Duration::from_millis(20), Duration::ZERO);
		let stuck = bus.subscribe_with_capacity(1);
		let healthy = bus.subscribe();
		let begun = Instant::now();
		bus.publish(&started("job-1"));
		bus.publish(&finished("job-1"));
		bus.publish(&started("job-2"));
		bus.publish(&finished("job-2"));
		assert!(begun.elapsed() < Duration::from_secs(2));
		assert!(stuck.is_lagging());
		assert!(!healthy.is_lagging());
		assert_eq!(
			names(&drain(&healthy)),
			["job.started", "job.finished", "job.started", "job.finished"]
		);
		assert_eq!(names(&drain(&stuck)), ["job.started"]);
	}

	#[test]
	fn a_dropped_subscriber_is_forgotten() {
		let bus = EventBus::new();
		let keep = bus.subscribe();
		drop(bus.subscribe());
		bus.publish(&started("job-1"));
		bus.publish(&finished("job-1"));
		assert_eq!(names(&drain(&keep)), ["job.started", "job.finished"]);
		assert_eq!(bus.lock().subscribers.len(), 1);
	}
}
