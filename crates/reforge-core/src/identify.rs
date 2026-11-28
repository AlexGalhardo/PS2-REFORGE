//! `identify` and `library_add`: read an image, derive its identity, admit it.
//!
//! The image is only ever opened for reading. Its hash is cached by path, size and
//! modification time so that a later job on an unchanged file does not read it again.

use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::UNIX_EPOCH;

use reforge_disc::{DiscImage, DiscLimits, ImageFormat, Sha256Hex};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::adapters::from_disc;
use crate::core::{Core, Services};
use crate::error::{CoreError, ErrorCode};
use crate::layout::{DataDirLayout, create_private_dir};
use crate::library::AddOutcome;
use crate::records::{BootExecutable, IdentityRecord, ImageInfo, RECORD_POLICY};
use crate::scheduler::{JobCtx, JobHandle};
use crate::schema::{Extra, SchemaPolicy, read_versioned, write_versioned};
use crate::state::JobKind;
use crate::time::utc_now;

const CACHE_FILE: &str = "hash-cache.json";
const CACHE_MAX: usize = 256;
const CACHE_POLICY: SchemaPolicy = SchemaPolicy::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CacheEntry {
	path: String,
	size_bytes: u64,
	modified_unix_ms: i64,
	sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct CacheFile {
	schema_version: u32,
	entries: Vec<CacheEntry>,
}

/// Size and modification time of an image file, the cache key besides its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileStamp {
	size_bytes: u64,
	modified_unix_ms: i64,
}

impl FileStamp {
	fn of(path: &Path) -> Result<Self, CoreError> {
		let meta = fs::metadata(path).map_err(|e| CoreError::from_io(&e, "read image metadata"))?;
		let modified_unix_ms = meta
			.modified()
			.ok()
			.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
			.and_then(|d| i64::try_from(d.as_millis()).ok())
			.unwrap_or(0);
		Ok(Self {
			size_bytes: meta.len(),
			modified_unix_ms,
		})
	}
}

fn cache_path(layout: &DataDirLayout) -> PathBuf {
	layout.cache_dir().join(CACHE_FILE)
}

fn read_cache(layout: &DataDirLayout) -> Vec<CacheEntry> {
	// A cache that cannot be read is only a cache miss; it is rewritten on the next hash.
	read_versioned::<CacheFile>(&cache_path(layout), &CACHE_POLICY)
		.map(|f| f.entries)
		.unwrap_or_default()
}

fn cached_hash(layout: &DataDirLayout, key: &str, stamp: FileStamp) -> Option<String> {
	if stamp.modified_unix_ms == 0 {
		return None;
	}
	read_cache(layout)
		.into_iter()
		.find(|e| {
			e.path == key
				&& e.size_bytes == stamp.size_bytes
				&& e.modified_unix_ms == stamp.modified_unix_ms
		})
		.filter(|e| Sha256Hex::from_str(&e.sha256).is_ok())
		.map(|e| e.sha256)
}

fn remember_hash(layout: &DataDirLayout, key: &str, stamp: FileStamp, sha256: &str) {
	if stamp.modified_unix_ms == 0 {
		return;
	}
	let mut entries = read_cache(layout);
	entries.retain(|e| e.path != key);
	entries.push(CacheEntry {
		path: key.to_owned(),
		size_bytes: stamp.size_bytes,
		modified_unix_ms: stamp.modified_unix_ms,
		sha256: sha256.to_owned(),
	});
	if entries.len() > CACHE_MAX {
		entries.remove(0);
	}
	let file = CacheFile {
		schema_version: CACHE_POLICY.current,
		entries,
	};
	// Best effort: losing the cache costs a re-hash, never correctness.
	if create_private_dir(&layout.cache_dir()).is_ok() {
		let _ = write_versioned(&cache_path(layout), &file, &CACHE_POLICY);
	}
}

/// The cache key of a path: its raw operating-system bytes in hex, so that two different
/// paths never share a key the way two names that differ only in invalid text would.
fn cache_key(path: &Path) -> String {
	let mut key = String::new();
	for byte in path.as_os_str().as_encoded_bytes() {
		let _ = write!(key, "{byte:02x}");
	}
	key
}

/// Drops the cached hash of `path`, for example after a copy of it did not match.
pub(crate) fn forget_hash(layout: &DataDirLayout, path: &Path) {
	let key = cache_key(path);
	let mut entries = read_cache(layout);
	let before = entries.len();
	entries.retain(|e| e.path != key);
	if entries.len() != before && create_private_dir(&layout.cache_dir()).is_ok() {
		let file = CacheFile {
			schema_version: CACHE_POLICY.current,
			entries,
		};
		let _ = write_versioned(&cache_path(layout), &file, &CACHE_POLICY);
	}
}

/// The hash of the image at `path`, from the cache when path, size and time still match.
pub(crate) fn image_sha256(
	layout: &DataDirLayout,
	image: &DiscImage,
	path: &Path,
	ctx: &JobCtx<'_>,
) -> Result<String, CoreError> {
	let key = cache_key(path);
	let stamp = FileStamp::of(path)?;
	if let Some(hit) = cached_hash(layout, &key, stamp) {
		return Ok(hit);
	}
	let hash = hash_image(image, ctx)?;
	remember_hash(layout, &key, stamp, &hash);
	Ok(hash)
}

/// Hashes the image file now, ignoring the cache.
pub(crate) fn hash_image(image: &DiscImage, ctx: &JobCtx<'_>) -> Result<String, CoreError> {
	let mut progress = |done: u64, total: u64| {
		#[expect(
			clippy::cast_precision_loss,
			reason = "a percentage needs no more than f64 precision"
		)]
		let percent = (total > 0).then(|| done as f64 * 100.0 / total as f64);
		ctx.progress_counts(percent, "hashing the image", Some(done), Some(total));
	};
	let hash = image
		.sha256(&mut progress, ctx.cancel_flag())
		.map_err(|e| from_disc(&e))?;
	Ok(hash.as_str().to_owned())
}

pub(crate) fn format_name(format: ImageFormat) -> &'static str {
	match format {
		ImageFormat::Iso => "iso",
		ImageFormat::Chd => "chd",
	}
}

/// An absolute form of `path` without resolving links, as the library stores it.
pub(crate) fn absolute(path: &Path) -> Result<PathBuf, CoreError> {
	std::path::absolute(path).map_err(|e| CoreError::from_io(&e, "resolve image path"))
}

/// Opens, identifies and hashes the image at `path`.
pub(crate) fn identify_image(
	svc: &Services,
	path: &Path,
	ctx: &JobCtx<'_>,
) -> Result<IdentityRecord, CoreError> {
	ctx.check_cancelled()?;
	let image = DiscImage::open(path, &DiscLimits::default()).map_err(|e| from_disc(&e))?;
	let identity = image.identify().map_err(|e| from_disc(&e))?;
	let sha256 = image_sha256(&svc.layout, &image, path, ctx)?;
	Ok(IdentityRecord {
		schema_version: RECORD_POLICY.current,
		game_id: identity.game_id.as_str().to_owned(),
		region: identity.region.as_str().to_owned(),
		disc_version: identity.disc_version,
		media: identity.media.as_str().to_owned(),
		boot_executable: BootExecutable {
			name: identity.boot_executable.name,
			size_bytes: identity.boot_executable.size_bytes,
		},
		video_mode: identity.video_mode,
		image: ImageInfo {
			format: format_name(identity.image_format).to_owned(),
			size_bytes: identity.image_size_bytes,
			sha256,
		},
		identified_at: utc_now(),
		tool_version: env!("CARGO_PKG_VERSION").to_owned(),
		serial_raw: Some(identity.serial_raw),
		volume_id: Some(identity.volume_id),
		extra: Extra::new(),
	})
}

fn to_value<T: Serialize>(value: &T) -> Result<Value, CoreError> {
	serde_json::to_value(value)
		.map_err(|_| CoreError::storage(ErrorCode::IO_GENERIC, "result could not be serialised"))
}

impl Core {
	/// Identifies the image at `image` without admitting it. The job's result is the
	/// `identity.json` object of SDD-000 section 11.3.
	///
	/// # Errors
	/// Never fails at submission today; the job fails with `RF-DISC-*` for a bad image.
	pub fn identify(&self, image: &Path) -> Result<JobHandle, CoreError> {
		let path = absolute(image)?;
		let svc = std::sync::Arc::clone(&self.services);
		self.scheduler().submit_with_args(
			JobKind::Identify,
			None,
			json!({ "image_path": path.to_string_lossy() }),
			move |ctx| to_value(&identify_image(&svc, &path, ctx)?),
		)
	}

	/// Identifies the image and admits it to the library. The job's result holds `outcome`
	/// (`added` or `relocated`) and the library `entry`.
	///
	/// # Errors
	/// Never fails at submission today; the job fails with `RF-DISC-*` for a bad image,
	/// `RF-LIB-002` for a duplicate and `RF-LIB-006` for the same serial with another image.
	pub fn library_add(&self, image: &Path) -> Result<JobHandle, CoreError> {
		let path = absolute(image)?;
		let svc = std::sync::Arc::clone(&self.services);
		self.scheduler().submit_with_args(
			JobKind::Identify,
			None,
			json!({ "image_path": path.to_string_lossy(), "add": true }),
			move |ctx| {
				let identity = identify_image(&svc, &path, ctx)?;
				ctx.check_cancelled()?;
				let (outcome, entry) = match svc.library.add(&identity, &path.to_string_lossy())? {
					AddOutcome::Added(entry) => ("added", entry),
					AddOutcome::Relocated(entry) => ("relocated", entry),
				};
				Ok(json!({ "outcome": outcome, "entry": to_value(&entry)? }))
			},
		)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_cache_key_is_the_raw_bytes_of_the_path_in_hex() {
		assert_eq!(cache_key(Path::new("a/B")), "612f42");
		assert_ne!(cache_key(Path::new("a")), cache_key(Path::new("A")));
	}

	#[cfg(unix)]
	#[test]
	fn paths_that_differ_only_in_invalid_text_have_different_keys() {
		use std::ffi::OsStr;
		use std::os::unix::ffi::OsStrExt;
		let one = Path::new(OsStr::from_bytes(b"x\xff"));
		let two = Path::new(OsStr::from_bytes(b"x\xfe"));
		assert_ne!(cache_key(one), cache_key(two));
	}
}
