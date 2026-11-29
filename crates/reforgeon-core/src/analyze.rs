//! `analyze`: read the boot executable of a library game and write `analysis.json`.
//!
//! Only counts, addresses and short names reach the stored file (SDD-020). The executable
//! and the module files are read from the image under size caps and are never written.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use reforgeon_analysis::{AnalysisInput, AnalysisLimits, ModuleFile, analyze_boot_executable};
use reforgeon_disc::{DiscImage, DiscLimits, GameId};
use serde_json::{Map, Value, json};

use crate::adapters::{from_disc, from_elf};
use crate::compat::CompatLevel;
use crate::core::{Core, Services};
use crate::error::{CoreError, ErrorCode, HasErrorCode};
use crate::identify::{absolute, image_sha256};
use crate::locks::LockName;
use crate::records::{LibraryEntry, RECORD_POLICY};
use crate::scheduler::{JobCtx, JobHandle, Settle};
use crate::schema::{presence, read_version, write_versioned};
use crate::state::{GameEvent, GameState, JobKind};
use crate::time::utc_now;

/// Most module files read from one image.
const MAX_MODULE_FILES: usize = 64;
/// Most module bytes read from one image in total.
const MAX_MODULE_TOTAL: u64 = 32 * 1024 * 1024;

/// How a caller names a game: by serial or by the image path it was added from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameRef {
	Id(GameId),
	Path(PathBuf),
}

impl Core {
	/// Resolves a [`GameRef`] to a library entry.
	///
	/// # Errors
	/// `RF-LIB-001` when no game matches.
	pub fn resolve_game(&self, game: &GameRef) -> Result<LibraryEntry, CoreError> {
		resolve_entry(&self.services, game)
	}

	/// Analyses the boot executable of a library game. The job's result is the
	/// `analysis.json` object of SDD-000 section 11.4.
	///
	/// # Errors
	/// `RF-LIB-001` when the game is not in the library. The job itself fails with
	/// `RF-DISC-*`, `RF-ELF-*`, `RF-LIB-007` (the image changed) or `RF-IO-*`.
	pub fn analyze(&self, game: &GameRef) -> Result<JobHandle, CoreError> {
		let entry = resolve_entry(&self.services, game)?;
		let id = GameId::new(&entry.game_id)
			.map_err(|_| CoreError::library(ErrorCode::LIB_NOT_FOUND, "game not found"))?;
		let svc = Arc::clone(&self.services);
		// Only a freshly imported game moves through `analysis-pending`; analysing a built
		// game again does not change its state.
		let tracked = entry.state == GameState::Imported;
		if tracked {
			svc.library.set_state(&id, GameEvent::AnalyzeQueued)?;
		}
		let job_id = id.clone();
		// A job that is cancelled before it starts, cannot start or panics never reaches
		// `run_analysis`; this puts the game back to `imported` for it (SDD-000 section 3.2).
		let settle: Option<Settle> = tracked.then(|| {
			let svc = Arc::clone(&svc);
			let id = id.clone();
			Arc::new(move |err: &CoreError| settle_analysis(&svc, &id, err)) as Settle
		});
		let submitted = self.scheduler().submit_settled(
			JobKind::Analyze,
			Some(id.clone()),
			json!({}),
			move |ctx| run_analysis(&svc, &job_id, tracked, ctx),
			settle,
		);
		if submitted.is_err() && tracked {
			let _ = self
				.services
				.library
				.set_state(&id, GameEvent::AnalyzeCancelled);
		}
		submitted
	}
}

pub(crate) fn resolve_entry(svc: &Services, game: &GameRef) -> Result<LibraryEntry, CoreError> {
	match game {
		GameRef::Id(id) => svc.library.get(id),
		GameRef::Path(path) => {
			let wanted = absolute(path)?;
			let canonical = std::fs::canonicalize(path).ok();
			svc.library
				.list()?
				.into_iter()
				.find(|e| {
					Path::new(&e.image_path) == wanted
						|| canonical.as_deref().is_some_and(|c| {
							std::fs::canonicalize(&e.image_path).is_ok_and(|p| p == c)
						})
				})
				.ok_or_else(|| CoreError::library(ErrorCode::LIB_NOT_FOUND, "game not found"))
		}
	}
}

/// The path the library recorded for the image; an entry rebuilt from its identity file has
/// none (`RF-LIB-008`). A recorded path whose file is gone is left to the disc layer.
pub(crate) fn recorded_image_path(entry: &LibraryEntry) -> Result<PathBuf, CoreError> {
	if entry.image_path.is_empty() {
		return Err(CoreError::library(
			ErrorCode::LIB_IMAGE_NOT_RECORDED,
			"the library entry has no recorded image; add the image again with `reforgeon library add <image>`",
		));
	}
	Ok(PathBuf::from(&entry.image_path))
}

/// Returns a game that is still `analysis-pending` to `imported` after its job ended without
/// running to its own conclusion. Does nothing when the state was already settled.
fn settle_analysis(svc: &Services, id: &GameId, err: &CoreError) {
	let cancelled = matches!(err, CoreError::Cancelled);
	let event = if cancelled {
		GameEvent::AnalyzeCancelled
	} else {
		GameEvent::AnalyzeFailed
	};
	if svc.library.set_state(id, event).is_err() || cancelled {
		return;
	}
	let code = err.code().unwrap_or("RF-LIB-006").to_owned();
	let _ = svc.library.update_entry(id, |e| e.last_error = Some(code));
}

fn run_analysis(
	svc: &Services,
	id: &GameId,
	tracked: bool,
	ctx: &JobCtx<'_>,
) -> Result<Value, CoreError> {
	if tracked {
		svc.library.set_state(id, GameEvent::AnalyzeStarted)?;
	}
	let result = analyze_once(svc, id, ctx);
	let (event, last_error) = match &result {
		Ok(_) => (GameEvent::AnalyzeSucceeded, None),
		Err(CoreError::Cancelled) => (GameEvent::AnalyzeCancelled, None),
		Err(e) => (
			GameEvent::AnalyzeFailed,
			Some(e.code().unwrap_or("RF-LIB-006").to_owned()),
		),
	};
	if tracked {
		svc.library.set_state(id, event)?;
	}
	if !matches!(result, Err(CoreError::Cancelled)) {
		svc.library.update_entry(id, |e| {
			e.last_error = last_error;
		})?;
	}
	result
}

fn analyze_once(svc: &Services, id: &GameId, ctx: &JobCtx<'_>) -> Result<Value, CoreError> {
	let entry = svc.library.get(id)?;
	let path = recorded_image_path(&entry)?;
	let analysis_path = svc.layout.analysis_path(id);
	// Checked first so a refusal costs no image read; checked again before the write.
	refuse_newer_analysis(&analysis_path)?;
	ctx.check_cancelled()?;
	let image = DiscImage::open(&path, &DiscLimits::default()).map_err(|e| from_disc(&e))?;
	let sha256 = image_sha256(&svc.layout, &image, &path, ctx)?;
	if sha256 != entry.image_sha256 {
		return Err(CoreError::library(
			ErrorCode::LIB_IMAGE_CHANGED,
			"the image differs from the one recorded for the game",
		));
	}
	let limits = AnalysisLimits::default();
	let identity = image.identify().map_err(|e| from_disc(&e))?;
	let executable = image
		.read_file(&identity.boot_executable.name, limits.max_elf_bytes)
		.map_err(|e| from_disc(&e))?;
	let modules = read_modules(&image, &limits, ctx);
	ctx.check_cancelled()?;
	let files: Vec<ModuleFile<'_>> = modules
		.iter()
		.map(|(name, bytes)| ModuleFile { name, bytes })
		.collect();
	let analysis = analyze_boot_executable(
		&AnalysisInput {
			boot_name: &identity.boot_executable.name,
			executable: &executable,
			modules: &files,
		},
		&limits,
		ctx.cancel_flag(),
	)
	.map_err(|e| from_elf(&e))?;

	let mut document = Map::new();
	document.insert("schema_version".to_owned(), json!(RECORD_POLICY.current));
	document.insert("game_id".to_owned(), json!(id.as_str()));
	document.insert("image_sha256".to_owned(), json!(sha256));
	document.insert("analyzed_at".to_owned(), json!(utc_now()));
	document.insert("tool_version".to_owned(), json!(env!("CARGO_PKG_VERSION")));
	if let Value::Object(blocks) = analysis.to_json_value() {
		document.extend(blocks);
	}
	let document = Value::Object(document);
	{
		// The version check and the write are one step for every writer that takes this lock.
		let _game = svc.lock_manager().acquire(&LockName::Game(id.clone()))?;
		refuse_newer_analysis(&analysis_path)?;
		write_versioned(&analysis_path, &document, &RECORD_POLICY)?;
	}

	if analysis.evidence.satisfied {
		// C2 is measured evidence of a readable, well-formed boot executable.
		let c2 = CompatLevel::new(2)
			.map_err(|_| CoreError::library(ErrorCode::LIB_CONFLICT, "compat level"))?;
		svc.library.update_entry(id, |e| {
			if e.compat_level < c2 {
				e.compat_level = c2;
			}
		})?;
	}
	Ok(document)
}

/// `RF-LIB-003` when `path` holds a file written by a newer version (SDD-040 section 4.3).
/// A missing or corrupt file is not refused: `analyze` regenerates it. A file that cannot be
/// read now may be a newer one, so that failure is returned.
fn refuse_newer_analysis(path: &Path) -> Result<(), CoreError> {
	if !presence(std::fs::symlink_metadata(path).map(|_| ()))? {
		return Ok(());
	}
	match read_version(path) {
		Ok(found) if found > RECORD_POLICY.current => Err(CoreError::library(
			ErrorCode::LIB_STORED_FILE,
			"stored file was written by a newer version of the application",
		)
		.with_detail(format!(
			"schema_version {found}, supported {}",
			RECORD_POLICY.current
		))),
		Err(e) if e.code() != Some(ErrorCode::LIB_STORED_FILE.as_str()) => Err(e),
		_ => Ok(()),
	}
}

/// Reads the `.IRX` files of the root directory, within the file, size and total caps.
/// A file that cannot be read is skipped: modules are optional evidence.
fn read_modules(
	image: &DiscImage,
	limits: &AnalysisLimits,
	ctx: &JobCtx<'_>,
) -> Vec<(String, Vec<u8>)> {
	let Ok(entries) = image.list_dir("/") else {
		return Vec::new();
	};
	let mut total = 0u64;
	let mut out = Vec::new();
	for entry in entries {
		let is_module = !entry.is_dir
			&& entry
				.name
				.rsplit_once('.')
				.is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("irx"));
		if !is_module || entry.size_bytes > limits.max_module_bytes {
			continue;
		}
		if out.len() >= MAX_MODULE_FILES || total + entry.size_bytes > MAX_MODULE_TOTAL {
			break;
		}
		if ctx.is_cancelled() {
			break;
		}
		if let Ok(bytes) = image.read_file(&entry.name, limits.max_module_bytes) {
			total += bytes.len() as u64;
			out.push((entry.name, bytes));
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	/// An analysis that cannot be read now may be a newer one, which must not be replaced.
	#[test]
	fn an_analysis_that_cannot_be_read_is_not_taken_for_a_missing_or_old_one() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("analysis.json");
		refuse_newer_analysis(&path).expect("missing");
		std::fs::write(&path, b"not json").expect("write");
		refuse_newer_analysis(&path).expect("corrupt, regenerated");
		std::fs::write(&path, br#"{"schema_version": 7}"#).expect("write");
		let err = refuse_newer_analysis(&path).expect_err("newer");
		assert_eq!(err.code(), Some("RF-LIB-003"));
		let Some(_held) = crate::schema::unreadable::Unreadable::new(&path) else {
			return;
		};
		let err = refuse_newer_analysis(&path).expect_err("not readable now");
		assert!(err.code().is_some_and(|c| c.starts_with("RF-IO-")));
	}
}
