//! `NativeRecompEngine::prepare`: obtain, verify, unpack and record the pinned engine.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::contract::RunCtx;
use crate::error::EngineError;
use crate::events::EngineEvent;
use crate::hash::sha256_file;
use crate::launcher::SetupScripts;
use crate::manifest::now_rfc3339;
use crate::native::NativeRecompEngine;
use crate::pin::{ArchiveStage, PinnedArchive};
use crate::prepare::validate_listing;
use crate::prepared::{
	EngineRefRecord, PreparedRecord, SEED_DIR, SnapshotRecord, ToolRecord, ToolchainRecord,
	scan_tree, verify_tree, write_record,
};
use crate::process::{LogOverflow, ProcessSpec, SuperviseError, Supervision, supervise};
use crate::seed_check::{SeedSpec, check_seeds};
use crate::types::{EngineDirs, EngineState, EngineStatus, PrepareRequest, ProcessLimits};

fn check_cancel(ctx: &RunCtx<'_>) -> Result<(), EngineError> {
	if ctx.cancel.load(Ordering::SeqCst) {
		Err(EngineError::Cancelled)
	} else {
		Ok(())
	}
}

fn partial_dir(engine_root: &Path) -> Result<PathBuf, EngineError> {
	let name = engine_root
		.file_name()
		.ok_or_else(|| EngineError::UnknownEngine("engine root has no name".into()))?;
	let mut partial = name.to_os_string();
	partial.push(".partial");
	Ok(engine_root.with_file_name(partial))
}

fn remove_if_present(path: &Path) -> Result<(), EngineError> {
	match fs::remove_dir_all(path) {
		Ok(()) => Ok(()),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
		Err(e) => Err(EngineError::io("removing a stale directory", &e)),
	}
}

fn matches_pin(
	path: &Path,
	item: &PinnedArchive,
) -> Result<Result<(), (String, String)>, EngineError> {
	let size = fs::metadata(path)
		.map_err(|e| EngineError::io("reading a downloaded archive", &e))?
		.len();
	if item.size_bytes != 0 && size != item.size_bytes {
		return Ok(Err((
			format!("{} bytes", item.size_bytes),
			format!("{size} bytes"),
		)));
	}
	let found =
		sha256_file(path).map_err(|e| EngineError::io("hashing a downloaded archive", &e))?;
	Ok(if found == item.sha256 {
		Ok(())
	} else {
		Err((item.sha256.clone(), found))
	})
}

impl NativeRecompEngine {
	/// Places the pinned snapshot and toolchain from verified archives.
	///
	/// Idempotent: a tree that matches its record is left alone and the source is not
	/// consulted. Archives are verified before they are listed, and listed before they are
	/// unpacked into `<engine root>.partial`, which replaces the engine root only when
	/// complete. Translator tools are not built here (that needs the real engine).
	///
	/// # Errors
	///
	/// Returns [`EngineError::Offline`] when archives are missing and the source needs the
	/// network, [`EngineError::HashMismatch`] when an archive fails its pin,
	/// [`EngineError::Unpack`] for a hostile archive, and [`EngineError::Cancelled`].
	pub fn prepare(
		&self,
		req: &PrepareRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<EngineStatus, EngineError> {
		let locks = dirs.cache_root.join("locks");
		fs::create_dir_all(&locks)
			.map_err(|e| EngineError::io("creating the lock directory", &e))?;
		let lock = File::create(locks.join(format!(
			"engine-{}.lock",
			dirs.engine_root
				.file_name()
				.map_or_default(|n| n.to_string_lossy().into_owned())
		)))
		.map_err(|e| EngineError::io("creating the engine lock", &e))?;
		lock.try_lock().map_err(|e| match e {
			std::fs::TryLockError::WouldBlock => EngineError::Io {
				detail: "the engine directory is locked by another process".into(),
				out_of_space: false,
			},
			std::fs::TryLockError::Error(e) => EngineError::io("locking the engine directory", &e),
		})?;
		let result = self.prepare_locked(req.offline || ctx.offline, dirs, ctx);
		drop(lock);
		result
	}

	fn prepare_locked(
		&self,
		offline: bool,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<EngineStatus, EngineError> {
		if self.status(dirs)?.state == EngineState::Prepared
			&& verify_tree(&dirs.engine_root, ctx)?.ok
		{
			return self.status(dirs);
		}
		check_cancel(ctx)?;
		let downloads = dirs.cache_root.join("downloads");
		fs::create_dir_all(&downloads)
			.map_err(|e| EngineError::io("creating the download cache", &e))?;
		// The engine's scripts only support Windows archives; the fake engines use the host's.
		let os = if self.scripts.is_some() {
			"windows"
		} else {
			std::env::consts::OS
		};
		let toolchain: &[PinnedArchive] = self.pin.toolchain.get(os).map_or(&[], Vec::as_slice);
		let mut local = Vec::new();
		for item in std::iter::once(&self.pin.snapshot).chain(toolchain) {
			local.push(self.obtain(item, &downloads, offline, ctx)?);
		}
		let partial = partial_dir(&dirs.engine_root)?;
		if let Some(scripts) = &self.scripts {
			return self.prepare_with_scripts(scripts, &local, toolchain, &partial, dirs, ctx);
		}
		let built = self.unpack_all(&local, toolchain, &partial, ctx);
		if built.is_err() {
			// A partial tree is never kept: it would look like progress.
			let _ = fs::remove_dir_all(&partial);
		}
		built?;
		remove_if_present(&dirs.engine_root)?;
		fs::rename(&partial, &dirs.engine_root)
			.map_err(|e| EngineError::io("publishing the engine directory", &e))?;
		self.status(dirs)
	}

	/// Returns the path of a verified local copy of the archive.
	fn obtain(
		&self,
		item: &PinnedArchive,
		downloads: &Path,
		offline: bool,
		ctx: &mut RunCtx<'_>,
	) -> Result<PathBuf, EngineError> {
		check_cancel(ctx)?;
		let dest = downloads.join(&item.file);
		if dest.is_file() {
			match matches_pin(&dest, item)? {
				Ok(()) => {
					ctx.sink.emit(EngineEvent::VerifyResult {
						item: item.name.clone(),
						ok: true,
						expected: Some(item.sha256.clone()),
						found: Some(item.sha256.clone()),
					});
					return Ok(dest);
				}
				Err(_) => fs::remove_file(&dest)
					.map_err(|e| EngineError::io("removing a stale download", &e))?,
			}
		}
		if offline && self.source.needs_network() {
			return Err(EngineError::Offline(format!(
				"{} is not in the local cache",
				item.name
			)));
		}
		let part = downloads.join(format!("{}.part", item.file));
		match fs::remove_file(&part) {
			Ok(()) => {}
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
			Err(e) => return Err(EngineError::io("removing a stale partial download", &e)),
		}
		let sink = ctx.sink;
		let name = item.name.clone();
		let fetched = self
			.source
			.fetch(item, &part, ctx.cancel, &mut |done, total| {
				sink.emit(EngineEvent::DownloadProgress {
					item: name.clone(),
					bytes_done: done,
					bytes_total: total,
				});
			});
		if let Err(e) = fetched {
			let _ = fs::remove_file(&part);
			return Err(e);
		}
		if let Err((expected, found)) = matches_pin(&part, item)? {
			fs::remove_file(&part)
				.map_err(|e| EngineError::io("deleting a rejected download", &e))?;
			ctx.sink.emit(EngineEvent::VerifyResult {
				item: item.name.clone(),
				ok: false,
				expected: Some(expected.clone()),
				found: Some(found.clone()),
			});
			return Err(EngineError::HashMismatch {
				item: item.name.clone(),
				expected,
				found,
			});
		}
		ctx.sink.emit(EngineEvent::VerifyResult {
			item: item.name.clone(),
			ok: true,
			expected: Some(item.sha256.clone()),
			found: Some(item.sha256.clone()),
		});
		fs::rename(&part, &dest).map_err(|e| EngineError::io("storing a verified download", &e))?;
		Ok(dest)
	}

	/// Unpacks the snapshot and toolchain archives into `partial` and writes the record.
	fn unpack_all(
		&self,
		local: &[PathBuf],
		toolchain: &[PinnedArchive],
		partial: &Path,
		ctx: &mut RunCtx<'_>,
	) -> Result<(), EngineError> {
		remove_if_present(partial)?;
		fs::create_dir_all(partial)
			.map_err(|e| EngineError::io("creating the partial directory", &e))?;
		let (snapshot, tool_archives) = local
			.split_first()
			.ok_or_else(|| EngineError::Unpack("no archives to unpack".into()))?;
		let listing = self.extractor.list(snapshot, ctx.cancel)?;
		validate_listing(&listing)?;
		self.extractor.extract(snapshot, partial, ctx.cancel)?;
		hoist_top_directory(partial, &self.snapshot_prefix())?;
		check_cancel(ctx)?;
		let tree = scan_tree(partial)?;
		let mut records = Vec::new();
		for (archive, pinned) in tool_archives.iter().zip(toolchain) {
			let listing = self.extractor.list(archive, ctx.cancel)?;
			validate_listing(&listing)?;
			let target = partial.join("tools").join("portable").join(&pinned.name);
			fs::create_dir_all(&target)
				.map_err(|e| EngineError::io("creating a toolchain directory", &e))?;
			self.extractor.extract(archive, &target, ctx.cancel)?;
			records.push(ToolchainRecord {
				name: pinned.name.clone(),
				archive_sha256: pinned.sha256.clone(),
				marker: "ok".into(),
				file: String::new(),
				size_bytes: 0,
			});
		}
		let record = PreparedRecord {
			schema_version: 1,
			engine_ref: EngineRefRecord::of(&self.engine_ref),
			prepared_at: now_rfc3339(),
			snapshot: SnapshotRecord {
				sha256: self.pin.snapshot.sha256.clone(),
				tree,
			},
			toolchain: records,
			tools: Vec::new(),
		};
		write_record(partial, &record)
	}
}

/// Probe file of a portable archive, relative to its folder under `tools/portable`
/// (`scripts/portable.ps1` at the pinned commit).
const PORTABLE_PROBES: [(&str, &str); 6] = [
	("llvm-mingw", "bin/clang++.exe"),
	("cmake", "bin/cmake.exe"),
	("ninja", "ninja.exe"),
	("python", "python.exe"),
	("mingit", "usr/bin/sh.exe"),
	("busybox", "busybox.exe"),
];

/// File each library archive leaves behind, relative to the engine root
/// (`scripts/fetch_*.sh` and `scripts/setup.sh` at the pinned commit).
const SETUP_PROBES: [(&str, &str); 3] = [
	(
		"wgpu-native",
		"third_party/wgpu-native/lib/libwgpu_native.a",
	),
	("sdl2", "third_party/sdl2/lib/libSDL2.dll.a"),
	("dxc", "third_party/dxc/dxcompiler.dll"),
];

/// Moves the children of `dir/<name>` up into `dir` when that is the only entry of `dir`:
/// the snapshot archive wraps the tree in one folder named after the commit.
fn hoist_top_directory(dir: &Path, name: &str) -> Result<(), EngineError> {
	let top = dir.join(name);
	if !top.is_dir() {
		return Ok(());
	}
	let count = fs::read_dir(dir)
		.map_err(|e| EngineError::io("listing the unpacked snapshot", &e))?
		.count();
	if count != 1 {
		return Ok(());
	}
	let moving = dir.join(".hoisting");
	fs::rename(&top, &moving).map_err(|e| EngineError::io("unwrapping the snapshot", &e))?;
	let children = fs::read_dir(&moving)
		.map_err(|e| EngineError::io("unwrapping the snapshot", &e))?
		.collect::<Result<Vec<_>, _>>()
		.map_err(|e| EngineError::io("unwrapping the snapshot", &e))?;
	for child in children {
		fs::rename(child.path(), dir.join(child.file_name()))
			.map_err(|e| EngineError::io("unwrapping the snapshot", &e))?;
	}
	fs::remove_dir(&moving).map_err(|e| EngineError::io("unwrapping the snapshot", &e))
}

/// The record of one archive installed by the engine's scripts.
fn script_record(archive: &PinnedArchive) -> Result<ToolchainRecord, EngineError> {
	let marker = match archive.stage {
		ArchiveStage::Portable => PORTABLE_PROBES
			.iter()
			.find(|(name, _)| *name == archive.name)
			.map(|_| format!("tools/portable/{}/.installed", archive.name)),
		ArchiveStage::Setup => SETUP_PROBES
			.iter()
			.find(|(name, _)| *name == archive.name)
			.map(|(_, path)| (*path).to_owned()),
	}
	.ok_or_else(|| {
		EngineError::Unpack(format!(
			"no install check is known for toolchain archive {}",
			archive.name
		))
	})?;
	Ok(ToolchainRecord {
		name: archive.name.clone(),
		archive_sha256: archive.sha256.clone(),
		marker,
		file: archive.file.clone(),
		size_bytes: archive.size_bytes,
	})
}

impl NativeRecompEngine {
	/// The folder the snapshot archive wraps its files in.
	fn snapshot_prefix(&self) -> String {
		format!(
			"{}-{}",
			self.pin.snapshot.name,
			self.pin.commit.get(..7).unwrap_or(&self.pin.commit)
		)
	}

	/// Unpacks the snapshot into `partial` and copies every verified toolchain archive to
	/// `partial/downloads/<file>`, where both engine scripts look for a file saved by hand.
	/// Returns the tree of the snapshot files (taken before anything else is added).
	fn stage_and_seed(
		&self,
		local: &[PathBuf],
		toolchain: &[PinnedArchive],
		partial: &Path,
		ctx: &mut RunCtx<'_>,
	) -> Result<Vec<crate::prepared::TreeEntry>, EngineError> {
		remove_if_present(partial)?;
		fs::create_dir_all(partial)
			.map_err(|e| EngineError::io("creating the partial directory", &e))?;
		let (snapshot, archives) = local
			.split_first()
			.ok_or_else(|| EngineError::Unpack("no archives to unpack".into()))?;
		let listing = self.extractor.list(snapshot, ctx.cancel)?;
		validate_listing(&listing)?;
		self.extractor.extract(snapshot, partial, ctx.cancel)?;
		hoist_top_directory(partial, &self.snapshot_prefix())?;
		check_cancel(ctx)?;
		let tree = scan_tree(partial)?;
		let seed = partial.join(SEED_DIR);
		fs::create_dir_all(&seed)
			.map_err(|e| EngineError::io("creating the seeded downloads folder", &e))?;
		for (path, pinned) in archives.iter().zip(toolchain) {
			check_cancel(ctx)?;
			let target = seed.join(&pinned.file);
			fs::copy(path, &target)
				.map_err(|e| EngineError::io("seeding a verified archive", &e))?;
		}
		Ok(tree)
	}

	/// Script-driven preparation, after every archive was obtained and verified.
	fn prepare_with_scripts(
		&self,
		scripts: &SetupScripts,
		local: &[PathBuf],
		toolchain: &[PinnedArchive],
		partial: &Path,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<EngineStatus, EngineError> {
		let staged = self.stage_and_seed(local, toolchain, partial, ctx);
		let tree = match staged {
			Ok(tree) => tree,
			Err(e) => {
				// A partial tree is never kept: it would look like progress.
				let _ = fs::remove_dir_all(partial);
				return Err(e);
			}
		};
		// The scripts run in the final location: toolchain folders hold absolute paths.
		// Without a record the directory reports `Partial`, and the next prepare replaces it.
		remove_if_present(&dirs.engine_root)?;
		fs::rename(partial, &dirs.engine_root)
			.map_err(|e| EngineError::io("publishing the engine directory", &e))?;
		let records = toolchain
			.iter()
			.map(script_record)
			.collect::<Result<Vec<_>, _>>()?;
		check_cancel(ctx)?;
		// Each script downloads an archive itself when its copy is missing or wrong, so it only
		// starts when every archive it can use is there and right. A script can still download
		// after a pass, for example when it cannot make its own copy (SDD-030 section 7.1).
		check_seeds_for(
			&dirs.engine_root,
			toolchain,
			Some(ArchiveStage::Portable),
			Some("the portable script"),
			ctx,
		)?;
		let spec = scripts.portable_spec(&dirs.engine_root, &script_scratch(dirs, "portable"));
		run_script(&spec, "engine-portable.log", dirs, ctx, EngineError::Unpack)?;
		check_portable_install(&dirs.engine_root, toolchain)?;
		check_cancel(ctx)?;
		check_seeds_for(
			&dirs.engine_root,
			toolchain,
			Some(ArchiveStage::Setup),
			Some("the setup script"),
			ctx,
		)?;
		let spec = scripts.setup_spec(&dirs.engine_root, &script_scratch(dirs, "setup"));
		run_script(&spec, "engine-setup.log", dirs, ctx, build_failed)?;
		let tools = check_setup_outputs(&dirs.engine_root, toolchain)?;
		// The size check above is cheap; the engine is only ready when the hashes still match.
		check_seeds_for(&dirs.engine_root, toolchain, None, None, ctx)?;
		let record = PreparedRecord {
			schema_version: 1,
			engine_ref: EngineRefRecord::of(&self.engine_ref),
			prepared_at: now_rfc3339(),
			snapshot: SnapshotRecord {
				sha256: self.pin.snapshot.sha256.clone(),
				tree,
			},
			toolchain: records,
			tools,
		};
		write_record(&dirs.engine_root, &record)?;
		self.status(dirs)
	}
}

/// Checks the seeded copies of the archives of one stage (all of them when `stage` is `None`).
fn check_seeds_for(
	engine_root: &Path,
	toolchain: &[PinnedArchive],
	stage: Option<ArchiveStage>,
	script: Option<&str>,
	ctx: &RunCtx<'_>,
) -> Result<(), EngineError> {
	let specs: Vec<SeedSpec<'_>> = toolchain
		.iter()
		.filter(|a| stage.is_none_or(|s| a.stage == s))
		.map(|a| SeedSpec {
			name: &a.name,
			file: &a.file,
			sha256: &a.sha256,
			size_bytes: a.size_bytes,
		})
		.collect();
	check_seeds(engine_root, &specs, script, ctx.cancel)
}

fn build_failed(detail: String) -> EngineError {
	EngineError::BuildFailed {
		stage: None,
		detail,
	}
}

fn script_scratch(dirs: &EngineDirs, name: &str) -> PathBuf {
	dirs.cache_root
		.join("scratch")
		.join(format!("prepare-{name}"))
}

/// Parses `@app download <done> <total>`, the progress line of `portable.ps1 -ForApp`.
fn parse_progress(line: &str) -> Option<(u64, u64)> {
	let mut parts = line.strip_prefix("@app download ")?.split_whitespace();
	let done = parts.next()?.parse().ok()?;
	let total = parts.next()?.parse().ok()?;
	Some((done, total))
}

/// Runs one engine script as a supervised child. The merged output goes to `log_name` in the
/// logs folder and is kept; `fail` maps a non-zero exit to the error of the step.
fn run_script(
	spec: &ProcessSpec,
	log_name: &str,
	dirs: &EngineDirs,
	ctx: &mut RunCtx<'_>,
	fail: fn(String) -> EngineError,
) -> Result<(), EngineError> {
	fs::create_dir_all(&dirs.logs_root)
		.map_err(|e| EngineError::io("creating the logs folder", &e))?;
	let log_path = dirs.logs_root.join(log_name);
	let sup = Supervision {
		limits: ProcessLimits {
			wall_clock: Duration::from_hours(2),
			..ProcessLimits::default()
		},
		log_path: Some(&log_path),
		cancel: ctx.cancel,
		overflow: LogOverflow::Truncate,
		pid_record: None,
	};
	let sink = ctx.sink;
	let result = supervise(spec, &sup, &mut |_| {}, &mut |_stream, line| {
		if let Some((bytes_done, bytes_total)) = parse_progress(line) {
			sink.emit(EngineEvent::DownloadProgress {
				item: "toolchain".into(),
				bytes_done,
				bytes_total,
			});
		}
	});
	let _ = fs::remove_dir_all(&spec.scratch);
	match result {
		Ok(out) if out.exit_code == Some(0) => Ok(()),
		Ok(out) => Err(fail(match out.exit_code {
			Some(c) => format!("{log_name}: the script exited with code {c}; see the log"),
			None => format!("{log_name}: the script was terminated by a signal; see the log"),
		})),
		Err(SuperviseError::Cancelled) => Err(EngineError::Cancelled),
		Err(e @ (SuperviseError::WallClock(_) | SuperviseError::LogBudget(_))) => {
			Err(EngineError::LimitExceeded(e.to_string()))
		}
		Err(e) => Err(fail(format!("{log_name}: {e}"))),
	}
}

/// Checks the six markers and probe files `portable.ps1` leaves for the pinned archives.
fn check_portable_install(
	engine_root: &Path,
	toolchain: &[PinnedArchive],
) -> Result<(), EngineError> {
	let base = crate::launcher::portable_dir(engine_root);
	for archive in toolchain
		.iter()
		.filter(|a| a.stage == ArchiveStage::Portable)
	{
		let (_, probe) = PORTABLE_PROBES
			.iter()
			.find(|(name, _)| *name == archive.name)
			.ok_or_else(|| {
				EngineError::Unpack(format!("no install check is known for {}", archive.name))
			})?;
		let folder = base.join(&archive.name);
		let stamp = fs::read_to_string(folder.join(".installed")).unwrap_or_default();
		if !stamp.trim().starts_with(&archive.sha256) {
			return Err(EngineError::Unpack(format!(
				"{} was not installed: its marker is missing or names another archive",
				archive.name
			)));
		}
		let probe_path = probe.split('/').fold(folder, |p, part| p.join(part));
		if !probe_path.is_file() {
			return Err(EngineError::Unpack(format!(
				"{} was not installed: its program is missing",
				archive.name
			)));
		}
	}
	Ok(())
}

/// Translator tools `scripts/setup.sh` builds, relative to the engine root, without suffix.
const BUILT_TOOLS: [(&str, &str); 2] = [
	("eerecomp", "build/tools/eerecomp"),
	("vurecomp", "build/tools/vurecomp"),
];

/// Checks what `setup.sh --native-only` must leave behind: the two translator tools, the three
/// library folders of the setup-stage archives, and the seeded archives, unchanged. Returns
/// the tool records.
fn check_setup_outputs(
	engine_root: &Path,
	toolchain: &[PinnedArchive],
) -> Result<Vec<ToolRecord>, EngineError> {
	let missing = |what: &str| build_failed(format!("setup did not produce {what}"));
	let mut tools = Vec::new();
	for (name, stem) in BUILT_TOOLS {
		let path = format!("{stem}{}", std::env::consts::EXE_SUFFIX);
		if !engine_root.join(&path).is_file() {
			return Err(missing(name));
		}
		tools.push(ToolRecord {
			name: name.to_owned(),
			path,
		});
	}
	for archive in toolchain.iter().filter(|a| a.stage == ArchiveStage::Setup) {
		let (_, probe) = SETUP_PROBES
			.iter()
			.find(|(name, _)| *name == archive.name)
			.ok_or_else(|| {
				EngineError::Unpack(format!("no install check is known for {}", archive.name))
			})?;
		if !engine_root.join(probe).is_file() {
			return Err(missing(&archive.name));
		}
	}
	for archive in toolchain {
		let seeded = engine_root.join(SEED_DIR).join(&archive.file);
		let intact =
			fs::metadata(&seeded).is_ok_and(|m| m.is_file() && m.len() == archive.size_bytes);
		if !intact {
			return Err(build_failed(format!(
				"the seeded archive {} was removed or replaced",
				archive.name
			)));
		}
	}
	Ok(tools)
}
