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

/// An image argument the core would only report as an I/O error: an empty path, or a directory.
/// Both are unreadable images (`RF-DISC-001`, exit 10); the core says "permission denied" for a
/// directory on Windows, which misleads.
fn check_image_arg(image: &str) -> Result<(), BackendError> {
	let message = if image.is_empty() {
		"the image path is empty"
	} else if std::fs::metadata(image).is_ok_and(|m| m.is_dir()) {
		"the image path is a directory, not an image file"
	} else {
		return Ok(());
	};
	Err(BackendError {
		code: Some("RF-DISC-001".to_owned()),
		message: message.to_owned(),
		hint: None,
		exit_code: reforge_core::exit_code_for("RF-DISC-001").unwrap_or(10),
		kind: ErrorKind::Failed,
	})
}

fn game_id(raw: &str) -> Result<GameId, BackendError> {
	raw.parse::<GameId>().map_err(|e| {
		BackendError::usage(format!("{e} (expected a GameId such as SLUS-21672)"), None)
	})
}

/// Forwards events and, right after `job.started`, adds one `job.log` warning (SDD-000 event
/// table) so that the stream still starts with `job.started` and the note carries its job id.
struct NoteSink<'a> {
	inner: &'a mut dyn EventSink,
	note: Option<String>,
}

impl EventSink for NoteSink<'_> {
	fn event(&mut self, event: &Value) {
		self.inner.event(event);
		if event["event"] == "job.started"
			&& let Some(message) = self.note.take()
		{
			let mut log = event.clone();
			log["event"] = Value::from("job.log");
			if let Some(map) = log.as_object_mut() {
				map.retain(|k, _| {
					matches!(
						k.as_str(),
						"event" | "schema_version" | "ts" | "job_id" | "game_id"
					)
				});
				map.insert("level".to_owned(), Value::from("warn"));
				map.insert("message".to_owned(), Value::from(message));
				map.insert("source".to_owned(), Value::from("reforge"));
			}
			self.inner.event(&log);
		}
	}
}

/// The application behind the command line.
pub struct CoreBackend {
	core: Core,
}

impl CoreBackend {
	/// Opens the data directory with the real engine resolution.
	///
	/// # Errors
	/// The core's error for an unusable data directory or an invalid `REFORGE_OFFLINE`. `offline` is
	/// the `--offline` flag only; the core reads the environment variable itself.
	pub fn open(data_dir: PathBuf, offline: bool) -> Result<Self, BackendError> {
		Core::open(CoreOptions { data_dir, offline })
			.map(|core| Self { core })
			.map_err(|e| convert(&e))
	}

	/// Like [`CoreBackend::open`] for `doctor`, which must report a data directory that exists
	/// but cannot be written (SDD-050 section 6.9) instead of failing with `RF-IO-006`.
	///
	/// # Errors
	/// As [`CoreBackend::open`], except for an unwritable directory that exists.
	pub fn open_for_doctor(data_dir: PathBuf, offline: bool) -> Result<Self, BackendError> {
		Core::open_for_doctor(CoreOptions { data_dir, offline })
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
	) -> Result<(), BackendError> {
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
			Ok(_) => Ok(()),
			Err(_) if terminal => Ok(()),
			Err(e) => Err(convert(&e)),
		}
	}

	fn run_job(
		&self,
		start: impl FnOnce(&Core) -> Result<JobHandle, CoreError>,
		sink: &mut dyn EventSink,
	) -> Result<(), BackendError> {
		// Subscribed before the job exists so `job.started` is not missed.
		let events = self.core.subscribe();
		let handle = start(&self.core).map_err(|e| convert(&e))?;
		Self::stream(handle, &events, sink)
	}

	/// SDD-050 section 4.3: an existing file is an image; otherwise a `GameId`-shaped argument is
	/// a game. The flag is true when both readings were possible and the file won.
	fn game_ref(arg: &str) -> (GameRef, bool) {
		match arg.parse::<GameId>() {
			Ok(_) if Path::new(arg).is_file() => (GameRef::Path(PathBuf::from(arg)), true),
			Ok(id) => (GameRef::Id(id), false),
			Err(_) => (GameRef::Path(PathBuf::from(arg)), false),
		}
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

	fn config_unset(
		&self,
		key: &str,
		game: Option<&GameId>,
	) -> Result<ConfigEntryView, BackendError> {
		self.core
			.settings()
			.unset(key, game)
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
		check_image_arg(image)?;
		self.run_job(|core| core.identify(Path::new(image)), sink)
	}

	fn analyze(&self, target: &str, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		let (game, ambiguous) = Self::game_ref(target);
		if matches!(game, GameRef::Path(_)) {
			check_image_arg(target)?;
		}
		let mut sink = NoteSink {
			inner: sink,
			note: ambiguous.then(|| {
				format!(
					"'{target}' is both a GameId and an existing file; using the file as an image (rename or move the file to name the game)"
				)
			}),
		};
		let sink = &mut sink;
		if let GameRef::Path(path) = &game
			&& let Err(e) = self.core.resolve_game(&game)
		{
			let noted = |mut err: BackendError| {
				if ambiguous {
					let note = format!(
						"'{target}' was read as the existing file of that name; move the file to use the GameId"
					);
					err.hint = Some(match err.hint.take() {
						Some(h) => format!("{note}. {h}"),
						None => note,
					});
				}
				err
			};
			if e.code() != Some("RF-LIB-001") {
				return Err(noted(convert(&e)));
			}
			self.admit(path).map_err(noted)?;
		}
		self.run_job(|core| core.analyze(&game), sink)
	}

	fn library_add(&self, image: &str, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		check_image_arg(image)?;
		self.run_job(|core| core.library_add(Path::new(image)), sink)
	}

	fn library_scan(&self, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		self.run_job(Core::scan_library, sink)
	}

	fn engine_prepare(&self, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		self.run_job(Core::engine_prepare, sink)
	}

	fn engine_verify(&self, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		self.run_job(Core::engine_verify, sink)
	}

	fn build(&self, game: &str, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		let game = GameRef::Id(game_id(game)?);
		self.run_job(|core| core.build(&game, None), sink)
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
	}

	fn report(&self, game: &str, sink: &mut dyn EventSink) -> Result<(), BackendError> {
		let id = game_id(game)?;
		self.run_job(|core| core.report(&id), sink)
	}
}
