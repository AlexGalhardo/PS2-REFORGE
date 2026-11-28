//! PINE wire codec: framing, opcodes, requests, replies and batches.
//!
//! # Protocol source (epic D-1)
//!
//! Primary source: the public PINE draft standard, file `standard/draft.dtd`
//! of the repository `github.com/GovanifY/pine` (MIT licence). Sections cited
//! below are quoted by their titles. Secondary source, used only to resolve a
//! numbering error in the draft: the public enum `PINECommand` of the MIT
//! crate `pine-ipc-rs` 1.0.2 (`docs.rs/pine-ipc/1.0.2`). No third-party code
//! was read; only these documented facts are used.
//!
//! ## Framing (section "Messages")
//!
//! Every message starts with a `u32` little-endian size of the WHOLE message,
//! including the size field itself. A request is `size, u8 opcode, arguments`;
//! an answer is `size, u8 result code, arguments`. Example request
//! `MsgRead8` of `0x00347D34`: `09 00 00 00 | 00 | 34 7d 34 00`. Example
//! answer with value 0: `06 00 00 00 | 00 | 00`.
//!
//! ## Result codes (section "Answers")
//!
//! `0x00` OK, `0xFF` FAIL. Special opcodes: `0xFF` unimplemented, `0xF0` to
//! `0xFE` reserved for multiple-opcode commands, `0xD0` to `0xEF`
//! target-specific.
//!
//! ## Opcodes (section "Requests")
//!
//! | Opcode | Value | Request arguments | Answer arguments |
//! | --- | --- | --- | --- |
//! | Read8 | 0 | `u32 mem` | `u8 val` |
//! | Read16 | 1 | `u32 mem` | `u16 val` |
//! | Read32 | 2 | `u32 mem` | `u32 val` |
//! | Read64 | 3 | `u32 mem` | `u64 val` |
//! | Write8 to Write64 | 4 to 7 | `u32 mem, value` | none (NEVER emitted, D-3) |
//! | Version | 8 | none | `u32 size, char[size]` |
//! | `SaveState` | 9 | `u8 sta` | none (NEVER emitted, D-3) |
//! | `LoadState` | 10 | `u8 sta` | none (NEVER emitted, D-3) |
//! | Title | 11 | none | `u32 size, char[size]` |
//! | ID | 12 | none | `u32 size, char[size]` |
//! | Status | 15 | none | `u32 status` (0 Running, 1 Paused, 2 Shutdown) |
//!
//! Discrepancy: the draft lists `Title=10, ID=11, UUID=12, GameVersion=13,
//! Status=14` after `LoadState=10`, which duplicates 10 and is an editing
//! error. The MIT client enum gives `Title=11, ID=12, UUID=13,
//! GameVersion=14, Status=15`, consistent with `LoadState=10`. This crate
//! uses `Title=11, ID=12, Status=15` (orchestrator decision). The table lives
//! in exactly one place, [`Opcode::code`], so it can be changed in one line.
//!
//! ## Batches (section "Batch messages")
//!
//! A batch request is ONE size header followed by the concatenated requests
//! without their own size headers (example: `0e 00 00 00 | 00 34 7d 34 00 |
//! 00 34 7d 34 00`). A batch answer is ONE size header, ONE result code, then
//! the concatenated answer arguments. Answers carry no identifiers, so the
//! client relocates answer arguments by the known sizes of the requests it
//! sent. A single request is simply a batch of one. String requests are never
//! batched by this crate.
//!
//! ## Limits
//!
//! The draft documents no maximum message size. This crate caps every
//! message at [`MAX_MESSAGE_SIZE`] and treats every size field as hostile:
//! the cap is checked before any allocation.

use std::io::Read;

use crate::OracleError;

/// Largest message (size field included) accepted or produced: 1 MiB.
pub const MAX_MESSAGE_SIZE: usize = 1 << 20;
/// Smallest valid message: size field plus one opcode or result byte.
pub const MIN_MESSAGE_SIZE: usize = 5;
/// Largest number of requests in one batch, chosen so that the answer to a
/// batch of `Read64` (8 bytes of payload each) stays far below the cap.
pub const MAX_BATCH_REQUESTS: usize = 8192;
/// Largest accepted string in a `Version`, `Title` or `ID` answer.
pub const MAX_STRING_LEN: usize = 4096;

const RESULT_OK: u8 = 0x00;
const RESULT_FAIL: u8 = 0xFF;

/// The read-only opcodes this crate can emit. Write and state opcodes have no
/// variant on purpose (D-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opcode {
	/// Read one byte.
	Read8,
	/// Read a 16-bit value.
	Read16,
	/// Read a 32-bit value.
	Read32,
	/// Read a 64-bit value.
	Read64,
	/// Emulator version string.
	Version,
	/// Title of the running game.
	Title,
	/// Game identifier string.
	GameId,
	/// Emulator status.
	Status,
}

impl Opcode {
	/// The single place where opcode numbers are defined.
	#[must_use]
	pub const fn code(self) -> u8 {
		match self {
			Self::Read8 => 0,
			Self::Read16 => 1,
			Self::Read32 => 2,
			Self::Read64 => 3,
			Self::Version => 8,
			Self::Title => 11,
			Self::GameId => 12,
			Self::Status => 15,
		}
	}

	/// Inverse of [`Opcode::code`]; `None` for every other number, including
	/// the write and state opcodes.
	#[must_use]
	pub const fn from_code(code: u8) -> Option<Self> {
		match code {
			0 => Some(Self::Read8),
			1 => Some(Self::Read16),
			2 => Some(Self::Read32),
			3 => Some(Self::Read64),
			8 => Some(Self::Version),
			11 => Some(Self::Title),
			12 => Some(Self::GameId),
			15 => Some(Self::Status),
			_ => None,
		}
	}
}

/// One read-only request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
	/// Read 8 bits at an address.
	Read8(u32),
	/// Read 16 bits at an address.
	Read16(u32),
	/// Read 32 bits at an address.
	Read32(u32),
	/// Read 64 bits at an address.
	Read64(u32),
	/// Ask for the emulator version.
	Version,
	/// Ask for the game title.
	Title,
	/// Ask for the game identifier.
	GameId,
	/// Ask for the emulator status.
	Status,
}

impl Request {
	/// Opcode of this request.
	#[must_use]
	pub const fn opcode(self) -> Opcode {
		match self {
			Self::Read8(_) => Opcode::Read8,
			Self::Read16(_) => Opcode::Read16,
			Self::Read32(_) => Opcode::Read32,
			Self::Read64(_) => Opcode::Read64,
			Self::Version => Opcode::Version,
			Self::Title => Opcode::Title,
			Self::GameId => Opcode::GameId,
			Self::Status => Opcode::Status,
		}
	}

	const fn is_read(self) -> bool {
		matches!(
			self,
			Self::Read8(_) | Self::Read16(_) | Self::Read32(_) | Self::Read64(_)
		)
	}
}

/// Emulator status reported by the `Status` request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmuStatus {
	/// Code 0.
	Running,
	/// Code 1.
	Paused,
	/// Code 2.
	Shutdown,
}

impl EmuStatus {
	/// Wire value of the status.
	#[must_use]
	pub const fn code(self) -> u32 {
		match self {
			Self::Running => 0,
			Self::Paused => 1,
			Self::Shutdown => 2,
		}
	}

	/// Parses a wire value; `None` when out of range.
	#[must_use]
	pub const fn from_code(code: u32) -> Option<Self> {
		match code {
			0 => Some(Self::Running),
			1 => Some(Self::Paused),
			2 => Some(Self::Shutdown),
			_ => None,
		}
	}
}

/// The decoded answer argument of one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
	/// Answer to `Read8`.
	U8(u8),
	/// Answer to `Read16`.
	U16(u16),
	/// Answer to `Read32`.
	U32(u32),
	/// Answer to `Read64`.
	U64(u64),
	/// Answer to `Version`, `Title` or `ID`.
	Text(String),
	/// Answer to `Status`.
	Status(EmuStatus),
}

fn protocol(msg: &str) -> OracleError {
	OracleError::Protocol(msg.to_owned())
}

fn limit(msg: &str) -> OracleError {
	OracleError::Limit(msg.to_owned())
}

/// Bounds-checked cursor over a byte slice; never panics.
struct Reader<'a> {
	buf: &'a [u8],
	pos: usize,
}

impl<'a> Reader<'a> {
	fn new(buf: &'a [u8]) -> Self {
		Self { buf, pos: 0 }
	}

	fn remaining(&self) -> usize {
		self.buf.len().saturating_sub(self.pos)
	}

	fn take(&mut self, n: usize) -> Result<&'a [u8], OracleError> {
		let end = self
			.pos
			.checked_add(n)
			.ok_or_else(|| protocol("length overflow"))?;
		let s = self
			.buf
			.get(self.pos..end)
			.ok_or_else(|| protocol("message is truncated"))?;
		self.pos = end;
		Ok(s)
	}

	fn array<const N: usize>(&mut self) -> Result<[u8; N], OracleError> {
		self.take(N)?
			.try_into()
			.map_err(|_| protocol("message is truncated"))
	}

	fn u8(&mut self) -> Result<u8, OracleError> {
		Ok(u8::from_le_bytes(self.array()?))
	}

	fn u16(&mut self) -> Result<u16, OracleError> {
		Ok(u16::from_le_bytes(self.array()?))
	}

	fn u32(&mut self) -> Result<u32, OracleError> {
		Ok(u32::from_le_bytes(self.array()?))
	}

	fn u64(&mut self) -> Result<u64, OracleError> {
		Ok(u64::from_le_bytes(self.array()?))
	}
}

/// Validates a size header and returns the total message size.
///
/// # Errors
///
/// [`OracleError::Limit`] above [`MAX_MESSAGE_SIZE`], [`OracleError::Protocol`]
/// below [`MIN_MESSAGE_SIZE`].
pub fn parse_size_header(header: [u8; 4]) -> Result<usize, OracleError> {
	let size = usize::try_from(u32::from_le_bytes(header))
		.map_err(|_| limit("size field does not fit the platform"))?;
	if size > MAX_MESSAGE_SIZE {
		return Err(limit("message size exceeds the cap"));
	}
	if size < MIN_MESSAGE_SIZE {
		return Err(protocol("message size is below the minimum"));
	}
	Ok(size)
}

/// Reads one whole message (size field included) from a stream.
///
/// The size field is validated before anything is allocated, and the buffer
/// grows only as bytes actually arrive, so a hostile size cannot force a
/// large allocation.
///
/// # Errors
///
/// Size errors from [`parse_size_header`], [`OracleError::Protocol`] when the
/// stream ends early, [`OracleError::Transport`] for other I/O failures
/// (timeouts included).
pub fn read_message<R: Read>(reader: &mut R) -> Result<Vec<u8>, OracleError> {
	let mut header = [0_u8; 4];
	reader.read_exact(&mut header).map_err(map_read_error)?;
	let size = parse_size_header(header)?;
	let body_len = size.saturating_sub(4);
	let mut msg = Vec::new();
	msg.extend_from_slice(&header);
	let got = reader
		.take(body_len as u64)
		.read_to_end(&mut msg)
		.map_err(map_read_error)?;
	if got != body_len {
		return Err(protocol(
			"connection ended before the whole message arrived",
		));
	}
	Ok(msg)
}

fn map_read_error(e: std::io::Error) -> OracleError {
	if e.kind() == std::io::ErrorKind::UnexpectedEof {
		protocol("connection ended before the whole message arrived")
	} else {
		OracleError::from(e)
	}
}

fn frame(body: &[u8]) -> Result<Vec<u8>, OracleError> {
	let total = body
		.len()
		.checked_add(4)
		.ok_or_else(|| limit("message size overflow"))?;
	if total > MAX_MESSAGE_SIZE {
		return Err(limit("message size exceeds the cap"));
	}
	let size = u32::try_from(total).map_err(|_| limit("message size overflow"))?;
	let mut out = Vec::with_capacity(total);
	out.extend_from_slice(&size.to_le_bytes());
	out.extend_from_slice(body);
	Ok(out)
}

fn push_request(body: &mut Vec<u8>, request: Request) {
	body.push(request.opcode().code());
	match request {
		Request::Read8(a) | Request::Read16(a) | Request::Read32(a) | Request::Read64(a) => {
			body.extend_from_slice(&a.to_le_bytes());
		}
		Request::Version | Request::Title | Request::GameId | Request::Status => {}
	}
}

/// Encodes one request as a complete message.
///
/// # Errors
///
/// Never fails for the current request set; the signature matches
/// [`encode_batch`].
pub fn encode_request(request: Request) -> Result<Vec<u8>, OracleError> {
	encode_batch(std::slice::from_ref(&request))
}

/// Encodes one or more requests as a single message (batch framing).
///
/// # Errors
///
/// [`OracleError::Setup`] for an empty batch or a batch of more than one
/// request containing a non-read request; [`OracleError::Limit`] above
/// [`MAX_BATCH_REQUESTS`] or [`MAX_MESSAGE_SIZE`].
pub fn encode_batch(requests: &[Request]) -> Result<Vec<u8>, OracleError> {
	if requests.is_empty() {
		return Err(OracleError::Setup(
			"a batch needs at least one request".into(),
		));
	}
	if requests.len() > MAX_BATCH_REQUESTS {
		return Err(limit("too many requests in one batch"));
	}
	if requests.len() > 1 && !requests.iter().copied().all(Request::is_read) {
		return Err(OracleError::Setup(
			"only read requests may be batched".into(),
		));
	}
	let mut body = Vec::with_capacity(requests.len().saturating_mul(5));
	for &r in requests {
		push_request(&mut body, r);
	}
	frame(&body)
}

/// Decodes a request message (single or batch) as a server would.
///
/// # Errors
///
/// [`OracleError::Protocol`] for a wrong size field, an unknown opcode, a
/// truncated argument or an empty body; [`OracleError::Limit`] for too many
/// requests or an oversized message.
pub fn decode_requests(message: &[u8]) -> Result<Vec<Request>, OracleError> {
	if message.len() > MAX_MESSAGE_SIZE {
		return Err(limit("message size exceeds the cap"));
	}
	let mut r = Reader::new(message);
	let size = r.u32()?;
	if usize::try_from(size).ok() != Some(message.len()) {
		return Err(protocol("size field does not match the message length"));
	}
	let mut out = Vec::new();
	while r.remaining() > 0 {
		if out.len() >= MAX_BATCH_REQUESTS {
			return Err(limit("too many requests in one batch"));
		}
		let code = r.u8()?;
		let op = Opcode::from_code(code).ok_or_else(|| protocol("unknown or forbidden opcode"))?;
		out.push(match op {
			Opcode::Read8 => Request::Read8(r.u32()?),
			Opcode::Read16 => Request::Read16(r.u32()?),
			Opcode::Read32 => Request::Read32(r.u32()?),
			Opcode::Read64 => Request::Read64(r.u32()?),
			Opcode::Version => Request::Version,
			Opcode::Title => Request::Title,
			Opcode::GameId => Request::GameId,
			Opcode::Status => Request::Status,
		});
	}
	if out.is_empty() {
		return Err(protocol("request message has no opcode"));
	}
	Ok(out)
}

/// Encodes a successful answer carrying the given reply arguments.
///
/// # Errors
///
/// [`OracleError::Limit`] when the answer would exceed [`MAX_MESSAGE_SIZE`]
/// or a string exceeds [`MAX_STRING_LEN`].
pub fn encode_reply(replies: &[Reply]) -> Result<Vec<u8>, OracleError> {
	let mut body = vec![RESULT_OK];
	for reply in replies {
		match reply {
			Reply::U8(v) => body.push(*v),
			Reply::U16(v) => body.extend_from_slice(&v.to_le_bytes()),
			Reply::U32(v) => body.extend_from_slice(&v.to_le_bytes()),
			Reply::U64(v) => body.extend_from_slice(&v.to_le_bytes()),
			Reply::Status(s) => body.extend_from_slice(&s.code().to_le_bytes()),
			Reply::Text(t) => {
				if t.len() > MAX_STRING_LEN {
					return Err(limit("string exceeds the cap"));
				}
				let n = u32::try_from(t.len()).map_err(|_| limit("string exceeds the cap"))?;
				body.extend_from_slice(&n.to_le_bytes());
				body.extend_from_slice(t.as_bytes());
			}
		}
		if body.len() > MAX_MESSAGE_SIZE {
			return Err(limit("message size exceeds the cap"));
		}
	}
	frame(&body)
}

/// Encodes a failure answer (result code `0xFF`, no arguments).
#[must_use]
pub fn encode_failure() -> Vec<u8> {
	let mut out = Vec::with_capacity(MIN_MESSAGE_SIZE);
	out.extend_from_slice(&5_u32.to_le_bytes());
	out.push(RESULT_FAIL);
	out
}

fn decode_one(r: &mut Reader<'_>, request: Request) -> Result<Reply, OracleError> {
	Ok(match request {
		Request::Read8(_) => Reply::U8(r.u8()?),
		Request::Read16(_) => Reply::U16(r.u16()?),
		Request::Read32(_) => Reply::U32(r.u32()?),
		Request::Read64(_) => Reply::U64(r.u64()?),
		Request::Status => {
			let code = r.u32()?;
			Reply::Status(
				EmuStatus::from_code(code).ok_or_else(|| protocol("unknown status code"))?,
			)
		}
		Request::Version | Request::Title | Request::GameId => {
			let n = usize::try_from(r.u32()?).map_err(|_| limit("string length overflow"))?;
			if n > MAX_STRING_LEN {
				return Err(limit("string exceeds the cap"));
			}
			let bytes = r.take(n)?;
			let text =
				std::str::from_utf8(bytes).map_err(|_| protocol("string is not valid UTF-8"))?;
			// The size field may count a trailing terminator.
			Reply::Text(text.trim_end_matches('\0').to_owned())
		}
	})
}

/// Decodes the answer to a batch of requests (a single request is a batch of
/// one). `message` is the whole answer including its size field.
///
/// # Errors
///
/// [`OracleError::Protocol`] for a size mismatch, a failure result code, an
/// unknown result code, truncation or extra trailing bytes;
/// [`OracleError::Limit`] for an oversized message or string.
pub fn decode_reply(requests: &[Request], message: &[u8]) -> Result<Vec<Reply>, OracleError> {
	if message.len() > MAX_MESSAGE_SIZE {
		return Err(limit("message size exceeds the cap"));
	}
	let mut r = Reader::new(message);
	let size = r.u32()?;
	if usize::try_from(size).ok() != Some(message.len()) {
		return Err(protocol("size field does not match the message length"));
	}
	match r.u8()? {
		RESULT_OK => {}
		RESULT_FAIL => return Err(protocol("emulator answered with a failure result")),
		_ => return Err(protocol("unknown result code")),
	}
	let mut out = Vec::with_capacity(requests.len().min(MAX_BATCH_REQUESTS));
	for &request in requests {
		out.push(decode_one(&mut r, request)?);
	}
	if r.remaining() != 0 {
		return Err(protocol("answer has unexpected extra bytes"));
	}
	Ok(out)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn enc(r: Request) -> Vec<u8> {
		encode_request(r).unwrap_or_default()
	}

	#[test]
	fn read8_request_matches_the_documented_example() {
		assert_eq!(
			enc(Request::Read8(0x0034_7D34)),
			[0x09, 0, 0, 0, 0x00, 0x34, 0x7d, 0x34, 0x00]
		);
	}

	#[test]
	fn batch_request_matches_the_documented_example() {
		let reqs = [Request::Read8(0x0034_7D34), Request::Read8(0x0034_7D34)];
		let got = encode_batch(&reqs).unwrap_or_default();
		assert_eq!(
			got,
			[
				0x0e, 0, 0, 0, 0x00, 0x34, 0x7d, 0x34, 0x00, 0x00, 0x34, 0x7d, 0x34, 0x00
			]
		);
		assert_eq!(decode_requests(&got), Ok(reqs.to_vec()));
	}

	#[test]
	fn every_request_has_its_literal_bytes() {
		let cases: [(Request, &[u8]); 8] = [
			(Request::Read8(1), &[9, 0, 0, 0, 0, 1, 0, 0, 0]),
			(Request::Read16(2), &[9, 0, 0, 0, 1, 2, 0, 0, 0]),
			(Request::Read32(3), &[9, 0, 0, 0, 2, 3, 0, 0, 0]),
			(Request::Read64(0x0100_0000), &[9, 0, 0, 0, 3, 0, 0, 0, 1]),
			(Request::Version, &[5, 0, 0, 0, 8]),
			(Request::Title, &[5, 0, 0, 0, 11]),
			(Request::GameId, &[5, 0, 0, 0, 12]),
			(Request::Status, &[5, 0, 0, 0, 15]),
		];
		for (req, bytes) in cases {
			assert_eq!(enc(req), bytes, "{req:?}");
			assert_eq!(decode_requests(bytes), Ok(vec![req]), "{req:?}");
		}
	}

	#[test]
	fn write_and_state_opcodes_are_never_decodable() {
		for code in [4_u8, 5, 6, 7, 9, 10] {
			assert_eq!(Opcode::from_code(code), None);
			let msg = [9, 0, 0, 0, code, 0, 0, 0, 0];
			assert!(decode_requests(&msg).is_err());
		}
	}

	#[test]
	fn read_replies_decode_from_literal_bytes() {
		assert_eq!(
			decode_reply(&[Request::Read8(0)], &[6, 0, 0, 0, 0, 0]),
			Ok(vec![Reply::U8(0)])
		);
		assert_eq!(
			decode_reply(&[Request::Read16(0)], &[7, 0, 0, 0, 0, 0x34, 0x12]),
			Ok(vec![Reply::U16(0x1234)])
		);
		assert_eq!(
			decode_reply(
				&[Request::Read32(0)],
				&[9, 0, 0, 0, 0, 0x78, 0x56, 0x34, 0x12]
			),
			Ok(vec![Reply::U32(0x1234_5678)])
		);
		assert_eq!(
			decode_reply(
				&[Request::Read64(0)],
				&[13, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]
			),
			Ok(vec![Reply::U64(0x0807_0605_0403_0201)])
		);
	}

	#[test]
	fn batch_reply_matches_the_documented_example() {
		let reqs = [Request::Read8(1), Request::Read8(2)];
		assert_eq!(
			decode_reply(&reqs, &[7, 0, 0, 0, 0, 0, 0]),
			Ok(vec![Reply::U8(0), Reply::U8(0)])
		);
	}

	#[test]
	fn string_and_status_replies_decode() {
		let msg = [11, 0, 0, 0, 0, 2, 0, 0, 0, b'h', b'i'];
		assert_eq!(
			decode_reply(&[Request::Version], &msg),
			Ok(vec![Reply::Text("hi".into())])
		);
		let nul = [12, 0, 0, 0, 0, 3, 0, 0, 0, b'h', b'i', 0];
		assert_eq!(
			decode_reply(&[Request::Title], &nul),
			Ok(vec![Reply::Text("hi".into())])
		);
		let st = [9, 0, 0, 0, 0, 1, 0, 0, 0];
		assert_eq!(
			decode_reply(&[Request::Status], &st),
			Ok(vec![Reply::Status(EmuStatus::Paused)])
		);
		let bad = [9, 0, 0, 0, 0, 3, 0, 0, 0];
		assert!(decode_reply(&[Request::Status], &bad).is_err());
		let not_utf8 = [10, 0, 0, 0, 0, 1, 0, 0, 0, 0xFF];
		assert!(decode_reply(&[Request::GameId], &not_utf8).is_err());
	}

	#[test]
	fn failure_and_unknown_result_codes_are_errors() {
		let fail = encode_failure();
		assert_eq!(fail, [5, 0, 0, 0, 0xFF]);
		let err = decode_reply(&[Request::Read8(0)], &fail).unwrap_err();
		assert_eq!(err.kind(), "protocol");
		assert!(decode_reply(&[Request::Read8(0)], &[6, 0, 0, 0, 7, 0]).is_err());
	}

	#[test]
	fn truncated_and_extra_byte_replies_are_rejected() {
		let req = [Request::Read32(0)];
		assert!(decode_reply(&req, &[8, 0, 0, 0, 0, 1, 2, 3]).is_err());
		assert!(decode_reply(&req, &[10, 0, 0, 0, 0, 1, 2, 3, 4, 5]).is_err());
		assert!(decode_reply(&req, &[9, 0, 0, 0, 0, 1, 2, 3]).is_err());
		assert!(decode_reply(&req, &[]).is_err());
		assert!(decode_reply(&req, &[9, 0]).is_err());
	}

	#[test]
	fn oversized_size_field_is_rejected_before_allocation() {
		let huge = u32::MAX.to_le_bytes();
		assert_eq!(parse_size_header(huge).unwrap_err().kind(), "limit");
		let over = u32::try_from(MAX_MESSAGE_SIZE + 1)
			.unwrap_or(u32::MAX)
			.to_le_bytes();
		assert_eq!(parse_size_header(over).unwrap_err().kind(), "limit");
		let at_cap = u32::try_from(MAX_MESSAGE_SIZE).unwrap_or(0).to_le_bytes();
		assert_eq!(parse_size_header(at_cap), Ok(MAX_MESSAGE_SIZE));
		assert!(parse_size_header([4, 0, 0, 0]).is_err());
		let mut stream: &[u8] = &huge;
		assert_eq!(read_message(&mut stream).unwrap_err().kind(), "limit");
	}

	#[test]
	fn read_message_returns_exact_message_and_detects_short_streams() {
		let wire = [6_u8, 0, 0, 0, 0, 9, 99, 99];
		let mut s: &[u8] = &wire;
		assert_eq!(read_message(&mut s), Ok(vec![6, 0, 0, 0, 0, 9]));
		let mut short: &[u8] = &[9, 0, 0, 0, 0, 1];
		assert_eq!(read_message(&mut short).unwrap_err().kind(), "protocol");
		let mut empty: &[u8] = &[];
		assert_eq!(read_message(&mut empty).unwrap_err().kind(), "protocol");
	}

	#[test]
	fn batch_rules_are_enforced() {
		assert!(encode_batch(&[]).is_err());
		assert!(encode_batch(&[Request::Read8(0), Request::Version]).is_err());
		let many = vec![Request::Read8(0); MAX_BATCH_REQUESTS + 1];
		assert_eq!(encode_batch(&many).unwrap_err().kind(), "limit");
		let max = vec![Request::Read8(0); MAX_BATCH_REQUESTS];
		assert!(encode_batch(&max).is_ok());
	}

	#[test]
	fn reply_encoder_round_trips_every_kind() {
		let reqs = [
			Request::Read8(0),
			Request::Read16(0),
			Request::Read32(0),
			Request::Read64(0),
		];
		let replies = vec![Reply::U8(1), Reply::U16(2), Reply::U32(3), Reply::U64(4)];
		let bytes = encode_reply(&replies).unwrap_or_default();
		assert_eq!(decode_reply(&reqs, &bytes), Ok(replies));
		let long = Reply::Text("x".repeat(MAX_STRING_LEN + 1));
		assert_eq!(encode_reply(&[long]).unwrap_err().kind(), "limit");
	}

	#[test]
	fn request_decoder_rejects_bad_input() {
		assert!(decode_requests(&[]).is_err());
		assert!(decode_requests(&[5, 0, 0, 0]).is_err());
		assert!(decode_requests(&[9, 0, 0, 0, 0, 1]).is_err());
		assert!(decode_requests(&[9, 0, 0, 0, 0, 1, 0, 0]).is_err());
		assert!(decode_requests(&[8, 0, 0, 0, 0, 1, 0, 0, 0]).is_err());
	}
}
