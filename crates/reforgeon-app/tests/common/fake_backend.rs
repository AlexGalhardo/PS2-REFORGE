//! A backend that only lists synthetic library entries, for the structural performance test.
//! Behaviour claims are made against the real core, never against this.
#![allow(
	clippy::expect_used,
	dead_code,
	reason = "test helpers fail loudly by design"
)]

use std::path::Path;

use reforgeon_app::backend::Backend;
use reforgeon_core::engine::EngineStatus;
use reforgeon_core::{
	BuildManifest, CoreError, ErrorCode, EventBus, GameId, IdentityRecord, JobHandle, KeyInfo,
	LibraryEntry, OpenReport, RecoveryOutcome, RemoveReport, RemoveScope, ResolvedValue,
	Subscription,
};

pub struct ListOnly {
	pub entries: Vec<LibraryEntry>,
	bus: EventBus,
}

impl ListOnly {
	pub fn new(entries: Vec<LibraryEntry>) -> Self {
		Self {
			entries,
			bus: EventBus::new(),
		}
	}
}

fn unsupported() -> CoreError {
	CoreError::library(ErrorCode::LIB_NOT_FOUND, "not available in this fake")
}

impl Backend for ListOnly {
	fn subscribe(&self) -> Subscription {
		self.bus.subscribe()
	}

	fn open_report(&self) -> OpenReport {
		OpenReport {
			stale_temps_removed: 0,
			index: RecoveryOutcome::NotNeeded,
			index_error: None,
			interrupted_jobs: Vec::new(),
		}
	}

	fn library_list(&self) -> Result<Vec<LibraryEntry>, CoreError> {
		Ok(self.entries.clone())
	}

	fn library_get(&self, id: &GameId) -> Result<LibraryEntry, CoreError> {
		self.entries
			.iter()
			.find(|e| e.game_id == id.as_str())
			.cloned()
			.ok_or_else(unsupported)
	}

	fn library_remove(&self, _: &GameId, _: RemoveScope) -> Result<RemoveReport, CoreError> {
		Err(unsupported())
	}

	fn identify(&self, _: &Path) -> Result<JobHandle, CoreError> {
		Err(unsupported())
	}

	fn library_add(&self, _: &Path) -> Result<JobHandle, CoreError> {
		Err(unsupported())
	}

	fn analyze(&self, _: &GameId) -> Result<JobHandle, CoreError> {
		Err(unsupported())
	}

	fn build(&self, _: &GameId) -> Result<JobHandle, CoreError> {
		Err(unsupported())
	}

	fn run(&self, _: &GameId) -> Result<JobHandle, CoreError> {
		Err(unsupported())
	}

	fn scan_library(&self) -> Result<JobHandle, CoreError> {
		Err(unsupported())
	}

	fn engine_status(&self) -> Result<EngineStatus, CoreError> {
		Err(unsupported())
	}

	fn is_offline(&self) -> bool {
		false
	}

	fn settings_registry(&self) -> Vec<KeyInfo> {
		Vec::new()
	}

	fn settings_list(&self, _: Option<&GameId>) -> Result<Vec<ResolvedValue>, CoreError> {
		Ok(Vec::new())
	}

	fn settings_set(
		&self,
		_: &str,
		_: &str,
		_: Option<&GameId>,
	) -> Result<ResolvedValue, CoreError> {
		Err(unsupported())
	}

	fn settings_unset(&self, _: &str, _: Option<&GameId>) -> Result<ResolvedValue, CoreError> {
		Err(unsupported())
	}

	fn last_build(&self, _: &LibraryEntry) -> Option<BuildManifest> {
		None
	}

	fn identity(&self, _: &GameId) -> Option<IdentityRecord> {
		None
	}

	fn image_present(&self, _: &LibraryEntry) -> bool {
		true
	}
}
