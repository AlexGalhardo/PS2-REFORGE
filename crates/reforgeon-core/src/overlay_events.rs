//! The authenticated event channel of the in-game menu (EPIC-021, D-3, D-16, D-17 and D-18).
//!
//! The runtime reports on its standard output, one line per event: `@@reforge-overlay` at
//! column 0, one space and one JSON object that repeats the per-run token of the settings
//! snapshot. Everything else on the output is guest and engine text and changes nothing. This
//! module parses and validates a line; the byte, rate and log caps are the tap's
//! (`reforgeon_engine::OverlayTap`), and applying the changes is the coalescer's.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use reforgeon_disc::GameId;
use reforgeon_engine::LogStream;
use serde_json::{Map, Value};

use crate::core::Core;
use crate::error::{CoreError, ErrorCode, HasErrorCode};
use crate::runtime_settings::OverlayToken;
use crate::settings::{KeyOutcome, SettingsStore};

/// The reserved prefix of an event line. It is followed by one space and the JSON object.
pub const LINE_PREFIX: &str = reforgeon_engine::OVERLAY_PREFIX;
/// Most bytes of one event line, prefix included; a longer line is counted and not parsed.
pub const MAX_LINE_BYTES: usize = reforgeon_engine::OVERLAY_MAX_LINE_BYTES;
/// Most distinct keys the coalescer holds pending in one run.
pub const MAX_DISTINCT_KEYS: usize = 64;
/// Most prefixed lines parsed per second.
pub const MAX_LINES_PER_SECOND: u32 = reforgeon_engine::OVERLAY_MAX_LINES_PER_SECOND;
/// Time between two flushes of the coalescer, in milliseconds.
pub const FLUSH_INTERVAL_MS: u64 = 250;

/// Longest key, string value and list entry accepted from the runtime.
const MAX_TEXT: usize = 256;
/// Most entries of the capability lists.
const MAX_ENTRIES: usize = 64;

/// What the runtime reports it cannot do and what it can change live.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Capabilities {
	/// Keys the renderer cannot honour, with the values it refuses (a list) or `true`.
	pub unsupported: BTreeMap<String, Value>,
	/// Keys that take effect without a restart.
	pub live: Vec<String>,
}

/// A validated event line.
#[derive(Debug, Clone, PartialEq)]
pub enum OverlayEvent {
	/// A setting was changed in the menu; always for the game's own scope.
	SettingChanged {
		/// A registry key, not yet checked against the registry.
		key: String,
		/// A scalar JSON value, not yet checked against the key's type.
		value: Value,
	},
	/// What the renderer supports.
	Capabilities(Capabilities),
	/// The menu opened.
	Opened,
	/// The menu closed after the game was paused for `paused_ms`.
	Closed {
		/// Milliseconds the game stood still.
		paused_ms: u64,
	},
}

/// Why a line is not an event. None of these ever stops the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OverlayLineError {
	/// The line did not come from standard output.
	WrongStream,
	/// No prefix at column 0 followed by one space.
	NoPrefix,
	/// Longer than [`MAX_LINE_BYTES`].
	TooLong,
	/// The line held bytes that are not UTF-8.
	NotUtf8,
	/// Not one JSON object.
	InvalidJson,
	/// The object has no token, or not a text one.
	MissingToken,
	/// The token is not the one of this run.
	WrongToken,
	/// An `event` this version does not know.
	UnknownEvent,
	/// A field is missing, has the wrong type, or is out of bounds.
	BadField,
	/// The scope is not `game` (D-17).
	BadScope,
}

impl OverlayLineError {
	/// A short stable name, used in the end-of-run report.
	#[must_use]
	pub fn reason(self) -> &'static str {
		match self {
			Self::WrongStream => "wrong-stream",
			Self::NoPrefix => "no-prefix",
			Self::TooLong => "too-long",
			Self::NotUtf8 => "not-utf8",
			Self::InvalidJson => "invalid-json",
			Self::MissingToken => "missing-token",
			Self::WrongToken => "wrong-token",
			Self::UnknownEvent => "unknown-event",
			Self::BadField => "bad-field",
			Self::BadScope => "bad-scope",
		}
	}
}

impl std::fmt::Display for OverlayLineError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str(self.reason())
	}
}

impl std::error::Error for OverlayLineError {}

/// Parses one output line of the runtime.
///
/// Only a standard-output line that starts with [`LINE_PREFIX`] and a space, is at most
/// [`MAX_LINE_BYTES`] long, holds one JSON object and carries `token` equal to the run's token
/// (constant-time comparison) is an event. The token is checked before anything else of the
/// object is read. The line is text that the output reader already decoded, so a byte that was
/// not UTF-8 appears as U+FFFD and is refused. The function never panics.
///
/// # Errors
/// An [`OverlayLineError`] naming the first rule the line breaks.
pub fn parse_overlay_line(
	stream: LogStream,
	line: &str,
	token: &OverlayToken,
) -> Result<OverlayEvent, OverlayLineError> {
	if stream != LogStream::Stdout {
		return Err(OverlayLineError::WrongStream);
	}
	let body = line
		.strip_prefix(LINE_PREFIX)
		.and_then(|rest| rest.strip_prefix(' '))
		.ok_or(OverlayLineError::NoPrefix)?;
	if line.len() > MAX_LINE_BYTES {
		return Err(OverlayLineError::TooLong);
	}
	if line.contains('\u{fffd}') {
		return Err(OverlayLineError::NotUtf8);
	}
	let Ok(Value::Object(object)) = serde_json::from_str::<Value>(body) else {
		return Err(OverlayLineError::InvalidJson);
	};
	let supplied = object
		.get("token")
		.and_then(Value::as_str)
		.ok_or(OverlayLineError::MissingToken)?;
	if !token.matches(supplied) {
		return Err(OverlayLineError::WrongToken);
	}
	let name = object
		.get("event")
		.and_then(Value::as_str)
		.ok_or(OverlayLineError::BadField)?;
	match name {
		"overlay.setting_changed" => setting_changed(&object),
		"overlay.capabilities" => capabilities(&object),
		"overlay.opened" => Ok(OverlayEvent::Opened),
		"overlay.closed" => {
			let paused_ms = object
				.get("paused_ms")
				.and_then(Value::as_u64)
				.ok_or(OverlayLineError::BadField)?;
			Ok(OverlayEvent::Closed { paused_ms })
		}
		_ => Err(OverlayLineError::UnknownEvent),
	}
}

fn short_text(value: &Value) -> Option<&str> {
	value.as_str().filter(|s| s.len() <= MAX_TEXT)
}

fn setting_changed(object: &Map<String, Value>) -> Result<OverlayEvent, OverlayLineError> {
	if object.get("scope").and_then(Value::as_str) != Some("game") {
		return Err(OverlayLineError::BadScope);
	}
	let key = object
		.get("key")
		.and_then(short_text)
		.filter(|k| !k.is_empty())
		.ok_or(OverlayLineError::BadField)?;
	let value = object.get("value").ok_or(OverlayLineError::BadField)?;
	let scalar = match value {
		Value::Bool(_) | Value::Number(_) => true,
		Value::String(s) => s.len() <= MAX_TEXT,
		Value::Null | Value::Array(_) | Value::Object(_) => false,
	};
	if !scalar {
		return Err(OverlayLineError::BadField);
	}
	Ok(OverlayEvent::SettingChanged {
		key: key.to_owned(),
		value: value.clone(),
	})
}

fn capabilities(object: &Map<String, Value>) -> Result<OverlayEvent, OverlayLineError> {
	let mut caps = Capabilities::default();
	if let Some(unsupported) = object.get("unsupported") {
		let map = unsupported.as_object().ok_or(OverlayLineError::BadField)?;
		if map.len() > MAX_ENTRIES {
			return Err(OverlayLineError::BadField);
		}
		for (key, value) in map {
			let fine = match value {
				Value::Bool(_) => true,
				Value::Array(items) => {
					items.len() <= MAX_ENTRIES && items.iter().all(|i| short_text(i).is_some())
				}
				_ => false,
			};
			if key.len() > MAX_TEXT || !fine {
				return Err(OverlayLineError::BadField);
			}
			caps.unsupported.insert(key.clone(), value.clone());
		}
	}
	if let Some(live) = object.get("live") {
		let items = live.as_array().ok_or(OverlayLineError::BadField)?;
		if items.len() > MAX_ENTRIES {
			return Err(OverlayLineError::BadField);
		}
		for item in items {
			caps.live.push(
				short_text(item)
					.ok_or(OverlayLineError::BadField)?
					.to_owned(),
			);
		}
	}
	Ok(OverlayEvent::Capabilities(caps))
}

/// Runs the batch store on a thread of its own. The output of a run is read on the thread that
/// holds the game lock for the whole run, and the lock order puts the settings lock before the
/// game lock, so taking it there would be refused; a fresh thread holds no lock. The caller
/// waits for it, so a flush still takes no longer than the settings lock wait and the write.
fn store_on_a_clean_thread(
	settings: &SettingsStore,
	items: Vec<(String, Value)>,
	game: &GameId,
) -> Result<Vec<KeyOutcome>, CoreError> {
	let failed = |what: &str| CoreError::from_io(&std::io::Error::other(what.to_owned()), what);
	std::thread::scope(|scope| {
		std::thread::Builder::new()
			.name("overlay-settings".to_owned())
			.spawn_scoped(scope, || settings.set_game_values(items, game))
			.map_err(|_| failed("start the settings writer"))?
			.join()
			.map_err(|_| failed("the settings writer stopped"))?
	})
}

/// What [`Coalescer::push`] did with an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushResult {
	/// A new key is pending.
	Accepted,
	/// The key was already pending; its value was replaced by the newer one.
	Replaced,
	/// A new key while [`MAX_DISTINCT_KEYS`] others are pending: dropped and counted.
	DroppedKeyCap,
	/// Not a setting change; nothing is pending for it.
	NotASetting,
}

/// What one [`Coalescer::flush`] did, key by key. A failure never reaches the running game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlushReport {
	/// Keys that were stored.
	pub applied: Vec<String>,
	/// Keys that were not stored, with the reason name (see [`reject_reason`]).
	pub rejected: Vec<(String, &'static str)>,
	/// Set when the whole batch failed (the settings lock timed out, or a file could not be read
	/// or written): the reason name, and every pending key is in `rejected`.
	pub batch_failure: Option<&'static str>,
}

/// A short stable name for why a settings call failed, from its registered error code.
#[must_use]
pub fn reject_reason(error: &CoreError) -> &'static str {
	match error.code() {
		Some(c) if c == ErrorCode::CFG_UNKNOWN_KEY.as_str() => "unknown-key",
		Some(c) if c == ErrorCode::CFG_USAGE.as_str() => "global-key",
		Some(c) if c == ErrorCode::CFG_INVALID_VALUE.as_str() => "invalid-value",
		Some(c) if c == ErrorCode::LIB_CONFLICT.as_str() => "lock-timeout",
		Some(c) if c == ErrorCode::LIB_NOT_FOUND.as_str() => "unknown-game",
		_ => "io-error",
	}
}

/// One pending value per key, the last one received. It holds at most [`MAX_DISTINCT_KEYS`]
/// keys, each of at most a few hundred bytes, so its size has a fixed ceiling whatever the
/// runtime sends.
#[derive(Debug, Default)]
pub struct Coalescer {
	pending: BTreeMap<String, Value>,
}

impl Coalescer {
	/// An empty coalescer.
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// Remembers a setting change as the pending value of its key. A repeated key replaces the
	/// value and is never dropped; a new key past the cap is dropped.
	pub fn push(&mut self, event: OverlayEvent) -> PushResult {
		let OverlayEvent::SettingChanged { key, value } = event else {
			return PushResult::NotASetting;
		};
		if let Some(slot) = self.pending.get_mut(&key) {
			*slot = value;
			return PushResult::Replaced;
		}
		if self.pending.len() >= MAX_DISTINCT_KEYS {
			return PushResult::DroppedKeyCap;
		}
		self.pending.insert(key, value);
		PushResult::Accepted
	}

	/// Bytes the pending set holds: each key and its value as JSON text.
	#[must_use]
	pub fn pending_bytes(&self) -> usize {
		self.pending
			.iter()
			.map(|(k, v)| k.len() + v.to_string().len())
			.sum()
	}

	/// Number of keys pending.
	#[must_use]
	pub fn pending_keys(&self) -> usize {
		self.pending.len()
	}

	/// Stores the pending values in the game's `settings.toml` through the settings store
	/// (the registry decides what is valid) and empties the set. Never panics and never stops
	/// the run: a lock timeout or an I/O error drops the batch and is reported.
	pub fn flush(&mut self, core: &Core, game: &GameId) -> FlushReport {
		// The output thread of a run calls this, so the wait for the lock is short whatever the
		// core's own deadline is.
		let settings = core.settings().clone().with_lock_timeout(FLUSH_LOCK_WAIT);
		self.flush_with(&settings, game)
	}

	/// [`Coalescer::flush`] on a settings store, for callers that hold no `Core`.
	pub fn flush_with(&mut self, settings: &SettingsStore, game: &GameId) -> FlushReport {
		let pending = self.take();
		if pending.is_empty() {
			return FlushReport::default();
		}
		let keys: Vec<String> = pending.iter().map(|(k, _)| k.clone()).collect();
		match store_on_a_clean_thread(settings, pending, game) {
			Ok(outcomes) => report_of(outcomes),
			Err(e) => batch_failure(&keys, &e),
		}
	}

	/// Empties the pending set and returns it in key order.
	pub(crate) fn take(&mut self) -> Vec<(String, Value)> {
		std::mem::take(&mut self.pending).into_iter().collect()
	}
}

fn report_of(outcomes: Vec<KeyOutcome>) -> FlushReport {
	let mut report = FlushReport::default();
	for (key, outcome) in outcomes {
		match outcome {
			Ok(()) => report.applied.push(key),
			Err(e) => report.rejected.push((key, reject_reason(&e))),
		}
	}
	report
}

fn batch_failure(keys: &[String], error: &CoreError) -> FlushReport {
	let why = reject_reason(error);
	FlushReport {
		applied: Vec::new(),
		rejected: keys.iter().map(|k| (k.clone(), why)).collect(),
		batch_failure: Some(why),
	}
}

/// Stores a batch from a thread that holds no lock (the writer thread).
fn store_batch(
	settings: &SettingsStore,
	batch: Vec<(String, Value)>,
	game: &GameId,
) -> FlushReport {
	let keys: Vec<String> = batch.iter().map(|(k, _)| k.clone()).collect();
	match settings.set_game_values(batch, game) {
		Ok(outcomes) => report_of(outcomes),
		Err(e) => batch_failure(&keys, &e),
	}
}

/// How long a flush waits for the settings lock: short, because it runs on the thread that
/// drains the game's output, and a game must never block on a full pipe (D-18).
pub const FLUSH_LOCK_WAIT: Duration = Duration::from_millis(250);

/// How often `wait_idle` looks again at the writer thread when no notification came.
const WRITER_POLL: Duration = Duration::from_millis(50);

#[derive(Debug)]
struct HandlerState {
	coalescer: Coalescer,
	last_flush: Instant,
	reasons: BTreeMap<&'static str, u64>,
	paused_ms: u64,
	opened: u64,
	capabilities: Option<Capabilities>,
	writer: Option<Writer>,
}

impl HandlerState {
	fn count(&mut self, reason: &'static str, dropped: usize) {
		*self.reasons.entry(reason).or_default() += u64::try_from(dropped).unwrap_or(u64::MAX);
	}
}

/// What the writer thread has done, shared with the output thread.
#[derive(Debug, Default)]
struct WriterOut {
	/// A batch has been handed over and not yet finished.
	busy: bool,
	/// Keys stored since the output thread last asked (for `config.changed`).
	fresh: Vec<String>,
	/// Every key stored during the run.
	applied: BTreeSet<String>,
	/// Failures by reason.
	reasons: BTreeMap<&'static str, u64>,
}

type SharedOut = Arc<(Mutex<WriterOut>, Condvar)>;

/// The thread that writes the settings, so that the thread draining the game's output never
/// waits for a disk or a lock: a game that writes faster than it is read blocks on a full pipe
/// (D-18). One batch is in flight at most; changes that arrive meanwhile stay in the coalescer.
#[derive(Debug)]
struct Writer {
	batches: mpsc::SyncSender<Vec<(String, Value)>>,
	thread: thread::JoinHandle<()>,
}

fn lock_out(out: &SharedOut) -> MutexGuard<'_, WriterOut> {
	out.0.lock().unwrap_or_else(PoisonError::into_inner)
}

fn spawn_writer(settings: SettingsStore, game: GameId, out: SharedOut) -> Option<Writer> {
	let (batches, incoming) = mpsc::sync_channel::<Vec<(String, Value)>>(1);
	let thread = thread::Builder::new()
		.name("overlay-settings".to_owned())
		.spawn(move || {
			for batch in incoming {
				let report = store_batch(&settings, batch, &game);
				let mut shared = lock_out(&out);
				for (_, why) in &report.rejected {
					*shared.reasons.entry(why).or_default() += 1;
				}
				shared.applied.extend(report.applied.iter().cloned());
				shared.fresh.extend(report.applied);
				shared.busy = false;
				out.1.notify_all();
			}
		})
		.ok()?;
	Some(Writer { batches, thread })
}

/// What the handler did with one line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Handled {
	/// The line carried the run's token and was a well-formed event. It is then written
	/// nowhere, even when the event itself is later dropped (D-16); a false makes the tap log
	/// the line, redacted.
	pub accepted: bool,
	/// Keys a flush stored while handling this line (`config.changed`, D-20).
	pub changed: Vec<String>,
}

/// What the handler reports once at the end of the run (D-19).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OverlayReport {
	/// Everything dropped, counted by reason: the reasons of [`OverlayLineError::reason`] and of
	/// [`reject_reason`], plus `key-cap`, `rate` and `byte-cap` from the tap.
	pub reasons: BTreeMap<String, u64>,
	/// Keys stored during the run.
	pub applied: Vec<String>,
	/// Milliseconds the runtime says the game was paused by the menu.
	pub paused_ms: u64,
	/// Times the menu opened.
	pub opened: u64,
	/// The last capability report, when there was one.
	pub capabilities: Option<Capabilities>,
}

impl OverlayReport {
	/// Total of the dropped events and lines.
	#[must_use]
	pub fn dropped(&self) -> u64 {
		self.reasons.values().sum()
	}
}

/// Receives the lines of one run, checks them, coalesces the changes and hands them to a
/// writer thread that stores them in the game's settings. Shared by reference between the
/// output thread and the end of the run.
#[derive(Debug)]
pub struct OverlayHandler {
	secret: String,
	token: OverlayToken,
	game: GameId,
	settings: SettingsStore,
	out: SharedOut,
	state: Mutex<HandlerState>,
}

impl OverlayHandler {
	/// A handler for `game` and the run whose snapshot holds `token`.
	#[must_use]
	pub fn new(token: OverlayToken, game: GameId, settings: &SettingsStore) -> Self {
		Self {
			secret: token.hex(),
			token,
			game,
			settings: settings.clone().with_lock_timeout(FLUSH_LOCK_WAIT),
			out: Arc::new((Mutex::new(WriterOut::default()), Condvar::new())),
			state: Mutex::new(HandlerState {
				coalescer: Coalescer::new(),
				last_flush: Instant::now(),
				reasons: BTreeMap::new(),
				paused_ms: 0,
				opened: 0,
				capabilities: None,
				writer: None,
			}),
		}
	}

	/// The token in text, for the output filter that keeps it out of every log.
	#[must_use]
	pub fn secret(&self) -> &str {
		&self.secret
	}

	fn state(&self) -> MutexGuard<'_, HandlerState> {
		self.state.lock().unwrap_or_else(PoisonError::into_inner)
	}

	/// Hands the pending changes to the writer, unless it is still busy with the last batch, in
	/// which case they stay pending and go with the next flush. Never waits.
	fn flush(&self, state: &mut HandlerState, now: Instant) {
		state.last_flush = now;
		if state.coalescer.pending_keys() == 0 || lock_out(&self.out).busy {
			return;
		}
		if state.writer.is_none() {
			state.writer = spawn_writer(self.settings.clone(), self.game.clone(), self.out.clone());
		}
		let batch = state.coalescer.take();
		let keys = batch.len();
		let handed = match &state.writer {
			Some(writer) => {
				lock_out(&self.out).busy = true;
				writer.batches.try_send(batch).is_ok()
			}
			None => false,
		};
		if !handed {
			lock_out(&self.out).busy = false;
			state.count("io-error", keys);
		}
	}

	/// Keys the writer stored since the last call: what `config.changed` announces.
	#[must_use]
	pub fn drain_changed(&self) -> Vec<String> {
		std::mem::take(&mut lock_out(&self.out).fresh)
	}

	/// Waits until the writer has no batch in flight. For tests and for callers that must see what
	/// was handed over. There is no deadline: the writer's steps end (it waits [`FLUSH_LOCK_WAIT`]
	/// for the settings lock at most, then does file I/O, which can take seconds on a loaded disk),
	/// and a deadline that passed while it still worked made the caller read too early and take a
	/// batch that was stored a moment later for one that was lost (BUG-015). A writer that has
	/// ended without clearing the flag counts as idle, so this never waits for a thread that is gone.
	pub fn wait_idle(&self) {
		let (_, ready) = &*self.out;
		loop {
			{
				let out = lock_out(&self.out);
				if !out.busy {
					return;
				}
				// The guard is dropped before the writer is looked at: the state lock comes first
				// in `flush`, so it is never taken while this one is held.
				drop(
					ready
						.wait_timeout(out, WRITER_POLL)
						.unwrap_or_else(PoisonError::into_inner),
				);
			}
			if self
				.state()
				.writer
				.as_ref()
				.is_some_and(|writer| writer.thread.is_finished())
			{
				return;
			}
		}
	}

	/// Handles one standard-output line at time `now`. Never panics and never waits for the
	/// settings: the output thread only parses, coalesces and hands over.
	pub fn handle_line(&self, line: &str, now: Instant) -> Handled {
		let mut state = self.state();
		let event = match parse_overlay_line(LogStream::Stdout, line, &self.token) {
			Ok(event) => event,
			Err(why) => {
				*state.reasons.entry(why.reason()).or_default() += 1;
				return Handled {
					accepted: false,
					changed: self.drain_changed(),
				};
			}
		};
		let mut flush_now = false;
		match &event {
			OverlayEvent::Capabilities(caps) => state.capabilities = Some(caps.clone()),
			OverlayEvent::Opened => state.opened += 1,
			OverlayEvent::Closed { paused_ms } => {
				state.paused_ms = state.paused_ms.saturating_add(*paused_ms);
				flush_now = true;
			}
			OverlayEvent::SettingChanged { .. } => {}
		}
		if state.coalescer.push(event) == PushResult::DroppedKeyCap {
			*state.reasons.entry("key-cap").or_default() += 1;
		}
		let due = now.saturating_duration_since(state.last_flush)
			>= Duration::from_millis(FLUSH_INTERVAL_MS);
		if flush_now || due {
			self.flush(&mut state, now);
		}
		Handled {
			accepted: true,
			changed: self.drain_changed(),
		}
	}

	/// Hands over what is pending when the interval has passed; the supervisor calls it while
	/// the output is quiet, so that the last change of a burst is stored without waiting for a
	/// line. Returns the keys stored since the last call.
	pub fn idle(&self, now: Instant) -> Vec<String> {
		let mut state = self.state();
		let due = now.saturating_duration_since(state.last_flush)
			>= Duration::from_millis(FLUSH_INTERVAL_MS);
		if due {
			self.flush(&mut state, now);
		}
		self.drain_changed()
	}

	/// The closing flush and the report of the run: hands what is left to the writer, however
	/// busy it is, and waits until it has ended. The game has ended by now, so waiting here
	/// blocks no output, and no change is lost to a deadline. `tap` adds the lines the tap
	/// dropped before they were parsed. Returns the report and the keys stored since the last call.
	pub fn finish(&self, tap: Option<&reforgeon_engine::TapStats>) -> (OverlayReport, Vec<String>) {
		let (writer, batch) = {
			let mut state = self.state();
			let batch = state.coalescer.take();
			if state.writer.is_none() && !batch.is_empty() {
				state.writer =
					spawn_writer(self.settings.clone(), self.game.clone(), self.out.clone());
			}
			(state.writer.take(), batch)
		};
		let mut lost = batch.len();
		if let Some(writer) = writer {
			if batch.is_empty() || writer.batches.send(batch).is_ok() {
				lost = 0;
			}
			// Dropping the sender ends the writer's loop, after the batches it was given.
			drop(writer.batches);
			if writer.thread.join().is_err() {
				lost = lost.max(1);
			}
			// The thread has ended. One that failed on its last batch left the flag set, and
			// `wait_idle` has no writer to look at any more.
			lock_out(&self.out).busy = false;
			self.out.1.notify_all();
		}
		if lost > 0 {
			self.state().count("io-error", lost);
		}
		let changed = self.drain_changed();
		let state = self.state();
		let written = lock_out(&self.out);
		let mut reasons: BTreeMap<String, u64> = BTreeMap::new();
		for (k, v) in state.reasons.iter().chain(written.reasons.iter()) {
			*reasons.entry((*k).to_owned()).or_default() += v;
		}
		if let Some(tap) = tap {
			for (name, count) in [
				("too-long", tap.oversized),
				("rate", tap.over_rate),
				("byte-cap", tap.over_byte_cap),
			] {
				if count > 0 {
					*reasons.entry(name.to_owned()).or_default() += count;
				}
			}
		}
		let report = OverlayReport {
			reasons,
			applied: written.applied.iter().cloned().collect(),
			paused_ms: state.paused_ms,
			opened: state.opened,
			capabilities: state.capabilities.clone(),
		};
		(report, changed)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn finish_keeps_the_last_change_when_the_writer_is_slow() {
		let dir = tempfile::tempdir().expect("tempdir");
		let core = Core::open(crate::CoreOptions {
			data_dir: dir.path().join("data"),
			offline: false,
		})
		.expect("open");
		let game = GameId::new("SLUS-21672").expect("id");
		let token = OverlayToken::from_hex(&"ab".repeat(16)).expect("token");
		let handler = OverlayHandler::new(token, game, core.settings());
		let (batches, incoming) = mpsc::sync_channel::<Vec<(String, Value)>>(1);
		let out = handler.out.clone();
		let thread = thread::spawn(move || {
			for batch in incoming {
				thread::sleep(FLUSH_LOCK_WAIT * 6);
				let mut shared = lock_out(&out);
				shared.applied.extend(batch.into_iter().map(|(k, _)| k));
				shared.busy = false;
				out.1.notify_all();
			}
		});
		batches
			.send(vec![("audio.volume".to_owned(), Value::from(10))])
			.expect("first batch");
		lock_out(&handler.out).busy = true;
		{
			let mut state = handler.state();
			state.writer = Some(Writer { batches, thread });
			state.coalescer.push(OverlayEvent::SettingChanged {
				key: "video.vsync".to_owned(),
				value: Value::Bool(false),
			});
		}
		let (report, _) = handler.finish(None);
		assert_eq!(report.applied, ["audio.volume", "video.vsync"]);
		assert_eq!(report.dropped(), 0);
	}

	/// A handler whose writer is a thread that waits for a signal, so that the test decides when
	/// a batch ends instead of the speed of the disk (BUG-015).
	fn gated() -> (OverlayHandler, mpsc::Sender<()>, tempfile::TempDir) {
		let dir = tempfile::tempdir().expect("tempdir");
		let core = Core::open(crate::CoreOptions {
			data_dir: dir.path().join("data"),
			offline: false,
		})
		.expect("open");
		let game = GameId::new("SLUS-21672").expect("id");
		let token = OverlayToken::from_hex(&"ab".repeat(16)).expect("token");
		let handler = OverlayHandler::new(token, game, core.settings());
		let (batches, incoming) = mpsc::sync_channel::<Vec<(String, Value)>>(1);
		let (unblock, wait_for) = mpsc::channel::<()>();
		let out = handler.out.clone();
		let thread = thread::spawn(move || {
			for batch in incoming {
				if wait_for.recv().is_err() {
					// Ends like a panic does: with the batch lost and the flag still set.
					return;
				}
				let mut shared = lock_out(&out);
				shared.fresh.extend(batch.into_iter().map(|(k, _)| k));
				shared.busy = false;
				out.1.notify_all();
			}
		});
		batches
			.send(vec![("audio.volume".to_owned(), Value::from(10))])
			.expect("batch");
		lock_out(&handler.out).busy = true;
		handler.state().writer = Some(Writer { batches, thread });
		(handler, unblock, dir)
	}

	#[test]
	fn wait_idle_does_not_return_while_the_writer_is_still_working() {
		let (handler, unblock, _dir) = gated();
		let handler = Arc::new(handler);
		let (returned, seen) = mpsc::channel::<Vec<String>>();
		let waiter = {
			let handler = Arc::clone(&handler);
			thread::spawn(move || {
				handler.wait_idle();
				let _ = returned.send(handler.drain_changed());
			})
		};
		// Longer than the deadline the wait used to have (`FLUSH_LOCK_WAIT` times four): a slow
		// disk is slower than that, and the wait gave up while the writer still worked.
		assert!(
			seen.recv_timeout(FLUSH_LOCK_WAIT * 6).is_err(),
			"wait_idle returned with the batch still in flight"
		);
		unblock.send(()).expect("release");
		let stored = seen.recv_timeout(Duration::from_secs(60)).expect("returns");
		assert_eq!(stored, ["audio.volume"], "what the writer stored is there");
		waiter.join().expect("waiter");
	}

	#[test]
	fn wait_idle_does_not_wait_for_a_writer_that_is_gone() {
		let (handler, unblock, _dir) = gated();
		// The writer ends without ever clearing the flag.
		drop(unblock);
		let handler = Arc::new(handler);
		let (returned, seen) = mpsc::channel::<()>();
		let waiter = {
			let handler = Arc::clone(&handler);
			thread::spawn(move || {
				handler.wait_idle();
				let _ = returned.send(());
			})
		};
		seen.recv_timeout(Duration::from_secs(60))
			.expect("a writer that is gone counts as idle");
		waiter.join().expect("waiter");
	}

	#[test]
	fn wait_idle_after_the_end_of_a_run_does_not_wait_for_a_writer_that_was_gone() {
		let (handler, unblock, _dir) = gated();
		drop(unblock);
		let _ = handler.finish(None);
		let (returned, seen) = mpsc::channel::<()>();
		thread::spawn(move || {
			handler.wait_idle();
			let _ = returned.send(());
		});
		seen.recv_timeout(Duration::from_secs(20))
			.expect("a run that has ended has nothing in flight");
	}
}
