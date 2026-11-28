//! [`Backend`] over `reforge_core::Core`: every command is a call to the core, and job events are
//! forwarded as they arrive. No application logic lives here (FR-CLI-007).

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use reforge_core::engine::BuildId;
use reforge_core::{
	CheckStatus as CoreCheck, Core, CoreError, CoreOptions, GameId, GameRef, HasErrorCode,
	JobHandle, RemoveScope, Subscription, status_json,
};
use serde_json::{Value, json};

use crate::backend::{
	Backend, BackendError, CheckStatus, ConfigEntryView, DoctorCheck, DoctorView, ErrorKind,
	EventSink,
};

/// How long the forwarding loop waits for an event before it looks at the job again.
const POLL: Duration = Duration::from_millis(20);

fn hint_for(code: &str) -> Option<&'static str> {
	Some(match code {
		"RF-NET-001" => "Run without --offline, or prepare the engine on a connected machine.",
		"RF-ENGINE-001" => "Run 'reforge engine prepare' first.",
		"RF-DISC-002" => "Convert the dump to a plain ISO or to CHD.",
		"RF-LIB-001" => "Run 'reforge library list' to see the games in the library.",
		"RF-LIB-004" => "Run 'reforge build <GameId>' first.",
		_ => return None,
	})
}

/// Converts a core failure; the exit code comes from the core's table, never from here.
fn convert(error: &CoreError) -> BackendError {
	let code = error.code().map(str::to_owned);
	let message = match error.body() {
		Some(b) => match &b.detail {
			Some(detail) => format!("{} ({detail})", b.message),
			None => b.message.clone(),
		},
		None => "cancelled".to_owned(),
	};
	BackendError {
		hint: code.as_deref().and_then(hint_for).map(str::to_owned),
		code,
		message,
		exit_code: error.exit_code(),
		kind: if matches!(error, CoreError::Cancelled) {
			ErrorKind::Cancelled
		} else {
			ErrorKind::Failed
		},
	}
}

fn game_id(raw: &str) -> Result<GameId, BackendError> {
	raw.parse::<GameId>().map_err(|e| {
		BackendError::usage(format!("{e} (expected a GameId such as SLUS-21672)"), None)
	})
}

/// What a job left behind besides its events.
struct Finished {
	/// The job's result when it succeeded.
	result: Option<Value>,
}

/// The application behind the command line.
pub struct CoreBackend {
	core: Core,
}

impl CoreBackend {
	/// Opens the data directory with the real engine resolution.
	///
	/// # Errors
	/// The core's error for an unusable data directory or an invalid `REFORGE_OFFLINE`.
	pub fn open(data_dir: PathBuf, offline: bool) -> Result<Self, BackendError> {
		Core::open(CoreOptions { data_dir, offline })
			.map(|core| Self { core })
			.map_err(|e| convert(&e))
	}

	/// Wraps an already opened core; tests use it to inject a fake engine through
	/// `Core::open_with`. The binary never calls it.
	#[must_use]
	pub fn with_core(core: Core) -> Self {
		Self { core }
	}

	/// Forwards the events of `handle` to `sink` until the job ends, then returns its outcome.
	/// A failed or cancelled job is already described by its terminal event, so it is `Ok`
	/// here; the error is returned only when the stream never carried the terminal event.
	fn stream(
		handle: JobHandle,
		events: &Subscription,
		sink: &mut dyn EventSink,
	) -> Result<Finished, BackendError> {
		let job = handle.id().as_str().to_owned();
		let (tx, rx) = mpsc::channel();
		let mut terminal = false;
		let mut forward = |event: &reforge_core::Event, sink: &mut dyn EventSink| {
			if event.job_id.as_deref() == Some(job.as_str()) {
				terminal |= event.body.is_terminal();
				sink.event(&event.to_json());
			}
		};
		let waited = thread::scope(|scope| {
			scope.spawn(move || {
				// The receiver outlives the thread; a failed send only means nobody waits.
				let _ = tx.send(handle.wait());
			});
			loop {
				if let Some(event) = events.recv_timeout(POLL) {
					forward(&event, sink);
				}
				if let Ok(outcome) = rx.try_recv() {
					// The terminal event is published before the outcome is sent.
					while let Some(event) = events.try_recv() {
						forward(&event, sink);
					}
					return outcome;
				}
			}
		});
		match waited {
			Ok(result) => Ok(Finished {
				result: Some(result.0),
			}),
			Err(_) if terminal => Ok(Finished { result: None }),
			Err(e) => Err(convert(&e)),
		}
	}

	fn run_job(
		&self,
		start: impl FnOnce(&Core) -> Result<JobHandle, CoreError>,
		sink: &mut dyn EventSink,
	) -> Result<Finished, BackendError> {
		// Subscribed before the job exists so `job.started` is not missed.
		let events = self.core.subscribe();
		let handle = start(&self.core).map_err(|e| convert(&e))?;
		Self::stream(handle, &events, sink)
	}

	fn game_ref(arg: &str) -> GameRef {
		arg.parse::<GameId>()
			.map_or_else(|_| GameRef::Path(PathBuf::from(arg)), GameRef::Id)
	}

	/// Silently admits an image the user named to `analyze`, as SDD-050 section 6.2 asks.
	fn admit(&self, image: &Path) -> Result<(), BackendError> {
		let handle = self.core.library_add(image).map_err(|e| convert(&e))?;
		handle.wait().map(drop).map_err(|e| convert(&e))
	}

	fn region_of(&self, id: &GameId) -> Value {
		std::fs::read(self.core.layout().identity_path(id))
			.ok()
			.and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
			.and_then(|v| v.get("region").cloned())
			.unwrap_or(Value::Null)
	}
}

fn view(value: &reforge_core::ResolvedValue) -> ConfigEntryView {
	ConfigEntryView {
		key: value.key.clone(),
		value: value.value.clone(),
		source: value.source.as_str().to_owned(),
		not_applied: value.not_applied,
	}
}

impl Backend for CoreBackend {
	fn config_get(
		&self,
		key: &str,
		game: Option<&GameId>,
	) -> Result<ConfigEntryView, BackendError> {
		self.core
			.settings()
			.get(key, game)
			.map(|v| view(&v))
			.map_err(|e| convert(&e))
	}

	fn config_set(
		&self,
		key: &str,
		value: &str,
		game: Option<&GameId>,
	) -> Result<ConfigEntryView, BackendError> {
		self.core
			.settings()
			.set(key, value, game)
			.map(|v| view(&v))
			.map_err(|e| convert(&e))
	}

	fn config_list(&self, game: Option<&GameId>) -> Result<Vec<ConfigEntryView>, BackendError> {
		self.core
			.settings()
			.list(game)
			.map(|all| all.iter().map(view).collect())
			.map_err(|e| convert(&e))
	}

	fn doctor(&self) -> Result<DoctorView, BackendError> {
		let report = self.core.doctor().map_err(|e| convert(&e))?;
		Ok(DoctorView {
			checks: report
				.checks
				.into_iter()
				.map(|c| DoctorCheck {
					id: c.id,
					status: match c.status {
						CoreCheck::Ok => CheckStatus::Ok,
						CoreCheck::Warn => CheckStatus::Warn,
						CoreCheck::Fail => CheckStatus::Fail,
					},
					message: c.message,
				})
				.collect(),
			failures: report.failures,
			warnings: report.warnings,
		})
	}

	fn library_list(&self) -> Result<Value, BackendError> {
		let entries = self.core.library().list().map_err(|e| convert(&e))?;
		let games: Vec<Value> = entries
			.iter()
			.map(|e| {
				let region = e
					.game_id
					.parse::<GameId>()
					.map_or(Value::Null, |id| self.region_of(&id));
				json!({
					"game_id": e.game_id,
					"title": e.title,
					"state": e.state.to_string(),
					"level": e.compat_level.to_string(),
					"region": region,
				})
			})
			.collect();
		Ok(json!({ "games": games }))
	}

	fn library_show(&self, game: &str) -> Result<Value, BackendError> {
		let id = game_id(game)?;
		let entry = self.core.library().get(&id).map_err(|e| convert(&e))?;
		let identity = std::fs::read(self.core.layout().identity_path(&id))
			.ok()
			.and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
		Ok(json!({
			"game": entry,
			"identity": identity,
			"image_present": Path::new(&entry.image_path).is_file(),
		}))
	}

	fn library_remove(&self, game: &str) -> Result<Value, BackendError> {
		let id = game_id(game)?;
		self.core
			.library()
			.remove(&id, RemoveScope::Entry)
			.map_err(|e| convert(&e))?;
		Ok(json!({ "removed": id.as_str() }))
	}

	fn engine_status(&self) -> Result<Value, BackendError> {
		self.core
			.engine_status()
			.map(|s| status_json(&s))
			.map_err(|e| convert(&e))
	}

	fn identify(&self, image: &str, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		self.run_job(|core| core.identify(Path::new(image)), sink)
			.map(drop)
	}

	fn analyze(&self, target: &str, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		let game = Self::game_ref(target);
		if let GameRef::Path(path) = &game
			&& let Err(e) = self.core.resolve_game(&game)
		{
			if e.code() != Some("RF-LIB-001") {
				return Err(convert(&e));
			}
			self.admit(path)?;
		}
		self.run_job(|core| core.analyze(&game), sink).map(drop)
	}

	fn library_add(&self, image: &str, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		self.run_job(|core| core.library_add(Path::new(image)), sink)
			.map(drop)
	}

	fn engine_prepare(&self, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		self.run_job(Core::engine_prepare, sink).map(drop)
	}

	fn engine_verify(&self, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		let finished = self.run_job(Core::engine_verify, sink)?;
		match finished.result {
			Some(result) if result["ok"] == json!(false) => Err(BackendError {
				code: Some("RF-ENGINE-002".to_owned()),
				message: "the prepared engine does not match its pinned hashes".to_owned(),
				hint: Some("Run 'reforge engine prepare' to repair it.".to_owned()),
				exit_code: reforge_core::exit_code_for("RF-ENGINE-002").unwrap_or(20),
				kind: ErrorKind::Failed,
			}),
			_ => Ok(()),
		}
	}

	fn build(&self, game: &str, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		let game = GameRef::Id(game_id(game)?);
		self.run_job(|core| core.build(&game, None), sink).map(drop)
	}

	fn run(
		&self,
		game: &str,
		build: Option<&str>,
		sink: &mut dyn EventSink,
	) -> Result<(), BackendError> {
		let game = GameRef::Id(game_id(game)?);
		let build = build
			.map(|raw| {
				BuildId::parse(raw).map_err(|_| BackendError {
					code: Some("RF-LIB-004".to_owned()),
					message: format!("no such build: {raw}"),
					hint: hint_for("RF-LIB-004").map(str::to_owned),
					exit_code: reforge_core::exit_code_for("RF-LIB-004").unwrap_or(22),
					kind: ErrorKind::Failed,
				})
			})
			.transpose()?;
		self.run_job(|core| core.run(&game, build.as_ref()), sink)
			.map(drop)
	}

	fn report(&self, game: &str, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		let id = game_id(game)?;
		self.run_job(|core| core.report(&id), sink).map(drop)
	}
}
