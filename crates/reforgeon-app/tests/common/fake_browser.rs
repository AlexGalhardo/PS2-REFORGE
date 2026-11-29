//! A folder reader that a test controls: what each folder holds, which reads were asked for, and
//! when a read runs (the job waits in a queue until the test runs it, so no test needs a sleep).
#![allow(
	clippy::expect_used,
	dead_code,
	reason = "test helpers fail loudly by design"
)]

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use reforgeon_app::browser::{Entry, Executor, Job, Listing, Mode, ReadError, Reader};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
	List(PathBuf),
	Verify(PathBuf),
	Folders,
}

#[derive(Default)]
pub struct FakeReader {
	dirs: Mutex<HashMap<PathBuf, Result<Listing, ReadError>>>,
	verify: Mutex<HashMap<PathBuf, ReadError>>,
	real_folders: Mutex<Vec<PathBuf>>,
	calls: Mutex<Vec<Call>>,
}

impl FakeReader {
	pub fn new() -> Arc<Self> {
		Arc::new(Self::default())
	}

	/// The folder holds these entries; a name ending in `/` is a folder.
	pub fn folder(&self, dir: &Path, names: &[&str]) {
		let entries = names
			.iter()
			.map(|n| Entry {
				name: n.trim_end_matches('/').into(),
				folder: n.ends_with('/'),
			})
			.collect();
		self.dirs.lock().expect("dirs").insert(
			dir.to_path_buf(),
			Ok(Listing {
				entries,
				cut: false,
			}),
		);
	}

	pub fn entries(&self, dir: &Path, entries: Vec<Entry>, cut: bool) {
		self.dirs
			.lock()
			.expect("dirs")
			.insert(dir.to_path_buf(), Ok(Listing { entries, cut }));
	}

	pub fn fail(&self, dir: &Path, why: ReadError) {
		self.dirs
			.lock()
			.expect("dirs")
			.insert(dir.to_path_buf(), Err(why));
	}

	pub fn fail_verify(&self, path: &Path, why: ReadError) {
		self.verify
			.lock()
			.expect("verify")
			.insert(path.to_path_buf(), why);
	}

	pub fn places_exist(&self, paths: &[PathBuf]) {
		*self.real_folders.lock().expect("places") = paths.to_vec();
	}

	pub fn calls(&self) -> Vec<Call> {
		self.calls.lock().expect("calls").clone()
	}
}

impl Reader for FakeReader {
	fn list(&self, dir: &Path, _mode: Mode, _cancel: &AtomicBool) -> Result<Listing, ReadError> {
		self.calls
			.lock()
			.expect("calls")
			.push(Call::List(dir.to_path_buf()));
		self.dirs
			.lock()
			.expect("dirs")
			.get(dir)
			.cloned()
			.unwrap_or(Err(ReadError::Missing))
	}

	fn verify(&self, path: &Path, _mode: Mode) -> Result<(), ReadError> {
		self.calls
			.lock()
			.expect("calls")
			.push(Call::Verify(path.to_path_buf()));
		match self.verify.lock().expect("verify").get(path) {
			Some(why) => Err(*why),
			None => Ok(()),
		}
	}

	fn folders(&self, paths: &[PathBuf]) -> Vec<PathBuf> {
		self.calls.lock().expect("calls").push(Call::Folders);
		let real = self.real_folders.lock().expect("places");
		paths.iter().filter(|p| real.contains(p)).cloned().collect()
	}
}

/// Runs a job only when the test says so.
#[derive(Clone, Default)]
pub struct Manual(Arc<Mutex<VecDeque<Job>>>);

impl Manual {
	pub fn pending(&self) -> usize {
		self.0.lock().expect("jobs").len()
	}

	/// Runs the oldest waiting job; false when none waits.
	pub fn run_next(&self) -> bool {
		let job = self.0.lock().expect("jobs").pop_front();
		job.is_some_and(|j| {
			j();
			true
		})
	}

	pub fn run_all(&self) {
		while self.run_next() {}
	}
}

impl Executor for Manual {
	fn run(&self, job: Job) {
		self.0.lock().expect("jobs").push_back(job);
	}
}
