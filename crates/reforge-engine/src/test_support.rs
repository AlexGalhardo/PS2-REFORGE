//! Fixtures for tests of this crate and of crates that use the engine contract.
//!
//! Everything here is synthetic: a fake engine tree, a fake disc image and an event
//! collector. Enabled by the `test-support` feature.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use reforge_disc::GameId;

use crate::contract::EngineRef;
use crate::disc::seal_read_only;
use crate::error::EngineError;
use crate::events::{EngineEvent, EngineEventSink};
use crate::hash::sha256_hex;
use crate::launcher::FakeLauncher;
use crate::manifest::now_rfc3339;
use crate::native::NativeRecompEngine;
use crate::pin::{EnginePin, PinSet};
use crate::prepared::{EngineRefRecord, PreparedRecord, SnapshotRecord, scan_tree, write_record};
use crate::types::{
	BuildId, BuildOptions, BuildRequest, EngineDirs, PrivateDisc, ProcessLimits, RunOptions,
	RunRequest,
};

/// Commit of the synthetic pin.
pub const FAKE_COMMIT: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";

/// Event sink that stores every event.
#[derive(Default)]
pub struct CollectingSink {
	events: Mutex<Vec<EngineEvent>>,
}

impl CollectingSink {
	/// Creates an empty collector.
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// Snapshot of the events received so far.
	#[must_use]
	pub fn events(&self) -> Vec<EngineEvent> {
		self.events
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.clone()
	}
}

impl EngineEventSink for CollectingSink {
	fn emit(&self, event: EngineEvent) {
		self.events
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.push(event);
	}
}

/// A synthetic data directory with an engine tree, a private disc copy and a pin.
pub struct FakeEngineRoot {
	/// Data directory.
	pub data: PathBuf,
	/// Directories handed to engine operations.
	pub dirs: EngineDirs,
	/// The synthetic pin.
	pub pin: EnginePin,
	/// Private disc copy, sealed and adopted.
	pub disc: PrivateDisc,
	/// The user's original image, which no child may ever receive.
	pub original: PathBuf,
	/// Game used by the requests.
	pub game_id: GameId,
	/// Build used by the requests.
	pub build_id: BuildId,
	fake_bin: PathBuf,
}

fn io(context: &str, e: &std::io::Error) -> EngineError {
	EngineError::io(context, e)
}

impl FakeEngineRoot {
	/// Builds the tree under `base`. `fake_bin` is the path of `reforge-fake-engine`.
	///
	/// # Errors
	///
	/// Returns [`EngineError`] on file-system failures or an invalid synthetic pin.
	pub fn new(base: &Path, fake_bin: &Path) -> Result<Self, EngineError> {
		let data = base.join("data");
		let engine_root = data.join("engine").join(&FAKE_COMMIT[..12]);
		let game_id =
			GameId::new("SCUS-97481").map_err(|e| EngineError::UnknownEngine(e.to_string()))?;
		let dirs = EngineDirs {
			engine_root: engine_root.clone(),
			builds_root: data.join("builds").join(game_id.as_str()),
			cache_root: data.join("cache"),
			logs_root: data.join("logs"),
		};
		fs::create_dir_all(engine_root.join("scripts")).map_err(|e| io("engine tree", &e))?;
		fs::write(
			engine_root.join("scripts").join("port.sh"),
			b"# placeholder\n",
		)
		.map_err(|e| io("port.sh", &e))?;
		fs::create_dir_all(&dirs.logs_root).map_err(|e| io("logs", &e))?;

		let content = b"synthetic disc image for tests";
		let sha = sha256_hex(content);
		let original = base.join("user files").join("my game.iso");
		fs::create_dir_all(original.parent().unwrap_or(base)).map_err(|e| io("user dir", &e))?;
		fs::write(&original, content).map_err(|e| io("original", &e))?;
		let cache_disc = data.join("cache").join("disc");
		fs::create_dir_all(&cache_disc).map_err(|e| io("cache", &e))?;
		let copy = cache_disc.join(format!("{sha}.iso"));
		fs::write(&copy, content).map_err(|e| io("private copy", &e))?;
		seal_read_only(&copy)?;
		let disc = PrivateDisc::adopt(&cache_disc, &copy, &sha)?;

		let pins = PinSet::from_toml(&format!(
			r#"
schema_version = 1

[[pins]]
kind = "native-recomp"
commit = "{FAKE_COMMIT}"

[pins.snapshot]
name = "fork"
file = "fork.tar"
sha256 = "{}"
size_bytes = 0

[[pins.toolchain.windows]]
name = "toolchain"
file = "toolchain.zip"
sha256 = "{}"
size_bytes = 0
"#,
			sha256_hex(b"snapshot"),
			sha256_hex(b"toolchain")
		))?;
		let pin = pins.lookup("native-recomp", FAKE_COMMIT)?.clone();
		write_record(
			&engine_root,
			&PreparedRecord {
				schema_version: 1,
				engine_ref: EngineRefRecord::of(&pin.engine_ref()?),
				prepared_at: now_rfc3339(),
				snapshot: SnapshotRecord {
					sha256: sha256_hex(b"snapshot"),
					tree: scan_tree(&engine_root)?,
				},
				toolchain: Vec::new(),
				tools: Vec::new(),
			},
		)?;
		let build_id = BuildId::from_parts("20261128T140307Z", FAKE_COMMIT)
			.map_err(|e| EngineError::UnknownEngine(e.to_string()))?;
		Ok(Self {
			data,
			dirs,
			pin,
			disc,
			original,
			game_id,
			build_id,
			fake_bin: fake_bin.to_path_buf(),
		})
	}

	/// Engine whose launcher runs the fake binary in the given modes.
	///
	/// # Errors
	///
	/// Returns [`EngineError`] when the pin is invalid.
	pub fn engine(
		&self,
		build_mode: &str,
		run_mode: &str,
	) -> Result<NativeRecompEngine, EngineError> {
		NativeRecompEngine::new(
			self.pin.clone(),
			Box::new(FakeLauncher {
				program: self.fake_bin.clone(),
				build_mode: build_mode.to_owned(),
				run_mode: run_mode.to_owned(),
			}),
		)
	}

	/// Identity of the synthetic engine.
	///
	/// # Errors
	///
	/// Returns [`EngineError`] when the pin is invalid.
	pub fn engine_ref(&self) -> Result<EngineRef, EngineError> {
		self.pin.engine_ref()
	}

	/// A default build request for the synthetic game.
	#[must_use]
	pub fn build_request(&self) -> BuildRequest {
		BuildRequest {
			game_id: self.game_id.clone(),
			build_id: self.build_id.clone(),
			disc: self.disc.clone(),
			options: BuildOptions::default(),
			limits: ProcessLimits::default(),
		}
	}

	/// A default run request for the synthetic game.
	#[must_use]
	pub fn run_request(&self) -> RunRequest {
		RunRequest {
			game_id: self.game_id.clone(),
			build_id: self.build_id.clone(),
			disc: self.disc.clone(),
			memory_card: self
				.data
				.join("games")
				.join(self.game_id.as_str())
				.join("saves")
				.join("card.ps2"),
			options: RunOptions::default(),
		}
	}
}
