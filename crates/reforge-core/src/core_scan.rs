//! `Core::scan_library`: add the disc images found in `paths.library_dirs`.
//!
//! One job of kind `scan`. It reads the directories, never writes into them, never follows a
//! link, and adds a game only when its `GameId` is absent from the library: an image already
//! known, at this or another path, is reported and left alone (D-11), so repeated scans do not
//! move a game from one folder to another.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use reforge_disc::GameId;
use serde_json::{Value, json};

use crate::core::{Core, Services};
use crate::error::{CoreError, ErrorCode, HasErrorCode};
use crate::identify::identify_image;
use crate::library::AddOutcome;
use crate::scan::{
	Class, SCAN_MAX_DIRECTORIES, SCAN_MAX_ENTRIES, SCAN_MAX_IDENTIFIED, SCAN_MAX_REPORTED_SKIPS,
	SkipKind, is_link, resolve_library_dir, scan_candidates,
};
use crate::scheduler::{JobCtx, JobHandle};
use crate::state::JobKind;

/// The caps of one scan. Production code uses [`ScanLimits::default`]; tests lower them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanLimits {
	pub directories: usize,
	pub entries: usize,
	pub identified: usize,
	pub reported_skips: usize,
}

impl Default for ScanLimits {
	fn default() -> Self {
		Self {
			directories: SCAN_MAX_DIRECTORIES,
			entries: SCAN_MAX_ENTRIES,
			identified: SCAN_MAX_IDENTIFIED,
			reported_skips: SCAN_MAX_REPORTED_SKIPS,
		}
	}
}

#[derive(Default)]
struct Outcome {
	added: Vec<Value>,
	skipped: Vec<Value>,
	missing: Vec<String>,
	links: Vec<String>,
	truncated: bool,
	directories: u64,
	examined: u64,
	added_count: u64,
	skipped_count: u64,
	not_examined: u64,
	identified: usize,
}

impl Outcome {
	fn skip(&mut self, limits: &ScanLimits, file: &str, reason: &str, code: Option<&str>) {
		self.examined += 1;
		self.skipped_count += 1;
		if self.skipped.len() < limits.reported_skips {
			self.skipped
				.push(json!({ "file": file, "reason": reason, "code": code }));
		}
	}

	fn add(&mut self, file: &str, game_id: &str) {
		self.examined += 1;
		self.added_count += 1;
		self.added.push(json!({ "game_id": game_id, "file": file }));
	}

	fn into_value(self) -> Value {
		json!({
			"added": self.added,
			"skipped": self.skipped,
			"missing_directories": self.missing,
			"link_directories": self.links,
			"truncated": self.truncated,
			"counts": {
				"directories": self.directories,
				"examined": self.examined,
				"added": self.added_count,
				"skipped": self.skipped_count,
				"not_examined": self.not_examined,
			},
		})
	}
}

/// Why a file was not added, from the error that stopped it.
fn reason_of(err: &CoreError) -> &'static str {
	match err.code() {
		Some("RF-DISC-002" | "RF-DISC-003" | "RF-DISC-006") => "not-an-image",
		Some(c) if c.starts_with("RF-DISC-") || c.starts_with("RF-IO-") => "unreadable",
		Some("RF-LIB-002") => "already-in-library",
		_ => "rejected",
	}
}

impl Core {
	/// Scans the directories of `paths.library_dirs` (not recursive) and adds the disc images
	/// found. The job's result is the document of SDD-000 section 6.2 (`library scan`).
	///
	/// # Errors
	/// `RF-CFG-*` when the settings cannot be read. A file that cannot be added is reported in
	/// the result, not as a failure of the job.
	pub fn scan_library(&self) -> Result<JobHandle, CoreError> {
		self.scan_library_with(ScanLimits::default())
	}

	/// Like [`Core::scan_library`] with the caps given by the caller.
	///
	/// # Errors
	/// As [`Core::scan_library`].
	pub fn scan_library_with(&self, limits: ScanLimits) -> Result<JobHandle, CoreError> {
		let dirs: Vec<String> = self
			.services
			.settings
			.get("paths.library_dirs", None)?
			.value
			.as_array()
			.map(|a| {
				a.iter()
					.filter_map(|v| v.as_str().map(str::to_owned))
					.collect()
			})
			.unwrap_or_default();
		let svc = Arc::clone(&self.services);
		self.scheduler()
			.submit_with_args(JobKind::Scan, None, json!({}), move |ctx| {
				scan(&svc, &dirs, &limits, ctx)
			})
	}
}

fn scan(
	svc: &Services,
	dirs: &[String],
	limits: &ScanLimits,
	ctx: &JobCtx<'_>,
) -> Result<Value, CoreError> {
	let mut out = Outcome::default();
	for (index, raw) in dirs.iter().enumerate() {
		if index >= limits.directories {
			out.truncated = true;
			break;
		}
		ctx.check_cancelled()?;
		out.directories += 1;
		let Some(dir) = resolve_library_dir(raw) else {
			out.missing.push(raw.clone());
			continue;
		};
		match fs::symlink_metadata(&dir) {
			Ok(meta) if is_link(&meta) => {
				out.links.push(raw.clone());
				continue;
			}
			Ok(meta) if meta.is_dir() => {}
			_ => {
				out.missing.push(raw.clone());
				continue;
			}
		}
		let Ok(listing) = scan_candidates(&dir, limits.entries) else {
			out.missing.push(raw.clone());
			continue;
		};
		out.truncated |= listing.truncated;
		for entry in listing.entries {
			// Before the work, so the first progress of the job is this one and not the
			// hashing progress of the first image.
			ctx.progress_counts(
				None,
				"scanning the library folders",
				Some(out.examined),
				None,
			);
			let file = entry.name.to_string_lossy().into_owned();
			match entry.class {
				Class::Skip(SkipKind::Extension) => out.skip(limits, &file, "extension", None),
				Class::Skip(SkipKind::Link) => out.skip(limits, &file, "link", None),
				Class::Candidate => {
					if out.identified >= limits.identified {
						out.not_examined += 1;
						out.truncated = true;
						continue;
					}
					out.identified += 1;
					ctx.check_cancelled()?;
					candidate(svc, ctx, limits, &mut out, &dir.join(&entry.name), &file)?;
				}
			}
		}
	}
	Ok(out.into_value())
}

/// Identifies one candidate and adds it when the library does not know it. Only a cancellation
/// is an error; every other failure becomes a skipped entry.
fn candidate(
	svc: &Services,
	ctx: &JobCtx<'_>,
	limits: &ScanLimits,
	out: &mut Outcome,
	path: &Path,
	file: &str,
) -> Result<(), CoreError> {
	// `DiscImage::open` follows links, so look once more right before opening.
	match fs::symlink_metadata(path) {
		Ok(meta) if is_link(&meta) => {
			out.skip(limits, file, "link", None);
			return Ok(());
		}
		Ok(meta) if meta.is_file() => {}
		Ok(_) => {
			out.skip(limits, file, "unreadable", None);
			return Ok(());
		}
		Err(e) => {
			let err = CoreError::from_io(&e, "read the image");
			out.skip(limits, file, "unreadable", err.code());
			return Ok(());
		}
	}
	let identity = match identify_image(svc, path, ctx) {
		Ok(identity) => identity,
		Err(CoreError::Cancelled) => return Err(CoreError::Cancelled),
		Err(e) => {
			out.skip(limits, file, reason_of(&e), e.code());
			return Ok(());
		}
	};
	let known = GameId::new(&identity.game_id)
		.map_err(|_| CoreError::library(ErrorCode::LIB_NOT_FOUND, "game not found"))
		.and_then(|id| svc.library.get(&id));
	match known {
		Ok(entry) if entry.image_sha256 == identity.image.sha256 => {
			out.skip(limits, file, "already-in-library", Some("RF-LIB-002"));
		}
		Ok(_) => out.skip(limits, file, "rejected", Some("RF-LIB-006")),
		Err(e) if e.code() == Some("RF-LIB-001") => {
			match svc.library.add(&identity, &path.to_string_lossy()) {
				Ok(AddOutcome::Added(entry) | AddOutcome::Relocated(entry)) => {
					out.add(file, &entry.game_id);
				}
				Err(e) => out.skip(limits, file, reason_of(&e), e.code()),
			}
		}
		Err(e) => out.skip(limits, file, "unreadable", e.code()),
	}
	Ok(())
}
