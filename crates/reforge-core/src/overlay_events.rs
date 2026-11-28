//! The authenticated event channel of the in-game menu (EPIC-021, D-3, D-16, D-17 and D-18).
//!
//! The runtime reports on its standard output, one line per event: `@@reforge-overlay` at
//! column 0, one space and one JSON object that repeats the per-run token of the settings
//! snapshot. Everything else on the output is guest and engine text and changes nothing. This
//! module parses and validates a line; the byte, rate and log caps are the tap's
//! (`reforge_engine::OverlayTap`), and applying the changes is the coalescer's.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use reforge_disc::GameId;
use reforge_engine::LogStream;
use serde_json::{Map, Value};

use crate::core::Core;
use crate::error::{CoreError, ErrorCode, HasErrorCode};
use crate::runtime_settings::OverlayToken;
use crate::settings::{KeyOutcome, SettingsStore};

/// The reserved prefix of an event line. It is followed by one space and the JSON object.
pub const LINE_PREFIX: &str = reforge_engine::OVERLAY_PREFIX;
/// Most bytes of one event line, prefix included; a longer line is counted and not parsed.
pub const MAX_LINE_BYTES: usize = reforge_engine::OVERLAY_MAX_LINE_BYTES;
/// Most distinct keys the coalescer holds pending in one run.
pub const MAX_DISTINCT_KEYS: usize = 64;
/// Most prefixed lines parsed per second.
pub const MAX_LINES_PER_SECOND: u32 = reforge_engine::OVERLAY_MAX_LINES_PER_SECOND;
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
		let pending = std::mem::take(&mut self.pending);
		let mut report = FlushReport::default();
		if pending.is_empty() {
			return report;
		}
		let keys: Vec<String> = pending.keys().cloned().collect();
		match store_on_a_clean_thread(settings, pending.into_iter().collect(), game) {
			Ok(outcomes) => {
				for (key, outcome) in outcomes {
					match outcome {
						Ok(()) => report.applied.push(key),
						Err(e) => report.rejected.push((key, reject_reason(&e))),
					}
				}
			}
			Err(e) => {
				let why = reject_reason(&e);
				report.batch_failure = Some(why);
				report.rejected = keys.into_iter().map(|k| (k, why)).collect();
			}
		}
		report
	}
}

/// How long a flush waits for the settings lock: short, because it runs on the thread that
/// drains the game's output, and a game must never block on a full pipe (D-18).
pub const FLUSH_LOCK_WAIT: Duration = Duration::from_millis(250);

#[derive(Debug)]
struct HandlerState {
	coalescer: Coalescer,
	last_flush: Instant,
	reasons: BTreeMap<&'static str, u64>,
	applied: BTreeSet<String>,
	paused_ms: u64,
	opened: u64,
	capabilities: Option<Capabilities>,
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

/// Receives the lines of one run, checks them, coalesces the changes and stores them in the
/// game's settings. Shared by reference between the output thread and the end of the run.
#[derive(Debug)]
pub struct OverlayHandler {
	secret: String,
	token: OverlayToken,
	game: GameId,
	settings: SettingsStore,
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
			state: Mutex::new(HandlerState {
				coalescer: Coalescer::new(),
				last_flush: Instant::now(),
				reasons: BTreeMap::new(),
				applied: BTreeSet::new(),
				paused_ms: 0,
				opened: 0,
				capabilities: None,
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

	fn flush(&self, state: &mut HandlerState, now: Instant) -> Vec<String> {
		state.last_flush = now;
		let report = state.coalescer.flush_with(&self.settings, &self.game);
		for (_, why) in &report.rejected {
			*state.reasons.entry(why).or_default() += 1;
		}
		state.applied.extend(report.applied.iter().cloned());
		report.applied
	}

	/// Handles one standard-output line at time `now`. Never panics, never blocks longer than
	/// [`FLUSH_LOCK_WAIT`], and never reports a failure to the game.
	pub fn handle_line(&self, line: &str, now: Instant) -> Handled {
		let mut state = self.state();
		let event = match parse_overlay_line(LogStream::Stdout, line, &self.token) {
			Ok(event) => event,
			Err(why) => {
				*state.reasons.entry(why.reason()).or_default() += 1;
				return Handled::default();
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
		let changed = if flush_now || (due && state.coalescer.pending_keys() > 0) {
			self.flush(&mut state, now)
		} else {
			Vec::new()
		};
		Handled {
			accepted: true,
			changed,
		}
	}

	/// Flushes what is pending when the interval has passed; the supervisor calls it while the
	/// output is quiet, so that the last change of a burst is stored without waiting for a line.
	pub fn idle(&self, now: Instant) -> Vec<String> {
		let mut state = self.state();
		let due = now.saturating_duration_since(state.last_flush)
			>= Duration::from_millis(FLUSH_INTERVAL_MS);
		if due && state.coalescer.pending_keys() > 0 {
			self.flush(&mut state, now)
		} else {
			Vec::new()
		}
	}

	/// The closing flush and the report of the run. `tap` adds the lines the tap dropped before
	/// they were parsed. Safe to call more than once; the later report is the fuller one.
	pub fn finish(&self, tap: Option<&reforge_engine::TapStats>) -> (OverlayReport, Vec<String>) {
		let mut state = self.state();
		let changed = self.flush(&mut state, Instant::now());
		let mut reasons: BTreeMap<String, u64> = state
			.reasons
			.iter()
			.map(|(k, v)| ((*k).to_owned(), *v))
			.collect();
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
			applied: state.applied.iter().cloned().collect(),
			paused_ms: state.paused_ms,
			opened: state.opened,
			capabilities: state.capabilities.clone(),
		};
		(report, changed)
	}
}
