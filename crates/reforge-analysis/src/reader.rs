#![cfg_attr(
	not(test),
	expect(dead_code, reason = "remaining helpers get callers in TASK-032")
)]

use crate::error::ElfError;

/// Bounds-checked little-endian cursor over untrusted bytes.
///
/// Every method returns an error instead of panicking; offsets use checked
/// arithmetic.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
	bytes: &'a [u8],
	pos: usize,
}

impl<'a> Reader<'a> {
	/// Starts at offset 0.
	#[must_use]
	pub fn new(bytes: &'a [u8]) -> Self {
		Self { bytes, pos: 0 }
	}

	/// Starts at `offset`; an offset past the end is an error.
	///
	/// # Errors
	///
	/// [`ElfError::OutOfRange`] when `offset` is beyond the end of `bytes`.
	pub fn at(bytes: &'a [u8], offset: usize) -> Result<Self, ElfError> {
		if offset > bytes.len() {
			return Err(ElfError::OutOfRange {
				offset,
				len: 0,
				size: bytes.len(),
			});
		}
		Ok(Self { bytes, pos: offset })
	}

	/// Current offset.
	#[must_use]
	pub fn position(&self) -> usize {
		self.pos
	}

	/// Bytes left after the current offset.
	#[must_use]
	pub fn remaining(&self) -> usize {
		self.bytes.len().saturating_sub(self.pos)
	}

	fn out_of_range(&self, len: usize) -> ElfError {
		ElfError::OutOfRange {
			offset: self.pos,
			len,
			size: self.bytes.len(),
		}
	}

	/// Reads `len` bytes and advances.
	///
	/// # Errors
	///
	/// [`ElfError::OutOfRange`] when fewer than `len` bytes remain or the end
	/// offset overflows.
	pub fn slice(&mut self, len: usize) -> Result<&'a [u8], ElfError> {
		let end = self
			.pos
			.checked_add(len)
			.ok_or_else(|| self.out_of_range(len))?;
		let out = self
			.bytes
			.get(self.pos..end)
			.ok_or_else(|| self.out_of_range(len))?;
		self.pos = end;
		Ok(out)
	}

	/// Skips `len` bytes.
	///
	/// # Errors
	///
	/// Same as [`Reader::slice`].
	pub fn skip(&mut self, len: usize) -> Result<(), ElfError> {
		self.slice(len).map(|_| ())
	}

	fn array<const N: usize>(&mut self) -> Result<[u8; N], ElfError> {
		let start = self.pos;
		let s = self.slice(N)?;
		<[u8; N]>::try_from(s).map_err(|_| ElfError::OutOfRange {
			offset: start,
			len: N,
			size: self.bytes.len(),
		})
	}

	/// Reads one byte.
	///
	/// # Errors
	///
	/// [`ElfError::OutOfRange`] at the end of input.
	pub fn u8(&mut self) -> Result<u8, ElfError> {
		self.array::<1>().map(|[b]| b)
	}

	/// Reads a little-endian `u16`.
	///
	/// # Errors
	///
	/// [`ElfError::OutOfRange`] at the end of input.
	pub fn u16(&mut self) -> Result<u16, ElfError> {
		self.array().map(u16::from_le_bytes)
	}

	/// Reads a little-endian `u32`.
	///
	/// # Errors
	///
	/// [`ElfError::OutOfRange`] at the end of input.
	pub fn u32(&mut self) -> Result<u32, ElfError> {
		self.array().map(u32::from_le_bytes)
	}

	/// Reads a NUL-terminated string of at most `max_len` bytes (terminator
	/// excluded) and advances past the terminator.
	///
	/// # Errors
	///
	/// [`ElfError::OutOfRange`] when no terminator occurs within `max_len + 1`
	/// bytes or before the end of input.
	pub fn cstr(&mut self, max_len: usize) -> Result<&'a [u8], ElfError> {
		let window = max_len.saturating_add(1);
		let rest = self.bytes.get(self.pos..).unwrap_or_default();
		let rest = rest.get(..window.min(rest.len())).unwrap_or_default();
		let Some(n) = rest.iter().position(|&b| b == 0) else {
			return Err(self.out_of_range(window));
		};
		let s = self.slice(n)?;
		self.skip(1)?;
		Ok(s)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn reads_little_endian_and_advances() {
		let mut r = Reader::new(&[1, 2, 3, 4, 5, 6, 7]);
		assert_eq!(r.u8(), Ok(1));
		assert_eq!(r.u16(), Ok(0x0302));
		assert_eq!(r.u32(), Ok(0x0706_0504));
		assert_eq!(r.remaining(), 0);
		assert!(r.u8().is_err());
	}

	#[test]
	fn rejects_out_of_range_without_advancing() {
		let mut r = Reader::new(&[1, 2, 3]);
		assert!(r.u32().is_err());
		assert_eq!(r.position(), 0);
		assert_eq!(r.slice(3), Ok(&[1u8, 2, 3][..]));
	}

	#[test]
	fn rejects_length_overflow() {
		let mut r = Reader::at(&[0; 8], 4).unwrap();
		assert!(r.slice(usize::MAX).is_err());
		assert!(r.skip(usize::MAX - 2).is_err());
		assert_eq!(r.position(), 4);
	}

	#[test]
	fn at_rejects_offset_past_end_but_allows_end() {
		assert!(Reader::at(&[0; 4], 5).is_err());
		assert!(Reader::at(&[0; 4], usize::MAX).is_err());
		assert_eq!(Reader::at(&[0; 4], 4).unwrap().remaining(), 0);
	}

	#[test]
	fn cstr_reads_terminated_strings() {
		let mut r = Reader::new(b"abc\x00de\x00");
		assert_eq!(r.cstr(8), Ok(&b"abc"[..]));
		assert_eq!(r.cstr(2), Ok(&b"de"[..]));
		assert_eq!(r.remaining(), 0);
	}

	#[test]
	fn cstr_empty_string_and_boundary() {
		assert_eq!(Reader::new(b"\x00").cstr(0), Ok(&b""[..]));
		assert_eq!(Reader::new(b"ab\x00").cstr(2), Ok(&b"ab"[..]));
		assert!(Reader::new(b"abc\x00").cstr(2).is_err());
	}

	#[test]
	fn cstr_without_terminator_is_an_error() {
		assert!(Reader::new(b"abc").cstr(usize::MAX).is_err());
		assert!(Reader::new(b"").cstr(4).is_err());
	}
}
