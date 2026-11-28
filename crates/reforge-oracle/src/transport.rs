//! Transports and endpoint resolution (epic D-4).
//!
//! Source: PINE draft section "Communication". On Windows the slot is a TCP
//! port on localhost; on Linux the socket is a Unix stream socket in
//! `$XDG_RUNTIME_DIR` (default `/tmp`); on macOS in `$TMPDIR` (default
//! `/tmp`). The file is `<target>.sock` for the default slot and
//! `<target>.sock.<slot>` for any other slot. The reference emulator target is
//! `pcsx2` with default slot 28011.
//!
//! Only loopback TCP addresses are ever connected, and every read and write
//! has a timeout. `std` offers no connect timeout for Unix sockets; a local
//! connect does not block unless the listener backlog is full, and the first
//! read then fails on the read timeout.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use crate::OracleError;

/// Target name of the reference emulator in socket file names.
pub const DEFAULT_TARGET: &str = "pcsx2";
/// Default slot of the reference emulator.
pub const DEFAULT_SLOT: u16 = 28011;

/// Operating-system family, as far as endpoint resolution cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
	/// Loopback TCP, the slot is the port.
	Windows,
	/// Unix socket in `$XDG_RUNTIME_DIR`.
	Linux,
	/// Unix socket in `$TMPDIR`.
	MacOs,
}

impl Platform {
	/// The platform this binary was compiled for. Anything that is neither
	/// Windows nor macOS resolves like Linux.
	#[must_use]
	pub const fn current() -> Self {
		if cfg!(windows) {
			Self::Windows
		} else if cfg!(target_os = "macos") {
			Self::MacOs
		} else {
			Self::Linux
		}
	}
}

/// Where a PINE server listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
	/// Loopback TCP port.
	Tcp {
		/// Port on `127.0.0.1`.
		port: u16,
	},
	/// Unix stream socket path.
	Unix {
		/// Socket file.
		path: PathBuf,
	},
}

/// Timeouts applied to every connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeouts {
	/// Connect timeout (TCP only).
	pub connect: Duration,
	/// Timeout of every read.
	pub read: Duration,
	/// Timeout of every write.
	pub write: Duration,
	/// Hard limit for one whole request and answer, so that a peer dripping
	/// bytes just under the read timeout cannot stall a caller forever.
	pub exchange: Duration,
}

impl Default for Timeouts {
	fn default() -> Self {
		Self {
			connect: Duration::from_secs(2),
			read: Duration::from_secs(5),
			write: Duration::from_secs(5),
			exchange: Duration::from_secs(30),
		}
	}
}

/// Endpoint of the reference emulator at its default slot.
#[must_use]
pub fn default_endpoint(env: &dyn Fn(&str) -> Option<String>, platform: Platform) -> Endpoint {
	endpoint_for_slot(env, platform, DEFAULT_TARGET, DEFAULT_SLOT, DEFAULT_SLOT)
}

/// Endpoint of `target` at `slot`, where `default_slot` is that target's
/// default (which selects the plain `<target>.sock` file name).
///
/// A pure function over an injected environment, so it can be tested for
/// every platform from any platform. Empty variables count as unset.
#[must_use]
pub fn endpoint_for_slot(
	env: &dyn Fn(&str) -> Option<String>,
	platform: Platform,
	target: &str,
	slot: u16,
	default_slot: u16,
) -> Endpoint {
	let var = match platform {
		Platform::Windows => return Endpoint::Tcp { port: slot },
		Platform::Linux => "XDG_RUNTIME_DIR",
		Platform::MacOs => "TMPDIR",
	};
	let dir = env(var)
		.filter(|v| !v.is_empty())
		.unwrap_or_else(|| "/tmp".to_owned());
	let file = if slot == default_slot {
		format!("{target}.sock")
	} else {
		format!("{target}.sock.{slot}")
	};
	Endpoint::Unix {
		path: PathBuf::from(dir).join(file),
	}
}

enum Inner {
	Tcp(TcpStream),
	#[cfg(unix)]
	Unix(std::os::unix::net::UnixStream),
}

/// An open, timeout-protected byte stream to a PINE server.
///
/// Crate-private on purpose: it implements `Read` and `Write`, and raw writes
/// must not be reachable from outside the crate (epic D-3). Only
/// [`crate::PineClient`] owns one.
pub(crate) struct Connection {
	inner: Inner,
}

impl Read for Connection {
	fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
		match &mut self.inner {
			Inner::Tcp(s) => s.read(buf),
			#[cfg(unix)]
			Inner::Unix(s) => s.read(buf),
		}
	}
}

impl Write for Connection {
	fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
		match &mut self.inner {
			Inner::Tcp(s) => s.write(buf),
			#[cfg(unix)]
			Inner::Unix(s) => s.write(buf),
		}
	}

	fn flush(&mut self) -> io::Result<()> {
		match &mut self.inner {
			Inner::Tcp(s) => s.flush(),
			#[cfg(unix)]
			Inner::Unix(s) => s.flush(),
		}
	}
}

/// Connects to a TCP address, refusing anything that is not loopback.
///
/// # Errors
///
/// [`OracleError::Setup`] for a non-loopback address; [`OracleError::Transport`]
/// when the connection fails or times out.
pub(crate) fn connect_tcp(
	addr: SocketAddr,
	timeouts: &Timeouts,
) -> Result<Connection, OracleError> {
	if !addr.ip().is_loopback() {
		return Err(OracleError::Setup(
			"only loopback addresses are accepted".into(),
		));
	}
	let stream = TcpStream::connect_timeout(&addr, timeouts.connect)?;
	stream.set_read_timeout(Some(timeouts.read))?;
	stream.set_write_timeout(Some(timeouts.write))?;
	stream.set_nodelay(true)?;
	Ok(Connection {
		inner: Inner::Tcp(stream),
	})
}

/// Connects to an [`Endpoint`].
///
/// # Errors
///
/// [`OracleError::Transport`] when the connection fails, times out or the
/// endpoint kind is not supported on this platform.
pub(crate) fn connect(endpoint: &Endpoint, timeouts: &Timeouts) -> Result<Connection, OracleError> {
	match endpoint {
		Endpoint::Tcp { port } => connect_tcp(
			SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), *port),
			timeouts,
		),
		#[cfg(unix)]
		Endpoint::Unix { path } => {
			let stream = std::os::unix::net::UnixStream::connect(path)?;
			stream.set_read_timeout(Some(timeouts.read))?;
			stream.set_write_timeout(Some(timeouts.write))?;
			Ok(Connection {
				inner: Inner::Unix(stream),
			})
		}
		#[cfg(not(unix))]
		Endpoint::Unix { .. } => Err(OracleError::Transport(
			"unix sockets are not supported on this platform".into(),
		)),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::net::TcpListener;
	use std::time::Instant;

	fn env_of<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
		move |k| {
			pairs
				.iter()
				.find(|(n, _)| *n == k)
				.map(|(_, v)| (*v).to_owned())
		}
	}

	#[test]
	fn windows_uses_the_slot_as_tcp_port() {
		let env = env_of(&[]);
		assert_eq!(
			default_endpoint(&env, Platform::Windows),
			Endpoint::Tcp { port: 28011 }
		);
		assert_eq!(
			endpoint_for_slot(&env, Platform::Windows, "pcsx2", 123, 28011),
			Endpoint::Tcp { port: 123 }
		);
	}

	#[test]
	fn linux_uses_the_runtime_dir_with_tmp_fallback() {
		let env = env_of(&[("XDG_RUNTIME_DIR", "/run/user/1000")]);
		assert_eq!(
			default_endpoint(&env, Platform::Linux),
			Endpoint::Unix {
				path: PathBuf::from("/run/user/1000").join("pcsx2.sock")
			}
		);
		let none = env_of(&[]);
		assert_eq!(
			endpoint_for_slot(&none, Platform::Linux, "pcsx2", 123, 28011),
			Endpoint::Unix {
				path: PathBuf::from("/tmp").join("pcsx2.sock.123")
			}
		);
		let empty = env_of(&[("XDG_RUNTIME_DIR", "")]);
		assert_eq!(
			default_endpoint(&empty, Platform::Linux),
			Endpoint::Unix {
				path: PathBuf::from("/tmp").join("pcsx2.sock")
			}
		);
	}

	#[test]
	fn macos_uses_tmpdir_with_tmp_fallback() {
		let env = env_of(&[
			("TMPDIR", "/var/folders/x"),
			("XDG_RUNTIME_DIR", "/ignored"),
		]);
		assert_eq!(
			default_endpoint(&env, Platform::MacOs),
			Endpoint::Unix {
				path: PathBuf::from("/var/folders/x").join("pcsx2.sock")
			}
		);
		assert_eq!(
			default_endpoint(&env_of(&[]), Platform::MacOs),
			Endpoint::Unix {
				path: PathBuf::from("/tmp").join("pcsx2.sock")
			}
		);
	}

	#[test]
	fn non_loopback_addresses_are_refused_without_connecting() {
		let t = Timeouts::default();
		for ip in ["192.0.2.1:28011", "10.0.0.5:80", "[2001:db8::1]:80"] {
			let addr: SocketAddr = ip
				.parse()
				.unwrap_or_else(|_| SocketAddr::from(([0, 0, 0, 0], 0)));
			let err = connect_tcp(addr, &t).err();
			assert_eq!(err.map(|e| e.kind()), Some("setup"), "{ip}");
		}
		let unspecified = SocketAddr::from(([0, 0, 0, 0], 28011));
		assert!(connect_tcp(unspecified, &t).is_err());
	}

	#[test]
	fn connect_to_closed_port_fails_within_the_timeout() {
		let port = TcpListener::bind("127.0.0.1:0")
			.and_then(|l| l.local_addr())
			.map_or(1, |a| a.port());
		let t = Timeouts {
			connect: Duration::from_millis(500),
			..Timeouts::default()
		};
		let start = Instant::now();
		let res = connect(&Endpoint::Tcp { port }, &t);
		assert!(res.is_err());
		assert!(start.elapsed() < Duration::from_secs(4));
	}

	#[test]
	fn tcp_connection_round_trips_and_times_out_on_silence() {
		let listener = TcpListener::bind("127.0.0.1:0").ok();
		let port = listener
			.as_ref()
			.and_then(|l| l.local_addr().ok())
			.map_or(1, |a| a.port());
		let server = std::thread::spawn(move || {
			if let Some((mut s, _)) = listener.and_then(|l| l.accept().ok()) {
				let mut b = [0_u8; 3];
				if s.read_exact(&mut b).is_ok() {
					let _ = s.write_all(&b);
				}
				// Stay silent until the client gives up and closes.
				let mut rest = [0_u8; 1];
				let _ = s.read(&mut rest);
			}
		});
		let t = Timeouts {
			read: Duration::from_millis(200),
			..Timeouts::default()
		};
		let conn = connect(&Endpoint::Tcp { port }, &t);
		assert!(conn.is_ok());
		if let Ok(mut c) = conn {
			assert!(c.write_all(b"abc").is_ok());
			let mut got = [0_u8; 3];
			assert!(c.read_exact(&mut got).is_ok());
			assert_eq!(&got, b"abc");
			let start = Instant::now();
			let mut one = [0_u8; 1];
			assert!(c.read(&mut one).is_err());
			assert!(start.elapsed() < Duration::from_secs(4));
		}
		assert!(server.join().is_ok());
	}

	#[cfg(unix)]
	#[test]
	fn unix_connection_round_trips() {
		use std::os::unix::net::UnixListener;
		let dir = tempfile::tempdir().ok();
		let path = dir.as_ref().map(|d| d.path().join("t.sock"));
		let listener = path.as_ref().and_then(|p| UnixListener::bind(p).ok());
		assert!(listener.is_some());
		let server = std::thread::spawn(move || {
			if let Some((mut s, _)) = listener.and_then(|l| l.accept().ok()) {
				let mut b = [0_u8; 2];
				if s.read_exact(&mut b).is_ok() {
					let _ = s.write_all(&b);
				}
			}
		});
		if let Some(path) = path {
			let conn = connect(&Endpoint::Unix { path }, &Timeouts::default());
			assert!(conn.is_ok());
			if let Ok(mut c) = conn {
				assert!(c.write_all(b"hi").is_ok());
				let mut got = [0_u8; 2];
				assert!(c.read_exact(&mut got).is_ok());
				assert_eq!(&got, b"hi");
			}
		}
		assert!(server.join().is_ok());
	}

	#[cfg(not(unix))]
	#[test]
	fn unix_endpoint_is_an_error_on_this_platform() {
		let ep = Endpoint::Unix {
			path: PathBuf::from("x.sock"),
		};
		assert!(connect(&ep, &Timeouts::default()).is_err());
	}
}
