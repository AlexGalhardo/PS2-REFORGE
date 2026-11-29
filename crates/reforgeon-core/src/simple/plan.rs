//! What Build will do before it does it (EPIC-025 `TASK-476`, plan 6.4 and 6.6).
//!
//! The plan reads and writes nothing else than it must read: the settings, the pin, the state
//! of the engine, the size of the image, the files of the download cache and the free space of
//! the data folder's volume. It opens no connection, starts no job, creates no folder and
//! removes nothing. A damaged cache file is only not counted as cached: the preparation that
//! follows replaces it. No text it makes holds a path.

use std::fs;
use std::io::Read;
use std::path::Path;

use reforgeon_engine::{EngineState, PinSet, PinnedArchive};
use sha2::{Digest, Sha256};

use crate::adapters::from_engine;
use crate::core::Core;
use crate::error::{CoreError, ErrorCode};
use crate::output::{
	DOWNLOAD_CACHE_ESTIMATE_BYTES, ENGINE_FOLDER_ESTIMATE_BYTES, SpaceEstimate, SpaceProbe,
	SpaceReport, check_space,
};
use crate::patches::hex_lower;
use crate::user_path::{PathUse, screen_user_path};

use super::support::{Support, support_for};

/// The key of the pin's toolchain list for the only system that has one.
const TOOLCHAIN_OS: &str = "windows";
/// Bytes read from a cached file at a time.
const HASH_CHUNK: usize = 64 * 1024;

/// One archive the build tools need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadItem {
	/// The short name of the archive in the pin.
	pub name: String,
	/// The file name in the download cache; never a path.
	pub file: String,
	/// The host the archive comes from (`github.com`); empty for a local-only artifact.
	pub host: String,
	/// The size the pin states.
	pub size_bytes: u64,
	/// A file of this name is in the cache and has the size and the SHA-256 of the pin.
	pub cached: bool,
}

/// Why a download cannot simply start: the two causes have different texts and remedies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadBlock {
	/// `--offline` or `REFORGEON_OFFLINE`: nothing overrides it.
	OfflineFlag,
	/// `network.allow_toolchain_download` is false: one consented run may still download.
	Configuration,
}

/// The state of the build tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineNeed {
	/// Prepared: no dialog, the job can start.
	Ready,
	/// Not prepared. `remaining_bytes` leaves out the verified items of the cache.
	Download {
		items: Vec<DownloadItem>,
		remaining_bytes: u64,
		/// What the build tools take on disk once they are in place: the download cache and the
		/// engine folder, as measured on 2026-11-28 (an estimate).
		installed_estimate_bytes: u64,
	},
	/// `engine.commit` names a commit that no pin holds.
	NotConfigured,
	/// The system cannot build games (see [`Support`]).
	UnsupportedSystem,
}

/// What Build will do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimplePlan {
	pub engine: EngineNeed,
	/// Set only when a download is needed and cannot start without a permission.
	pub blocked: Option<DownloadBlock>,
	/// The space of the volume of the data folder. The output folder is another volume to ask
	/// about, and is the business of `simple_check_output`.
	pub space: SpaceReport,
}

/// What the plan reads from outside the core.
pub(crate) struct PlanInput<'a> {
	pub(crate) image: &'a Path,
	pub(crate) pins: &'a PinSet,
	pub(crate) os: &'a str,
	pub(crate) arch: &'a str,
	pub(crate) probe: &'a dyn SpaceProbe,
}

impl Core {
	pub(crate) fn plan_build(&self, input: &PlanInput<'_>) -> Result<SimplePlan, CoreError> {
		if support_for(input.os, input.arch) == Support::UnavailableOnThisSystem {
			return Ok(without_space(EngineNeed::UnsupportedSystem));
		}
		let svc = &self.services;
		let setting = |key: &str| -> Result<Option<String>, CoreError> {
			Ok(svc
				.settings
				.get(key, None)?
				.value
				.as_str()
				.map(str::to_owned))
		};
		let (Some(kind), Some(commit)) = (setting("engine.kind")?, setting("engine.commit")?)
		else {
			return Ok(without_space(EngineNeed::NotConfigured));
		};
		let Ok(pin) = input.pins.lookup(&kind, &commit) else {
			return Ok(without_space(EngineNeed::NotConfigured));
		};
		let image_bytes = image_size(input.image)?;

		let engine = svc.engine_with_pins(input.pins)?;
		let dirs = svc.engine_dirs(&engine.reference(), None)?;
		let status = engine.status(&dirs).map_err(|e| from_engine(&e))?;
		let (need, blocked) = if status.state == EngineState::Prepared {
			(EngineNeed::Ready, None)
		} else {
			let toolchain = pin
				.toolchain
				.get(TOOLCHAIN_OS)
				.map_or(&[][..], Vec::as_slice);
			let downloads = svc.downloads_dir();
			let items = std::iter::once(&pin.snapshot)
				.chain(toolchain)
				.map(|archive| item_of(archive, &downloads))
				.collect::<Vec<_>>();
			let remaining_bytes = items
				.iter()
				.filter(|item| !item.cached)
				.fold(0_u64, |sum, item| sum.saturating_add(item.size_bytes));
			let installed_estimate_bytes =
				DOWNLOAD_CACHE_ESTIMATE_BYTES.saturating_add(ENGINE_FOLDER_ESTIMATE_BYTES);
			let need = EngineNeed::Download {
				items,
				remaining_bytes,
				installed_estimate_bytes,
			};
			(need, block_reason(svc)?)
		};
		let estimate = SpaceEstimate {
			first_run: matches!(need, EngineNeed::Download { .. }),
			image_bytes,
			copy_bytes: None,
		};
		let space = check_space(input.probe, svc.layout.root(), &estimate)?;
		Ok(SimplePlan {
			engine: need,
			blocked,
			space,
		})
	}
}

/// The answer of a plan that goes no further: no space is measured, nothing is estimated.
fn without_space(engine: EngineNeed) -> SimplePlan {
	SimplePlan {
		engine,
		blocked: None,
		space: SpaceReport {
			needed_bytes: 0,
			free_bytes: None,
			drive: String::new(),
			estimate_is_partial: true,
		},
	}
}

/// `--offline` and `REFORGEON_OFFLINE` win over the setting, whatever the consent.
fn block_reason(svc: &crate::core::Services) -> Result<Option<DownloadBlock>, CoreError> {
	if svc.settings.is_offline() {
		return Ok(Some(DownloadBlock::OfflineFlag));
	}
	let allowed = svc.settings.get("network.allow_toolchain_download", None)?;
	Ok((allowed.value != serde_json::json!(true)).then_some(DownloadBlock::Configuration))
}

/// The size of the disc image: its length. A CHD is not opened here, so its decoded size is not
/// known and the estimate stays an estimate.
fn image_size(image: &Path) -> Result<u64, CoreError> {
	let unreadable = || {
		let code = ErrorCode::parse("RF-DISC-001").unwrap_or(ErrorCode::IO_GENERIC);
		CoreError::lower(code, "the disc image cannot be read")
	};
	let screened = screen_user_path(image, PathUse::Read).map_err(|_| unreadable())?;
	let meta = fs::metadata(screened).map_err(|_| unreadable())?;
	if meta.is_file() {
		Ok(meta.len())
	} else {
		Err(unreadable())
	}
}

fn item_of(archive: &PinnedArchive, downloads: &Path) -> DownloadItem {
	DownloadItem {
		name: archive.name.clone(),
		file: archive.file.clone(),
		host: archive.url.as_deref().map_or_default(host_of),
		size_bytes: archive.size_bytes,
		cached: is_cached(archive, &downloads.join(&archive.file)),
	}
}

/// The host of an address, for the consent dialog: after the scheme and any user part, before
/// the port, the path, a query or a fragment. Anything that is not a plain host name is empty.
fn host_of(url: &str) -> String {
	let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
	let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
	let host = authority.rsplit('@').next().unwrap_or_default();
	let host = host.split(':').next().unwrap_or_default();
	let plain = !host.is_empty()
		&& host
			.bytes()
			.all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
	if plain {
		host.to_ascii_lowercase()
	} else {
		String::new()
	}
}

/// A plain file (never a link) with the size and the SHA-256 of the pin: the same test as the
/// preparation applies before it reuses an archive. It reads the file and changes nothing.
fn is_cached(archive: &PinnedArchive, path: &Path) -> bool {
	let Ok(meta) = fs::symlink_metadata(path) else {
		return false;
	};
	if !meta.is_file() || (archive.size_bytes != 0 && meta.len() != archive.size_bytes) {
		return false;
	}
	let Ok(file) = fs::File::open(path) else {
		return false;
	};
	// One byte more than the length seen: a file that grows while it is read does not match.
	let mut reader = file.take(meta.len().saturating_add(1));
	let mut hasher = Sha256::new();
	let mut buffer = vec![0_u8; HASH_CHUNK];
	let mut total: u64 = 0;
	loop {
		match reader.read(&mut buffer) {
			Ok(0) => break,
			Ok(n) => {
				hasher.update(&buffer[..n]);
				total = total.saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
			}
			Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
			Err(_) => return false,
		}
	}
	total == meta.len() && hex_lower(&hasher.finalize()) == archive.sha256
}

#[cfg(test)]
mod tests {
	use super::host_of;

	#[test]
	fn the_host_is_what_the_address_names_and_nothing_else() {
		for (url, host) in [
			("https://github.com/o/r/a.zip", "github.com"),
			("https://www.python.org/ftp/b.zip", "www.python.org"),
			("https://Example.ORG:8443/x?y=1#z", "example.org"),
			("https://user:secret@frippery.org/p", "frippery.org"),
			("https://host.example", "host.example"),
			("host.example/path", "host.example"),
		] {
			assert_eq!(host_of(url), host, "{url}");
		}
		for odd in [
			"",
			"https://",
			"https:///x",
			"https://[::1]/x",
			"https://a b/x",
			"https://a%b/x",
		] {
			assert_eq!(host_of(odd), "", "{odd}");
		}
	}
}
