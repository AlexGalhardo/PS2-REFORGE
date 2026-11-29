//! The real backend with faults that a test queues on purpose (BUG-014). With no fault queued it
//! forwards every call unchanged, so a test that does not queue one runs on the real core.
#![allow(
	clippy::expect_used,
	dead_code,
	reason = "test helpers fail loudly by design"
)]

use std::path::Path;
use std::sync::{Arc, Mutex};

use reforgeon_app::backend::{Backend, CoreBackend};
use reforgeon_core::engine::EngineStatus;
use reforgeon_core::{
	BuildManifest, CoreError, ErrorCode, GameId, IdentityRecord, JobHandle, KeyInfo, LibraryEntry,
	OpenReport, RemoveReport, RemoveScope, ResolvedValue, Subscription,
};

/// What the next calls of `library_get` return instead of the real answer, oldest first.
#[derive(Default)]
pub struct Faults {
	get: Mutex<Vec<(ErrorCode, &'static str, Option<&'static str>)>>,
	engine: Mutex<Vec<(ErrorCode, &'static str)>>,
	identified: Mutex<Vec<std::path::PathBuf>>,
}

impl Faults {
	/// The next `library_get` fails with this code.
	pub fn fail_next_get(&self, code: ErrorCode, message: &'static str) {
		self.get.lock().expect("faults").push((code, message, None));
	}

	/// The next `library_get` fails with this code and a detail (a core error can carry one).
	pub fn fail_next_get_with_detail(
		&self,
		code: ErrorCode,
		message: &'static str,
		detail: &'static str,
	) {
		self.get
			.lock()
			.expect("faults")
			.push((code, message, Some(detail)));
	}

	/// The next `engine_status` fails with this code.
	pub fn fail_next_engine_status(&self, code: ErrorCode, message: &'static str) {
		self.engine.lock().expect("faults").push((code, message));
	}

	/// The paths `identify` was called with, oldest first.
	pub fn identified(&self) -> Vec<std::path::PathBuf> {
		self.identified.lock().expect("faults").clone()
	}

	pub fn pending(&self) -> usize {
		self.get.lock().expect("faults").len() + self.engine.lock().expect("faults").len()
	}
}

pub struct Faulty {
	inner: Arc<CoreBackend>,
	faults: Arc<Faults>,
}

impl Faulty {
	pub fn new(inner: Arc<CoreBackend>, faults: Arc<Faults>) -> Self {
		Self { inner, faults }
	}
}

impl Backend for Faulty {
	fn subscribe(&self) -> Subscription {
		self.inner.subscribe()
	}

	fn open_report(&self) -> OpenReport {
		self.inner.open_report()
	}

	fn library_list(&self) -> Result<Vec<LibraryEntry>, CoreError> {
		self.inner.library_list()
	}

	fn library_get(&self, id: &GameId) -> Result<LibraryEntry, CoreError> {
		let mut queued = self.faults.get.lock().expect("faults");
		if queued.is_empty() {
			drop(queued);
			return self.inner.library_get(id);
		}
		let (code, message, detail) = queued.remove(0);
		let error = CoreError::library(code, message);
		Err(match detail {
			Some(d) => error.with_detail(d),
			None => error,
		})
	}

	fn library_remove(&self, id: &GameId, scope: RemoveScope) -> Result<RemoveReport, CoreError> {
		self.inner.library_remove(id, scope)
	}

	fn identify(&self, image: &Path) -> Result<JobHandle, CoreError> {
		self.faults
			.identified
			.lock()
			.expect("faults")
			.push(image.to_path_buf());
		self.inner.identify(image)
	}

	fn library_add(&self, image: &Path) -> Result<JobHandle, CoreError> {
		self.inner.library_add(image)
	}

	fn analyze(&self, id: &GameId) -> Result<JobHandle, CoreError> {
		self.inner.analyze(id)
	}

	fn build(&self, id: &GameId) -> Result<JobHandle, CoreError> {
		self.inner.build(id)
	}

	fn run(&self, id: &GameId) -> Result<JobHandle, CoreError> {
		self.inner.run(id)
	}

	fn scan_library(&self) -> Result<JobHandle, CoreError> {
		self.inner.scan_library()
	}

	fn engine_status(&self) -> Result<EngineStatus, CoreError> {
		let mut queued = self.faults.engine.lock().expect("faults");
		if queued.is_empty() {
			drop(queued);
			return self.inner.engine_status();
		}
		let (code, message) = queued.remove(0);
		Err(CoreError::storage(code, message))
	}

	fn is_offline(&self) -> bool {
		self.inner.is_offline()
	}

	fn settings_registry(&self) -> Vec<KeyInfo> {
		self.inner.settings_registry()
	}

	fn settings_list(&self, game: Option<&GameId>) -> Result<Vec<ResolvedValue>, CoreError> {
		self.inner.settings_list(game)
	}

	fn settings_set(
		&self,
		key: &str,
		value: &str,
		game: Option<&GameId>,
	) -> Result<ResolvedValue, CoreError> {
		self.inner.settings_set(key, value, game)
	}

	fn settings_unset(&self, key: &str, game: Option<&GameId>) -> Result<ResolvedValue, CoreError> {
		self.inner.settings_unset(key, game)
	}

	fn last_build(&self, entry: &LibraryEntry) -> Option<BuildManifest> {
		self.inner.last_build(entry)
	}

	fn identity(&self, id: &GameId) -> Option<IdentityRecord> {
		self.inner.identity(id)
	}

	fn image_present(&self, entry: &LibraryEntry) -> bool {
		self.inner.image_present(entry)
	}
}
