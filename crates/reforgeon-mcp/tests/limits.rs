//! The transport limits (`TASK-354`, `EPIC-019` section 6.5). The clock is injected; no test waits.
#![expect(clippy::unwrap_used, reason = "test code")]

use std::cell::Cell;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};
use std::time::Duration;

use reforgeon_mcp::limits::{
	Clock, JobGate, LimitError, LineEvent, LineReader, MAX_CONCURRENT_JOBS, MAX_ENGINE_TEXT_CHARS,
	MAX_EVENT_BYTES, MAX_NESTING, MAX_REQUEST_BYTES, MAX_RESULT_BYTES, MAX_RESULT_EVENTS,
	MAX_STRING_CHARS, RATE_REQUESTS, RATE_WINDOW_SECS, RETAINED_EVENTS, RETAINED_JOBS, RateLimiter,
	check_nesting,
};
use tokio::io::{AsyncRead, BufReader, ReadBuf};

fn block_on<F: std::future::Future>(f: F) -> F::Output {
	tokio::runtime::Builder::new_current_thread()
		.build()
		.unwrap()
		.block_on(f)
}

#[test]
fn the_constants_are_the_values_of_the_plan() {
	assert_eq!(MAX_REQUEST_BYTES, 1_048_576);
	assert_eq!(MAX_NESTING, 32);
	assert_eq!(RATE_REQUESTS, 30);
	assert_eq!(RATE_WINDOW_SECS, 10);
	assert_eq!(MAX_CONCURRENT_JOBS, 4);
	assert_eq!(MAX_RESULT_BYTES, 262_144);
	assert_eq!(MAX_RESULT_EVENTS, 200);
	assert_eq!(MAX_STRING_CHARS, 4096);
	assert_eq!(MAX_ENGINE_TEXT_CHARS, 256);
	assert_eq!(MAX_EVENT_BYTES, 8192);
	assert_eq!(RETAINED_JOBS, 16);
	assert_eq!(RETAINED_EVENTS, 1000);
}

// ---- the bounded line reader ----

/// Hands out at most `step` bytes per read, so that lines arrive in pieces.
struct Pieces<'a> {
	data: &'a [u8],
	step: usize,
}

impl AsyncRead for Pieces<'_> {
	fn poll_read(
		mut self: Pin<&mut Self>,
		_cx: &mut Context<'_>,
		buf: &mut ReadBuf<'_>,
	) -> Poll<io::Result<()>> {
		let n = self.step.min(self.data.len()).min(buf.remaining());
		buf.put_slice(&self.data[..n]);
		self.data = &self.data[n..];
		Poll::Ready(Ok(()))
	}
}

fn lines_of(data: &[u8], step: usize) -> Vec<LineEvent> {
	block_on(async {
		let mut reader = LineReader::new(BufReader::with_capacity(64, Pieces { data, step }));
		let mut out = Vec::new();
		while let Some(event) = reader.next_line().await.unwrap() {
			out.push(event);
		}
		out
	})
}

fn line(bytes: &[u8]) -> LineEvent {
	LineEvent::Line(bytes.to_vec())
}

#[test]
fn a_line_of_exactly_the_limit_is_accepted_and_one_more_byte_is_refused() {
	for step in [7, 4096, usize::MAX] {
		let at_limit = vec![b'a'; MAX_REQUEST_BYTES];
		let mut input = at_limit.clone();
		input.push(b'\n');
		assert_eq!(lines_of(&input, step), vec![LineEvent::Line(at_limit)]);

		let over = vec![b'a'; MAX_REQUEST_BYTES + 1];
		let mut input = over;
		input.push(b'\n');
		assert_eq!(
			lines_of(&input, step),
			vec![LineEvent::TooLong {
				discarded: u64::try_from(MAX_REQUEST_BYTES + 1).unwrap()
			}]
		);
	}
}

#[test]
fn a_carriage_return_before_the_line_feed_is_not_counted() {
	let at_limit = vec![b'a'; MAX_REQUEST_BYTES];
	let mut input = at_limit.clone();
	input.extend_from_slice(b"\r\n");
	assert_eq!(lines_of(&input, 4096), vec![LineEvent::Line(at_limit)]);

	let mut over = vec![b'a'; MAX_REQUEST_BYTES + 1];
	over.extend_from_slice(b"\r\n");
	assert!(matches!(
		lines_of(&over, 4096).as_slice(),
		[LineEvent::TooLong { .. }]
	));
}

#[test]
fn lines_are_split_on_line_feeds_and_the_session_continues_after_a_refusal() {
	let mut input = b"{\"a\":1}\r\n\n".to_vec();
	input.extend(std::iter::repeat_n(b'x', MAX_REQUEST_BYTES + 10));
	input.extend_from_slice(b"\n{\"b\":2}\nlast");
	for step in [1, 3, 100, usize::MAX] {
		assert_eq!(
			lines_of(&input, step),
			vec![
				line(b"{\"a\":1}"),
				line(b""),
				LineEvent::TooLong {
					discarded: u64::try_from(MAX_REQUEST_BYTES + 10).unwrap()
				},
				line(b"{\"b\":2}"),
				line(b"last"),
			],
			"step {step}"
		);
	}
}

#[test]
fn an_oversized_line_cut_by_the_end_of_the_input_is_still_refused_once() {
	let input = vec![b'x'; MAX_REQUEST_BYTES + 5];
	assert_eq!(
		lines_of(&input, 4096),
		vec![LineEvent::TooLong {
			discarded: u64::try_from(MAX_REQUEST_BYTES + 5).unwrap()
		}]
	);
	assert_eq!(lines_of(b"", 4096), vec![]);
	assert_eq!(lines_of(b"\n", 4096), vec![line(b"")]);
}

/// Produces `remaining` bytes of `a` without ever holding them, then the tail.
struct Endless {
	remaining: u64,
	served: Rc<Cell<u64>>,
	tail: &'static [u8],
}

impl AsyncRead for Endless {
	fn poll_read(
		mut self: Pin<&mut Self>,
		_cx: &mut Context<'_>,
		buf: &mut ReadBuf<'_>,
	) -> Poll<io::Result<()>> {
		if self.remaining > 0 {
			let n = usize::try_from(self.remaining)
				.unwrap_or(usize::MAX)
				.min(buf.remaining());
			buf.put_slice(&vec![b'a'; n]);
			self.remaining -= n as u64;
			self.served.set(self.served.get() + n as u64);
		} else if !self.tail.is_empty() {
			let n = self.tail.len().min(buf.remaining());
			let (now, rest) = self.tail.split_at(n);
			buf.put_slice(now);
			self.tail = rest;
		}
		Poll::Ready(Ok(()))
	}
}

#[test]
fn a_line_of_100_mebibytes_is_read_in_constant_memory() {
	const TOTAL: u64 = 100 * 1024 * 1024;
	let served = Rc::new(Cell::new(0));
	block_on(async {
		let source = Endless {
			remaining: TOTAL,
			served: Rc::clone(&served),
			tail: b"\n{\"ok\":1}\n",
		};
		let mut reader = LineReader::new(BufReader::with_capacity(64 * 1024, source));
		assert_eq!(
			reader.next_line().await.unwrap(),
			Some(LineEvent::TooLong { discarded: TOTAL })
		);
		assert_eq!(reader.next_line().await.unwrap(), Some(line(b"{\"ok\":1}")));
		assert_eq!(reader.next_line().await.unwrap(), None);
		assert!(
			reader.peak_buffered() <= MAX_REQUEST_BYTES + 1,
			"the reader held {} bytes",
			reader.peak_buffered()
		);
	});
	assert_eq!(
		served.get(),
		TOTAL,
		"the whole line went through the reader"
	);
}

/// Hands out one piece per read and is not ready once after each piece.
struct Pausing {
	pieces: Vec<Vec<u8>>,
	ready: bool,
}

impl AsyncRead for Pausing {
	fn poll_read(
		mut self: Pin<&mut Self>,
		_cx: &mut Context<'_>,
		buf: &mut ReadBuf<'_>,
	) -> Poll<io::Result<()>> {
		self.ready = !self.ready;
		if !self.ready {
			return Poll::Pending;
		}
		if !self.pieces.is_empty() {
			let piece = self.pieces.remove(0);
			buf.put_slice(&piece);
		}
		Poll::Ready(Ok(()))
	}
}

/// The events when the caller drops the future of `next_line` each time that it is not ready, as
/// `tokio::select!` does.
fn lines_with_dropped_futures(pieces: Vec<Vec<u8>>) -> Vec<LineEvent> {
	let input = Pausing {
		pieces,
		ready: false,
	};
	let mut reader = LineReader::new(BufReader::with_capacity(MAX_REQUEST_BYTES, input));
	let mut cx = Context::from_waker(std::task::Waker::noop());
	let mut out = Vec::new();
	loop {
		let polled = std::pin::pin!(reader.next_line()).poll(&mut cx);
		match polled {
			Poll::Pending => {}
			Poll::Ready(event) => match event.unwrap() {
				Some(event) => out.push(event),
				None => return out,
			},
		}
	}
}

#[test]
fn a_dropped_read_never_turns_the_rest_of_a_line_into_a_new_line() {
	assert_eq!(
		lines_with_dropped_futures(vec![
			b"first ".to_vec(),
			b"half
next
"
			.to_vec()
		]),
		vec![line(b"first half"), line(b"next")]
	);
	// The rest of a line that is too long is not a line either.
	let big = vec![b'a'; MAX_REQUEST_BYTES];
	assert_eq!(
		lines_with_dropped_futures(vec![
			big.clone(),
			big,
			b"{\"forged\":1}
next
"
			.to_vec()
		]),
		vec![
			LineEvent::TooLong {
				discarded: u64::try_from(2 * MAX_REQUEST_BYTES + 12).unwrap()
			},
			line(b"next")
		]
	);
}

// ---- the nesting depth ----

fn arrays(depth: usize) -> Vec<u8> {
	let mut v = vec![b'['; depth];
	v.extend(std::iter::repeat_n(b']', depth));
	v
}

fn objects(depth: usize) -> Vec<u8> {
	let mut v = Vec::new();
	for _ in 0..depth {
		v.extend_from_slice(b"{\"a\":");
	}
	v.push(b'1');
	v.extend(std::iter::repeat_n(b'}', depth));
	v
}

#[test]
fn nesting_of_32_is_accepted_and_33_is_refused() {
	assert_eq!(check_nesting(&arrays(32)), Ok(()));
	assert_eq!(check_nesting(&arrays(33)), Err(LimitError::TooDeep));
	assert_eq!(check_nesting(&objects(32)), Ok(()));
	assert_eq!(check_nesting(&objects(33)), Err(LimitError::TooDeep));
	let mut mixed = b"{\"a\":[".repeat(16);
	mixed.push(b'1');
	mixed.extend(b"]}".repeat(16));
	assert_eq!(check_nesting(&mixed), Ok(()));
	let mut deeper = b"{\"a\":[".repeat(17);
	deeper.push(b'1');
	deeper.extend(b"]}".repeat(17));
	assert_eq!(check_nesting(&deeper), Err(LimitError::TooDeep));
}

#[test]
fn nesting_counts_open_brackets_not_their_total() {
	let sequential = b"[[[1]]]".repeat(1000);
	assert_eq!(check_nesting(&sequential), Ok(()));
	let wide = format!("[{}]", "[1],".repeat(5000) + "[2]");
	assert_eq!(check_nesting(wide.as_bytes()), Ok(()));
}

#[test]
fn brackets_inside_strings_do_not_count_and_escapes_are_understood() {
	let text = format!("{{\"a\":\"{}\"}}", "[".repeat(100));
	assert_eq!(check_nesting(text.as_bytes()), Ok(()));
	let escaped = format!("{{\"a\":\"\\\"{}\"}}", "[".repeat(100));
	assert_eq!(check_nesting(escaped.as_bytes()), Ok(()));
	// An escaped backslash does not escape the quote after it: the string ends and the brackets count.
	let after = format!("{{\"a\":\"\\\\\"{}", "[".repeat(40));
	assert_eq!(check_nesting(after.as_bytes()), Err(LimitError::TooDeep));
	let key = format!("{{\"{}\":1}}", "{".repeat(100));
	assert_eq!(check_nesting(key.as_bytes()), Ok(()));
}

#[test]
fn unbalanced_input_cannot_reach_below_zero_or_hide_a_deep_nest() {
	assert_eq!(check_nesting(b"]]]]]]"), Ok(()));
	let mut input = b"}}}}".to_vec();
	input.extend(arrays(33));
	assert_eq!(check_nesting(&input), Err(LimitError::TooDeep));
	assert_eq!(check_nesting(b""), Ok(()));
	assert_eq!(check_nesting(&[0xff, b'[', 0xfe]), Ok(()));
}

// ---- the rate limiter ----

#[derive(Clone)]
struct Manual(Rc<Cell<Duration>>);

impl Manual {
	fn at(ms: u64) -> Self {
		Self(Rc::new(Cell::new(Duration::from_millis(ms))))
	}
	fn set(&self, ms: u64) {
		self.0.set(Duration::from_millis(ms));
	}
}

impl Clock for Manual {
	fn now(&self) -> Duration {
		self.0.get()
	}
}

#[test]
fn the_31st_message_in_a_window_is_refused_and_the_window_slides() {
	let clock = Manual::at(1_000);
	let mut limiter = RateLimiter::new(clock.clone());
	for i in 0..RATE_REQUESTS {
		assert_eq!(limiter.admit(), Ok(()), "message {i}");
	}
	assert_eq!(limiter.admit(), Err(LimitError::RateExceeded));
	clock.set(1_000 + 9_999);
	assert_eq!(limiter.admit(), Err(LimitError::RateExceeded));
	clock.set(1_000 + 10_000);
	assert_eq!(limiter.admit(), Ok(()), "the window has slid past them");
	assert_eq!(limiter.admit(), Ok(()));
}

#[test]
fn messages_spread_over_time_leave_places_one_by_one() {
	let clock = Manual::at(0);
	let mut limiter = RateLimiter::new(clock.clone());
	for i in 0..30u64 {
		clock.set(i * 100);
		assert_eq!(limiter.admit(), Ok(()), "message {i}");
	}
	clock.set(5_000);
	assert_eq!(limiter.admit(), Err(LimitError::RateExceeded));
	clock.set(10_000);
	assert_eq!(limiter.admit(), Ok(()), "the first of them is 10 s old");
	assert_eq!(limiter.admit(), Err(LimitError::RateExceeded));
	clock.set(10_100);
	assert_eq!(limiter.admit(), Ok(()), "the second of them is 10 s old");
	assert_eq!(limiter.admit(), Err(LimitError::RateExceeded));
}

#[test]
fn a_refused_message_does_not_take_a_place() {
	let clock = Manual::at(0);
	let mut limiter = RateLimiter::new(clock.clone());
	for _ in 0..30 {
		limiter.admit().unwrap();
	}
	for _ in 0..1000 {
		assert_eq!(limiter.admit(), Err(LimitError::RateExceeded));
	}
	clock.set(10_000);
	for i in 0..30 {
		assert_eq!(limiter.admit(), Ok(()), "message {i} after the flood");
	}
}

#[test]
fn a_clock_that_goes_back_does_not_free_places_or_panic() {
	let clock = Manual::at(50_000);
	let mut limiter = RateLimiter::new(clock.clone());
	for _ in 0..30 {
		limiter.admit().unwrap();
	}
	clock.set(1_000);
	assert_eq!(limiter.admit(), Err(LimitError::RateExceeded));
}

// ---- the job gate ----

#[test]
fn the_fifth_concurrent_job_is_refused_until_one_ends() {
	let gate = JobGate::new();
	let mut permits: Vec<_> = (0..MAX_CONCURRENT_JOBS)
		.map(|_| gate.try_acquire().unwrap())
		.collect();
	assert_eq!(gate.try_acquire().unwrap_err(), LimitError::TooManyJobs);
	drop(permits.pop());
	let again = gate.try_acquire().unwrap();
	assert_eq!(gate.try_acquire().unwrap_err(), LimitError::TooManyJobs);
	drop(again);
	drop(permits);
	assert!(gate.try_acquire().is_ok());
}

#[test]
fn competing_threads_never_hold_more_than_the_limit() {
	let gate = JobGate::new();
	let held = std::sync::Arc::new(std::sync::Barrier::new(9));
	let release = std::sync::Arc::new(std::sync::Barrier::new(9));
	let handles: Vec<_> = (0..8)
		.map(|_| {
			let (gate, held, release) = (gate.clone(), held.clone(), release.clone());
			std::thread::spawn(move || {
				let permit = gate.try_acquire();
				let got = permit.is_ok();
				held.wait();
				release.wait();
				got
			})
		})
		.collect();
	held.wait();
	assert_eq!(gate.try_acquire().unwrap_err(), LimitError::TooManyJobs);
	release.wait();
	let winners = handles
		.into_iter()
		.map(|h| h.join().unwrap())
		.filter(|got| *got)
		.count();
	assert_eq!(winners, MAX_CONCURRENT_JOBS);
	assert!(gate.try_acquire().is_ok(), "every place came back");
}

#[test]
fn the_errors_say_which_limit_without_echoing_any_input() {
	for (error, text) in [
		(LimitError::RequestTooLarge, "the request is too large"),
		(LimitError::TooDeep, "the request is nested too deeply"),
		(
			LimitError::RateExceeded,
			"too many requests in a short time",
		),
		(LimitError::TooManyJobs, "too many jobs are running"),
	] {
		assert_eq!(error.to_string(), text);
	}
}
