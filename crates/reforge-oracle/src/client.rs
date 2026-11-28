//! Read-only PINE client (epic D-3).
//!
//! The client has no function that can emit a write, save-state or
//! load-state opcode: the request type of [`crate::wire`] has no such variant,
//! and a test scans the public method names of this module and of the codec.

use std::io::{self, Read, Write};
use std::time::Instant;

use crate::OracleError;
use crate::transport::{self, Connection, Endpoint, Timeouts};
use crate::wire::{
	EmuStatus, MAX_BATCH_REQUESTS, Reply, Request, decode_reply, encode_batch, read_message,
};

/// Largest block `read_block` accepts in one call (16 MiB, epic D-5).
pub const MAX_BLOCK_LEN: u32 = 16 * 1024 * 1024;

/// A connected, read-only PINE client.
pub struct PineClient {
	conn: Connection,
	exchange_limit: std::time::Duration,
	/// Set after any failed exchange: leftover bytes may desynchronise the
	/// stream, so the connection is never reused.
	broken: bool,
}

/// Reader that fails once an overall deadline has passed.
struct DeadlineReader<'a> {
	conn: &'a mut Connection,
	deadline: Instant,
}

impl Read for DeadlineReader<'_> {
	fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
		if Instant::now() >= self.deadline {
			return Err(io::ErrorKind::TimedOut.into());
		}
		self.conn.read(buf)
	}
}

fn unexpected() -> OracleError {
	OracleError::Protocol("the answer does not match the request".into())
}

impl PineClient {
	/// Connects to a PINE server.
	///
	/// # Errors
	///
	/// [`OracleError::Transport`] or [`OracleError::Setup`] from the transport.
	pub fn connect(endpoint: &Endpoint, timeouts: &Timeouts) -> Result<Self, OracleError> {
		Ok(Self::from_connection(
			transport::connect(endpoint, timeouts)?,
			timeouts.exchange,
		))
	}

	/// Wraps an already open connection; `exchange_limit` bounds one whole
	/// request and answer.
	#[must_use]
	pub(crate) const fn from_connection(
		conn: Connection,
		exchange_limit: std::time::Duration,
	) -> Self {
		Self {
			conn,
			exchange_limit,
			broken: false,
		}
	}

	/// Sends one message and decodes its answer.
	fn exchange(&mut self, requests: &[Request]) -> Result<Vec<Reply>, OracleError> {
		if self.broken {
			return Err(OracleError::Transport(
				"connection is unusable after an earlier failure".into(),
			));
		}
		let result = self.exchange_inner(requests);
		if result.is_err() {
			self.broken = true;
		}
		result
	}

	fn exchange_inner(&mut self, requests: &[Request]) -> Result<Vec<Reply>, OracleError> {
		let bytes = encode_batch(requests)?;
		self.conn.write_all(&bytes)?;
		self.conn.flush()?;
		let mut reader = DeadlineReader {
			conn: &mut self.conn,
			deadline: Instant::now()
				.checked_add(self.exchange_limit)
				.unwrap_or_else(|| Instant::now() + std::time::Duration::from_hours(8760)),
		};
		let answer = read_message(&mut reader)?;
		let replies = decode_reply(requests, &answer)?;
		if replies.len() == requests.len() {
			Ok(replies)
		} else {
			Err(unexpected())
		}
	}

	fn single(&mut self, request: Request) -> Result<Reply, OracleError> {
		self.exchange(&[request])?
			.into_iter()
			.next()
			.ok_or_else(unexpected)
	}

	/// Reads one byte.
	///
	/// # Errors
	///
	/// Any transport, protocol or limit error.
	pub fn read8(&mut self, address: u32) -> Result<u8, OracleError> {
		match self.single(Request::Read8(address))? {
			Reply::U8(v) => Ok(v),
			_ => Err(unexpected()),
		}
	}

	/// Reads a little-endian 16-bit value.
	///
	/// # Errors
	///
	/// Any transport, protocol or limit error.
	pub fn read16(&mut self, address: u32) -> Result<u16, OracleError> {
		match self.single(Request::Read16(address))? {
			Reply::U16(v) => Ok(v),
			_ => Err(unexpected()),
		}
	}

	/// Reads a little-endian 32-bit value.
	///
	/// # Errors
	///
	/// Any transport, protocol or limit error.
	pub fn read32(&mut self, address: u32) -> Result<u32, OracleError> {
		match self.single(Request::Read32(address))? {
			Reply::U32(v) => Ok(v),
			_ => Err(unexpected()),
		}
	}

	/// Reads a little-endian 64-bit value.
	///
	/// # Errors
	///
	/// Any transport, protocol or limit error.
	pub fn read64(&mut self, address: u32) -> Result<u64, OracleError> {
		match self.single(Request::Read64(address))? {
			Reply::U64(v) => Ok(v),
			_ => Err(unexpected()),
		}
	}

	/// Reads `length` bytes starting at `address`, split into batched
	/// requests that stay under the message size cap.
	///
	/// # Errors
	///
	/// [`OracleError::Limit`] when `length` exceeds [`MAX_BLOCK_LEN`] or the
	/// range leaves the 32-bit address space; otherwise any error of the
	/// underlying exchange.
	pub fn read_block(&mut self, address: u32, length: u32) -> Result<Vec<u8>, OracleError> {
		if length > MAX_BLOCK_LEN {
			return Err(OracleError::Limit("block length exceeds the cap".into()));
		}
		let end = u64::from(address) + u64::from(length);
		if end > u64::from(u32::MAX) + 1 {
			return Err(OracleError::Limit(
				"block leaves the 32-bit address space".into(),
			));
		}
		let mut out = Vec::with_capacity(usize::try_from(length).unwrap_or(0));
		let mut cursor = u64::from(address);
		while cursor < end {
			let mut batch = Vec::new();
			while batch.len() < MAX_BATCH_REQUESTS && cursor < end {
				let left = end - cursor;
				let a = u32::try_from(cursor).map_err(|_| unexpected())?;
				// Naturally aligned reads only: an emulator may answer an
				// unaligned wide read wrongly across page or IO boundaries.
				let (req, width) = if left >= 8 && a % 8 == 0 {
					(Request::Read64(a), 8)
				} else if left >= 4 && a % 4 == 0 {
					(Request::Read32(a), 4)
				} else if left >= 2 && a % 2 == 0 {
					(Request::Read16(a), 2)
				} else {
					(Request::Read8(a), 1)
				};
				batch.push(req);
				cursor += width;
			}
			for reply in self.exchange(&batch)? {
				match reply {
					Reply::U8(v) => out.push(v),
					Reply::U16(v) => out.extend_from_slice(&v.to_le_bytes()),
					Reply::U32(v) => out.extend_from_slice(&v.to_le_bytes()),
					Reply::U64(v) => out.extend_from_slice(&v.to_le_bytes()),
					_ => return Err(unexpected()),
				}
			}
		}
		Ok(out)
	}

	fn text(&mut self, request: Request) -> Result<String, OracleError> {
		match self.single(request)? {
			Reply::Text(t) => Ok(t),
			_ => Err(unexpected()),
		}
	}

	/// Emulator version string.
	///
	/// # Errors
	///
	/// Any transport, protocol or limit error.
	pub fn version(&mut self) -> Result<String, OracleError> {
		self.text(Request::Version)
	}

	/// Title of the running game.
	///
	/// # Errors
	///
	/// Any transport, protocol or limit error.
	pub fn title(&mut self) -> Result<String, OracleError> {
		self.text(Request::Title)
	}

	/// Identifier of the running game.
	///
	/// # Errors
	///
	/// Any transport, protocol or limit error.
	pub fn game_id(&mut self) -> Result<String, OracleError> {
		self.text(Request::GameId)
	}

	/// Emulator status.
	///
	/// # Errors
	///
	/// Any transport, protocol or limit error.
	pub fn status(&mut self) -> Result<EmuStatus, OracleError> {
		match self.single(Request::Status)? {
			Reply::Status(s) => Ok(s),
			_ => Err(unexpected()),
		}
	}
}

#[cfg(test)]
#[cfg(feature = "test-support")]
mod tests {
	use super::*;
	use crate::fake::FakePineServer;
	use crate::wire;
	use std::time::{Duration, Instant};

	fn image(len: usize) -> Vec<u8> {
		let mut x: u32 = 0x1234_5678;
		(0..len)
			.map(|_| {
				x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
				x.to_le_bytes()[2]
			})
			.collect()
	}

	fn start(base: u32, bytes: &[u8]) -> (FakePineServer, PineClient) {
		let server = FakePineServer::builder()
			.memory(base, bytes)
			.version("fake 1")
			.title("A Title")
			.game_id("SLUS-12345")
			.status(EmuStatus::Paused)
			.start()
			.unwrap_or_else(|e| panic!("server: {e}"));
		let client = PineClient::connect(&server.endpoint(), &Timeouts::default())
			.unwrap_or_else(|e| panic!("client: {e}"));
		(server, client)
	}

	#[test]
	fn scalar_reads_match_the_image() {
		let bytes = [1_u8, 2, 3, 4, 5, 6, 7, 8, 9];
		let (_s, mut c) = start(0x100, &bytes);
		assert_eq!(c.read8(0x100).ok(), Some(1));
		assert_eq!(c.read16(0x100).ok(), Some(0x0201));
		assert_eq!(c.read32(0x101).ok(), Some(0x0504_0302));
		assert_eq!(c.read64(0x100).ok(), Some(0x0807_0605_0403_0201));
		assert!(c.read8(0x109).is_err());
	}

	#[test]
	fn metadata_calls_return_the_configured_values() {
		let (_s, mut c) = start(0, &[0]);
		assert_eq!(c.version().ok().as_deref(), Some("fake 1"));
		assert_eq!(c.title().ok().as_deref(), Some("A Title"));
		assert_eq!(c.game_id().ok().as_deref(), Some("SLUS-12345"));
		assert_eq!(c.status().ok(), Some(EmuStatus::Paused));
	}

	#[test]
	fn one_mebibyte_block_is_exact_aligned_and_unaligned() {
		let bytes = image(1 << 20);
		let (_s, mut c) = start(0x0010_0000, &bytes);
		assert_eq!(c.read_block(0x0010_0000, 1 << 20).ok(), Some(bytes.clone()));
		let got = c.read_block(0x0010_0003, 1021);
		assert_eq!(got.ok().as_deref(), bytes.get(3..1024));
		assert_eq!(c.read_block(0x0010_0000, 0).ok(), Some(Vec::new()));
		for len in 1..=17_u32 {
			let want = bytes.get(5..5 + len as usize);
			assert_eq!(c.read_block(0x0010_0005, len).ok().as_deref(), want);
		}
	}

	#[test]
	fn block_reads_are_naturally_aligned_and_exact() {
		let bytes = image(4096);
		let base = 0x0010_0000_u32;
		let (s, mut c) = start(base, &bytes);
		for (off, len) in [(3_u32, 1021_u32), (1, 7), (5, 40), (7, 1), (2, 3), (0, 64)] {
			let want = bytes.get(off as usize..(off + len) as usize);
			assert_eq!(
				c.read_block(base + off, len).ok().as_deref(),
				want,
				"{off}+{len}"
			);
		}
		let mut seen_wide = false;
		for msg in s.raw_requests() {
			for r in wire::decode_requests(&msg).unwrap_or_default() {
				let (addr, width) = match r {
					Request::Read8(a) => (a, 1),
					Request::Read16(a) => (a, 2),
					Request::Read32(a) => (a, 4),
					Request::Read64(a) => {
						seen_wide = true;
						(a, 8)
					}
					_ => continue,
				};
				assert_eq!(addr % width, 0, "{r:?} is not naturally aligned");
			}
		}
		assert!(seen_wide, "wide reads must still be used in the middle");
	}

	#[test]
	fn four_mebibyte_block_is_fast_enough() {
		let bytes = image(4 << 20);
		let (_s, mut c) = start(0x0020_0000, &bytes);
		let start = Instant::now();
		let got = c.read_block(0x0020_0000, 4 << 20);
		assert!(start.elapsed() < Duration::from_secs(5), "too slow");
		assert_eq!(got.ok(), Some(bytes));
	}

	#[test]
	fn block_limits_are_enforced() {
		let (_s, mut c) = start(0, &[0]);
		assert_eq!(
			c.read_block(0, MAX_BLOCK_LEN + 1).err().map(|e| e.kind()),
			Some("limit")
		);
		assert_eq!(
			c.read_block(u32::MAX, 2).err().map(|e| e.kind()),
			Some("limit")
		);
	}

	#[test]
	fn only_read_and_info_opcodes_reach_the_server() {
		let bytes = image(64);
		let (s, mut c) = start(0, &bytes);
		let _ = (c.read8(0), c.read16(0), c.read32(0), c.read64(0));
		let _ = c.read_block(0, 64);
		let _ = (c.version(), c.title(), c.game_id(), c.status());
		let log = s.raw_requests();
		assert_ne!(log.len(), 0);
		for msg in log {
			let reqs = wire::decode_requests(&msg).unwrap_or_default();
			assert_ne!(reqs.len(), 0);
			for r in reqs {
				assert!(matches!(
					r.opcode().code(),
					0 | 1 | 2 | 3 | 8 | 11 | 12 | 15
				));
			}
		}
	}

	/// Names of the `pub fn` items in the non-test part of a source file.
	fn public_fn_names(source: &str) -> Vec<String> {
		let code = source.split("mod tests {").next().unwrap_or(source);
		code.lines()
			.map(str::trim_start)
			.filter_map(|l| {
				let l = l.strip_prefix("pub ")?;
				let l = l.strip_prefix("const ").unwrap_or(l);
				let l = l.strip_prefix("fn ")?;
				Some(l.split(['(', '<']).next().unwrap_or("").to_owned())
			})
			.collect()
	}

	#[test]
	fn public_methods_have_no_write_or_state_names() {
		let sources = [
			include_str!("client.rs"),
			include_str!("wire.rs"),
			include_str!("transport.rs"),
		];
		let mut seen = 0;
		for src in sources {
			for name in public_fn_names(src) {
				seen += 1;
				let lower = name.to_lowercase();
				assert!(!lower.contains("write"), "{name}");
				assert!(!lower.contains("load_state"), "{name}");
				assert!(!lower.contains("save_state"), "{name}");
				assert!(!lower.contains("savestate"), "{name}");
				assert!(!lower.contains("loadstate"), "{name}");
			}
		}
		assert!(seen > 20, "the guard must actually see the methods");
	}

	/// Bounds of the source walk: a runaway tree or a huge file fails the test
	/// instead of hanging it.
	const WALK_MAX_DEPTH: usize = 8;
	const WALK_MAX_FILES: usize = 256;
	const WALK_MAX_FILE_BYTES: u64 = 1 << 20;

	fn is_rust(name: &str) -> bool {
		std::path::Path::new(name)
			.extension()
			.is_some_and(|e| e.eq_ignore_ascii_case("rs"))
	}

	/// The file-system calls the walk makes, injectable so that the error
	/// paths can be tested without breaking a real file system.
	trait WalkFs {
		fn read_dir(
			&self,
			dir: &std::path::Path,
		) -> std::io::Result<Vec<std::io::Result<std::path::PathBuf>>>;
		fn stat(&self, path: &std::path::Path) -> std::io::Result<WalkMeta>;
		fn read(&self, path: &std::path::Path) -> std::io::Result<String>;
	}

	struct WalkMeta {
		symlink: bool,
		dir: bool,
		file: bool,
		len: u64,
	}

	/// Any Windows reparse point (symlink, junction, mount point, cloud
	/// placeholder) can redirect the walk, whether or not `is_symlink` says so.
	#[cfg(windows)]
	fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
		use std::os::windows::fs::MetadataExt;
		const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
		meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
	}

	#[cfg(not(windows))]
	fn is_reparse_point(_: &std::fs::Metadata) -> bool {
		false
	}

	struct RealFs;

	impl WalkFs for RealFs {
		fn read_dir(
			&self,
			dir: &std::path::Path,
		) -> std::io::Result<Vec<std::io::Result<std::path::PathBuf>>> {
			Ok(std::fs::read_dir(dir)?
				.map(|e| e.map(|e| e.path()))
				.collect())
		}

		fn stat(&self, path: &std::path::Path) -> std::io::Result<WalkMeta> {
			let meta = std::fs::symlink_metadata(path)?;
			Ok(WalkMeta {
				symlink: meta.file_type().is_symlink() || is_reparse_point(&meta),
				dir: meta.is_dir(),
				file: meta.is_file(),
				len: meta.len(),
			})
		}

		fn read(&self, path: &std::path::Path) -> std::io::Result<String> {
			std::fs::read_to_string(path)
		}
	}

	/// Collects the `.rs` files under `dir`. Every I/O error, and every symlink
	/// (Cargo would follow a linked `.rs` into the build), is reported.
	fn try_walk(
		fs: &dyn WalkFs,
		dir: &std::path::Path,
		prefix: &str,
		depth: usize,
		out: &mut Vec<(String, String)>,
	) -> Result<(), String> {
		if depth > WALK_MAX_DEPTH {
			return Err("src nests too deeply".into());
		}
		let mut paths = Vec::new();
		for entry in fs.read_dir(dir).map_err(|e| format!("read dir: {e}"))? {
			paths.push(entry.map_err(|e| format!("read dir entry: {e}"))?);
		}
		paths.sort_by_key(|p| p.file_name().map(std::ffi::OsStr::to_os_string));
		for path in paths {
			let name = path
				.file_name()
				.map(|n| n.to_string_lossy().into_owned())
				.unwrap_or_default();
			let meta = fs.stat(&path).map_err(|e| format!("stat {name}: {e}"))?;
			if meta.symlink {
				return Err(format!("{prefix}{name} is a symlink"));
			}
			if meta.dir {
				try_walk(fs, &path, &format!("{prefix}{name}/"), depth + 1, out)?;
			} else if meta.file && is_rust(&name) {
				if meta.len > WALK_MAX_FILE_BYTES {
					return Err(format!("{name} is too large"));
				}
				if out.len() >= WALK_MAX_FILES {
					return Err("too many source files".into());
				}
				let text = fs.read(&path).map_err(|e| format!("read {name}: {e}"))?;
				out.push((format!("{prefix}{name}"), text));
			}
		}
		Ok(())
	}

	fn walk(dir: &std::path::Path, prefix: &str, depth: usize, out: &mut Vec<(String, String)>) {
		try_walk(&RealFs, dir, prefix, depth, out).expect("source walk");
	}

	fn walk_err(dir: &std::path::Path) -> String {
		try_walk(&RealFs, dir, "", 0, &mut Vec::new()).expect_err("the walk must fail")
	}

	/// A real file system with one injected failure.
	#[derive(PartialEq)]
	enum Fault {
		Entry,
		Stat,
		Read,
		Symlink,
	}

	struct Faulty(Fault);

	impl WalkFs for Faulty {
		fn read_dir(
			&self,
			dir: &std::path::Path,
		) -> std::io::Result<Vec<std::io::Result<std::path::PathBuf>>> {
			let mut entries = RealFs.read_dir(dir)?;
			if self.0 == Fault::Entry {
				entries.push(Err(std::io::Error::other("injected entry error")));
			}
			Ok(entries)
		}

		fn stat(&self, path: &std::path::Path) -> std::io::Result<WalkMeta> {
			if self.0 == Fault::Stat {
				return Err(std::io::Error::other("injected stat error"));
			}
			let mut meta = RealFs.stat(path)?;
			meta.symlink |= self.0 == Fault::Symlink;
			Ok(meta)
		}

		fn read(&self, path: &std::path::Path) -> std::io::Result<String> {
			if self.0 == Fault::Read {
				return Err(std::io::Error::other("injected read error"));
			}
			RealFs.read(path)
		}
	}

	fn faulty_err(fs: &Faulty, dir: &std::path::Path) -> String {
		try_walk(fs, dir, "", 0, &mut Vec::new()).expect_err("the walk must fail")
	}

	#[test]
	fn the_walk_fails_on_read_errors() {
		let dir = tempfile::tempdir().expect("tempdir");
		let err = walk_err(&dir.path().join("missing"));
		assert!(err.contains("read dir"), "{err}");
	}

	#[test]
	fn the_walk_fails_on_an_entry_error() {
		let dir = tempfile::tempdir().expect("tempdir");
		std::fs::write(dir.path().join("a.rs"), "").expect("write");
		let fs = Faulty(Fault::Entry);
		let err = faulty_err(&fs, dir.path());
		assert!(
			err.contains("read dir entry") && err.contains("injected"),
			"{err}"
		);
	}

	#[test]
	fn the_walk_fails_on_a_metadata_error() {
		let dir = tempfile::tempdir().expect("tempdir");
		std::fs::write(dir.path().join("a.rs"), "").expect("write");
		let fs = Faulty(Fault::Stat);
		let err = faulty_err(&fs, dir.path());
		assert!(
			err.contains("stat a.rs") && err.contains("injected"),
			"{err}"
		);
	}

	#[test]
	fn the_walk_fails_on_a_file_read_error() {
		let dir = tempfile::tempdir().expect("tempdir");
		std::fs::write(dir.path().join("a.rs"), "").expect("write");
		let fs = Faulty(Fault::Read);
		let err = faulty_err(&fs, dir.path());
		assert!(
			err.contains("read a.rs") && err.contains("injected"),
			"{err}"
		);
	}

	#[test]
	fn the_walk_accepts_a_clean_tree() {
		let dir = tempfile::tempdir().expect("tempdir");
		std::fs::create_dir(dir.path().join("sub")).expect("mkdir");
		std::fs::write(dir.path().join("sub").join("a.rs"), "fn a() {}").expect("write");
		std::fs::write(dir.path().join("note.txt"), "x").expect("write");
		let mut out = Vec::new();
		try_walk(&RealFs, dir.path(), "", 0, &mut out).expect("clean tree");
		assert_eq!(out, vec![("sub/a.rs".to_owned(), "fn a() {}".to_owned())]);
	}

	#[test]
	fn the_walk_stops_at_the_depth_bound() {
		let nest = |levels: usize| {
			let dir = tempfile::tempdir().expect("tempdir");
			let mut p = dir.path().to_path_buf();
			for i in 0..levels {
				p.push(format!("d{i}"));
			}
			std::fs::create_dir_all(&p).expect("mkdir");
			dir
		};
		// The root is depth 0, so `WALK_MAX_DEPTH` levels below it still pass.
		let ok = nest(WALK_MAX_DEPTH);
		try_walk(&RealFs, ok.path(), "", 0, &mut Vec::new()).expect("at the bound");
		let deep = nest(WALK_MAX_DEPTH + 1);
		let err = walk_err(deep.path());
		assert!(err.contains("nests too deeply"), "{err}");
	}

	#[test]
	fn the_walk_stops_at_the_file_count_bound() {
		let dir = tempfile::tempdir().expect("tempdir");
		for i in 0..WALK_MAX_FILES {
			std::fs::write(dir.path().join(format!("f{i}.rs")), "").expect("write");
		}
		let mut out = Vec::new();
		try_walk(&RealFs, dir.path(), "", 0, &mut out).expect("at the bound");
		assert_eq!(out.len(), WALK_MAX_FILES);
		std::fs::write(dir.path().join("extra.rs"), "").expect("write");
		let err = walk_err(dir.path());
		assert!(err.contains("too many source files"), "{err}");
	}

	#[test]
	fn the_walk_stops_at_the_file_size_bound() {
		let dir = tempfile::tempdir().expect("tempdir");
		let write_len = |name: &str, len: u64| {
			let f = std::fs::File::create(dir.path().join(name)).expect("create");
			f.set_len(len).expect("set_len");
		};
		write_len("ok.rs", WALK_MAX_FILE_BYTES);
		try_walk(&RealFs, dir.path(), "", 0, &mut Vec::new()).expect("at the bound");
		write_len("big.rs", WALK_MAX_FILE_BYTES + 1);
		let err = walk_err(dir.path());
		assert!(err.contains("big.rs is too large"), "{err}");
	}

	/// Needs no privilege, so the symlink check is exercised on every platform
	/// even where the real symlink tests below cannot create a link.
	#[test]
	fn the_walk_fails_on_a_reported_symlink() {
		let dir = tempfile::tempdir().expect("tempdir");
		std::fs::write(dir.path().join("a.rs"), "").expect("write");
		let fs = Faulty(Fault::Symlink);
		let err = faulty_err(&fs, dir.path());
		assert!(err.contains("a.rs is a symlink"), "{err}");
	}

	/// Creates a symlink, or returns `false` when Windows refuses it for lack
	/// of privilege. Unix has no such skip: the call must succeed there.
	fn try_symlink(target: &std::path::Path, link: &std::path::Path, is_dir: bool) -> bool {
		#[cfg(unix)]
		{
			let _ = is_dir;
			std::os::unix::fs::symlink(target, link).expect("symlink");
			true
		}
		#[cfg(windows)]
		{
			let made = if is_dir {
				std::os::windows::fs::symlink_dir(target, link)
			} else {
				std::os::windows::fs::symlink_file(target, link)
			};
			match made {
				Ok(()) => true,
				// 1314 is ERROR_PRIVILEGE_NOT_HELD.
				Err(e)
					if e.kind() == std::io::ErrorKind::PermissionDenied
						|| e.raw_os_error() == Some(1314) =>
				{
					eprintln!("SKIPPED: this account may not create symlinks ({e})");
					false
				}
				Err(e) => panic!("symlink: {e}"),
			}
		}
	}

	#[test]
	fn the_walk_fails_on_a_symlinked_source_file() {
		let dir = tempfile::tempdir().expect("tempdir");
		std::fs::write(dir.path().join("real.txt"), "fn x() {}").expect("write");
		if !try_symlink(
			&dir.path().join("real.txt"),
			&dir.path().join("linked.rs"),
			false,
		) {
			return;
		}
		let err = walk_err(dir.path());
		assert!(err.contains("linked.rs is a symlink"), "{err}");
	}

	#[test]
	fn the_walk_fails_on_a_symlinked_directory() {
		let dir = tempfile::tempdir().expect("tempdir");
		std::fs::create_dir(dir.path().join("real")).expect("mkdir");
		if !try_symlink(&dir.path().join("real"), &dir.path().join("linked"), true) {
			return;
		}
		let err = walk_err(dir.path());
		assert!(err.contains("linked is a symlink"), "{err}");
	}

	/// A junction is a reparse point that `FileType::is_symlink` reports as
	/// false, and `mklink /J` needs no privilege, so this never skips.
	#[cfg(windows)]
	#[test]
	fn the_walk_fails_on_a_junction() {
		let dir = tempfile::tempdir().expect("tempdir");
		std::fs::create_dir(dir.path().join("real")).expect("mkdir");
		let status = std::process::Command::new("cmd")
			.arg("/C")
			.arg("mklink")
			.arg("/J")
			.arg(dir.path().join("linked"))
			.arg(dir.path().join("real"))
			.stdout(std::process::Stdio::null())
			.status()
			.expect("run cmd");
		assert!(status.success(), "mklink /J failed: {status}");
		let err = walk_err(dir.path());
		assert!(err.contains("linked is a symlink"), "{err}");
	}

	/// Every library source file under `src/`, without its `#[cfg(test)]`
	/// module, so that a new file is covered by the guards automatically.
	fn library_sources() -> Vec<(String, String)> {
		let mut files = Vec::new();
		walk(
			std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
			"",
			0,
			&mut files,
		);
		files
			.into_iter()
			.map(|(n, s)| {
				let code = s.split("\n#[cfg(test)]").next().unwrap_or(&s).to_owned();
				(n, code)
			})
			.collect()
	}

	/// The guards must cover exactly the modules `src/lib.rs` declares, so a
	/// module the walk misses (or a stray file it picks up) fails (TD-027).
	#[test]
	fn the_guards_see_every_source_file() {
		let lib = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs"))
			.expect("read lib.rs");
		let mut expected: Vec<String> = vec!["lib.rs".to_owned()];
		for line in lib.lines() {
			let line = line.trim();
			let line = line.strip_prefix("pub ").unwrap_or(line);
			if let Some(name) = line.strip_prefix("mod ").and_then(|r| r.strip_suffix(';')) {
				expected.push(format!("{}.rs", name.trim()));
			}
		}
		expected.sort();
		assert!(expected.len() > 5, "lib.rs must declare the modules");
		let mut seen: Vec<String> = library_sources().into_iter().map(|(n, _)| n).collect();
		seen.sort();
		assert_eq!(
			seen, expected,
			"scanned files differ from the declared modules"
		);
	}

	/// Raw I/O must not be reachable from outside the crate (epic D-3). A
	/// negative trait bound cannot be tested in stable Rust, so this scans
	/// every `impl ... Write for T` in the library and requires that `T` is
	/// declared without a plain `pub`, so that it is not nameable by users.
	#[test]
	fn no_public_type_implements_io_write() {
		let sources = library_sources();
		let mut impls = 0;
		for (file, src) in &sources {
			for line in src.lines().map(str::trim_start) {
				if !line.starts_with("impl") {
					continue;
				}
				let Some((_, tail)) = line.split_once("Write for ") else {
					continue;
				};
				impls += 1;
				let ty = tail
					.split(|c: char| !(c.is_alphanumeric() || c == '_'))
					.next()
					.unwrap_or("");
				assert!(!ty.is_empty(), "{file}: cannot read the type of `{line}`");
				let mut declared = false;
				for (_, other) in &sources {
					for decl in other.lines().map(str::trim_start) {
						let rest = decl
							.strip_prefix("pub(crate) ")
							.or_else(|| decl.strip_prefix("pub(super) "))
							.or_else(|| decl.strip_prefix("pub "))
							.unwrap_or(decl);
						let is_decl = ["struct ", "enum ", "type "].iter().any(|k| {
							rest.strip_prefix(k).is_some_and(|r| {
								r.split(|c: char| !(c.is_alphanumeric() || c == '_')).next()
									== Some(ty)
							})
						});
						if is_decl {
							declared = true;
							assert!(
								!decl.starts_with("pub "),
								"{ty} implements io::Write and must not be public, found `{decl}`"
							);
						}
					}
				}
				assert!(declared, "{file}: no declaration found for {ty}");
			}
		}
		assert!(impls > 0, "the guard must actually see the Write impls");
	}

	/// No public function may take or return the raw connection type.
	#[test]
	fn public_functions_do_not_expose_the_connection() {
		for (file, src) in library_sources() {
			for line in src.lines().map(str::trim_start) {
				if line.starts_with("pub ") && line.contains("fn ") {
					assert!(!line.contains("Connection"), "{file}: {line}");
				}
			}
		}
	}
}
