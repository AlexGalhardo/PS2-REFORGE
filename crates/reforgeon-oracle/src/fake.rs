//! In-process fake PINE server for tests (feature `test-support`).
//!
//! Serves a configurable memory image, version, status, title and game id on
//! loopback TCP, with scripted faults for hostile-peer tests. It answers
//! exactly as the codec in [`crate::wire`] defines. Dropping the server stops
//! every thread it started.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::OracleError;
use crate::transport::Endpoint;
use crate::wire::{
	self, EmuStatus, MAX_MESSAGE_SIZE, Reply, Request, decode_requests, encode_failure,
	encode_reply,
};

/// Most raw requests kept in the log, so a long test cannot grow it unbounded.
const MAX_LOGGED_REQUESTS: usize = 4096;
const POLL: Duration = Duration::from_millis(20);

/// A scripted misbehaviour applied to every answer while it is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
	/// Behave correctly.
	None,
	/// Send half of the answer, then close the connection.
	CloseMidReply,
	/// Replace the size field with `u32::MAX`.
	OversizedSize,
	/// Answer with result code `0xFF` (failure).
	FailResult,
	/// Answer with an undefined result code.
	UnknownResult,
	/// Append four unexpected bytes and adjust the size field.
	ExtraBytes,
	/// Answer every request with a one-byte payload regardless of its type.
	WrongShape,
	/// Wait before answering.
	Delay(Duration),
	/// Read requests but never answer.
	Silent,
	/// Send a valid maximum-size header, then endless filler.
	Endless,
}

#[derive(Debug, Clone)]
struct State {
	memory: Vec<(u32, Vec<u8>)>,
	version: String,
	title: String,
	game_id: String,
	status: EmuStatus,
	fault: Fault,
}

struct Shared {
	state: Mutex<State>,
	log: Mutex<Vec<Vec<u8>>>,
	stop: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
	m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Builder for [`FakePineServer`].
#[derive(Debug, Clone)]
pub struct FakePineBuilder {
	state: State,
}

impl FakePineBuilder {
	/// Adds a memory segment starting at `base`.
	#[must_use]
	pub fn memory(mut self, base: u32, bytes: &[u8]) -> Self {
		self.state.memory.push((base, bytes.to_vec()));
		self
	}

	/// Sets the version string.
	#[must_use]
	pub fn version(mut self, v: &str) -> Self {
		v.clone_into(&mut self.state.version);
		self
	}

	/// Sets the title string.
	#[must_use]
	pub fn title(mut self, v: &str) -> Self {
		v.clone_into(&mut self.state.title);
		self
	}

	/// Sets the game identifier string.
	#[must_use]
	pub fn game_id(mut self, v: &str) -> Self {
		v.clone_into(&mut self.state.game_id);
		self
	}

	/// Sets the reported status.
	#[must_use]
	pub fn status(mut self, s: EmuStatus) -> Self {
		self.state.status = s;
		self
	}

	/// Sets the initial fault.
	#[must_use]
	pub fn fault(mut self, f: Fault) -> Self {
		self.state.fault = f;
		self
	}

	/// Binds a loopback port and starts serving.
	///
	/// # Errors
	///
	/// [`OracleError::Transport`] when the socket cannot be bound.
	pub fn start(self) -> Result<FakePineServer, OracleError> {
		let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
		listener.set_nonblocking(true)?;
		let port = listener.local_addr()?.port();
		let shared = Arc::new(Shared {
			state: Mutex::new(self.state),
			log: Mutex::new(Vec::new()),
			stop: AtomicBool::new(false),
		});
		let accept_shared = Arc::clone(&shared);
		let accept = std::thread::spawn(move || accept_loop(&listener, &accept_shared));
		Ok(FakePineServer {
			port,
			shared,
			accept: Some(accept),
		})
	}
}

/// A PINE server running on a loopback port inside the test process.
pub struct FakePineServer {
	port: u16,
	shared: Arc<Shared>,
	accept: Option<JoinHandle<()>>,
}

impl FakePineServer {
	/// Starts configuring a server (empty memory, no fault, status running).
	#[must_use]
	pub fn builder() -> FakePineBuilder {
		FakePineBuilder {
			state: State {
				memory: Vec::new(),
				version: "fake-1.0".to_owned(),
				title: "Fake Title".to_owned(),
				game_id: "SLXX-00000".to_owned(),
				status: EmuStatus::Running,
				fault: Fault::None,
			},
		}
	}

	/// The loopback port the server listens on.
	#[must_use]
	pub const fn port(&self) -> u16 {
		self.port
	}

	/// The endpoint a client should connect to.
	#[must_use]
	pub const fn endpoint(&self) -> Endpoint {
		Endpoint::Tcp { port: self.port }
	}

	/// Changes the fault applied to later answers.
	pub fn set_fault(&self, fault: Fault) {
		lock(&self.shared.state).fault = fault;
	}

	/// Changes the reported status.
	pub fn set_status(&self, status: EmuStatus) {
		lock(&self.shared.state).status = status;
	}

	/// Every request message received so far (size field included), oldest
	/// first, capped at a fixed number of entries.
	#[must_use]
	pub fn raw_requests(&self) -> Vec<Vec<u8>> {
		lock(&self.shared.log).clone()
	}
}

impl Drop for FakePineServer {
	fn drop(&mut self) {
		self.shared.stop.store(true, Ordering::SeqCst);
		if let Some(h) = self.accept.take() {
			// A panicking server thread has already failed its test.
			let _ = h.join();
		}
	}
}

fn accept_loop(listener: &TcpListener, shared: &Arc<Shared>) {
	let mut handlers: Vec<JoinHandle<()>> = Vec::new();
	while !shared.stop.load(Ordering::SeqCst) {
		match listener.accept() {
			Ok((stream, _)) => {
				let s = Arc::clone(shared);
				handlers.push(std::thread::spawn(move || {
					// Connection errors only end that connection.
					let _ = serve(stream, &s);
				}));
			}
			Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(POLL),
			Err(_) => break,
		}
		handlers.retain(|h| !h.is_finished());
	}
	for h in handlers {
		let _ = h.join();
	}
}

/// Fills `buf`; `Ok(false)` on a clean end before the first byte or on stop.
fn read_full(stream: &mut TcpStream, buf: &mut [u8], shared: &Shared) -> io::Result<bool> {
	let mut filled = 0;
	while filled < buf.len() {
		if shared.stop.load(Ordering::SeqCst) {
			return Ok(false);
		}
		let Some(rest) = buf.get_mut(filled..) else {
			return Ok(false);
		};
		match stream.read(rest) {
			Ok(0) if filled == 0 => return Ok(false),
			Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
			Ok(n) => filled += n,
			Err(e)
				if matches!(
					e.kind(),
					io::ErrorKind::WouldBlock
						| io::ErrorKind::TimedOut
						| io::ErrorKind::Interrupted
				) => {}
			Err(e) => return Err(e),
		}
	}
	Ok(true)
}

fn sleep_unless_stopped(total: Duration, shared: &Shared) {
	let start = Instant::now();
	while start.elapsed() < total && !shared.stop.load(Ordering::SeqCst) {
		std::thread::sleep(POLL.min(total));
	}
}

fn serve(mut stream: TcpStream, shared: &Shared) -> io::Result<()> {
	stream.set_nonblocking(false)?;
	stream.set_read_timeout(Some(POLL))?;
	stream.set_write_timeout(Some(Duration::from_secs(1)))?;
	loop {
		let mut header = [0_u8; 4];
		if !read_full(&mut stream, &mut header, shared)? {
			return Ok(());
		}
		let size = wire::parse_size_header(header).map_err(|_| io::ErrorKind::InvalidData)?;
		let mut msg = header.to_vec();
		msg.resize(size, 0);
		let Some(body) = msg.get_mut(4..) else {
			return Ok(());
		};
		if !read_full(&mut stream, body, shared)? {
			return Ok(());
		}
		{
			let mut log = lock(&shared.log);
			if log.len() < MAX_LOGGED_REQUESTS {
				log.push(msg.clone());
			}
		}
		let (reply, fault) = {
			let state = lock(&shared.state);
			(answer(&state, &msg), state.fault)
		};
		if !send(&mut stream, reply, fault, shared)? {
			return Ok(());
		}
	}
}

fn answer(state: &State, msg: &[u8]) -> Vec<u8> {
	let Ok(requests) = decode_requests(msg) else {
		return encode_failure();
	};
	let mut replies = Vec::with_capacity(requests.len());
	for r in requests {
		match reply_for(state, r) {
			Some(x) => replies.push(x),
			None => return encode_failure(),
		}
	}
	encode_reply(&replies).unwrap_or_else(|_| encode_failure())
}

fn read_mem<const N: usize>(state: &State, addr: u32) -> Option<[u8; N]> {
	let end = u64::from(addr).checked_add(N as u64)?;
	for (base, bytes) in &state.memory {
		let seg_end = u64::from(*base).checked_add(bytes.len() as u64)?;
		if addr >= *base && end <= seg_end {
			let off = usize::try_from(addr - *base).ok()?;
			return bytes.get(off..off.checked_add(N)?)?.try_into().ok();
		}
	}
	None
}

fn reply_for(state: &State, r: Request) -> Option<Reply> {
	Some(match r {
		Request::Read8(a) => Reply::U8(u8::from_le_bytes(read_mem(state, a)?)),
		Request::Read16(a) => Reply::U16(u16::from_le_bytes(read_mem(state, a)?)),
		Request::Read32(a) => Reply::U32(u32::from_le_bytes(read_mem(state, a)?)),
		Request::Read64(a) => Reply::U64(u64::from_le_bytes(read_mem(state, a)?)),
		Request::Version => Reply::Text(state.version.clone()),
		Request::Title => Reply::Text(state.title.clone()),
		Request::GameId => Reply::Text(state.game_id.clone()),
		Request::Status => Reply::Status(state.status),
	})
}

/// Writes the answer under the scripted fault; `Ok(false)` ends the connection.
fn send(stream: &mut TcpStream, reply: Vec<u8>, fault: Fault, shared: &Shared) -> io::Result<bool> {
	match fault {
		Fault::None => stream.write_all(&reply)?,
		Fault::Delay(d) => {
			sleep_unless_stopped(d, shared);
			stream.write_all(&reply)?;
		}
		Fault::Silent => {}
		Fault::CloseMidReply => {
			let half = (reply.len() / 2).max(1);
			stream.write_all(reply.get(..half).unwrap_or(&reply))?;
			stream.flush()?;
			return Ok(false);
		}
		Fault::OversizedSize => {
			let mut bad = reply;
			if let Some(h) = bad.get_mut(..4) {
				h.copy_from_slice(&u32::MAX.to_le_bytes());
			}
			stream.write_all(&bad)?;
		}
		Fault::FailResult => stream.write_all(&encode_failure())?,
		Fault::UnknownResult => {
			let mut bad = reply;
			if let Some(b) = bad.get_mut(4) {
				*b = 0x42;
			}
			stream.write_all(&bad)?;
		}
		Fault::ExtraBytes => {
			let mut bad = reply;
			bad.extend_from_slice(&[0xEE; 4]);
			if let Ok(n) = u32::try_from(bad.len())
				&& let Some(h) = bad.get_mut(..4)
			{
				h.copy_from_slice(&n.to_le_bytes());
			}
			stream.write_all(&bad)?;
		}
		Fault::WrongShape => stream.write_all(&[6, 0, 0, 0, 0, 0])?,
		Fault::Endless => {
			let size = u32::try_from(MAX_MESSAGE_SIZE).unwrap_or(u32::MAX);
			stream.write_all(&size.to_le_bytes())?;
			let filler = [0_u8; 4096];
			while !shared.stop.load(Ordering::SeqCst) {
				match stream.write(&filler) {
					Ok(_) => {}
					Err(e) if e.kind() == io::ErrorKind::TimedOut => {}
					Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
					Err(_) => break,
				}
			}
			return Ok(false);
		}
	}
	Ok(true)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::transport::{Timeouts, connect};
	use crate::wire::{decode_reply, encode_batch, encode_request, read_message};

	const IMAGE: [u8; 16] = [
		0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F,
		0x10,
	];

	fn server(fault: Fault) -> FakePineServer {
		FakePineServer::builder()
			.memory(0x1000, &IMAGE)
			.version("v1")
			.title("T")
			.game_id("SLUS-1")
			.status(EmuStatus::Paused)
			.fault(fault)
			.start()
			.unwrap_or_else(|e| panic!("fake server failed to start: {e}"))
	}

	fn client(s: &FakePineServer) -> crate::transport::Connection {
		let t = Timeouts {
			read: Duration::from_secs(2),
			..Timeouts::default()
		};
		connect(&s.endpoint(), &t).unwrap_or_else(|e| panic!("connect failed: {e}"))
	}

	fn ask(c: &mut impl Write, r: &[Request]) {
		let bytes = encode_batch(r).unwrap_or_default();
		assert!(c.write_all(&bytes).is_ok());
	}

	#[test]
	fn answers_every_opcode_with_the_codec_bytes() {
		let s = server(Fault::None);
		let mut c = client(&s);
		let cases: [(Request, Vec<u8>); 8] = [
			(Request::Read8(0x1000), vec![6, 0, 0, 0, 0, 0x01]),
			(Request::Read16(0x1000), vec![7, 0, 0, 0, 0, 0x01, 0x02]),
			(
				Request::Read32(0x1000),
				vec![9, 0, 0, 0, 0, 0x01, 0x02, 0x03, 0x04],
			),
			(
				Request::Read64(0x1008),
				vec![13, 0, 0, 0, 0, 9, 10, 11, 12, 13, 14, 15, 16],
			),
			(
				Request::Version,
				vec![11, 0, 0, 0, 0, 2, 0, 0, 0, b'v', b'1'],
			),
			(Request::Title, vec![10, 0, 0, 0, 0, 1, 0, 0, 0, b'T']),
			(
				Request::GameId,
				vec![
					15, 0, 0, 0, 0, 6, 0, 0, 0, b'S', b'L', b'U', b'S', b'-', b'1',
				],
			),
			(Request::Status, vec![9, 0, 0, 0, 0, 1, 0, 0, 0]),
		];
		for (req, expected) in cases {
			ask(&mut c, &[req]);
			assert_eq!(
				read_message(&mut c).unwrap_or_default(),
				expected,
				"{req:?}"
			);
		}
	}

	#[test]
	fn answers_a_batch_with_one_header() {
		let s = server(Fault::None);
		let mut c = client(&s);
		ask(&mut c, &[Request::Read8(0x1000), Request::Read8(0x1001)]);
		assert_eq!(
			read_message(&mut c).unwrap_or_default(),
			[7, 0, 0, 0, 0, 0x01, 0x02]
		);
	}

	#[test]
	fn unmapped_and_forbidden_requests_get_failure() {
		let s = server(Fault::None);
		let mut c = client(&s);
		ask(&mut c, &[Request::Read8(0x2000)]);
		assert_eq!(read_message(&mut c).unwrap_or_default(), [5, 0, 0, 0, 0xFF]);
		// Straddling the end of the segment is unmapped too.
		ask(&mut c, &[Request::Read32(0x100E)]);
		assert_eq!(read_message(&mut c).unwrap_or_default(), [5, 0, 0, 0, 0xFF]);
		// A write opcode (4) is not understood and is logged.
		assert!(c.write_all(&[9, 0, 0, 0, 4, 0, 0, 0, 0]).is_ok());
		assert_eq!(read_message(&mut c).unwrap_or_default(), [5, 0, 0, 0, 0xFF]);
		assert_eq!(s.raw_requests().len(), 3);
	}

	#[test]
	fn fault_close_mid_reply_truncates_the_answer() {
		let s = server(Fault::CloseMidReply);
		let mut c = client(&s);
		ask(&mut c, &[Request::Read32(0x1000)]);
		let err = read_message(&mut c).err();
		assert_eq!(err.map(|e| e.kind()), Some("protocol"));
	}

	#[test]
	fn fault_oversized_size_field_is_visible() {
		let s = server(Fault::OversizedSize);
		let mut c = client(&s);
		ask(&mut c, &[Request::Read8(0x1000)]);
		let err = read_message(&mut c).err();
		assert_eq!(err.map(|e| e.kind()), Some("limit"));
	}

	#[test]
	fn fault_result_codes_are_visible() {
		let s = server(Fault::FailResult);
		let mut c = client(&s);
		ask(&mut c, &[Request::Read8(0x1000)]);
		assert_eq!(read_message(&mut c).unwrap_or_default(), [5, 0, 0, 0, 0xFF]);
		s.set_fault(Fault::UnknownResult);
		ask(&mut c, &[Request::Read8(0x1000)]);
		assert_eq!(
			read_message(&mut c).unwrap_or_default(),
			[6, 0, 0, 0, 0x42, 0x01]
		);
	}

	#[test]
	fn fault_extra_and_wrong_shape_change_the_answer() {
		let s = server(Fault::ExtraBytes);
		let mut c = client(&s);
		ask(&mut c, &[Request::Read8(0x1000)]);
		assert_eq!(
			read_message(&mut c).unwrap_or_default(),
			[10, 0, 0, 0, 0, 0x01, 0xEE, 0xEE, 0xEE, 0xEE]
		);
		s.set_fault(Fault::WrongShape);
		ask(&mut c, &[Request::Read32(0x1000)]);
		assert_eq!(read_message(&mut c).unwrap_or_default(), [6, 0, 0, 0, 0, 0]);
	}

	#[test]
	fn fault_delay_postpones_the_answer() {
		let s = server(Fault::Delay(Duration::from_millis(150)));
		let mut c = client(&s);
		let start = Instant::now();
		ask(&mut c, &[Request::Read8(0x1000)]);
		assert!(read_message(&mut c).is_ok());
		assert!(start.elapsed() >= Duration::from_millis(140));
	}

	#[test]
	fn fault_silent_never_answers() {
		let s = server(Fault::Silent);
		let t = Timeouts {
			read: Duration::from_millis(200),
			..Timeouts::default()
		};
		let mut c = connect(&s.endpoint(), &t).unwrap_or_else(|e| panic!("{e}"));
		ask(&mut c, &[Request::Read8(0x1000)]);
		let err = read_message(&mut c).err();
		assert_eq!(err.map(|e| e.kind()), Some("transport"));
	}

	#[test]
	fn fault_endless_sends_more_than_the_cap_and_drop_cleans_up() {
		let s = server(Fault::Endless);
		let mut c = client(&s);
		ask(&mut c, &[Request::Read8(0x1000)]);
		let msg = read_message(&mut c).unwrap_or_default();
		assert_eq!(msg.len(), MAX_MESSAGE_SIZE);
		// The tail is still queued; dropping the server must not hang.
		drop(c);
		drop(s);
	}

	#[test]
	fn single_request_helper_matches_server_expectations() {
		let s = server(Fault::None);
		let mut c = client(&s);
		let req = Request::Read16(0x1002);
		assert!(
			c.write_all(&encode_request(req).unwrap_or_default())
				.is_ok()
		);
		let got = read_message(&mut c).unwrap_or_default();
		assert_eq!(decode_reply(&[req], &got), Ok(vec![Reply::U16(0x0403)]));
	}
}
