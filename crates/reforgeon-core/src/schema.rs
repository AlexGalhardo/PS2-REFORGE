//! Versioned JSON files (SDD-000 section 10.2).
//!
//! A reader accepts its own `schema_version` and older ones it can migrate, and refuses a
//! newer one with `RF-LIB-003` without touching the file. Before a migration rewrites a
//! file, the original bytes are kept as `<name>.bak.v<N>`. Records keep fields they do not
//! know through a flattened [`Extra`] map, so a rewrite never drops them.

use std::fs::{self, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::atomic::write_atomic;
use crate::error::{CoreError, ErrorCode};
use crate::scan::is_link;

/// Unknown fields of a record, to be flattened into it: `#[serde(flatten)] extra: Extra`.
pub type Extra = Map<String, Value>;

const VERSION_KEY: &str = "schema_version";

/// Most bytes read from a stored file that the user's data directory could have been
/// tampered with (index rebuild, report inputs). Far above any real record.
pub const MAX_STORED_READ: u64 = 8 * 1024 * 1024;

/// One migration step, from version `from` to `from + 1`, as a pure function.
#[derive(Clone, Copy)]
pub struct Migration {
	pub from: u32,
	pub apply: fn(Value) -> Result<Value, CoreError>,
}

/// The newest version of a file kind and the steps that lead to it.
#[derive(Clone, Copy)]
pub struct SchemaPolicy {
	pub current: u32,
	pub migrations: &'static [Migration],
}

impl SchemaPolicy {
	/// A policy with no migrations: only `current` is readable.
	#[must_use]
	pub const fn new(current: u32) -> Self {
		Self {
			current,
			migrations: &[],
		}
	}
}

fn corrupt(what: &str) -> CoreError {
	CoreError::library(
		ErrorCode::LIB_STORED_FILE,
		format!("stored file is corrupt: {what}"),
	)
}

fn read_error(err: &std::io::Error) -> CoreError {
	if err.kind() == std::io::ErrorKind::NotFound {
		CoreError::storage(ErrorCode::IO_GENERIC, "stored file does not exist")
	} else {
		CoreError::from_io(err, "read stored file")
	}
}

/// Whether a stored file is there, from the result of a `symlink_metadata` on it. Only a file that
/// is not found is absent. Any other failure (permission, I/O) is an error and never an absent
/// file: a reader that took it for one would start from an empty default and write that back
/// over the real file (BUG-016).
///
/// # Errors
/// An `RF-IO-*` code for every failure that is not "not found".
pub(crate) fn presence(stat: std::io::Result<()>) -> Result<bool, CoreError> {
	match stat {
		Ok(()) => Ok(true),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
		Err(e) => Err(CoreError::from_io(&e, "look at stored file")),
	}
}

fn version_of(value: &Value) -> Result<u32, CoreError> {
	value
		.get(VERSION_KEY)
		.and_then(Value::as_u64)
		.and_then(|v| u32::try_from(v).ok())
		.ok_or_else(|| corrupt("missing or invalid schema_version"))
}

/// The `schema_version` stored in `path`, without migrating anything.
///
/// # Errors
/// `RF-LIB-003` when the file is not a JSON object with an integer `schema_version`;
/// an `RF-IO-*` code when it cannot be read. A file that is not a regular one, or is larger
/// than `MAX_STORED_READ`, is `RF-LIB-003` (`read_regular_capped`).
pub fn read_version(path: &Path) -> Result<u32, CoreError> {
	let bytes = read_regular_capped(path, MAX_STORED_READ)?;
	let value: Value = serde_json::from_slice(&bytes).map_err(|_| corrupt("not valid JSON"))?;
	version_of(&value)
}

fn backup_path(path: &Path, version: u32) -> Result<PathBuf, CoreError> {
	let name = path
		.file_name()
		.ok_or_else(|| CoreError::storage(ErrorCode::IO_ATOMIC_WRITE, "stored file has no name"))?;
	let mut backup = name.to_os_string();
	backup.push(format!(".bak.v{version}"));
	Ok(path.with_file_name(backup))
}

/// Reads `path` as `T`, migrating older versions first.
///
/// # Errors
/// `RF-LIB-003` for a corrupt file, a version newer than `policy.current`, a missing
/// migration step or a shape `T` rejects; `RF-IO-005` when the backup or the rewrite fails.
pub fn read_versioned<T: DeserializeOwned>(
	path: &Path,
	policy: &SchemaPolicy,
) -> Result<T, CoreError> {
	let bytes = read_regular_capped(path, MAX_STORED_READ)?;
	let (typed, migrated) = parse_versioned(&bytes, policy)?;
	if let Some((found, value)) = migrated {
		write_atomic(&backup_path(path, found)?, &bytes)?;
		write_atomic(path, &to_pretty_bytes(&value)?)?;
	}
	Ok(typed)
}

/// Reads at most `cap` bytes of `path`, which must be a regular file: a symbolic link, a
/// Windows reparse point, a FIFO, a device or a directory is refused, and a longer file is
/// refused rather than truncated.
///
/// The type is checked before the open (so a FIFO is not opened in the normal case) and
/// again on the opened handle. On Windows the open uses `FILE_FLAG_OPEN_REPARSE_POINT`, so
/// a link swapped in after the first check is opened itself, never followed, and the second
/// check refuses it.
///
/// Residual (Unix): a link swapped in between the check and the open is followed by the open,
/// and then nothing is read from it. The open does not wait for a FIFO on the released targets
/// (`O_NONBLOCK`); on another Unix a FIFO swapped in there can block it. Both need write
/// access to the user's own data directory. On Windows the two looks have no identity to
/// compare, so a regular file that replaced the first one in between is read.
///
/// # Errors
/// `RF-LIB-003` for a refused file; an `RF-IO-*` code when it cannot be read.
pub fn read_regular_capped(path: &Path, cap: u64) -> Result<Vec<u8>, CoreError> {
	read_capped_with(&RealSteps { between: &|| {} }, path, cap)
}

/// `O_NONBLOCK` of the released Unix targets: std has no constant for it. A regular file is
/// read the same with it, and the open of a FIFO that was swapped in returns at once.
#[cfg(all(
	target_os = "linux",
	any(target_arch = "x86_64", target_arch = "aarch64")
))]
const O_NONBLOCK: i32 = 0o4000;
#[cfg(target_os = "macos")]
const O_NONBLOCK: i32 = 0x4;

/// How many times the read looks at the file before it gives up because the file was replaced
/// between its two looks each time. Small and fixed, with no wait: a replacement by `write_atomic`
/// is over in microseconds, and a hostile writer cannot make a read spin.
const READ_ATTEMPTS: usize = 4;

/// What one look at a file said, in the terms the checks use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seen {
	link: bool,
	file: bool,
	len: u64,
	/// Device and inode on Unix, where an open follows links and `fstat` never reports one.
	/// None elsewhere: on Windows the handle is opened as itself and `link` finds a swapped link.
	identity: Option<(u64, u64)>,
}

impl Seen {
	fn of(meta: &fs::Metadata) -> Self {
		#[cfg(unix)]
		let identity = {
			use std::os::unix::fs::MetadataExt;
			Some((meta.dev(), meta.ino()))
		};
		#[cfg(not(unix))]
		let identity = None;
		Self {
			link: is_link(meta),
			file: meta.file_type().is_file(),
			len: meta.len(),
			identity,
		}
	}
}

/// The two looks of the read, so that a test can put a replacement between them.
trait Steps {
	/// `symlink_metadata` of the path.
	fn lstat(&self, path: &Path) -> std::io::Result<Seen>;
	/// Opens the path (a reparse point as itself on Windows) and looks at the handle.
	fn open(&self, path: &Path) -> std::io::Result<(fs::File, Seen)>;
}

struct RealSteps<'a> {
	/// Called after the first look and before the open.
	between: &'a dyn Fn(),
}

impl Steps for RealSteps<'_> {
	fn lstat(&self, path: &Path) -> std::io::Result<Seen> {
		fs::symlink_metadata(path).map(|m| Seen::of(&m))
	}

	fn open(&self, path: &Path) -> std::io::Result<(fs::File, Seen)> {
		(self.between)();
		let mut options = OpenOptions::new();
		options.read(true);
		#[cfg(windows)]
		{
			use std::os::windows::fs::OpenOptionsExt;
			const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
			options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
		}
		#[cfg(any(
			target_os = "macos",
			all(
				target_os = "linux",
				any(target_arch = "x86_64", target_arch = "aarch64")
			)
		))]
		{
			use std::os::unix::fs::OpenOptionsExt;
			options.custom_flags(O_NONBLOCK);
		}
		let file = options.open(path)?;
		let seen = Seen::of(&file.metadata()?);
		Ok((file, seen))
	}
}

fn read_capped_with(steps: &dyn Steps, path: &Path, cap: u64) -> Result<Vec<u8>, CoreError> {
	for _ in 0..READ_ATTEMPTS {
		let before = steps.lstat(path).map_err(|e| read_error(&e))?;
		if before.link || !before.file {
			return Err(corrupt("not a regular file"));
		}
		if before.len > cap {
			return Err(corrupt("file is larger than the read limit"));
		}
		let (file, opened) = steps.open(path).map_err(|e| read_error(&e))?;
		if opened.link {
			return Err(corrupt("not a regular file"));
		}
		if before.identity != opened.identity {
			// Not the file the first look checked: a normal replacement by rename, or a link
			// swapped in. Nothing was read from it. Look again from the start, so that a link or
			// a special file is refused by the first check of the next try.
			continue;
		}
		if !opened.file {
			return Err(corrupt("not a regular file"));
		}
		let mut bytes = Vec::new();
		file.take(cap.saturating_add(1))
			.read_to_end(&mut bytes)
			.map_err(|e| read_error(&e))?;
		if bytes.len() as u64 > cap {
			return Err(corrupt("file is larger than the read limit"));
		}
		return Ok(bytes);
	}
	// Replaced every time: the file is not shown to be corrupt, only not readable just now.
	Err(CoreError::storage(
		ErrorCode::IO_GENERIC,
		"stored file changed while it was read",
	))
}

/// Like [`read_versioned`], but for a file that may be hostile: a bounded read of a regular
/// file ([`read_regular_capped`], at most `cap` bytes; callers with no tighter limit pass
/// [`MAX_STORED_READ`]), migrations applied in memory only, and nothing ever written, not
/// even a backup.
///
/// # Errors
/// As [`read_versioned`] without the write errors, plus the refusals of
/// [`read_regular_capped`].
pub fn read_versioned_readonly<T: DeserializeOwned>(
	path: &Path,
	policy: &SchemaPolicy,
	cap: u64,
) -> Result<T, CoreError> {
	let bytes = read_regular_capped(path, cap)?;
	parse_versioned(&bytes, policy).map(|(typed, _)| typed)
}

/// Parses and migrates `bytes`; the second item is the original version and the migrated
/// document when a migration ran, for a caller that persists it.
pub(crate) fn parse_versioned<T: DeserializeOwned>(
	bytes: &[u8],
	policy: &SchemaPolicy,
) -> Result<(T, Option<(u32, Value)>), CoreError> {
	let mut value: Value = serde_json::from_slice(bytes).map_err(|_| corrupt("not valid JSON"))?;
	let found = version_of(&value)?;

	if found > policy.current {
		return Err(CoreError::library(
			ErrorCode::LIB_STORED_FILE,
			"stored file was written by a newer version of the application",
		)
		.with_detail(format!(
			"schema_version {found}, supported {}",
			policy.current
		)));
	}

	if found == policy.current {
		let typed =
			serde_json::from_value(value).map_err(|_| corrupt("fields do not match the schema"))?;
		return Ok((typed, None));
	}

	let mut version = found;
	while version < policy.current {
		let step = policy
			.migrations
			.iter()
			.find(|m| m.from == version)
			.ok_or_else(|| corrupt("no migration for this schema_version"))?;
		value = (step.apply)(value)?;
		version += 1;
		if let Some(object) = value.as_object_mut() {
			object.insert(VERSION_KEY.to_owned(), Value::from(version));
		} else {
			return Err(corrupt("migration did not produce an object"));
		}
	}
	// The shape must load before a caller replaces the original.
	let typed: T = serde_json::from_value(value.clone())
		.map_err(|_| corrupt("fields do not match the schema"))?;
	Ok((typed, Some((found, value))))
}

fn to_pretty_bytes(value: &Value) -> Result<Vec<u8>, CoreError> {
	let mut bytes = serde_json::to_vec_pretty(value).map_err(|_| {
		CoreError::storage(ErrorCode::IO_ATOMIC_WRITE, "record could not be serialised")
	})?;
	bytes.push(b'\n');
	Ok(bytes)
}

/// Serialises `record` and writes it atomically; the record must carry the current version.
///
/// # Errors
/// `RF-LIB-003` when the record's `schema_version` is not `policy.current`; `RF-IO-005` on
/// write failure.
pub fn write_versioned<T: Serialize>(
	path: &Path,
	record: &T,
	policy: &SchemaPolicy,
) -> Result<(), CoreError> {
	let value = serde_json::to_value(record).map_err(|_| {
		CoreError::storage(ErrorCode::IO_ATOMIC_WRITE, "record could not be serialised")
	})?;
	if version_of(&value)? != policy.current {
		return Err(corrupt("record does not carry the current schema_version"));
	}
	write_atomic(path, &to_pretty_bytes(&value)?)
}

/// A file that exists and whose content cannot be read, for the tests of BUG-016.
#[cfg(test)]
pub(crate) mod unreadable {
	use std::path::Path;

	/// Holds the file unreadable until it is dropped.
	#[derive(Debug)]
	pub(crate) struct Unreadable {
		#[cfg(windows)]
		_handle: std::fs::File,
		#[cfg(not(windows))]
		path: std::path::PathBuf,
	}

	impl Unreadable {
		/// None when the tests run with rights that ignore the mode (root on Unix).
		pub(crate) fn new(path: &Path) -> Option<Self> {
			#[cfg(windows)]
			let held = {
				use std::os::windows::fs::OpenOptionsExt;
				// Others may rename or delete the file, so nothing but the code under test
				// keeps it in place, and nobody can open it to read.
				const FILE_SHARE_DELETE: u32 = 4;
				Self {
					_handle: std::fs::OpenOptions::new()
						.read(true)
						.share_mode(FILE_SHARE_DELETE)
						.open(path)
						.expect("open"),
				}
			};
			#[cfg(not(windows))]
			let held = {
				set_mode(path, 0o000);
				Self {
					path: path.to_path_buf(),
				}
			};
			std::fs::read(path).is_err().then_some(held)
		}
	}

	#[cfg(not(windows))]
	fn set_mode(path: &Path, mode: u32) {
		use std::os::unix::fs::PermissionsExt;
		let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
	}

	#[cfg(not(windows))]
	impl Drop for Unreadable {
		fn drop(&mut self) {
			set_mode(&self.path, 0o600);
		}
	}
}

#[cfg(test)]
mod tests {
	use serde::Deserialize;

	use super::*;
	use crate::HasErrorCode;

	#[derive(Debug, PartialEq, Serialize, Deserialize)]
	struct Record {
		schema_version: u32,
		name: String,
		#[serde(flatten)]
		extra: Extra,
	}

	/// v0 stored `title`; v1 renamed it to `name`.
	fn v0_to_v1(mut value: Value) -> Result<Value, CoreError> {
		let object = value
			.as_object_mut()
			.ok_or_else(|| corrupt("not an object"))?;
		let title = object.remove("title").ok_or_else(|| corrupt("no title"))?;
		object.insert("name".to_owned(), title);
		Ok(value)
	}

	const POLICY: SchemaPolicy = SchemaPolicy {
		current: 1,
		migrations: &[Migration {
			from: 0,
			apply: v0_to_v1,
		}],
	};

	const V0: &str = r#"{"schema_version":0,"title":"Alpha","future":{"k":[1,2]}}"#;
	const V1: &str = r#"{"schema_version":1,"name":"Alpha","note":"kept"}"#;
	const V99: &str = r#"{"schema_version":99,"name":"Alpha"}"#;

	fn put(contents: &str) -> (tempfile::TempDir, PathBuf) {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("record.json");
		fs::write(&path, contents).expect("write");
		(dir, path)
	}

	fn code<T>(r: Result<T, CoreError>) -> Option<&'static str> {
		r.err().and_then(|e| e.code())
	}

	#[test]
	fn current_version_reads_without_changes() {
		let (dir, path) = put(V1);
		let record: Record = read_versioned(&path, &POLICY).expect("read");
		assert_eq!(record.name, "Alpha");
		assert_eq!(fs::read_to_string(&path).expect("read"), V1);
		assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 1);
	}

	#[test]
	fn older_version_migrates_and_keeps_a_backup() {
		let (dir, path) = put(V0);
		let record: Record = read_versioned(&path, &POLICY).expect("migrate");
		assert_eq!(record.schema_version, 1);
		assert_eq!(record.name, "Alpha");
		assert_eq!(
			fs::read_to_string(dir.path().join("record.json.bak.v0")).expect("backup"),
			V0
		);
		let on_disk: Value = serde_json::from_slice(&fs::read(&path).expect("read")).expect("json");
		assert_eq!(on_disk["schema_version"], 1);
		assert_eq!(on_disk["name"], "Alpha");
		assert!(on_disk.get("title").is_none());
		assert_eq!(read_version(&path).expect("version"), 1);
	}

	#[test]
	fn migrated_file_reads_again_without_a_second_backup() {
		let (dir, path) = put(V0);
		let _: Record = read_versioned(&path, &POLICY).expect("migrate");
		let _: Record = read_versioned(&path, &POLICY).expect("reread");
		assert_eq!(
			fs::read_dir(dir.path())
				.expect("dir")
				.filter(|e| {
					e.as_ref()
						.is_ok_and(|e| e.file_name().to_string_lossy().contains(".bak.v"))
				})
				.count(),
			1
		);
	}

	#[test]
	fn newer_version_is_refused_and_the_file_is_untouched() {
		let (dir, path) = put(V99);
		let before = fs::read(&path).expect("read");
		assert_eq!(
			code(read_versioned::<Record>(&path, &POLICY)),
			Some("RF-LIB-003")
		);
		assert_eq!(fs::read(&path).expect("read"), before);
		assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 1);
	}

	#[test]
	fn unknown_fields_survive_a_migration_and_a_rewrite() {
		let (_dir, path) = put(V0);
		let record: Record = read_versioned(&path, &POLICY).expect("migrate");
		assert_eq!(record.extra["future"]["k"][1], 2);
		write_versioned(&path, &record, &POLICY).expect("write");
		let again: Record = read_versioned(&path, &POLICY).expect("read");
		assert_eq!(again, record);

		let (_dir, path) = put(V1);
		let record: Record = read_versioned(&path, &POLICY).expect("read");
		assert_eq!(record.extra["note"], "kept");
		write_versioned(&path, &record, &POLICY).expect("write");
		let text = fs::read_to_string(&path).expect("read");
		assert!(text.contains("\"note\": \"kept\""), "{text}");
		assert!(text.ends_with('\n'));
	}

	#[test]
	fn corrupt_files_give_rf_lib_003() {
		for bad in [
			"",
			"not json",
			"[]",
			"{}",
			r#"{"schema_version":"1"}"#,
			r#"{"schema_version":-1}"#,
			r#"{"schema_version":1.5}"#,
			r#"{"schema_version":1}"#,
			r#"{"schema_version":0,"nothing":true}"#,
		] {
			let (_dir, path) = put(bad);
			assert_eq!(
				code(read_versioned::<Record>(&path, &POLICY)),
				Some("RF-LIB-003"),
				"{bad}"
			);
		}
	}

	#[test]
	fn a_failed_migration_leaves_the_original_in_place() {
		let (dir, path) = put(r#"{"schema_version":0,"nothing":true}"#);
		assert!(read_versioned::<Record>(&path, &POLICY).is_err());
		assert_eq!(
			fs::read_to_string(&path).expect("read"),
			r#"{"schema_version":0,"nothing":true}"#
		);
		assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 1);
	}

	#[test]
	fn a_missing_migration_step_is_corruption() {
		let (_dir, path) = put(r#"{"schema_version":0,"title":"x"}"#);
		let policy = SchemaPolicy::new(1);
		assert_eq!(
			code(read_versioned::<Record>(&path, &policy)),
			Some("RF-LIB-003")
		);
	}

	#[test]
	fn writers_refuse_a_stale_record_version() {
		let (_dir, path) = put(V1);
		let stale = Record {
			schema_version: 0,
			name: "x".into(),
			extra: Extra::new(),
		};
		assert_eq!(
			code(write_versioned(&path, &stale, &POLICY)),
			Some("RF-LIB-003")
		);
	}

	#[test]
	fn a_missing_file_is_an_io_error_not_corruption() {
		let dir = tempfile::tempdir().expect("tempdir");
		let missing = dir.path().join("none.json");
		assert_eq!(
			code(read_versioned::<Record>(&missing, &POLICY)),
			Some("RF-IO-001")
		);
		assert_eq!(code(read_version(&missing)), Some("RF-IO-001"));
	}

	#[test]
	fn the_readonly_read_migrates_in_memory_and_writes_nothing() {
		let (dir, path) = put(r#"{"schema_version":0,"title":"old"}"#);
		let record: Record =
			read_versioned_readonly(&path, &POLICY, MAX_STORED_READ).expect("read");
		assert_eq!(record.name, "old");
		assert_eq!(
			fs::read_to_string(&path).expect("file"),
			r#"{"schema_version":0,"title":"old"}"#
		);
		assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 1);
	}

	#[test]
	fn the_readonly_read_takes_the_cap_of_its_caller() {
		let text = r#"{"schema_version":1,"name":"x"}"#;
		let (_dir, path) = put(text);
		let len = text.len() as u64;
		assert!(read_versioned_readonly::<Record>(&path, &POLICY, len).is_ok());
		assert_eq!(
			code(read_versioned_readonly::<Record>(&path, &POLICY, len - 1)),
			Some("RF-LIB-003")
		);
	}

	#[test]
	fn the_capped_read_refuses_a_longer_file_and_a_directory() {
		let (dir, path) = put("0123456789");
		assert_eq!(read_regular_capped(&path, 10).expect("fits").len(), 10);
		assert_eq!(code(read_regular_capped(&path, 9)), Some("RF-LIB-003"));
		assert_eq!(
			code(read_regular_capped(dir.path(), 100)),
			Some("RF-LIB-003")
		);
	}

	#[test]
	fn the_capped_read_refuses_a_sparse_file_above_the_cap_without_reading_it() {
		let (_dir, path) = put("");
		let file = fs::OpenOptions::new()
			.write(true)
			.open(&path)
			.expect("open");
		file.set_len(MAX_STORED_READ + 1).expect("sparse");
		assert_eq!(
			code(read_regular_capped(&path, MAX_STORED_READ)),
			Some("RF-LIB-003")
		);
	}

	#[cfg(unix)]
	#[test]
	fn the_capped_read_refuses_a_fifo_without_blocking() {
		let dir = tempfile::tempdir().expect("tempdir");
		let fifo = dir.path().join("record.json");
		let made = std::process::Command::new("mkfifo")
			.arg(&fifo)
			.status()
			.expect("mkfifo runs");
		assert!(made.success(), "mkfifo failed");
		let (tx, rx) = std::sync::mpsc::channel();
		std::thread::spawn(move || {
			let _ = tx.send(code(read_regular_capped(&fifo, 100)));
		});
		// A regression blocks in open(2) forever; the timeout turns that into a failure.
		let got = rx
			.recv_timeout(std::time::Duration::from_secs(10))
			.expect("the read of a FIFO must not block");
		assert_eq!(got, Some("RF-LIB-003"));
	}

	#[test]
	fn the_stored_readers_refuse_a_file_over_the_cap_and_a_directory() {
		let (dir, path) = put("");
		let pad = "x".repeat(usize::try_from(MAX_STORED_READ).expect("fits"));
		fs::write(&path, format!(r#"{{"schema_version":1,"name":"{pad}"}}"#)).expect("big");
		assert_eq!(
			code(read_versioned::<Record>(&path, &POLICY)),
			Some("RF-LIB-003")
		);
		assert_eq!(code(read_version(&path)), Some("RF-LIB-003"));
		assert_eq!(code(read_version(dir.path())), Some("RF-LIB-003"));
	}

	// ---- BUG-016: a file replaced between the two looks of the capped read ----------------------

	use std::cell::{Cell, RefCell};
	use std::collections::VecDeque;

	fn seen(len: u64, inode: u64) -> Seen {
		Seen {
			link: false,
			file: true,
			len,
			identity: Some((1, inode)),
		}
	}

	/// The looks of each try are scripted, so the decision logic runs on every system; the file
	/// that is really opened (and read) is `real`.
	struct Scripted<'a> {
		real: &'a Path,
		before: RefCell<VecDeque<Seen>>,
		opened: RefCell<VecDeque<Seen>>,
		lstats: Cell<usize>,
		opens: Cell<usize>,
	}

	impl<'a> Scripted<'a> {
		fn new(real: &'a Path, before: Vec<Seen>, opened: Vec<Seen>) -> Self {
			Self {
				real,
				before: RefCell::new(before.into()),
				opened: RefCell::new(opened.into()),
				lstats: Cell::new(0),
				opens: Cell::new(0),
			}
		}
	}

	impl Steps for Scripted<'_> {
		fn lstat(&self, _: &Path) -> std::io::Result<Seen> {
			self.lstats.set(self.lstats.get() + 1);
			Ok(self
				.before
				.borrow_mut()
				.pop_front()
				.expect("a scripted look"))
		}

		fn open(&self, _: &Path) -> std::io::Result<(fs::File, Seen)> {
			self.opens.set(self.opens.get() + 1);
			let seen = self
				.opened
				.borrow_mut()
				.pop_front()
				.expect("a scripted look");
			Ok((fs::File::open(self.real)?, seen))
		}
	}

	#[test]
	fn a_file_replaced_between_the_looks_is_looked_at_again_and_the_new_content_is_read() {
		let (_dir, path) = put("new content");
		let steps = Scripted::new(
			&path,
			vec![seen(11, 1), seen(11, 2)],
			vec![seen(11, 2), seen(11, 2)],
		);
		let bytes = read_capped_with(&steps, &path, 100).expect("a normal replacement");
		assert_eq!(bytes, b"new content");
		assert_eq!((steps.lstats.get(), steps.opens.get()), (2, 2));
	}

	#[test]
	fn a_file_that_keeps_changing_gives_an_io_error_that_is_not_corruption_after_the_fixed_tries() {
		let (_dir, path) = put("x");
		let tries = READ_ATTEMPTS;
		let before = (0..tries).map(|n| seen(1, 10 + n as u64)).collect();
		let opened = (0..tries).map(|n| seen(1, 100 + n as u64)).collect();
		let steps = Scripted::new(&path, before, opened);
		let err = read_capped_with(&steps, &path, 100).expect_err("never stable");
		assert_eq!(err.code(), Some("RF-IO-001"));
		assert_eq!((steps.lstats.get(), steps.opens.get()), (tries, tries));
	}

	#[test]
	fn the_number_of_tries_is_small_and_fixed() {
		assert!((2..=5).contains(&READ_ATTEMPTS));
	}

	#[test]
	fn a_link_that_takes_the_place_of_the_file_is_refused_on_the_look_that_follows() {
		let (_dir, path) = put("secret");
		let link = Seen {
			link: true,
			file: false,
			len: 0,
			identity: Some((1, 9)),
		};
		let steps = Scripted::new(&path, vec![seen(6, 1), link], vec![seen(6, 2)]);
		let err = read_capped_with(&steps, &path, 100).expect_err("a link");
		assert_eq!(err.code(), Some("RF-LIB-003"));
		assert_eq!(steps.opens.get(), 1, "the link was never opened");
	}

	#[test]
	fn a_special_file_that_takes_the_place_of_the_file_is_refused_on_the_look_that_follows() {
		let (_dir, path) = put("x");
		let special = Seen {
			link: false,
			file: false,
			len: 0,
			identity: Some((1, 9)),
		};
		let steps = Scripted::new(&path, vec![seen(1, 1), special], vec![seen(1, 2)]);
		let err = read_capped_with(&steps, &path, 100).expect_err("not a regular file");
		assert_eq!(err.code(), Some("RF-LIB-003"));
		assert_eq!(steps.opens.get(), 1);
	}

	#[test]
	fn a_handle_that_is_a_link_is_refused_at_once_without_another_try() {
		let (_dir, path) = put("x");
		let link = Seen {
			link: true,
			file: false,
			len: 0,
			identity: None,
		};
		let steps = Scripted::new(&path, vec![seen(1, 1), seen(1, 1)], vec![link, seen(1, 1)]);
		let err = read_capped_with(&steps, &path, 100).expect_err("a link");
		assert_eq!(err.code(), Some("RF-LIB-003"));
		assert_eq!(steps.lstats.get(), 1);
	}

	#[test]
	fn the_size_limit_holds_on_every_try() {
		let (_dir, path) = put("x");
		let steps = Scripted::new(&path, vec![seen(1, 1), seen(101, 2)], vec![seen(1, 2)]);
		let err = read_capped_with(&steps, &path, 100).expect_err("grown past the cap");
		assert_eq!(err.code(), Some("RF-LIB-003"));
		assert_eq!(steps.opens.get(), 1);
	}

	#[test]
	fn a_file_that_grows_after_the_looks_is_still_cut_at_the_cap() {
		let (_dir, path) = put("0123456789ABCDEF");
		let steps = Scripted::new(&path, vec![seen(4, 1)], vec![seen(4, 1)]);
		let err = read_capped_with(&steps, &path, 10).expect_err("more bytes than looked at");
		assert_eq!(err.code(), Some("RF-LIB-003"));
	}

	#[test]
	fn without_identities_the_looks_cannot_disagree() {
		let (_dir, path) = put("abc");
		let none = Seen {
			link: false,
			file: true,
			len: 3,
			identity: None,
		};
		let steps = Scripted::new(&path, vec![none], vec![none]);
		assert_eq!(read_capped_with(&steps, &path, 100).expect("read"), b"abc");
		assert_eq!(steps.lstats.get(), 1);
	}

	/// The real thing: the file is replaced by a rename after the first look, as `write_atomic`
	/// does. On Unix the inode changes, which used to be reported as `RF-LIB-003`.
	#[test]
	fn a_real_replacement_between_the_looks_is_not_reported_as_corruption() {
		let (dir, path) = put(r#"{"schema_version":1,"name":"old"}"#);
		let replaced = Cell::new(0);
		let swap = || {
			if replaced.get() == 0 {
				let temp = dir.path().join("record.json.tmp");
				fs::write(&temp, r#"{"schema_version":1,"name":"new"}"#).expect("temp");
				fs::rename(&temp, &path).expect("replace");
			}
			replaced.set(replaced.get() + 1);
		};
		let bytes = read_capped_with(&RealSteps { between: &swap }, &path, 1000).expect("read");
		let record: Record = serde_json::from_slice(&bytes).expect("json");
		assert_eq!(
			record.name, "new",
			"the read file is the one that was checked"
		);
		if cfg!(unix) {
			assert_eq!(replaced.get(), 2, "one look again, no more");
		}
	}

	#[cfg(unix)]
	#[test]
	fn a_real_link_swapped_in_after_the_first_look_is_never_read() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("record.json");
		let outside = dir.path().join("outside.json");
		fs::write(&path, r#"{"schema_version":1,"name":"old"}"#).expect("file");
		fs::write(&outside, r#"{"schema_version":1,"name":"outside"}"#).expect("outside");
		let swap = || {
			if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_file()) {
				fs::remove_file(&path).expect("remove");
				std::os::unix::fs::symlink(&outside, &path).expect("link");
			}
		};
		let err = read_capped_with(&RealSteps { between: &swap }, &path, 1000).expect_err("a link");
		assert_eq!(err.code(), Some("RF-LIB-003"));
	}

	#[test]
	fn only_a_file_that_is_not_found_is_absent() {
		use std::io::{Error, ErrorKind};
		assert!(presence(Ok(())).expect("there"));
		assert!(!presence(Err(Error::from(ErrorKind::NotFound))).expect("absent"));
		assert_eq!(
			code(presence(Err(Error::from(ErrorKind::PermissionDenied)))),
			Some("RF-IO-002")
		);
		assert_eq!(
			code(presence(Err(Error::from(ErrorKind::Other)))),
			Some("RF-IO-001")
		);
		assert_eq!(
			code(presence(Err(Error::from(ErrorKind::TimedOut)))),
			Some("RF-IO-001")
		);
	}

	#[cfg(unix)]
	#[test]
	fn a_real_fifo_swapped_in_after_the_first_look_does_not_block_the_open() {
		let (dir, path) = put("{}");
		let fifo = dir.path().join("fifo");
		let made = std::process::Command::new("mkfifo")
			.arg(&fifo)
			.status()
			.expect("mkfifo runs");
		assert!(made.success(), "mkfifo failed");
		let (tx, rx) = std::sync::mpsc::channel();
		std::thread::spawn(move || {
			let swap = || {
				if fifo.exists() {
					fs::rename(&fifo, &path).expect("swap");
				}
			};
			let _ = tx.send(code(read_capped_with(
				&RealSteps { between: &swap },
				&path,
				100,
			)));
		});
		// A regression blocks in open(2) forever; the timeout turns that into a failure.
		let got = rx
			.recv_timeout(std::time::Duration::from_secs(20))
			.expect("the open of a FIFO must not block");
		assert_eq!(got, Some("RF-LIB-003"));
	}

	/// A junction or a directory link that takes the place of the file between the looks.
	#[test]
	fn a_real_directory_link_swapped_in_after_the_first_look_is_never_read() {
		let (dir, path) = put("{}");
		let target = dir.path().join("elsewhere");
		fs::create_dir(&target).expect("target");
		let made = RefCell::new(None);
		let swap = || {
			if made.borrow().is_none() {
				fs::remove_file(&path).expect("remove");
				*made.borrow_mut() = Some(crate::test_links::try_dir_link(&target, &path));
			}
		};
		let result = read_capped_with(&RealSteps { between: &swap }, &path, 100);
		if !crate::test_links::link_made_or_skip(made.take().expect("the hook ran")) {
			return;
		}
		assert!(result.is_err());
	}
}
