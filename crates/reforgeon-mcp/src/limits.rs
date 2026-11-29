//! Transport limits (`EPIC-019` section 6.5, `TASK-354`): the bounded line reader, the nesting
//! check, the rate limiter and the job gate. Each is a pure type; the clock of the rate limiter is
//! injected, so the tests never wait. A request that a limit refuses is reported as a typed
//! [`LimitError`]; mapping it to the error code of the registry belongs to the handler.

use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::io::{AsyncBufRead, AsyncBufReadExt};

/// The largest request line, in bytes, not counting the line terminator.
pub const MAX_REQUEST_BYTES: usize = 1_048_576;
/// The deepest JSON nesting of a request: the number of `[` and `{` open at once.
pub const MAX_NESTING: usize = 32;
/// Incoming messages allowed in one window; every kind of message counts.
pub const RATE_REQUESTS: usize = 30;
/// Length of the rate window, in seconds.
pub const RATE_WINDOW_SECS: u64 = 10;
/// Jobs that may run at once.
pub const MAX_CONCURRENT_JOBS: usize = 4;
/// The largest tool result, in bytes.
pub const MAX_RESULT_BYTES: usize = 262_144;
/// Events kept in a tool result.
pub const MAX_RESULT_EVENTS: usize = 200;
/// The longest string of a response, in characters.
pub const MAX_STRING_CHARS: usize = 4096;
/// The longest engine-sourced text (`detail` and `hint`), in characters.
pub const MAX_ENGINE_TEXT_CHARS: usize = 256;
/// The largest stored event, in bytes.
pub const MAX_EVENT_BYTES: usize = 8192;
/// Jobs whose events are kept.
pub const RETAINED_JOBS: usize = 16;
/// Events kept per job.
pub const RETAINED_EVENTS: usize = 1000;

/// A request refused by a limit. The text names the limit and echoes nothing of the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitError {
	/// The line is longer than [`MAX_REQUEST_BYTES`].
	RequestTooLarge,
	/// The JSON nests deeper than [`MAX_NESTING`].
	TooDeep,
	/// More than [`RATE_REQUESTS`] messages in [`RATE_WINDOW_SECS`] seconds.
	RateExceeded,
	/// More than [`MAX_CONCURRENT_JOBS`] jobs at once.
	TooManyJobs,
}

impl std::fmt::Display for LimitError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str(match self {
			Self::RequestTooLarge => "the request is too large",
			Self::TooDeep => "the request is nested too deeply",
			Self::RateExceeded => "too many requests in a short time",
			Self::TooManyJobs => "too many jobs are running",
		})
	}
}

impl std::error::Error for LimitError {}

// ---- the bounded line reader ----

/// One line read from the input.
#[derive(Debug, PartialEq, Eq)]
pub enum LineEvent {
	/// A line without its terminator (`\n`, or `\r\n`), at most [`MAX_REQUEST_BYTES`] long.
	Line(Vec<u8>),
	/// A line over the limit. Its bytes were dropped as they arrived and are not held.
	TooLong {
		/// How many bytes of the line were dropped.
		discarded: u64,
	},
}

/// The most that is held for a line: the limit plus a carriage return that may precede the feed.
const HELD_MAX: usize = MAX_REQUEST_BYTES + 1;

/// Reads lines of at most [`MAX_REQUEST_BYTES`] from a buffered reader. A longer line is read through
/// without being kept: only the first [`MAX_REQUEST_BYTES`] + 1 bytes can ever be held, so memory
/// does not depend on how long the line is.
pub struct LineReader<R> {
	inner: R,
	line: Vec<u8>,
	/// The dropped bytes of the current line, once it is too long.
	discarded: Option<u64>,
	peak: usize,
}

impl<R: AsyncBufRead + Unpin> LineReader<R> {
	/// Wraps a buffered reader.
	pub fn new(inner: R) -> Self {
		Self {
			inner,
			line: Vec::new(),
			discarded: None,
			peak: 0,
		}
	}

	/// The next line, or `None` at the end of the input. A last line without a terminator is a line.
	///
	/// This is cancel safe: the part that was read stays in the reader, so a dropped future never
	/// turns the rest of a line into a new message.
	///
	/// # Errors
	/// The error of the underlying reader.
	pub async fn next_line(&mut self) -> io::Result<Option<LineEvent>> {
		loop {
			let chunk = self.inner.fill_buf().await?;
			if chunk.is_empty() {
				return Ok(match self.discarded.take() {
					Some(n) => Some(LineEvent::TooLong { discarded: n }),
					None if self.line.is_empty() => None,
					None => Some(self.finish()),
				});
			}
			let newline = chunk.iter().position(|b| *b == b'\n');
			let take = newline.unwrap_or(chunk.len());
			if let Some(total) = self.discarded.as_mut() {
				*total += take as u64;
			} else if self.line.len() + take > HELD_MAX {
				self.discarded = Some((self.line.len() + take) as u64);
				self.line.clear();
			} else {
				let need = self.line.len() + take;
				if need > self.line.capacity() {
					let target = need
						.max(self.line.capacity().saturating_mul(2))
						.min(HELD_MAX);
					self.line.reserve_exact(target - self.line.len());
				}
				self.line.extend_from_slice(&chunk[..take]);
				self.peak = self.peak.max(self.line.len());
			}
			self.inner.consume(take + usize::from(newline.is_some()));
			if newline.is_some() {
				return Ok(Some(match self.discarded.take() {
					Some(n) => LineEvent::TooLong { discarded: n },
					None => self.finish(),
				}));
			}
		}
	}

	/// Ends the held line: one carriage return before the feed is not part of it.
	fn finish(&mut self) -> LineEvent {
		let mut line = std::mem::take(&mut self.line);
		if line.last() == Some(&b'\r') {
			line.pop();
		}
		if line.len() > MAX_REQUEST_BYTES {
			LineEvent::TooLong {
				discarded: line.len() as u64,
			}
		} else {
			LineEvent::Line(line)
		}
	}

	/// The most bytes of a line that this reader ever held at once (for tests and diagnostics).
	pub fn peak_buffered(&self) -> usize {
		self.peak
	}
}

// ---- the nesting depth ----

/// Checks how deep one JSON line nests, without parsing it: the brackets outside strings are
/// counted, with the escapes of strings understood, in constant memory. A closing bracket that
/// has no opener is ignored. Whether the line is valid JSON is for the parser to say.
///
/// # Errors
/// [`LimitError::TooDeep`] when more than [`MAX_NESTING`] brackets are open at once.
pub fn check_nesting(line: &[u8]) -> Result<(), LimitError> {
	let mut depth = 0usize;
	let mut in_string = false;
	let mut escaped = false;
	for &byte in line {
		if in_string {
			if escaped {
				escaped = false;
			} else if byte == b'\\' {
				escaped = true;
			} else if byte == b'"' {
				in_string = false;
			}
			continue;
		}
		match byte {
			b'"' => in_string = true,
			b'[' | b'{' => {
				depth += 1;
				if depth > MAX_NESTING {
					return Err(LimitError::TooDeep);
				}
			}
			b']' | b'}' => depth = depth.saturating_sub(1),
			_ => {}
		}
	}
	Ok(())
}

// ---- the rate limiter ----

/// A monotonic clock, injected so that tests control time.
pub trait Clock {
	/// Time since an arbitrary fixed origin; it never needs to be the wall clock.
	fn now(&self) -> Duration;
}

/// A sliding-window rate limiter: at most [`RATE_REQUESTS`] messages in any
/// [`RATE_WINDOW_SECS`] seconds. Only admitted messages take a place, so the memory is bounded
/// and a flood cannot lock the window against itself. A message takes its place for exactly the
/// window: it is free again when the window has passed. A clock that goes back frees nothing.
pub struct RateLimiter<C> {
	clock: C,
	admitted: VecDeque<Duration>,
}

impl<C: Clock> RateLimiter<C> {
	/// A limiter with an empty window.
	pub fn new(clock: C) -> Self {
		Self {
			clock,
			admitted: VecDeque::with_capacity(RATE_REQUESTS),
		}
	}

	/// Counts one incoming message of any kind (a request, a notification, `initialize`).
	///
	/// # Errors
	/// [`LimitError::RateExceeded`] when the window is full; the message takes no place.
	pub fn admit(&mut self) -> Result<(), LimitError> {
		let now = self.clock.now();
		let window = Duration::from_secs(RATE_WINDOW_SECS);
		while self
			.admitted
			.front()
			.is_some_and(|first| now.saturating_sub(*first) >= window)
		{
			self.admitted.pop_front();
		}
		if self.admitted.len() >= RATE_REQUESTS {
			return Err(LimitError::RateExceeded);
		}
		self.admitted.push_back(now);
		Ok(())
	}
}

// ---- the job gate ----

/// The count of running jobs, shared between the threads that start and end them.
#[derive(Debug, Clone, Default)]
pub struct JobGate {
	running: Arc<AtomicUsize>,
}

/// A running job's place. Dropping it frees the place, on every path of the job.
#[derive(Debug)]
pub struct JobPermit {
	running: Arc<AtomicUsize>,
}

impl JobGate {
	/// A gate with every place free ([`MAX_CONCURRENT_JOBS`] of them).
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// Takes a place.
	///
	/// # Errors
	/// [`LimitError::TooManyJobs`] when every place is taken.
	pub fn try_acquire(&self) -> Result<JobPermit, LimitError> {
		let mut current = self.running.load(Ordering::Acquire);
		loop {
			if current >= MAX_CONCURRENT_JOBS {
				return Err(LimitError::TooManyJobs);
			}
			match self.running.compare_exchange_weak(
				current,
				current + 1,
				Ordering::AcqRel,
				Ordering::Acquire,
			) {
				Ok(_) => {
					return Ok(JobPermit {
						running: Arc::clone(&self.running),
					});
				}
				Err(actual) => current = actual,
			}
		}
	}
}

impl Drop for JobPermit {
	fn drop(&mut self) {
		self.running.fetch_sub(1, Ordering::AcqRel);
	}
}
