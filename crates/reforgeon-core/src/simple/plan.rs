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
/// the port, the path, a query or a fragment. A backslash ends the host as a slash does, as a
/// browser reads it. Anything that is not a plain host name is empty: a dot-separated list of
/// labels of letters, digits and hyphens, none empty or longer than 63, none starting or
/// ending with a hyphen.
fn host_of(url: &str) -> String {
	let rest = match url.split_once("://") {
		Some((scheme, rest))
			if !scheme.is_empty()
				&& scheme
					.bytes()
					.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')) =>
		{
			rest
		}
		// "://" inside a path or a query of an address with no scheme names no host.
		Some(_) => return String::new(),
		None => url,
	};
	let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
	let host = authority.rsplit('@').next().unwrap_or_default();
	let host = host.split(':').next().unwrap_or_default();
	if is_plain_host(host) {
		host.to_ascii_lowercase()
	} else {
		String::new()
	}
}

fn is_plain_host(host: &str) -> bool {
	host.len() <= 253
		&& host.split('.').all(|label| {
			(1..=63).contains(&label.len())
				&& !label.starts_with('-')
				&& !label.ends_with('-')
				&& label
					.bytes()
					.all(|b| b.is_ascii_alphanumeric() || b == b'-')
		})
}

/// A plain file with the size and the SHA-256 of the pin: the test of the preparation before it
/// reuses an archive, with one difference. A link is never counted here, although the
/// preparation follows it, so a plan may name a download that the preparation then skips: the
/// number errs on the safe side. It reads the file and changes nothing.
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
	digest_matches(file, meta.len(), &archive.sha256)
}

/// Whether `source` holds exactly `len` bytes with the SHA-256 `sha256`. It reads one byte more
/// than `len`, so a file that grew after its length was read does not match.
fn digest_matches(source: impl Read, len: u64, sha256: &str) -> bool {
	let mut reader = source.take(len.saturating_add(1));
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
	total == len && hex_lower(&hasher.finalize()) == sha256
}

#[cfg(test)]
mod tests {
	use std::fmt::Write as _;
	use std::io::{self, Cursor, Read};

	use sha2::{Digest, Sha256};

	use super::{digest_matches, host_of};

	fn sha256(bytes: &[u8]) -> String {
		let mut out = String::new();
		for byte in Sha256::digest(bytes) {
			let _ = write!(out, "{byte:02x}");
		}
		out
	}

	/// Gives the data in two reads, with a failure in between that the reader may retry.
	struct Interrupted<'a> {
		data: &'a [u8],
		step: u8,
	}

	impl Read for Interrupted<'_> {
		fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
			self.step += 1;
			match self.step {
				1 => Err(io::ErrorKind::Interrupted.into()),
				2 => {
					let n = self.data.len().min(buf.len());
					buf[..n].copy_from_slice(&self.data[..n]);
					self.data = &self.data[n..];
					Ok(n)
				}
				_ => Ok(0),
			}
		}
	}

	struct Fails {
		sent: bool,
	}

	impl Read for Fails {
		fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
			if self.sent {
				return Err(io::Error::other("the disk failed"));
			}
			self.sent = true;
			buf[0] = 1;
			Ok(1)
		}
	}

	#[test]
	fn the_host_is_what_the_address_names_and_nothing_else() {
		for (url, host) in [
			("https://github.com/o/r/a.zip", "github.com"),
			("https://www.python.org/ftp/b.zip", "www.python.org"),
			("https://Example.ORG:8443/x?y=1#z", "example.org"),
			("https://user:secret@frippery.org/p", "frippery.org"),
			("https://host.example", "host.example"),
			("host.example/path", "host.example"),
			("https://xn--bcher-kva.example/", "xn--bcher-kva.example"),
			// A backslash ends the host as a browser reads it.
			("https://good.example\\@evil.example/x", "good.example"),
			("https://good.example\\x", "good.example"),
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
			"https://a..b/x",
			"https://.a.example/x",
			"https://a.example./x",
			"https://-a.example/x",
			"https://a-.example/x",
			"https://a.example\t/x",
			"https://caf\u{e9}.example/x",
			// "://" inside the path or the query of an address with no scheme is no scheme.
			"host.example/p?u=http://evil.example/",
			"/p://evil.example/",
			"://evil.example/x",
			"1 2://evil.example/",
		] {
			assert_eq!(host_of(odd), "", "{odd}");
		}
		let label = "a".repeat(63);
		assert_eq!(
			host_of(&format!("https://{label}.example/")),
			format!("{label}.example")
		);
		assert_eq!(host_of(&format!("https://{label}a.example/")), "");
		let long = [label.as_str(); 4].join(".");
		assert_eq!(host_of(&format!("https://{long}/")), "", "over 253 bytes");
	}

	#[test]
	fn a_source_matches_only_with_exactly_the_length_and_the_hash_of_the_pin() {
		let good: Vec<u8> = (0..=255).cycle().take(70_000).collect();
		let hash = sha256(&good);
		let len = u64::try_from(good.len()).unwrap_or(u64::MAX);
		assert!(digest_matches(Cursor::new(&good), len, &hash));
		// The file grew after its length was read: one byte more is enough.
		let grown = [good.as_slice(), b"x"].concat();
		assert!(!digest_matches(Cursor::new(&grown), len, &hash));
		// It shrank.
		assert!(!digest_matches(
			Cursor::new(&good[..good.len() - 1]),
			len,
			&hash
		));
		// Same length, other bytes.
		let mut other = good.clone();
		other[5] ^= 1;
		assert!(!digest_matches(Cursor::new(&other), len, &hash));
		// A source that never ends is read for one byte more than the length and no further.
		assert!(!digest_matches(io::repeat(7), len, &hash));
		// A read that fails is not a match, and an interrupted read is tried again.
		assert!(!digest_matches(Fails { sent: false }, 1, &sha256(&[1])));
		let small = [9_u8; 10];
		let source = Interrupted {
			data: &small,
			step: 0,
		};
		assert!(digest_matches(source, 10, &sha256(&small)));
	}
}
