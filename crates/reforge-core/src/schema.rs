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
use crate::scan::{is_link, is_same_file};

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
/// Residual (Unix): std offers no `O_NOFOLLOW` or `O_NONBLOCK` without `libc` or a
/// hard-coded per-target constant, so a FIFO swapped in between the check and the open can
/// block the open, and a link swapped in is followed before the handle check refuses a
/// non-regular target. Both need write access to the user's own data directory.
///
/// # Errors
/// `RF-LIB-003` for a refused file; an `RF-IO-*` code when it cannot be read.
pub fn read_regular_capped(path: &Path, cap: u64) -> Result<Vec<u8>, CoreError> {
	let meta = fs::symlink_metadata(path).map_err(|e| read_error(&e))?;
	if is_link(&meta) || !meta.file_type().is_file() {
		return Err(corrupt("not a regular file"));
	}
	if meta.len() > cap {
		return Err(corrupt("file is larger than the read limit"));
	}
	let mut options = OpenOptions::new();
	options.read(true);
	#[cfg(windows)]
	{
		use std::os::windows::fs::OpenOptionsExt;
		const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
		options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
	}
	let file = options.open(path).map_err(|e| read_error(&e))?;
	let opened = file.metadata().map_err(|e| read_error(&e))?;
	if is_link(&opened) || !is_same_file(&meta, &opened) || !opened.file_type().is_file() {
		return Err(corrupt("not a regular file"));
	}
	let mut bytes = Vec::new();
	file.take(cap.saturating_add(1))
		.read_to_end(&mut bytes)
		.map_err(|e| read_error(&e))?;
	if bytes.len() as u64 > cap {
		return Err(corrupt("file is larger than the read limit"));
	}
	Ok(bytes)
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
fn parse_versioned<T: DeserializeOwned>(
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
}
