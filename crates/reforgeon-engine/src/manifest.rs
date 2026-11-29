//! `build-manifest.json` and the relocation of build outputs (SDD-000 section 11.5, D-3).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::contract::{ENGINE_CONTRACT_VERSION, EngineRef};
use crate::error::EngineError;
use crate::events::StageName;
use crate::folder_safety::{ensure_plain_chain, remove_disc_name};
use crate::hash::sha256_file;
use crate::stages::{BuildTracker, StageResult};
use crate::types::BuildRequest;

/// File name of the manifest inside a build directory.
pub const MANIFEST_FILE: &str = "build-manifest.json";

/// Where the outputs of a successful build ended up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Artifacts {
	/// Runner path, relative to the build directory (or to the engine root when `in_place`).
	pub(crate) executable: String,
	pub(crate) size_bytes: u64,
	pub(crate) sha256: String,
	pub(crate) in_place: bool,
	pub(crate) warnings: Vec<String>,
}

/// Whether an entry is a directory; anything that is neither a regular file nor a
/// directory (a symlink, junction, device) is refused, because build outputs come from a
/// process that could plant links to files outside the tree.
fn is_dir_or_refuse(kind: fs::FileType, path: &Path) -> std::io::Result<bool> {
	if kind.is_symlink() || !(kind.is_file() || kind.is_dir()) {
		return Err(refusal(path));
	}
	Ok(kind.is_dir())
}

/// The error for a refused entry; `rel` is relative to the tree root so that the message
/// never carries the user's directories (SDD-000 section 7).
fn refusal(rel: &Path) -> std::io::Error {
	std::io::Error::other(format!(
		"build output is not a regular file or directory: {}",
		rel.display()
	))
}

/// `rel` is the position of `src` below the tree root, used only in messages.
fn copy_tree(src: &Path, dst: &Path, rel: &Path) -> std::io::Result<()> {
	fs::create_dir_all(dst)?;
	for entry in fs::read_dir(src)? {
		let entry = entry?;
		let to = dst.join(entry.file_name());
		let path = entry.path();
		let rel = rel.join(entry.file_name());
		// `DirEntry::file_type` does not follow links.
		if is_dir_or_refuse(entry.file_type()?, &rel)? {
			copy_tree(&path, &to, &rel)?;
		} else {
			fs::copy(&path, &to)?;
		}
	}
	Ok(())
}

fn trees_match(a: &Path, b: &Path, rel: &Path) -> std::io::Result<bool> {
	let mut names_a: Vec<_> = fs::read_dir(a)?
		.map(|e| e.map(|e| e.file_name()))
		.collect::<Result<_, _>>()?;
	let mut names_b: Vec<_> = fs::read_dir(b)?
		.map(|e| e.map(|e| e.file_name()))
		.collect::<Result<_, _>>()?;
	names_a.sort();
	names_b.sort();
	if names_a != names_b {
		return Ok(false);
	}
	for name in names_a {
		let (pa, pb) = (a.join(&name), b.join(&name));
		let ka = fs::symlink_metadata(&pa)?.file_type();
		let kb = fs::symlink_metadata(&pb)?.file_type();
		let rel = rel.join(&name);
		let dir_a = is_dir_or_refuse(ka, &rel)?;
		if dir_a != is_dir_or_refuse(kb, &rel)? {
			return Ok(false);
		}
		let ok = if dir_a {
			trees_match(&pa, &pb, &rel)?
		} else {
			sha256_file(&pa)? == sha256_file(&pb)?
		};
		if !ok {
			return Ok(false);
		}
	}
	Ok(true)
}

/// Moves a directory: rename, or copy-and-verify then delete the source.
pub(crate) fn relocate_dir(src: &Path, dst: &Path, force_copy: bool) -> std::io::Result<()> {
	// Never merge into or replace something that is already there.
	if fs::symlink_metadata(dst).is_ok() {
		return Err(std::io::Error::new(
			std::io::ErrorKind::AlreadyExists,
			"relocation target exists",
		));
	}
	if !force_copy && fs::rename(src, dst).is_ok() {
		return Ok(());
	}
	if let Err(e) = copy_tree(src, dst, Path::new("")) {
		let _ = fs::remove_dir_all(dst);
		return Err(e);
	}
	if !trees_match(src, dst, Path::new(""))? {
		let _ = fs::remove_dir_all(dst);
		return Err(std::io::Error::other(
			"copied tree does not match its source",
		));
	}
	fs::remove_dir_all(src)
}

/// Verifies the runner and moves the per-game folders into the build directory.
pub(crate) fn finalize_outputs(
	engine_root: &Path,
	build_dir: &Path,
	game: &str,
	force_copy: bool,
) -> Result<Artifacts, EngineError> {
	let runner_rel = crate::launcher::runner_relative_path();
	let runner_name = Path::new(&runner_rel).file_name().unwrap_or_default();
	let native_src = engine_root.join("build").join(format!("native-{game}"));
	let runner_src = native_src.join(runner_name);
	if !fs::symlink_metadata(&runner_src).is_ok_and(|m| m.file_type().is_file()) {
		return Err(EngineError::UnexpectedOutput(
			"the runner executable is missing".into(),
		));
	}
	let mut warnings = Vec::new();
	// Remove the disc name before moving anything; it only names the private copy.
	// The script ran since the check before the cleanup, so every folder that is moved below is
	// checked again before the first move, and `remove_disc_name` checks `games` once more.
	ensure_plain_chain(
		engine_root,
		&[
			Path::new("build").join(format!("native-{game}")),
			Path::new("games").join(game),
			Path::new("generated").join(game),
		],
	)?;
	remove_disc_name(engine_root, &Path::new("games").join(game))?;
	let native_dst = build_dir.join("native");
	if relocate_dir(&native_src, &native_dst, force_copy).is_err() {
		// Fallback of SDD-030 section 9.4: run in place and record where the runner is.
		let rel = format!("build/native-{game}/{}", runner_name.to_string_lossy());
		let (size_bytes, sha256) = size_and_hash(&runner_src)?;
		return Ok(Artifacts {
			executable: rel,
			size_bytes,
			sha256,
			in_place: true,
			warnings: vec!["outputs could not be relocated; they stay in the engine root".into()],
		});
	}
	for (src, dst) in [
		(engine_root.join("games").join(game), build_dir.join("game")),
		(
			engine_root.join("generated").join(game),
			build_dir.join("generated"),
		),
	] {
		if src.is_dir() && relocate_dir(&src, &dst, force_copy).is_err() {
			warnings.push(format!(
				"could not relocate {}",
				src.file_name().unwrap_or_default().to_string_lossy()
			));
		}
	}
	let runner_dst = native_dst.join(runner_name);
	let (size_bytes, sha256) = size_and_hash(&runner_dst)?;
	Ok(Artifacts {
		executable: format!("native/{}", runner_name.to_string_lossy()),
		size_bytes,
		sha256,
		in_place: false,
		warnings,
	})
}

fn size_and_hash(path: &Path) -> Result<(u64, String), EngineError> {
	let size = fs::metadata(path)
		.map_err(|e| EngineError::io("reading the runner", &e))?
		.len();
	let sha = sha256_file(path).map_err(|e| EngineError::io("hashing the runner", &e))?;
	Ok((size, sha))
}

/// Formats seconds since the Unix epoch as RFC 3339 UTC.
pub(crate) fn rfc3339_utc(secs: u64) -> String {
	let days = i64::try_from(secs / 86_400).unwrap_or(0);
	let rem = secs % 86_400;
	// Civil-from-days (Howard Hinnant, public domain algorithm).
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let doe = z.rem_euclid(146_097);
	let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let day = doy - (153 * mp + 2) / 5 + 1;
	let month = if mp < 10 { mp + 3 } else { mp - 9 };
	let year = yoe + era * 400 + i64::from(month <= 2);
	format!(
		"{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
		rem / 3600,
		rem % 3600 / 60,
		rem % 60
	)
}

pub(crate) fn now_rfc3339() -> String {
	rfc3339_utc(
		SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.map_or(0, |d| d.as_secs()),
	)
}

fn started_at(stamp: &str) -> String {
	// yyyymmddThhmmssZ, already validated by BuildId.
	let g = |r: std::ops::Range<usize>| stamp.get(r).unwrap_or("00");
	format!(
		"{}-{}-{}T{}:{}:{}Z",
		g(0..4),
		g(4..6),
		g(6..8),
		g(9..11),
		g(11..13),
		g(13..15)
	)
}

#[derive(Serialize)]
struct EngineRefJson<'a> {
	kind: &'a str,
	commit: &'a str,
	toolchain_manifest_sha256: &'a str,
}

#[derive(Serialize)]
struct Host {
	os: &'static str,
	arch: &'static str,
}

#[derive(Serialize)]
struct OptionsJson {
	native_only: bool,
	jobs: u32,
	frames: Option<u32>,
	rounds: Option<u32>,
	explore: bool,
}

#[derive(Serialize)]
struct StageJson {
	stage: u8,
	name: &'static str,
	status: &'static str,
	duration_ms: u64,
}

#[derive(Serialize)]
struct RoundJson {
	round: u32,
	reason: String,
	new_entry_points: u32,
	new_window_images: u32,
}

#[derive(Serialize)]
struct ExplorationJson {
	rounds: usize,
	new_entry_points: u64,
	round_results: Vec<RoundJson>,
	halt_reason: Option<String>,
}

#[derive(Serialize)]
struct ArtifactsJson {
	executable: String,
	executable_size_bytes: u64,
	executable_sha256: String,
	in_place: bool,
}

#[derive(Serialize)]
struct ManifestJson<'a> {
	schema_version: u32,
	build_id: &'a str,
	game_id: &'a str,
	image_sha256: &'a str,
	engine: EngineRefJson<'a>,
	engine_contract_version: u32,
	host: Host,
	options: OptionsJson,
	started_at: String,
	finished_at: String,
	duration_ms: u64,
	stages: Vec<StageJson>,
	exploration: ExplorationJson,
	vu_programs_translated: Option<u32>,
	fallback_kind: &'static str,
	outcome: &'static str,
	error_code: Option<&'static str>,
	failed_stage: Option<u8>,
	cancelled: bool,
	artifacts: Option<ArtifactsJson>,
	log: &'static str,
	warnings: Vec<String>,
}

fn stage_entries(tracker: &BuildTracker<'_>) -> Vec<StageJson> {
	StageName::ALL
		.iter()
		.map(|&s| {
			let rec = tracker.stages.iter().find(|r| r.stage == s);
			StageJson {
				stage: s.number(),
				name: s.as_str(),
				status: match rec.map(|r| r.result) {
					Some(StageResult::Ok) => "ok",
					Some(StageResult::Failed) => "failed",
					None => "skipped",
				},
				duration_ms: rec.map_or(0, |r| r.duration_ms),
			}
		})
		.collect()
}

fn exploration_entry(tracker: &BuildTracker<'_>) -> ExplorationJson {
	ExplorationJson {
		rounds: tracker.rounds.len(),
		new_entry_points: tracker
			.rounds
			.iter()
			.map(|r| u64::from(r.new_entry_points))
			.sum(),
		round_results: tracker
			.rounds
			.iter()
			.map(|r| RoundJson {
				round: r.round,
				reason: r.reason.clone(),
				new_entry_points: r.new_entry_points,
				new_window_images: r.new_window_images,
			})
			.collect(),
		halt_reason: None,
	}
}

/// How a build ended, for the manifest.
pub(crate) enum BuildEnd<'a> {
	Succeeded(&'a Artifacts),
	Failed(&'a EngineError),
}

/// Writes `build-manifest.json` atomically into `build_dir` and returns its path.
pub(crate) fn write_manifest(
	build_dir: &Path,
	req: &BuildRequest,
	engine_ref: &EngineRef,
	tracker: &BuildTracker<'_>,
	duration_ms: u64,
	end: &BuildEnd<'_>,
) -> Result<PathBuf, EngineError> {
	let stages = stage_entries(tracker);
	let failed_stage = tracker
		.stages
		.iter()
		.find(|r| r.result == StageResult::Failed)
		.map(|r| r.stage.number());
	let mut warnings = tracker.warnings.clone();
	let (outcome, error_code, cancelled, artifacts) = match end {
		BuildEnd::Succeeded(a) => {
			warnings.extend(a.warnings.iter().cloned());
			(
				"succeeded",
				None,
				false,
				Some(ArtifactsJson {
					executable: a.executable.clone(),
					executable_size_bytes: a.size_bytes,
					executable_sha256: a.sha256.clone(),
					in_place: a.in_place,
				}),
			)
		}
		BuildEnd::Failed(e) => ("failed", e.code(), **e == EngineError::Cancelled, None),
	};
	let manifest = ManifestJson {
		schema_version: 1,
		build_id: req.build_id.as_str(),
		game_id: req.game_id.as_str(),
		image_sha256: req.disc.sha256(),
		engine: EngineRefJson {
			kind: engine_ref.kind.as_str(),
			commit: &engine_ref.commit,
			toolchain_manifest_sha256: &engine_ref.toolchain_manifest_sha256,
		},
		engine_contract_version: ENGINE_CONTRACT_VERSION,
		host: Host {
			os: std::env::consts::OS,
			arch: std::env::consts::ARCH,
		},
		options: OptionsJson {
			native_only: req.options.native_only,
			jobs: req.options.jobs,
			frames: req.options.frames,
			rounds: req.options.rounds,
			explore: req.options.explore,
		},
		started_at: started_at(req.build_id.utc_stamp()),
		finished_at: now_rfc3339(),
		duration_ms,
		stages,
		exploration: exploration_entry(tracker),
		// Not reported by the engine output; null rather than an invented number.
		vu_programs_translated: None,
		fallback_kind: "none",
		outcome,
		error_code,
		failed_stage,
		cancelled,
		artifacts,
		log: "build.log",
		warnings,
	};
	let mut text = serde_json::to_string_pretty(&manifest)
		.map_err(|e| EngineError::UnexpectedOutput(format!("manifest serialisation: {e}")))?;
	text.push('\n');
	let tmp = build_dir.join(format!("{MANIFEST_FILE}.tmp"));
	let path = build_dir.join(MANIFEST_FILE);
	fs::write(&tmp, text).map_err(|e| EngineError::io("writing the manifest", &e))?;
	fs::rename(&tmp, &path).map_err(|e| EngineError::io("publishing the manifest", &e))?;
	Ok(path)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn rfc3339_known_values() {
		assert_eq!(rfc3339_utc(0), "1970-01-01T00:00:00Z");
		assert_eq!(rfc3339_utc(951_782_400), "2000-02-29T00:00:00Z");
		assert_eq!(rfc3339_utc(1_795_876_587), "2026-11-28T14:36:27Z");
		assert_eq!(rfc3339_utc(4_102_444_799), "2099-12-31T23:59:59Z");
	}

	#[test]
	fn started_at_reformats_the_build_stamp() {
		assert_eq!(started_at("20261128T140307Z"), "2026-11-28T14:03:07Z");
	}

	#[test]
	fn only_regular_files_and_directories_are_accepted() {
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("f");
		fs::write(&file, b"x").unwrap();
		let kind = |p: &Path| fs::symlink_metadata(p).unwrap().file_type();
		assert!(!is_dir_or_refuse(kind(&file), Path::new("f")).unwrap());
		assert!(is_dir_or_refuse(kind(dir.path()), Path::new("d")).unwrap());
	}

	/// Outcome of a link attempt: `Err` carries the reason the link could not be made.
	type LinkResult = Result<(), String>;

	/// Decides what a test does when it cannot make a link: skip with a printed reason, or
	/// fail when running under CI (where a skipped link test would hide a regression).
	fn link_skip_is_allowed(ci: bool) -> bool {
		!ci
	}

	/// Prints why a link test is skipped and returns false; panics under `CI`.
	fn link_made_or_skip(result: LinkResult) -> bool {
		match result {
			Ok(()) => true,
			Err(why) => {
				eprintln!("skipped: cannot create a link here: {why}");
				assert!(
					link_skip_is_allowed(std::env::var_os("CI").is_some()),
					"link test cannot run under CI: {why}"
				);
				false
			}
		}
	}

	/// Creates a symlink; `Err` holds the reason when the platform or privileges forbid it.
	fn try_symlink(target: &Path, link: &Path) -> LinkResult {
		#[cfg(windows)]
		let made = std::os::windows::fs::symlink_file(target, link);
		#[cfg(unix)]
		let made = std::os::unix::fs::symlink(target, link);
		#[cfg(not(any(windows, unix)))]
		let made: std::io::Result<()> = Err(std::io::Error::other("no symlinks"));
		made.map_err(|e| format!("symlink failed: {e}"))
	}

	/// `cmd` reinterprets these in a command line, so a path holding one is not passed on.
	fn cmd_metacharacter(path: &Path) -> Option<char> {
		path.to_string_lossy()
			.chars()
			.find(|c| "&|^%<>()\"".contains(*c))
	}

	/// Absolute `cmd.exe` of the Windows system directory (never a search-path lookup).
	fn system_cmd_exe(system_root: Option<std::ffi::OsString>) -> Result<PathBuf, String> {
		let root = system_root
			.map(PathBuf::from)
			.filter(|p| p.is_absolute())
			.ok_or_else(|| "SystemRoot and windir are not absolute paths".to_owned())?;
		let cmd = root.join("System32").join("cmd.exe");
		if cmd.is_file() {
			Ok(cmd)
		} else {
			Err(format!("{} is not present", cmd.display()))
		}
	}

	#[test]
	fn refusal_names_only_the_relative_path() {
		let err = refusal(&Path::new("sub").join("link"));
		let text = err.to_string();
		assert!(text.contains("sub"), "{text}");
		assert!(!text.contains(":\\") && !text.starts_with('/'), "{text}");
	}

	/// Creates a directory link: a junction on Windows (needs no privilege), a symlink
	/// elsewhere. `Err` holds the reason when it cannot be made.
	fn try_dir_link(target: &Path, link: &Path) -> LinkResult {
		#[cfg(windows)]
		{
			for p in [target, link] {
				if let Some(c) = cmd_metacharacter(p) {
					return Err(format!("a path holds the cmd metacharacter {c:?}"));
				}
			}
			let root = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("windir"));
			let cmd = system_cmd_exe(root)?;
			let status = std::process::Command::new(cmd)
				.args(["/C", "mklink", "/J"])
				.arg(link)
				.arg(target)
				.stdout(std::process::Stdio::null())
				.stderr(std::process::Stdio::null())
				.status()
				.map_err(|e| format!("cmd.exe did not start: {e}"))?;
			if status.success() {
				Ok(())
			} else {
				Err(format!("mklink /J exited with {:?}", status.code()))
			}
		}
		#[cfg(unix)]
		{
			std::os::unix::fs::symlink(target, link).map_err(|e| format!("symlink failed: {e}"))
		}
		#[cfg(not(any(windows, unix)))]
		{
			let _ = (target, link);
			Err("no directory links on this platform".to_owned())
		}
	}

	#[test]
	fn cmd_metacharacters_in_a_path_are_detected() {
		for bad in [
			"a&b", "a|b", "a^b", "a%b", "a<b", "a>b", "a(b", "a)b", "a\"b",
		] {
			assert!(cmd_metacharacter(Path::new(bad)).is_some(), "{bad}");
		}
		assert!(cmd_metacharacter(Path::new(r"Z:\Users\a b\x-1_2.tmp")).is_none());
	}

	#[test]
	fn cmd_is_taken_from_the_system_directory_only() {
		assert!(system_cmd_exe(None).is_err());
		assert!(system_cmd_exe(Some("relative".into())).is_err());
		let dir = tempfile::tempdir().unwrap();
		assert!(system_cmd_exe(Some(dir.path().as_os_str().to_owned())).is_err());
		fs::create_dir_all(dir.path().join("System32")).unwrap();
		fs::write(dir.path().join("System32").join("cmd.exe"), b"").unwrap();
		let cmd = system_cmd_exe(Some(dir.path().as_os_str().to_owned())).unwrap();
		assert!(cmd.is_absolute() && cmd.ends_with("cmd.exe"));
	}

	#[test]
	fn a_link_that_cannot_be_made_fails_under_ci_and_skips_elsewhere() {
		assert!(link_skip_is_allowed(false));
		assert!(!link_skip_is_allowed(true));
		assert!(link_made_or_skip(Ok(())));
	}

	#[test]
	fn a_directory_link_in_a_nested_output_is_refused_without_the_root_prefix() {
		let dir = tempfile::tempdir().unwrap();
		let outside = dir.path().join("outside");
		fs::create_dir_all(&outside).unwrap();
		let src = dir.path().join("src");
		fs::create_dir_all(src.join("sub")).unwrap();
		if !link_made_or_skip(try_dir_link(&outside, &src.join("sub").join("jlink"))) {
			return;
		}
		let dst = dir.path().join("dst");
		let text = relocate_dir(&src, &dst, true).unwrap_err().to_string();
		let prefix = dir.path().to_string_lossy().into_owned();
		assert!(text.contains("not a regular file"), "{text}");
		assert!(!text.contains(&prefix), "absolute path leaked: {text}");
		assert!(text.contains("jlink"), "{text}");
	}

	#[test]
	fn a_link_in_the_outputs_is_refused_when_links_can_be_made() {
		let dir = tempfile::tempdir().unwrap();
		let secret = dir.path().join("secret");
		fs::write(&secret, b"outside").unwrap();
		let src = dir.path().join("src");
		fs::create_dir_all(&src).unwrap();
		if !link_made_or_skip(try_symlink(&secret, &src.join("link"))) {
			return;
		}
		let dst = dir.path().join("dst");
		let err = relocate_dir(&src, &dst, true).unwrap_err();
		let text = err.to_string();
		assert!(text.contains("not a regular file"), "{text}");
		let prefix = dir.path().to_string_lossy().into_owned();
		assert!(!text.contains(&prefix), "absolute path leaked: {text}");
		assert!(text.contains("link"), "{text}");
		assert!(!dst.exists());
		assert!(fs::symlink_metadata(src.join("link")).is_ok());
	}

	#[test]
	fn relocation_by_rename_and_by_verified_copy() {
		let dir = tempfile::tempdir().unwrap();
		for (name, force_copy) in [("a", false), ("b", true)] {
			let src = dir.path().join(format!("src {name} \u{e9}"));
			fs::create_dir_all(src.join("sub")).unwrap();
			fs::write(src.join("sub").join("f.bin"), b"data").unwrap();
			let dst = dir.path().join(format!("dst {name}"));
			relocate_dir(&src, &dst, force_copy).unwrap();
			assert!(!src.exists());
			assert_eq!(fs::read(dst.join("sub").join("f.bin")).unwrap(), b"data");
		}
	}

	#[test]
	fn relocation_fails_cleanly_onto_a_file() {
		let dir = tempfile::tempdir().unwrap();
		let src = dir.path().join("src");
		fs::create_dir_all(&src).unwrap();
		fs::write(src.join("f"), b"x").unwrap();
		let dst = dir.path().join("dst");
		fs::write(&dst, b"in the way").unwrap();
		assert!(relocate_dir(&src, &dst, false).is_err());
		assert!(src.join("f").is_file());
	}

	/// The build script runs between the check before the cleanup and `finalize_outputs`, so a
	/// link that appears in `generated` or `games` in that time must not be followed by the moves.
	#[test]
	fn finalize_never_moves_a_folder_reached_through_a_link() {
		for linked in ["generated", "games"] {
			let dir = tempfile::tempdir().unwrap();
			let root = dir.path().join("engine");
			let outside = dir.path().join("outside");
			let build = dir.path().join("build-dir");
			fs::create_dir_all(&build).unwrap();
			let runner = crate::launcher::runner_relative_path();
			let runner = Path::new(&runner).file_name().unwrap().to_owned();
			let native = root.join("build").join("native-g");
			fs::create_dir_all(&native).unwrap();
			fs::write(native.join(&runner), b"runner").unwrap();
			fs::create_dir_all(outside.join("g")).unwrap();
			fs::write(outside.join("g").join("marker.txt"), b"synthetic").unwrap();
			let other = if linked == "games" {
				"generated"
			} else {
				"games"
			};
			fs::create_dir_all(root.join(other).join("g")).unwrap();
			if !link_made_or_skip(try_dir_link(&outside, &root.join(linked))) {
				return;
			}
			let result = finalize_outputs(&root, &build, "g", false);
			assert!(
				outside.join("g").join("marker.txt").is_file(),
				"{linked}: the folder behind the link was moved or removed"
			);
			let err = result.expect_err("a link must stop the moves");
			assert_eq!(err.code(), Some("RF-IO-001"), "{linked}");
		}
	}
}
