//! Streaming SHA-256 of image bytes.

use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::error::DiscError;

/// Size of the read buffer; hashing memory never exceeds this.
pub(crate) const BUFFER_BYTES: usize = 4 * 1024 * 1024;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// A SHA-256 digest as 64 lowercase hexadecimal characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Sha256Hex(String);

/// The text is not 64 lowercase hexadecimal characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sha256ParseError;

impl fmt::Display for Sha256ParseError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("expected 64 lowercase hexadecimal characters")
	}
}

impl std::error::Error for Sha256ParseError {}

impl Sha256Hex {
	/// The digest text.
	#[must_use]
	pub fn as_str(&self) -> &str {
		&self.0
	}

	pub(crate) fn from_digest(digest: &[u8]) -> Self {
		const HEX: &[u8; 16] = b"0123456789abcdef";
		let mut out = String::with_capacity(digest.len() * 2);
		for &b in digest {
			out.push(char::from(HEX[usize::from(b >> 4)]));
			out.push(char::from(HEX[usize::from(b & 15)]));
		}
		Self(out)
	}
}

impl fmt::Display for Sha256Hex {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

impl FromStr for Sha256Hex {
	type Err = Sha256ParseError;

	fn from_str(s: &str) -> Result<Self, Self::Err> {
		if s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
			Ok(Self(s.to_owned()))
		} else {
			Err(Sha256ParseError)
		}
	}
}

/// Hashes `reader` until end of stream, reporting `(done, total)` and honouring `cancel`.
///
/// Cancellation is checked before each buffer is read. Read errors are `RF-DISC-008`.
pub(crate) fn hash_reader(
	reader: &mut dyn Read,
	total: u64,
	buffer_bytes: usize,
	progress: &mut dyn FnMut(u64, u64),
	cancel: &AtomicBool,
) -> Result<(Sha256Hex, u64), DiscError> {
	pump(
		reader,
		None,
		total,
		buffer_bytes,
		progress,
		cancel,
		DiscError::HashRead,
	)
}

/// Streams `reader` through SHA-256, optionally copying every buffer to `sink` first.
///
/// `read_error` maps a read failure to the error the caller wants; a sink failure is
/// `RF-DISC-001`. The digest covers exactly the bytes handed to the sink.
pub(crate) fn pump(
	reader: &mut dyn Read,
	mut sink: Option<&mut dyn Write>,
	total: u64,
	buffer_bytes: usize,
	progress: &mut dyn FnMut(u64, u64),
	cancel: &AtomicBool,
	read_error: fn(ErrorKind) -> DiscError,
) -> Result<(Sha256Hex, u64), DiscError> {
	// One byte past `total` is enough for the caller to see the source grew; reading to EOF
	// would let a growing file push unbounded bytes into the sink first.
	let mut reader = reader.take(total.saturating_add(1));
	let mut hasher = Sha256::new();
	let mut buf = vec![0u8; buffer_bytes.max(1)];
	let (mut done, mut last_report) = (0u64, Instant::now());
	loop {
		if cancel.load(Ordering::Relaxed) {
			return Err(DiscError::Cancelled);
		}
		let n = match reader.read(&mut buf) {
			Ok(0) => break,
			Ok(n) => n,
			Err(e) if e.kind() == ErrorKind::Interrupted => continue,
			Err(e) => return Err(read_error(e.kind())),
		};
		let chunk = buf.get(..n).unwrap_or_default();
		if let Some(out) = sink.as_mut() {
			out.write_all(chunk)
				.map_err(|e| DiscError::io(&e, "writing the exported image"))?;
		}
		hasher.update(chunk);
		done += n as u64;
		if last_report.elapsed() >= PROGRESS_INTERVAL {
			progress(done, total);
			last_report = Instant::now();
		}
	}
	progress(done, total.max(done));
	Ok((Sha256Hex::from_digest(&hasher.finalize()), done))
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::io::Cursor;

	const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
	const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

	fn run(data: &[u8], buffer: usize) -> (Sha256Hex, Vec<(u64, u64)>) {
		let mut calls = Vec::new();
		let (h, done) = hash_reader(
			&mut Cursor::new(data),
			data.len() as u64,
			buffer,
			&mut |d, t| calls.push((d, t)),
			&AtomicBool::new(false),
		)
		.unwrap();
		assert_eq!(done, data.len() as u64);
		(h, calls)
	}

	#[test]
	fn a_growing_source_is_read_at_most_one_byte_past_the_recorded_size() {
		let mut sink = Vec::new();
		let (_, done) = pump(
			&mut std::io::repeat(7),
			Some(&mut sink),
			1000,
			64,
			&mut |_, _| {},
			&AtomicBool::new(false),
			DiscError::HashRead,
		)
		.unwrap();
		assert_eq!(done, 1001, "one extra byte is enough to detect growth");
		assert_eq!(sink.len(), 1001);
		let (_, done) = hash_reader(
			&mut std::io::repeat(7),
			10,
			4,
			&mut |_, _| {},
			&AtomicBool::new(false),
		)
		.unwrap();
		assert_eq!(done, 11);
	}

	#[test]
	fn published_vectors() {
		assert_eq!(run(b"", 16).0.as_str(), EMPTY);
		assert_eq!(run(b"abc", 2).0.as_str(), ABC);
	}

	#[test]
	fn three_mib_matches_independent_accumulation() {
		let data = crate::test_support::deterministic_bytes(3, 3 * 1024 * 1024);
		let mut reference = Sha256::new();
		for chunk in data.chunks(777) {
			reference.update(chunk);
		}
		let expected = Sha256Hex::from_digest(&reference.finalize());
		let (h, calls) = run(&data, BUFFER_BYTES);
		assert_eq!(h, expected);
		assert_eq!(calls.last(), Some(&(data.len() as u64, data.len() as u64)));
	}

	#[test]
	fn progress_always_ends_at_total() {
		assert_eq!(run(b"", 4).1, vec![(0, 0)]);
		assert_eq!(run(b"abcdef", 4).1.last(), Some(&(6, 6)));
	}

	struct Counting<'a> {
		inner: Cursor<Vec<u8>>,
		reads: usize,
		cancel: &'a AtomicBool,
	}

	impl Read for Counting<'_> {
		fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
			self.reads += 1;
			self.cancel.store(true, Ordering::Relaxed);
			self.inner.read(buf)
		}
	}

	#[test]
	fn cancel_returns_within_one_buffer() {
		let cancel = AtomicBool::new(false);
		let mut r = Counting {
			inner: Cursor::new(vec![0u8; 1000]),
			reads: 0,
			cancel: &cancel,
		};
		let e = hash_reader(&mut r, 1000, 10, &mut |_, _| {}, &cancel).unwrap_err();
		assert_eq!(e, DiscError::Cancelled);
		assert_eq!(r.reads, 1);
		assert_eq!(e.code(), None);
	}

	struct Failing;

	impl Read for Failing {
		fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
			Err(std::io::Error::new(
				ErrorKind::PermissionDenied,
				"secret/path",
			))
		}
	}

	#[test]
	fn read_error_is_rf_disc_008() {
		let e =
			hash_reader(&mut Failing, 1, 8, &mut |_, _| {}, &AtomicBool::new(false)).unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-008"));
		assert!(!e.to_string().contains("secret"));
	}

	#[test]
	fn hex_text_round_trips_and_validates() {
		let h: Sha256Hex = ABC.parse().unwrap();
		assert_eq!(h.to_string(), ABC);
		assert!(ABC.to_uppercase().parse::<Sha256Hex>().is_err());
		assert!("abc".parse::<Sha256Hex>().is_err());
		assert!(format!("{}g", &ABC[..63]).parse::<Sha256Hex>().is_err());
	}

	struct Zeros {
		left: u64,
		largest_buffer: usize,
	}

	impl Read for Zeros {
		fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
			self.largest_buffer = self.largest_buffer.max(buf.len());
			let n = usize::try_from(self.left)
				.unwrap_or(usize::MAX)
				.min(buf.len());
			buf[..n].fill(0);
			self.left -= n as u64;
			Ok(n)
		}
	}

	#[test]
	fn memory_stays_at_one_buffer_for_a_64_mib_stream() {
		let total = 64 * 1024 * 1024;
		let mut r = Zeros {
			left: total,
			largest_buffer: 0,
		};
		let (_, done) = hash_reader(
			&mut r,
			total,
			BUFFER_BYTES,
			&mut |_, _| {},
			&AtomicBool::new(false),
		)
		.unwrap();
		assert_eq!(done, total);
		assert_eq!(r.largest_buffer, BUFFER_BYTES);
	}
}
