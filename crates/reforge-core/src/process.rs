//! What a job leaves behind so that a later start can tell what happened to it.
//!
//! Every running job holds an advisory lock on `cache/locks/<JobId>.alive` and keeps a pid
//! record `cache/locks/<JobId>.pid.json`. The operating system releases the lock when the
//! owner dies, so a lock that can be taken means the owner is gone (SDD-040 section 9.3).
//! Announcing a job and recovering orphans exclude each other through one short-lived lock,
//! `cache/locks/presence.lock`: a job takes its `alive` lock and writes its pid record while
//! holding it, and recovery judges a job only while holding it. Without that, a start that
//! looked at a job between the creation of its `alive` file and the lock on it concluded the
//! owner was gone.
//!
//! A child process the job started is recorded with a start token; recovery ends it only
//! when the token still matches, so a reused pid is never touched.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, ErrorCode};
use crate::ids::JobId;
use crate::layout::{DataDirLayout, create_private_dir};
use crate::schema::{Extra, SchemaPolicy, write_versioned};
use crate::state::JobKind;
use crate::time::utc_now;

/// How long announcing or recovering waits for the presence lock; it is held for a few file
/// operations only.
#[cfg(not(test))]
pub(crate) const REGISTRY_WAIT: Duration = Duration::from_secs(5);
#[cfg(test)]
pub(crate) const REGISTRY_WAIT: Duration = Duration::from_millis(250);
const REGISTRY_POLL: Duration = Duration::from_millis(2);

/// Schema of the pid record.
pub(crate) const PID_POLICY: SchemaPolicy = SchemaPolicy::new(1);

/// The operating-system calls recovery needs, so that tests can replace them.
pub trait ProcessOps: Send + Sync {
	/// A token that identifies this incarnation of process `pid` (its start time), or `None`
	/// when the process does not exist or the platform cannot tell.
	fn start_token(&self, pid: u32) -> Option<String>;

	/// Asks process `pid` to end; true when the request was made.
	fn terminate(&self, pid: u32) -> bool;
}

/// The real implementation.
///
/// Only Linux can tell a process's start time through safe, dependency-free means (the
/// `/proc` file system). Elsewhere [`ProcessOps::start_token`] returns `None`, so recovery
/// never terminates anything there: a surviving child of a crashed host is left running
/// (roadmap blocker B-6: no Windows job object yet) and only the job record is repaired.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemProcessOps;

impl ProcessOps for SystemProcessOps {
	fn start_token(&self, pid: u32) -> Option<String> {
		#[cfg(target_os = "linux")]
		{
			let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
			// Field 22 (start time in clock ticks since boot); the command name in field 2
			// may hold spaces and parentheses, so count from the last closing parenthesis.
			let after_name = text.rsplit_once(')')?.1;
			let started = after_name.split_whitespace().nth(19)?;
			// Start times count from boot, so the boot identifier makes the token unique
			// across reboots.
			let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
			Some(format!("{}:{started}", boot.trim()))
		}
		#[cfg(not(target_os = "linux"))]
		{
			let _ = pid;
			None
		}
	}

	fn terminate(&self, pid: u32) -> bool {
		#[cfg(target_os = "linux")]
		{
			["/bin/kill", "/usr/bin/kill"]
				.iter()
				.find(|p| std::path::Path::new(p).is_file())
				.is_some_and(|program| {
					std::process::Command::new(program)
						.args(["-TERM", &pid.to_string()])
						.status()
						.is_ok_and(|s| s.success())
				})
		}
		#[cfg(not(target_os = "linux"))]
		{
			let _ = pid;
			false
		}
	}
}

/// A child process of a job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ChildRecord {
	pub(crate) pid: u32,
	pub(crate) start_token: String,
}

/// `cache/locks/<JobId>.pid.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PidRecord {
	pub(crate) schema_version: u32,
	pub(crate) job_id: String,
	pub(crate) kind: String,
	pub(crate) game_id: Option<String>,
	pub(crate) host_pid: u32,
	pub(crate) started_at: String,
	pub(crate) child: Option<ChildRecord>,
	#[serde(flatten)]
	pub(crate) extra: Extra,
}

pub(crate) fn alive_path(layout: &DataDirLayout, id: &JobId) -> PathBuf {
	layout.locks_dir().join(format!("{}.alive", id.as_str()))
}

pub(crate) fn pid_path(layout: &DataDirLayout, id: &JobId) -> PathBuf {
	layout.locks_dir().join(format!("{}.pid.json", id.as_str()))
}

/// The held presence lock; dropping it releases the lock.
pub(crate) struct RegistryGuard(File);

impl Drop for RegistryGuard {
	fn drop(&mut self) {
		let _ = self.0.unlock();
	}
}

/// Takes the presence lock, polling for up to `wait`.
///
/// # Errors
/// `RF-LIB-006` (detail `job presence`) when another job or process keeps it past `wait`;
/// `RF-IO-*` when the lock file cannot be opened.
pub(crate) fn lock_registry(
	layout: &DataDirLayout,
	wait: Duration,
) -> Result<RegistryGuard, CoreError> {
	create_private_dir(&layout.locks_dir())
		.map_err(|e| CoreError::from_io(&e, "create lock directory"))?;
	let file = OpenOptions::new()
		.read(true)
		.write(true)
		.create(true)
		.truncate(false)
		.open(layout.locks_dir().join("presence.lock"))
		.map_err(|e| CoreError::from_io(&e, "open presence lock"))?;
	let started = Instant::now();
	loop {
		match file.try_lock() {
			Ok(()) => return Ok(RegistryGuard(file)),
			Err(TryLockError::WouldBlock) => {
				if started.elapsed() >= wait {
					return Err(CoreError::library(
						ErrorCode::LIB_CONFLICT,
						"job presence is busy",
					)
					.with_detail("job presence"));
				}
				thread::sleep(REGISTRY_POLL);
			}
			Err(TryLockError::Error(e)) => {
				return Err(CoreError::from_io(&e, "presence lock"));
			}
		}
	}
}

/// The presence of one running job; dropping it removes the files.
pub(crate) struct JobPresence {
	layout: DataDirLayout,
	id: JobId,
	processes: Arc<dyn ProcessOps>,
	record: Mutex<PidRecord>,
	alive: Mutex<Option<File>>,
}

impl JobPresence {
	/// Takes the `alive` lock and writes the pid record, both while holding the presence
	/// lock, so that recovery never sees a job half announced. The `alive` lock comes
	/// first, so a record without a held lock means a dead owner.
	///
	/// # Errors
	/// `RF-LIB-006` when the presence lock or the job lock is held elsewhere; `RF-IO-*` when
	/// a file cannot be written. Nothing is left behind on failure.
	pub(crate) fn announce(
		layout: &DataDirLayout,
		id: &JobId,
		kind: JobKind,
		game: Option<&str>,
		processes: Arc<dyn ProcessOps>,
	) -> Result<Self, CoreError> {
		let _registry = lock_registry(layout, REGISTRY_WAIT)?;
		let alive = alive_path(layout, id);
		let (file, created) = match OpenOptions::new()
			.read(true)
			.write(true)
			.create_new(true)
			.open(&alive)
		{
			Ok(file) => (file, true),
			Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
				let file = OpenOptions::new()
					.read(true)
					.write(true)
					.open(&alive)
					.map_err(|e| CoreError::from_io(&e, "open job lock"))?;
				(file, false)
			}
			Err(e) => return Err(CoreError::from_io(&e, "open job lock")),
		};
		// Without the lock the files may belong to another owner: only a file this call
		// created is removed. With the lock the id is ours, so the record goes too.
		let undo = |file: File, locked: bool| {
			if locked {
				let _ = file.unlock();
			}
			drop(file);
			if locked {
				let _ = fs::remove_file(pid_path(layout, id));
			}
			if locked || created {
				let _ = fs::remove_file(&alive);
			}
		};
		match file.try_lock() {
			Ok(()) => {}
			Err(TryLockError::WouldBlock) => {
				undo(file, false);
				return Err(CoreError::library(
					ErrorCode::LIB_CONFLICT,
					"job lock is held elsewhere",
				)
				.with_detail("job presence"));
			}
			Err(TryLockError::Error(e)) => {
				undo(file, false);
				return Err(CoreError::from_io(&e, "job lock"));
			}
		}
		let record = PidRecord {
			schema_version: PID_POLICY.current,
			job_id: id.as_str().to_owned(),
			kind: kind.as_str().to_owned(),
			game_id: game.map(str::to_owned),
			host_pid: std::process::id(),
			started_at: utc_now(),
			child: None,
			extra: Extra::new(),
		};
		if let Err(e) = write_versioned(&pid_path(layout, id), &record, &PID_POLICY) {
			undo(file, true);
			return Err(e);
		}
		Ok(Self {
			layout: layout.clone(),
			id: id.clone(),
			processes,
			record: Mutex::new(record),
			alive: Mutex::new(Some(file)),
		})
	}

	/// Records a child process so that a later start can end it if this one dies. Best
	/// effort: without a start token (unsupported platform) nothing is recorded.
	pub(crate) fn record_child(&self, pid: u32) {
		let Some(start_token) = self.processes.start_token(pid) else {
			return;
		};
		let mut record = self.record.lock().unwrap_or_else(PoisonError::into_inner);
		record.child = Some(ChildRecord { pid, start_token });
		let _ = write_versioned(&pid_path(&self.layout, &self.id), &*record, &PID_POLICY);
	}
}

impl Drop for JobPresence {
	fn drop(&mut self) {
		// The record goes before the lock: a record with a free lock means a dead owner.
		let _ = fs::remove_file(pid_path(&self.layout, &self.id));
		let file = self
			.alive
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.take();
		if let Some(file) = file {
			let _ = file.unlock();
			drop(file);
		}
		let _ = fs::remove_file(alive_path(&self.layout, &self.id));
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::error::HasErrorCode;

	fn rig() -> (tempfile::TempDir, DataDirLayout) {
		let dir = tempfile::tempdir().expect("tempdir");
		let layout = DataDirLayout::new(dir.path());
		layout.ensure_dirs().expect("layout");
		(dir, layout)
	}

	#[test]
	fn a_refused_announcement_leaves_the_files_of_the_other_owner() {
		let (_dir, layout) = rig();
		let id = JobId::new();
		let ops: Arc<dyn ProcessOps> = Arc::new(SystemProcessOps);
		let owner = JobPresence::announce(&layout, &id, JobKind::Run, None, Arc::clone(&ops))
			.expect("first owner");
		let refused = JobPresence::announce(&layout, &id, JobKind::Run, None, ops);
		assert_eq!(refused.err().and_then(|e| e.code()), Some("RF-LIB-006"));
		assert!(pid_path(&layout, &id).is_file(), "the owner's record stays");
		assert!(
			alive_path(&layout, &id).is_file(),
			"the owner's lock file stays"
		);
		drop(owner);
		assert!(!pid_path(&layout, &id).exists());
		assert!(!alive_path(&layout, &id).exists());
	}

	#[test]
	fn an_announcement_that_fails_to_write_its_record_removes_what_it_made() {
		let (_dir, layout) = rig();
		let id = JobId::new();
		// A directory where the record goes makes the write fail after the lock is taken.
		fs::create_dir(pid_path(&layout, &id)).expect("blocker");
		let ops: Arc<dyn ProcessOps> = Arc::new(SystemProcessOps);
		let err = JobPresence::announce(&layout, &id, JobKind::Run, None, ops).err();
		assert!(err.is_some());
		assert!(
			!alive_path(&layout, &id).exists(),
			"its own lock file is removed"
		);
	}

	#[cfg(target_os = "linux")]
	#[test]
	fn the_start_token_of_this_process_is_stable_and_a_missing_pid_has_none() {
		let ops = SystemProcessOps;
		let first = ops.start_token(std::process::id()).expect("own token");
		assert_eq!(ops.start_token(std::process::id()), Some(first));
		assert_eq!(ops.start_token(u32::MAX), None);
	}

	#[cfg(not(target_os = "linux"))]
	#[test]
	fn without_proc_nothing_is_ever_terminated() {
		let ops = SystemProcessOps;
		assert_eq!(ops.start_token(std::process::id()), None);
		assert!(!ops.terminate(u32::MAX));
	}
}
