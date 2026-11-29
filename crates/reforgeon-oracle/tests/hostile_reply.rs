//! Hostile peer tests: every case must be an error, never a panic, within a
//! bounded time and with allocation bounded by the message cap.

#![cfg(feature = "test-support")]
#![expect(
	clippy::expect_used,
	reason = "test helpers outside #[test] functions fail the test by panicking"
)]

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use reforgeon_oracle::OracleError;
use reforgeon_oracle::client::PineClient;
use reforgeon_oracle::fake::{FakePineServer, Fault};
use reforgeon_oracle::transport::{Endpoint, Timeouts};
use reforgeon_oracle::wire::{MAX_MESSAGE_SIZE, read_message};

const READ: Duration = Duration::from_millis(300);
const EXCHANGE: Duration = Duration::from_millis(900);
/// The exchange deadline is checked between reads, so a failing exchange ends
/// within the deadline plus one read timeout. The limit is that bound times a
/// margin of 4 for scheduler and CI load (4.8 s with the values above); a
/// peer that ignored the deadline would hold the call far longer.
const LIMIT_MARGIN: u32 = 4;
const LIMIT: Duration = EXCHANGE.saturating_add(READ).saturating_mul(LIMIT_MARGIN);

fn timeouts() -> Timeouts {
	Timeouts {
		connect: Duration::from_secs(2),
		read: READ,
		write: Duration::from_secs(2),
		exchange: EXCHANGE,
	}
}

fn fake(fault: Fault) -> (FakePineServer, PineClient) {
	let server = FakePineServer::builder()
		.memory(0x1000, &[1, 2, 3, 4, 5, 6, 7, 8])
		.fault(fault)
		.start()
		.expect("fake server");
	let client = PineClient::connect(&server.endpoint(), &timeouts()).expect("connect");
	(server, client)
}

fn expect_error<T: std::fmt::Debug>(r: Result<T, OracleError>, kind: &str, started: Instant) {
	let err = r.expect_err("a hostile reply must be an error");
	assert_eq!(err.kind(), kind, "{err}");
	assert!(started.elapsed() < LIMIT, "took too long");
}

#[test]
fn oversized_size_field_is_a_limit_error() {
	let (_s, mut c) = fake(Fault::OversizedSize);
	let t = Instant::now();
	expect_error(c.read32(0x1000), "limit", t);
}

#[test]
fn reply_cut_short_is_a_protocol_error() {
	let (_s, mut c) = fake(Fault::CloseMidReply);
	let t = Instant::now();
	expect_error(c.read64(0x1000), "protocol", t);
}

#[test]
fn failure_and_unknown_result_codes_are_errors() {
	let (s, mut c) = fake(Fault::FailResult);
	let t = Instant::now();
	expect_error(c.read8(0x1000), "protocol", t);
	drop(c);
	s.set_fault(Fault::UnknownResult);
	let mut c = PineClient::connect(&s.endpoint(), &timeouts()).expect("connect");
	let t = Instant::now();
	expect_error(c.read8(0x1000), "protocol", t);
}

#[test]
fn wrong_shape_and_extra_bytes_are_protocol_errors() {
	let (_s, mut c) = fake(Fault::WrongShape);
	let t = Instant::now();
	expect_error(c.read32(0x1000), "protocol", t);
	let (_s2, mut c2) = fake(Fault::ExtraBytes);
	let t = Instant::now();
	expect_error(c2.read8(0x1000), "protocol", t);
}

#[test]
fn silence_times_out() {
	let (_s, mut c) = fake(Fault::Silent);
	let t = Instant::now();
	expect_error(c.read8(0x1000), "transport", t);
}

#[test]
fn endless_data_is_an_error_after_at_most_the_cap() {
	let (_s, mut c) = fake(Fault::Endless);
	let t = Instant::now();
	expect_error(c.read8(0x1000), "protocol", t);
}

#[test]
fn client_is_unusable_after_a_failure() {
	let (s, mut c) = fake(Fault::FailResult);
	assert!(c.read8(0x1000).is_err());
	s.set_fault(Fault::None);
	let err = c
		.read8(0x1000)
		.expect_err("desynchronised stream must not be reused");
	assert_eq!(err.kind(), "transport");
}

/// Accepts one connection, reads one request, then runs `script` on the
/// stream. Ends when the script returns or the client disconnects.
fn scripted<F>(script: F) -> (u16, JoinHandle<()>)
where
	F: FnOnce(&mut std::net::TcpStream) + Send + 'static,
{
	let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
	let port = listener.local_addr().expect("addr").port();
	let handle = std::thread::spawn(move || {
		if let Ok((mut s, _)) = listener.accept() {
			s.set_read_timeout(Some(Duration::from_secs(3))).ok();
			s.set_write_timeout(Some(Duration::from_secs(3))).ok();
			if read_message(&mut s).is_ok() {
				script(&mut s);
			}
		}
	});
	(port, handle)
}

#[test]
fn slow_drip_hits_the_exchange_deadline() {
	let (port, server) = scripted(|s| {
		let _ = s.write_all(&1000_u32.to_le_bytes());
		for _ in 0..100 {
			if s.write_all(&[0]).is_err() {
				return;
			}
			std::thread::sleep(Duration::from_millis(100));
		}
	});
	let mut c = PineClient::connect(&Endpoint::Tcp { port }, &timeouts()).expect("connect");
	let t = Instant::now();
	expect_error(c.read8(0), "transport", t);
	drop(c);
	server.join().expect("server thread");
}

#[test]
fn hostile_string_length_is_a_limit_error() {
	let (port, server) = scripted(|s| {
		let mut reply = Vec::new();
		reply.extend_from_slice(&13_u32.to_le_bytes());
		reply.push(0);
		reply.extend_from_slice(&u32::MAX.to_le_bytes());
		reply.extend_from_slice(&[b'a'; 4]);
		let _ = s.write_all(&reply);
	});
	let mut c = PineClient::connect(&Endpoint::Tcp { port }, &timeouts()).expect("connect");
	let t = Instant::now();
	expect_error(c.version(), "limit", t);
	drop(c);
	server.join().expect("server thread");
}

/// Reader that yields endless filler and counts what it handed out.
struct Endless {
	header: Vec<u8>,
	served: usize,
}

impl Read for Endless {
	fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
		let mut n = 0;
		for slot in buf.iter_mut() {
			*slot = self.header.get(self.served).copied().unwrap_or(0);
			self.served += 1;
			n += 1;
		}
		Ok(n)
	}
}

#[test]
fn allocation_is_bounded_by_the_cap_for_endless_input() {
	// Largest legal size: the reader may consume at most that many bytes.
	let size = u32::try_from(MAX_MESSAGE_SIZE).expect("cap fits u32");
	let mut r = Endless {
		header: size.to_le_bytes().to_vec(),
		served: 0,
	};
	let msg = read_message(&mut r).expect("a maximum-size message is legal");
	assert_eq!(msg.len(), MAX_MESSAGE_SIZE);
	assert_eq!(r.served, MAX_MESSAGE_SIZE, "no byte beyond the cap is read");

	// An oversized size field is refused before any body byte is read.
	let mut r = Endless {
		header: u32::MAX.to_le_bytes().to_vec(),
		served: 0,
	};
	let err = read_message(&mut r).expect_err("oversized size");
	assert_eq!(err.kind(), "limit");
	assert_eq!(r.served, 4, "only the size field was consumed");
}

#[test]
fn the_time_limit_is_derived_from_the_deadlines() {
	let t = timeouts();
	assert_eq!(t.exchange, EXCHANGE);
	assert_eq!(t.read, READ);
	assert_eq!(LIMIT, (EXCHANGE + READ) * LIMIT_MARGIN);
	assert!(
		LIMIT > EXCHANGE + READ,
		"the limit must exceed the worst case"
	);
}
