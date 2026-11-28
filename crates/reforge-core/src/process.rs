//! What a job leaves behind so that a later start can tell what happened to it.
//!
//! Every running job holds an advisory lock on `cache/locks/<JobId>.alive` and keeps a pid
//! record `cache/locks/<JobId>.pid.json`. The operating system releases the lock when the
//! owner dies, so a lock that can be taken means the owner is gone (SDD-040 section 9.3).
//! A child process the job started is recorded with a start token; recovery ends it only
//! when the token still matches, so a reused pid is never touched.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::error::CoreError;
use crate::ids::JobId;
use crate::layout::{DataDirLayout, create_private_dir};
use crate::schema::{Extra, SchemaPolicy, write_versioned};
use crate::state::JobKind;
use crate::time::utc_now;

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
			after_name.split_whitespace().nth(19).map(str::to_owned)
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

/// The presence of one running job; dropping it removes the files.
pub(crate) struct JobPresence {
	layout: DataDirLayout,
	id: JobId,
	processes: Arc<dyn ProcessOps>,
	record: Mutex<PidRecord>,
	alive: Mutex<Option<File>>,
}

impl JobPresence {
	/// Takes the `alive` lock and writes the pid record. The lock comes first, so a record
	/// without a held lock always means a dead owner.
	pub(crate) fn announce(
		layout: &DataDirLayout,
		id: &JobId,
		kind: JobKind,
		game: Option<&str>,
		processes: Arc<dyn ProcessOps>,
	) -> Result<Self, CoreError> {
		create_private_dir(&layout.locks_dir())
			.map_err(|e| CoreError::from_io(&e, "create lock directory"))?;
		let file = OpenOptions::new()
			.read(true)
			.write(true)
			.create(true)
			.truncate(false)
			.open(alive_path(layout, id))
			.map_err(|e| CoreError::from_io(&e, "open job lock"))?;
		match file.try_lock() {
			Ok(()) => {}
			Err(TryLockError::WouldBlock) => {
				return Err(CoreError::from_io(
					&std::io::Error::from(std::io::ErrorKind::WouldBlock),
					"job lock",
				));
			}
			Err(TryLockError::Error(e)) => return Err(CoreError::from_io(&e, "job lock")),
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
		write_versioned(&pid_path(layout, id), &record, &PID_POLICY)?;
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
