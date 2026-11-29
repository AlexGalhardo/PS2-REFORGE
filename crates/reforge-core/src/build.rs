//! The build job and the private copy of the disc image.
//!
//! The engine never receives the user's image. Core exports the logical disc into
//! `cache/disc/<sha256>.iso`, seals it read-only and hands the engine a [`PrivateDisc`].
//! A build holds the game lock and then the `engine` lock, so heavy work is exclusive
//! across processes (SDD-040 section 9.2).

use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use reforgeon_disc::{DiscImage, DiscLimits, GameId, ImageFormat};
use reforgeon_engine::{
	BuildId, BuildOptions, BuildRequest, Engine, EngineDirs, PrivateDisc, ProcessLimits, RunCtx,
	seal_read_only,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::adapters::{from_disc, from_engine};
use crate::analyze::{GameRef, recorded_image_path};
use crate::compat::CompatLevel;
use crate::core::{Core, Services};
use crate::engine_service::{JobSink, require_prepared};
use crate::error::{CoreError, ErrorCode, HasErrorCode};
use crate::identify::{forget_hash, hash_image, image_sha256};
use crate::layout::create_private_dir;
use crate::locks::LockName;
use crate::records::LibraryEntry;
use crate::scheduler::{JobCtx, JobHandle};
use crate::schema::{Extra, SchemaPolicy, read_versioned};
use crate::state::{GameEvent, GameState, JobKind};
use crate::time::utc_from_unix;

/// Schema version of `build-manifest.json`.
const MANIFEST_POLICY: SchemaPolicy = SchemaPolicy::new(1);
/// Most distinct build ids tried when several builds start within one second.
const BUILD_ID_TRIES: i64 = 3600;

/// `EngineRef` as recorded in a manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEngine {
	pub kind: String,
	pub commit: String,
	pub toolchain_manifest_sha256: String,
}

/// One stage entry of a manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestStage {
	pub stage: u8,
	pub name: String,
	/// `ok`, `failed` or `skipped`.
	pub status: String,
	pub duration_ms: u64,
}

/// `build-manifest.json` (SDD-000 section 11.5) as read back by core. Fields the engine adds
/// beyond these are kept in `extra` and survive a round trip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildManifest {
	pub schema_version: u32,
	pub build_id: String,
	pub game_id: String,
	pub image_sha256: String,
	pub engine: ManifestEngine,
	pub engine_contract_version: u32,
	pub started_at: String,
	pub finished_at: String,
	pub duration_ms: u64,
	pub stages: Vec<ManifestStage>,
	pub fallback_kind: String,
	/// `succeeded` or `failed`.
	pub outcome: String,
	pub error_code: Option<String>,
	#[serde(flatten)]
	pub extra: Extra,
}

impl BuildManifest {
	/// Reads and checks a manifest written by an engine.
	///
	/// # Errors
	/// `RF-ENGINE-005` when the file is missing or malformed.
	pub fn read(path: &Path) -> Result<Self, CoreError> {
		read_versioned(path, &MANIFEST_POLICY).map_err(|_| {
			from_engine(&reforgeon_engine::EngineError::UnexpectedOutput(
				"build-manifest.json is missing or malformed".into(),
			))
		})
	}

	#[must_use]
	pub fn succeeded(&self) -> bool {
		self.outcome == "succeeded"
	}
}

fn image_changed() -> CoreError {
	CoreError::library(
		ErrorCode::LIB_IMAGE_CHANGED,
		"the image differs from the one recorded for the game",
	)
}

fn io_error(err: &std::io::Error, context: &str) -> CoreError {
	CoreError::from_io(err, context)
}

/// Removes a sealed copy. Only a regular file is touched: a link or folder planted under the
/// copy's name is refused, never followed.
fn remove_sealed(path: &Path) -> std::io::Result<()> {
	if let Ok(meta) = fs::symlink_metadata(path) {
		if !meta.is_file() {
			return Err(std::io::Error::other("not a regular file"));
		}
		let mut perms = meta.permissions();
		#[expect(
			clippy::permissions_set_readonly_false,
			reason = "the file is our own sealed copy inside cache/disc"
		)]
		perms.set_readonly(false);
		fs::set_permissions(path, perms)?;
	}
	match fs::remove_file(path) {
		Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
		_ => Ok(()),
	}
}

/// The private, read-only copy of the game's image, created when absent.
///
/// The user's image is hashed (or found in the hash cache) and compared with the recorded
/// hash first, so a changed file never becomes the source of a build.
///
/// A CHD needs temporary disk space of its own size in `cache/disc` while it is verified and
/// exported; the temporary file is removed on every path.
pub(crate) fn private_disc(
	svc: &Services,
	entry: &LibraryEntry,
	ctx: &JobCtx<'_>,
) -> Result<PrivateDisc, CoreError> {
	let original = recorded_image_path(entry)?;
	ctx.check_cancelled()?;
	let image = DiscImage::open(&original, &DiscLimits::default()).map_err(|e| from_disc(&e))?;
	let sha256 = image_sha256(&svc.layout, &image, &original, ctx)?;
	if sha256 != entry.image_sha256 {
		forget_hash(&svc.layout, &original);
		return Err(image_changed());
	}

	let cache_disc = svc.layout.cache_dir().join("disc");
	create_private_dir(&cache_disc).map_err(|e| io_error(&e, "create the private copy folder"))?;
	let target = cache_disc.join(format!("{sha256}.iso"));

	// A plain ISO is copied byte for byte, so its copy hashes like the image and can be reused.
	if image.format() == ImageFormat::Iso
		&& target.is_file()
		&& let Ok(existing) = PrivateDisc::adopt(&cache_disc, &target, &sha256)
		&& existing.verify_hash().is_ok()
	{
		return Ok(existing);
	}

	// A CHD is first copied into a private temporary file and hashed there, so the bytes that
	// were verified are exactly the bytes that are exported; the user's file is never read
	// twice. This needs as much temporary disk as the CHD file itself, until the build's copy
	// is placed.
	let staged = match image.format() {
		ImageFormat::Chd => Some(stage_chd(svc, entry, &original, &cache_disc, ctx)?),
		ImageFormat::Iso => None,
	};
	let source = staged.as_ref().map_or(&image, |s| &s.image);

	let temp = cache_disc.join(format!(".{sha256}.iso.tmp-{}", ctx.job_id().as_str()));
	let exported = write_copy(source, &temp, ctx);
	let report = match exported {
		Ok(report) => report,
		Err(e) => {
			let _ = fs::remove_file(&temp);
			return Err(e);
		}
	};
	drop(staged);
	// The copy must be of the image that was recorded. The first hash may come from the cache,
	// which a file swapped with the same size and time would pass, and the file may change
	// after it. A plain ISO copy hashes like the file, so the hash taken while writing it is
	// compared. A CHD was verified through its private copy above.
	let unchanged = match image.format() {
		ImageFormat::Iso => report.sha256.as_str() == entry.image_sha256,
		ImageFormat::Chd => true,
	};
	if !unchanged {
		let _ = fs::remove_file(&temp);
		forget_hash(&svc.layout, &original);
		return Err(image_changed());
	}
	remove_sealed(&target).map_err(|e| io_error(&e, "replace the private copy"))?;
	fs::rename(&temp, &target).map_err(|e| {
		let _ = fs::remove_file(&temp);
		io_error(&e, "place the private copy")
	})?;
	seal_read_only(&target).map_err(|e| from_engine(&e))?;
	PrivateDisc::adopt(&cache_disc, &target, report.sha256.as_str()).map_err(|e| from_engine(&e))
}

/// A private temporary copy of a CHD, removed when dropped. The image is declared first so its
/// file handle closes before the file is removed.
struct StagedChd {
	image: DiscImage,
	_file: TempFile,
}

struct TempFile(PathBuf);

impl Drop for TempFile {
	fn drop(&mut self) {
		let _ = fs::remove_file(&self.0);
	}
}

/// Where `stage_chd` calls the test hook.
#[cfg(feature = "test-support")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChdStage {
	/// The original is open and the private copy is created, before any byte is copied.
	Opened,
	/// The private copy is complete and closed, before it is opened and hashed.
	Copied,
}

/// A test hook called by `stage_chd` with the stage reached and the path of the original.
#[cfg(feature = "test-support")]
pub type ChdHook = Arc<dyn Fn(ChdStage, &Path) + Send + Sync>;

#[cfg(feature = "test-support")]
fn chd_hook(svc: &Services, stage: ChdStage, original: &Path) {
	if let Some(hook) = &svc.chd_hook {
		hook(stage, original);
	}
}

/// Copies the CHD at `original` into `cache/disc`, checks that the copy has the recorded hash
/// and opens it. A different file is refused with `RF-LIB-007` and the cache entry forgotten.
fn stage_chd(
	svc: &Services,
	entry: &LibraryEntry,
	original: &Path,
	cache_disc: &Path,
	ctx: &JobCtx<'_>,
) -> Result<StagedChd, CoreError> {
	let path = cache_disc.join(format!(
		".{}.chd.tmp-{}",
		entry.image_sha256,
		ctx.job_id().as_str()
	));
	let mut out = OpenOptions::new()
		.write(true)
		.create_new(true)
		.open(&path)
		.map_err(|e| io_error(&e, "create the private image copy"))?;
	let file = TempFile(path);
	let mut input = File::open(original).map_err(|e| io_error(&e, "read the image"))?;
	let meta = input
		.metadata()
		.map_err(|e| io_error(&e, "read the image"))?;
	// A FIFO or device has no size to bound the copy by and a read on it cannot be cancelled.
	if !meta.is_file() {
		forget_hash(&svc.layout, original);
		return Err(image_changed());
	}
	let size = meta.len();
	#[cfg(feature = "test-support")]
	chd_hook(svc, ChdStage::Opened, original);
	bounded_copy(&mut input, &mut out, size, || ctx.check_cancelled())?;
	out.sync_all()
		.map_err(|e| io_error(&e, "flush the private image copy"))?;
	drop(out);
	#[cfg(feature = "test-support")]
	chd_hook(svc, ChdStage::Copied, original);
	let image = DiscImage::open(&file.0, &DiscLimits::default()).map_err(|e| from_disc(&e))?;
	let matches =
		image.format() == ImageFormat::Chd && hash_image(&image, ctx)? == entry.image_sha256;
	if !matches {
		drop(image);
		forget_hash(&svc.layout, original);
		return Err(image_changed());
	}
	Ok(StagedChd { image, _file: file })
}

/// Copies `input` to `out` in chunks, exactly `limit` bytes (the size seen when the file was
/// opened). A file that has more or fewer bytes than that changed under us and is refused with
/// `RF-LIB-007`, so a hostile swapped file cannot fill the disk. `check` runs before every
/// chunk and ends the copy with its error.
fn bounded_copy(
	input: &mut impl Read,
	out: &mut impl Write,
	limit: u64,
	mut check: impl FnMut() -> Result<(), CoreError>,
) -> Result<u64, CoreError> {
	let mut buffer = vec![0_u8; 1 << 20];
	let mut copied = 0_u64;
	loop {
		check()?;
		let remaining = limit - copied;
		// One byte more than the bound is read at the end to detect growth.
		let want = usize::try_from(remaining.saturating_add(1))
			.map_or(buffer.len(), |w| w.min(buffer.len()));
		let n = input
			.read(&mut buffer[..want])
			.map_err(|e| io_error(&e, "read the image"))?;
		if n == 0 {
			break;
		}
		if n as u64 > remaining {
			return Err(image_changed());
		}
		out.write_all(&buffer[..n])
			.map_err(|e| io_error(&e, "write the private image copy"))?;
		copied += n as u64;
	}
	if copied == limit {
		Ok(copied)
	} else {
		Err(image_changed())
	}
}

fn write_copy(
	image: &DiscImage,
	temp: &Path,
	ctx: &JobCtx<'_>,
) -> Result<reforgeon_disc::ExportReport, CoreError> {
	let file = OpenOptions::new()
		.write(true)
		.create_new(true)
		.open(temp)
		.map_err(|e| io_error(&e, "create the private copy"))?;
	let mut out = BufWriter::new(file);
	let mut progress = |done: u64, total: u64| {
		#[expect(
			clippy::cast_precision_loss,
			reason = "a percentage needs no more than f64 precision"
		)]
		let percent = (total > 0).then(|| done as f64 * 100.0 / total as f64);
		ctx.progress_counts(percent, "copying the image", Some(done), Some(total));
	};
	let report = image
		.export_iso(&mut out, &mut progress, ctx.cancel_flag())
		.map_err(|e| from_disc(&e))?;
	out.flush()
		.map_err(|e| io_error(&e, "write the private copy"))?;
	let file: File = out
		.into_inner()
		.map_err(|e| io_error(e.error(), "write the private copy"))?;
	file.sync_all()
		.map_err(|e| io_error(&e, "flush the private copy"))?;
	Ok(report)
}

fn compact_stamp(utc: &str) -> String {
	utc.chars().filter(|c| !matches!(c, '-' | ':')).collect()
}

fn new_build_id(svc: &Services, game: &GameId, commit: &str) -> Result<BuildId, CoreError> {
	let now = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.ok()
		.and_then(|d| i64::try_from(d.as_secs()).ok())
		.unwrap_or(0);
	for offset in 0..BUILD_ID_TRIES {
		let stamp = compact_stamp(&utc_from_unix(now + offset));
		let id = BuildId::from_parts(&stamp, commit).map_err(|_| {
			from_engine(&reforgeon_engine::EngineError::UnknownEngine(
				"the engine commit cannot form a build id".into(),
			))
		})?;
		if !svc.layout.builds_dir(game).join(id.as_str()).exists() {
			return Ok(id);
		}
	}
	Err(CoreError::library(
		ErrorCode::LIB_CONFLICT,
		"no free build id",
	))
}

impl Core {
	/// The build options the settings give for `game`.
	///
	/// # Errors
	/// `RF-CFG-003` when a settings file is bad.
	pub fn default_build_options(&self, game: &GameId) -> Result<BuildOptions, CoreError> {
		let jobs = self
			.services
			.settings
			.get("engine.jobs", Some(game))?
			.value
			.as_u64()
			.and_then(|n| u32::try_from(n).ok())
			.unwrap_or(0);
		Ok(BuildOptions {
			jobs,
			..BuildOptions::default()
		})
	}

	/// Starts a build of a library game: a heavy job that holds the game lock and the
	/// `engine` lock. The result is the `build-manifest.json` object.
	///
	/// # Errors
	/// `RF-LIB-001` for an unknown game; `RF-LIB-006` when the game's state does not allow
	/// a build; `RF-ENGINE-008` for an unknown engine. The job fails with `RF-ENGINE-001`
	/// (engine not prepared), `RF-LIB-007` (the image changed), `RF-ENGINE-*`, or `RF-LIB-006`
	/// when another process holds a lock past the timeout.
	pub fn build(
		&self,
		game: &GameRef,
		options: Option<BuildOptions>,
	) -> Result<JobHandle, CoreError> {
		let svc = Arc::clone(&self.services);
		let entry = crate::analyze::resolve_entry(&svc, game)?;
		let id = GameId::new(&entry.game_id)
			.map_err(|_| CoreError::library(ErrorCode::LIB_NOT_FOUND, "game not found"))?;
		let engine = svc.engine()?;
		let engine_ref = engine.reference();
		let dirs = svc.engine_dirs(&engine_ref, Some(&id))?;
		// Validates the transition without storing it: `building` is never persisted.
		svc.library.set_state(&id, GameEvent::BuildStarted)?;
		let options = match options {
			Some(o) => o,
			None => self.default_build_options(&id)?,
		};
		let build_id = new_build_id(&svc, &id, &engine_ref.commit)?;
		let args = json!({ "build_id": build_id.as_str() });
		let job = BuildJob {
			svc,
			engine,
			dirs,
			id: id.clone(),
			build_id,
			options,
			had_successful_build: entry.latest_build_id.is_some(),
			previous: entry.state,
		};
		self.scheduler()
			.submit_with_args(JobKind::Build, Some(id), args, move |ctx| job.run(ctx))
	}
}

struct BuildJob {
	svc: Arc<Services>,
	engine: Arc<dyn Engine>,
	dirs: EngineDirs,
	id: GameId,
	build_id: BuildId,
	options: BuildOptions,
	had_successful_build: bool,
	/// The stored state when the build was queued, which a failed or cancelled build returns to.
	previous: GameState,
}

impl BuildJob {
	fn run(&self, ctx: &JobCtx<'_>) -> Result<Value, CoreError> {
		let status = self
			.engine
			.status(&self.dirs)
			.map_err(|e| from_engine(&e))?;
		require_prepared(&status)?;

		let mut started = false;
		let result = self.build_locked(ctx, &mut started);
		// A failure before the engine started is a refused precondition, not a failed build.
		if !started {
			return result.map(|m| to_value(&m));
		}
		let svc = &self.svc;
		match result {
			Ok(manifest) => {
				svc.library.set_state(&self.id, GameEvent::BuildSucceeded)?;
				let measured = manifest.fallback_kind != "emulator";
				let c3 = CompatLevel::new(3)
					.map_err(|_| CoreError::library(ErrorCode::LIB_CONFLICT, "compat level"))?;
				svc.library.update_entry(&self.id, |e| {
					e.latest_build_id = Some(manifest.build_id.clone());
					e.last_error = None;
					if measured && e.compat_level < c3 {
						e.compat_level = c3;
					}
				})?;
				Ok(to_value(&manifest))
			}
			Err(CoreError::Cancelled) => {
				svc.library.set_state(
					&self.id,
					GameEvent::BuildCancelled {
						had_successful_build: self.had_successful_build,
						previous: self.previous,
					},
				)?;
				Err(CoreError::Cancelled)
			}
			Err(err) => {
				svc.library.set_state(
					&self.id,
					GameEvent::BuildFailed {
						had_successful_build: self.had_successful_build,
						previous: self.previous,
					},
				)?;
				let code = err.code().map(str::to_owned);
				svc.library
					.update_entry(&self.id, |e| e.last_error = code)?;
				Err(err)
			}
		}
	}

	/// Everything that needs the game and engine locks; they are released on return.
	fn build_locked(
		&self,
		ctx: &JobCtx<'_>,
		started: &mut bool,
	) -> Result<BuildManifest, CoreError> {
		let svc = &self.svc;
		let locks = svc.lock_manager();
		let _game = locks.acquire(&LockName::Game(self.id.clone()))?;
		let _engine = locks.acquire(&LockName::Engine)?;

		let entry = svc.library.get(&self.id)?;
		let disc = private_disc(svc, &entry, ctx)?;
		ctx.check_cancelled()?;
		create_private_dir(&self.dirs.builds_root)
			.map_err(|e| io_error(&e, "create the builds folder"))?;
		let request = BuildRequest {
			game_id: self.id.clone(),
			build_id: self.build_id.clone(),
			disc,
			options: self.options.clone(),
			limits: ProcessLimits::default(),
		};
		let sink = JobSink::new(ctx);
		let mut run = RunCtx {
			sink: &sink,
			cancel: ctx.cancel_flag(),
			offline: svc.settings.toolchain_download_blocked()?,
		};
		*started = true;
		let outcome = self
			.engine
			.build(&request, &self.dirs, &mut run)
			.map_err(|e| from_engine(&e))?;
		for warning in &outcome.warnings {
			ctx.log(crate::events::LogLevel::Warn, warning.clone());
		}
		if !is_inside(&self.dirs.builds_root, &outcome.manifest_path) {
			return Err(from_engine(
				&reforgeon_engine::EngineError::UnexpectedOutput(
					"the manifest lies outside the builds folder".into(),
				),
			));
		}
		let manifest = BuildManifest::read(&outcome.manifest_path)?;
		if !manifest.succeeded()
			|| manifest.build_id != self.build_id.as_str()
			|| manifest.game_id != self.id.as_str()
		{
			return Err(from_engine(
				&reforgeon_engine::EngineError::UnexpectedOutput(
					"the manifest does not describe a successful build of this game".into(),
				),
			));
		}
		Ok(manifest)
	}
}

/// Whether `path` lies under `root` by plain components: no `..`, no root or prefix after it.
fn is_inside(root: &Path, path: &Path) -> bool {
	path.strip_prefix(root).is_ok_and(|rest| {
		rest.components()
			.all(|c| matches!(c, std::path::Component::Normal(_)))
	})
}

fn to_value(manifest: &BuildManifest) -> Value {
	serde_json::to_value(manifest).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_plain_components_below_the_root_are_inside() {
		let root = Path::new("root/builds");
		assert!(is_inside(root, Path::new("root/builds/b1/manifest.json")));
		assert!(!is_inside(
			root,
			Path::new("root/builds/../x/manifest.json")
		));
		assert!(!is_inside(root, Path::new("root/other/manifest.json")));
	}

	#[test]
	fn a_sealed_copy_is_removed_but_anything_else_under_its_name_is_refused() {
		let dir = tempfile::tempdir().expect("tempdir");
		let file = dir.path().join("copy.iso");
		fs::write(&file, b"x").expect("write");
		seal_read_only(&file).expect("seal");
		remove_sealed(&file).expect("removed");
		assert!(!file.exists());
		remove_sealed(&file).expect("a missing copy is fine");

		let folder = dir.path().join("folder.iso");
		fs::create_dir(&folder).expect("dir");
		assert!(remove_sealed(&folder).is_err());
		assert!(folder.is_dir());
	}

	/// Yields `len` bytes of `0xAB`, however long the caller keeps reading.
	struct Endless(u64);

	impl Read for Endless {
		fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
			let n = buf.len().min(usize::try_from(self.0).unwrap_or(usize::MAX));
			buf[..n].fill(0xAB);
			self.0 -= n as u64;
			Ok(n)
		}
	}

	struct Counting(u64);

	impl Write for Counting {
		fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
			self.0 += buf.len() as u64;
			Ok(buf.len())
		}

		fn flush(&mut self) -> std::io::Result<()> {
			Ok(())
		}
	}

	#[test]
	fn the_copy_of_a_file_of_the_expected_size_is_complete() {
		let mut out = Counting(0);
		let copied =
			bounded_copy(&mut Endless(3 << 20), &mut out, 3 << 20, || Ok(())).expect("copy");
		assert_eq!((copied, out.0), (3 << 20, 3 << 20));
	}

	#[test]
	fn a_file_that_grows_past_the_size_seen_at_open_is_refused_before_filling_the_disk() {
		let mut out = Counting(0);
		// The file claimed 1 MiB at open and keeps producing 64 MiB.
		let err = bounded_copy(&mut Endless(64 << 20), &mut out, 1 << 20, || Ok(()))
			.expect_err("refused");
		assert_eq!(err.code(), Some("RF-LIB-007"));
		assert!(out.0 <= (1 << 20) + (1 << 20), "wrote {} bytes", out.0);
	}

	#[test]
	fn a_file_that_shrinks_during_the_copy_is_refused() {
		let mut out = Counting(0);
		let err =
			bounded_copy(&mut Endless(1 << 20), &mut out, 2 << 20, || Ok(())).expect_err("refused");
		assert_eq!(err.code(), Some("RF-LIB-007"));
	}

	#[test]
	fn the_copy_stops_when_cancelled() {
		let mut out = Counting(0);
		let mut calls = 0;
		let err = bounded_copy(&mut Endless(8 << 20), &mut out, 8 << 20, || {
			calls += 1;
			if calls > 2 {
				Err(CoreError::Cancelled)
			} else {
				Ok(())
			}
		})
		.expect_err("cancelled");
		assert!(matches!(err, CoreError::Cancelled));
		assert_eq!(out.0, 2 << 20);
	}
}
