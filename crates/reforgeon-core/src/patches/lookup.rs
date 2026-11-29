//! The online patch lookup rules: the gate, the provider interface, the disclosure and the
//! storage of candidates (EPIC-011 section 6.4). No network code lives here: a
//! [`PatchProvider`] is supplied by the caller, and this build has none.
//!
//! The gate, in this order: offline (`--offline`, `REFORGEON_OFFLINE`), then the global
//! `network.allow_patch_lookup` true AND an explicit per-game value true. The settings
//! resolver narrows only when a per-game value exists ("global on, game unset: on"), so the
//! gate reads both scopes and checks the source (open question Q-5); the resolver is not
//! changed.

use std::collections::HashSet;

use reforgeon_disc::GameId;
use serde::Serialize;
use serde_json::Value;

use super::index::{PatchIndex, PatchRecord, provider_id_is_valid};
use super::limits::{MAX_AUTHOR_CHARS, MAX_DESCRIPTION_CHARS};
use super::name::{collision_key, declared_crc, normalize_patch_name};
use super::store::{conflict, directory_has_name, game_lock};
use super::validate::{sha256_hex, validate_patch_bytes, validate_patch_text};
use super::{
	MAX_CANDIDATES, MAX_LOOKUP_BYTES, MAX_PATCH_BYTES, MAX_PATCHES_PER_GAME, MAX_STORED_BYTES,
	PatchesApi,
};
use crate::atomic::write_atomic;
use crate::error::{CoreError, ErrorCode};
use crate::layout::create_private_dir;
use crate::settings::Source;
use crate::time::utc_now;

const PATCH_LOOKUP_KEY: &str = "network.allow_patch_lookup";

/// What a lookup sends: exactly these two fields, nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LookupRequest {
	/// The game serial.
	pub serial: String,
	/// The executable CRC as eight hexadecimal digits.
	pub executable_crc: String,
}

/// The caps a provider shall stop fetching at; they are not part of the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookupLimits {
	/// Most candidates to return.
	pub max_candidates: usize,
	/// Most bytes to return in total.
	pub max_bytes: u64,
}

impl Default for LookupLimits {
	fn default() -> Self {
		Self {
			max_candidates: MAX_CANDIDATES,
			max_bytes: MAX_LOOKUP_BYTES,
		}
	}
}

/// Shown before any query: who receives which fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupDisclosure {
	/// Who receives the request.
	pub recipient: String,
	/// The names of the two fields that are sent.
	pub fields: [&'static str; 2],
}

impl LookupDisclosure {
	/// The disclosure of `provider`.
	#[must_use]
	pub fn of(provider: &dyn PatchProvider) -> Self {
		Self {
			recipient: provider.recipient().to_owned(),
			fields: ["serial", "executable_crc"],
		}
	}
}

/// A patch file offered by a provider, not yet validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
	/// File name.
	pub name: String,
	/// The file content.
	pub bytes: Vec<u8>,
	/// Plain-text description.
	pub description: String,
	/// Plain-text author.
	pub author: String,
}

/// Why a provider call failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProviderError {
	/// DNS, connection, timeout or HTTP error.
	Unreachable,
	/// The response could not be understood.
	BadResponse,
	/// The provider would have exceeded [`LookupLimits`].
	LimitExceeded,
	/// Certificate or TLS validation failed.
	Tls,
}

impl ProviderError {
	fn into_core(self) -> CoreError {
		match self {
			Self::Unreachable => {
				CoreError::library(ErrorCode::NET_FAILED, "the patch provider is unreachable")
			}
			Self::BadResponse => CoreError::library(
				ErrorCode::NET_FAILED,
				"the patch provider sent a response that cannot be used",
			),
			Self::LimitExceeded => CoreError::library(
				ErrorCode::NET_FAILED,
				"the patch provider answer exceeds the lookup limits",
			),
			Self::Tls => CoreError::library(
				ErrorCode::NET_TLS,
				"the patch provider certificate could not be validated",
			),
		}
	}
}

/// A source of patch candidates. No implementation exists in this build; the implementor
/// stops fetching at the limits.
pub trait PatchProvider {
	/// Stable id matching `^[a-z0-9][a-z0-9-]{0,31}$`; it becomes part of an origin.
	fn id(&self) -> &str;
	/// Who receives the request, as shown in the disclosure.
	fn recipient(&self) -> &str;
	/// Asks for candidates.
	///
	/// # Errors
	/// A [`ProviderError`].
	fn candidates(
		&self,
		request: &LookupRequest,
		limits: &LookupLimits,
	) -> Result<Vec<Candidate>, ProviderError>;
}

/// A candidate that was not stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedCandidate {
	/// The candidate's name when it is a valid one, otherwise `candidate-<n>`.
	pub name: String,
	/// The registered code of the refusal.
	pub code: &'static str,
}

/// What a lookup did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LookupOutcome {
	/// Canonical names of the candidates that were stored, disabled.
	pub stored: Vec<String>,
	/// The candidates that were refused.
	pub rejected: Vec<RejectedCandidate>,
}

fn net_disabled(detail: &str) -> CoreError {
	CoreError::library(
		ErrorCode::NET_DISABLED,
		"the operation needs the network but it is disabled",
	)
	.with_detail(detail)
}

impl PatchesApi<'_> {
	/// Checks that a patch lookup may reach a provider: offline mode first, then the global
	/// switch and an explicit per-game switch, both true.
	///
	/// # Errors
	/// `RF-LIB-001` for an unknown game; `RF-NET-001` with a detail that says which switch is
	/// closed.
	pub fn lookup_gate(&self, id: &GameId) -> Result<(), CoreError> {
		self.services.library.get(id)?;
		let settings = &self.services.settings;
		if settings.is_offline() {
			return Err(net_disabled(
				"offline mode is on (--offline or REFORGEON_OFFLINE)",
			));
		}
		let global = settings.get(PATCH_LOOKUP_KEY, None)?;
		if global.value != Value::Bool(true) {
			return Err(net_disabled("the global network.allow_patch_lookup is off"));
		}
		let game = settings.get(PATCH_LOOKUP_KEY, Some(id))?;
		if game.source != Source::Game || game.value != Value::Bool(true) {
			return Err(net_disabled(
				"network.allow_patch_lookup is not set to true for this game",
			));
		}
		Ok(())
	}

	/// Asks `provider` for candidate patches and stores the valid ones, disabled, with origin
	/// `lookup:<provider id>`. The gate runs first; the provider is called without the game
	/// lock; the storing phase takes the lock without waiting.
	///
	/// # Errors
	/// The gate's errors; `RF-CFG-002` for an `executable_crc` that is not eight hexadecimal
	/// digits; `RF-PATCH-004` for a provider id that breaks its pattern; `RF-NET-002` or
	/// `RF-NET-003` for a provider failure or an answer over the lookup limits; `RF-LIB-006`
	/// while the game is busy; `RF-PATCH-003` when a per-game limit would be exceeded (nothing
	/// is stored); `RF-LIB-003` for a corrupt index; `RF-IO-*`.
	pub fn lookup(
		&self,
		id: &GameId,
		provider: &dyn PatchProvider,
		executable_crc: &str,
	) -> Result<LookupOutcome, CoreError> {
		self.lookup_gate(id)?;
		if executable_crc.len() != 8 || !executable_crc.bytes().all(|b| b.is_ascii_hexdigit()) {
			return Err(CoreError::config(
				ErrorCode::CFG_INVALID_VALUE,
				"the executable checksum must be eight hexadecimal digits",
			));
		}
		let provider_id = provider.id();
		if !provider_id_is_valid(provider_id) {
			return Err(CoreError::library(
				ErrorCode::PATCH_NO_PROVIDER,
				"the patch provider has an invalid id",
			));
		}
		let request = LookupRequest {
			serial: id.as_str().to_owned(),
			executable_crc: executable_crc.to_ascii_lowercase(),
		};
		let limits = LookupLimits::default();
		let candidates = provider
			.candidates(&request, &limits)
			.map_err(ProviderError::into_core)?;
		let total: u64 = candidates.iter().map(|c| c.bytes.len() as u64).sum();
		if candidates.len() > limits.max_candidates || total > limits.max_bytes {
			return Err(ProviderError::LimitExceeded.into_core());
		}
		self.store_candidates(id, provider_id, candidates)
	}

	fn store_candidates(
		&self,
		id: &GameId,
		provider_id: &str,
		candidates: Vec<Candidate>,
	) -> Result<LookupOutcome, CoreError> {
		let _guard = game_lock(&self.locks(), id)?;
		self.services.library.get(id)?;
		let mut index = PatchIndex::load(&self.index_path(id))?;
		let disc_version = self.current_disc_version(id)?;
		let dir = self.services.layout.patches_dir(id);

		let mut taken: HashSet<String> = index
			.patches
			.iter()
			.map(|r| collision_key(&r.name))
			.collect();
		let mut outcome = LookupOutcome::default();
		let mut accepted: Vec<(String, Candidate)> = Vec::new();
		for (n, candidate) in candidates.into_iter().enumerate() {
			let label = format!("candidate-{}", n + 1);
			match validate_candidate(&candidate) {
				Err(()) => outcome.rejected.push(RejectedCandidate {
					name: label,
					code: ErrorCode::PATCH_REJECTED.as_str(),
				}),
				Ok(name) => {
					let key = collision_key(&name);
					let on_disk = directory_has_name(&dir, &key)?;
					if taken.contains(&key) || on_disk {
						outcome.rejected.push(RejectedCandidate {
							name,
							code: ErrorCode::PATCH_CONFLICT.as_str(),
						});
					} else {
						taken.insert(key);
						accepted.push((name, candidate));
					}
				}
			}
		}

		let new_bytes: u64 = accepted.iter().map(|(_, c)| c.bytes.len() as u64).sum();
		let stored: u64 = index.patches.iter().map(|r| r.size_bytes).sum();
		if index.patches.len() + accepted.len() > MAX_PATCHES_PER_GAME
			|| stored.saturating_add(new_bytes) > MAX_STORED_BYTES
		{
			return Err(conflict("the lookup would exceed a per-game limit"));
		}
		if accepted.is_empty() {
			return Ok(outcome);
		}

		create_private_dir(&dir).map_err(|e| CoreError::from_io(&e, "create patch directory"))?;
		for (name, candidate) in accepted {
			let target = self.patch_path(id, &name)?;
			write_atomic(&target, &candidate.bytes)?;
			index.patches.push(PatchRecord {
				declared_crc: declared_crc(&name),
				sha256: sha256_hex(&candidate.bytes),
				size_bytes: candidate.bytes.len() as u64,
				description: candidate.description,
				author: candidate.author,
				origin: format!("lookup:{provider_id}"),
				enabled: false,
				added_at: utc_now(),
				game_id: id.as_str().to_owned(),
				disc_version: disc_version.clone(),
				extra: crate::schema::Extra::new(),
				name: name.clone(),
			});
			outcome.stored.push(name);
		}
		index.save(&self.index_path(id))?;
		Ok(outcome)
	}
}

/// The canonical name of a candidate that passes every rule, or `()` for a refusal.
fn validate_candidate(candidate: &Candidate) -> Result<String, ()> {
	let name = normalize_patch_name(&candidate.name).map_err(|_| ())?;
	if candidate.bytes.len() as u64 > MAX_PATCH_BYTES {
		return Err(());
	}
	validate_patch_bytes(&candidate.bytes).map_err(|_| ())?;
	validate_patch_text(&candidate.description, MAX_DESCRIPTION_CHARS).map_err(|_| ())?;
	validate_patch_text(&candidate.author, MAX_AUTHOR_CHARS).map_err(|_| ())?;
	Ok(name)
}

#[cfg(test)]
mod tests {
	use std::fs;
	use std::sync::Mutex;
	use std::sync::atomic::{AtomicU32, Ordering};

	use super::*;
	use crate::HasErrorCode;
	use crate::patches::testkit::{Env, env, env_offline};

	struct Fake {
		id: String,
		calls: AtomicU32,
		seen: Mutex<Vec<LookupRequest>>,
		answer: Vec<Candidate>,
		fail: Option<ProviderError>,
	}

	impl Fake {
		fn new(answer: Vec<Candidate>) -> Self {
			Self {
				id: "fake-provider".to_owned(),
				calls: AtomicU32::new(0),
				seen: Mutex::new(Vec::new()),
				answer,
				fail: None,
			}
		}
	}

	impl PatchProvider for Fake {
		fn id(&self) -> &str {
			&self.id
		}
		fn recipient(&self) -> &'static str {
			"patches.example.invalid"
		}
		fn candidates(
			&self,
			request: &LookupRequest,
			_limits: &LookupLimits,
		) -> Result<Vec<Candidate>, ProviderError> {
			self.calls.fetch_add(1, Ordering::SeqCst);
			self.seen.lock().expect("lock").push(request.clone());
			match self.fail {
				Some(e) => Err(e),
				None => Ok(self.answer.clone()),
			}
		}
	}

	fn candidate(name: &str, bytes: &[u8]) -> Candidate {
		Candidate {
			name: name.to_owned(),
			bytes: bytes.to_vec(),
			description: "synthetic candidate".to_owned(),
			author: "someone".to_owned(),
		}
	}

	fn set(env: &Env, global: Option<&str>, game: Option<&str>) {
		let s = env.core.settings();
		if let Some(v) = global {
			s.set(PATCH_LOOKUP_KEY, v, None).expect("global");
		}
		if let Some(v) = game {
			s.set(PATCH_LOOKUP_KEY, v, Some(&env.id)).expect("game");
		}
	}

	fn code<T>(r: Result<T, CoreError>) -> Option<&'static str> {
		r.err().and_then(|e| e.code())
	}

	const CRC: &str = "ABCDEF12";

	#[test]
	fn only_both_switches_on_and_not_offline_reach_the_provider() {
		let cells: [(&str, Option<&str>, Option<&str>, bool); 6] = [
			("defaults", None, None, false),
			("global off, game off", Some("false"), Some("false"), false),
			("global on, game unset", Some("true"), None, false),
			("global on, game off", Some("true"), Some("false"), false),
			("global off, game on", Some("false"), Some("true"), false),
			("both on", Some("true"), Some("true"), true),
		];
		for (label, global, game, reaches) in cells {
			let env = env();
			set(&env, global, game);
			let fake = Fake::new(vec![]);
			let result = env.core.patches().lookup(&env.id, &fake, CRC);
			if reaches {
				assert!(result.is_ok(), "{label}");
				assert_eq!(fake.calls.load(Ordering::SeqCst), 1, "{label}");
			} else {
				assert_eq!(code(result), Some("RF-NET-001"), "{label}");
				assert_eq!(
					fake.calls.load(Ordering::SeqCst),
					0,
					"{label}: zero provider calls"
				);
			}
		}
	}

	#[test]
	fn offline_wins_even_with_both_switches_on() {
		let env = env_offline();
		let s = env.core.settings();
		// Offline forces the key off at resolution; the stored values do not matter.
		s.set(PATCH_LOOKUP_KEY, "true", None).expect("global");
		s.set(PATCH_LOOKUP_KEY, "true", Some(&env.id))
			.expect("game");
		let fake = Fake::new(vec![]);
		let e = env
			.core
			.patches()
			.lookup(&env.id, &fake, CRC)
			.expect_err("offline");
		assert_eq!(e.code(), Some("RF-NET-001"));
		assert_eq!(e.exit_code(), 50);
		assert!(e.detail().expect("detail").contains("offline"));
		assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
	}

	#[test]
	fn each_closed_switch_says_which() {
		let env = env();
		let patches = env.core.patches();
		let none = patches.lookup_gate(&env.id).expect_err("defaults");
		assert!(none.detail().expect("detail").contains("global"));
		set(&env, Some("true"), None);
		let game = patches.lookup_gate(&env.id).expect_err("game unset");
		assert!(game.detail().expect("detail").contains("this game"));
		set(&env, None, Some("true"));
		assert!(patches.lookup_gate(&env.id).is_ok());
	}

	#[test]
	fn the_request_has_exactly_the_serial_and_the_crc() {
		let env = env();
		set(&env, Some("true"), Some("true"));
		let fake = Fake::new(vec![]);
		env.core
			.patches()
			.lookup(&env.id, &fake, CRC)
			.expect("lookup");
		let seen = fake.seen.lock().expect("lock");
		assert_eq!(seen.len(), 1);
		assert_eq!(seen[0].serial, "SLUS-21672");
		assert_eq!(seen[0].executable_crc, "abcdef12");
		let json = serde_json::to_value(&seen[0]).expect("json");
		let mut keys: Vec<&str> = json
			.as_object()
			.expect("object")
			.keys()
			.map(String::as_str)
			.collect();
		keys.sort_unstable();
		assert_eq!(keys, ["executable_crc", "serial"]);
		let d = LookupDisclosure::of(&fake);
		assert_eq!(d.recipient, "patches.example.invalid");
		assert_eq!(d.fields, ["serial", "executable_crc"]);
	}

	#[test]
	fn a_bad_crc_or_provider_id_is_refused_before_any_call() {
		let env = env();
		set(&env, Some("true"), Some("true"));
		for crc in ["", "ABCDEF1", "ABCDEF123", "ABCDEFG1", "ABCDEF1\n"] {
			let fake = Fake::new(vec![]);
			assert_eq!(
				code(env.core.patches().lookup(&env.id, &fake, crc)),
				Some("RF-CFG-002"),
				"{crc:?}"
			);
			assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
		}
		for bad in ["", "Bad", "-a", "a b", "a".repeat(33).as_str()] {
			let mut fake = Fake::new(vec![]);
			bad.clone_into(&mut fake.id);
			assert_eq!(
				code(env.core.patches().lookup(&env.id, &fake, CRC)),
				Some("RF-PATCH-004"),
				"{bad:?}"
			);
			assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
		}
	}

	#[test]
	fn candidates_are_stored_disabled_with_their_origin() {
		let env = env();
		set(&env, Some("true"), Some("true"));
		let fake = Fake::new(vec![
			candidate("synthetic-a_ABCDEF12.pnach", b"one\n"),
			candidate("synthetic-b.PNACH", b"two\n"),
		]);
		let outcome = env
			.core
			.patches()
			.lookup(&env.id, &fake, CRC)
			.expect("lookup");
		assert_eq!(
			outcome.stored,
			["synthetic-a_ABCDEF12.pnach", "synthetic-b.pnach"]
		);
		let listing = env.core.patches().list(&env.id).expect("list");
		assert_eq!(listing.patches.len(), 2);
		for p in &listing.patches {
			assert!(!p.enabled);
			assert_eq!(p.origin, "lookup:fake-provider");
		}
		assert_eq!(listing.patches[0].declared_crc.as_deref(), Some("abcdef12"));
		assert_eq!(listing.patch_set_sha256, None);
	}

	#[test]
	fn an_invalid_candidate_is_rejected_alone() {
		let env = env();
		set(&env, Some("true"), Some("true"));
		let mut bidi = candidate("synthetic-c.pnach", b"three\n");
		bidi.description = "a\u{202e}b".to_owned();
		let fake = Fake::new(vec![
			candidate("synthetic-a.pnach", b"one\n"),
			candidate("../evil.pnach", b"two\n"),
			candidate("synthetic-b.pnach", b"bad\0byte\n"),
			bidi,
			candidate("synthetic-a.pnach", b"dup\n"),
			candidate("synthetic-d.pnach", b"four\n"),
		]);
		let outcome = env
			.core
			.patches()
			.lookup(&env.id, &fake, CRC)
			.expect("lookup");
		assert_eq!(outcome.stored, ["synthetic-a.pnach", "synthetic-d.pnach"]);
		let rejected: Vec<(&str, &str)> = outcome
			.rejected
			.iter()
			.map(|r| (r.name.as_str(), r.code))
			.collect();
		assert_eq!(
			rejected,
			[
				("candidate-2", "RF-PATCH-001"),
				("candidate-3", "RF-PATCH-001"),
				("candidate-4", "RF-PATCH-001"),
				("synthetic-a.pnach", "RF-PATCH-003"),
			]
		);
		let dir = env.core.layout().patches_dir(&env.id);
		assert_eq!(
			fs::read(dir.join("synthetic-a.pnach")).expect("read"),
			b"one\n"
		);
	}

	#[test]
	fn an_existing_file_or_record_makes_a_candidate_a_collision() {
		let env = env();
		set(&env, Some("true"), Some("true"));
		let dir = env.core.layout().patches_dir(&env.id);
		fs::create_dir_all(&dir).expect("dir");
		fs::write(dir.join("Synthetic-U.pnach"), b"mine\n").expect("file");
		let fake = Fake::new(vec![candidate("synthetic-u.pnach", b"theirs\n")]);
		let outcome = env
			.core
			.patches()
			.lookup(&env.id, &fake, CRC)
			.expect("lookup");
		assert_eq!(outcome.stored.len(), 0);
		assert_eq!(outcome.rejected[0].code, "RF-PATCH-003");
		assert_eq!(
			fs::read(dir.join("Synthetic-U.pnach")).expect("read"),
			b"mine\n"
		);
	}

	#[test]
	fn more_than_64_candidates_or_8_mib_are_refused_whole() {
		let env = env();
		set(&env, Some("true"), Some("true"));
		let many: Vec<Candidate> = (0..65)
			.map(|n| candidate(&format!("synthetic-{n:03}.pnach"), b"x\n"))
			.collect();
		let fake = Fake::new(many);
		assert_eq!(
			code(env.core.patches().lookup(&env.id, &fake, CRC)),
			Some("RF-NET-002")
		);
		let big: Vec<Candidate> = (0..9)
			.map(|n| {
				let mut line = "a".repeat(2047);
				line.push('\n');
				candidate(
					&format!("synthetic-{n:03}.pnach"),
					line.repeat(512).as_bytes(),
				)
			})
			.collect();
		let fake = Fake::new(big);
		assert_eq!(
			code(env.core.patches().lookup(&env.id, &fake, CRC)),
			Some("RF-NET-002")
		);
		assert_eq!(
			env.core
				.patches()
				.list(&env.id)
				.expect("list")
				.patches
				.len(),
			0
		);
	}

	#[test]
	fn a_per_game_limit_refuses_the_whole_batch() {
		let env = env();
		set(&env, Some("true"), Some("true"));
		let patches = env.core.patches();
		let path = patches.index_path(&env.id);
		let mut index = PatchIndex::empty();
		for n in 0..255 {
			index.patches.push(PatchRecord {
				name: format!("synthetic-n-{n:03}.pnach"),
				sha256: "a".repeat(64),
				size_bytes: 1,
				description: String::new(),
				author: String::new(),
				origin: "user".to_owned(),
				enabled: false,
				added_at: "t".to_owned(),
				game_id: env.id.as_str().to_owned(),
				disc_version: None,
				declared_crc: None,
				extra: crate::schema::Extra::new(),
			});
		}
		fs::create_dir_all(path.parent().expect("parent")).expect("dir");
		index.save(&path).expect("save");
		let fake = Fake::new(vec![
			candidate("synthetic-x.pnach", b"x\n"),
			candidate("synthetic-y.pnach", b"y\n"),
		]);
		assert_eq!(
			code(patches.lookup(&env.id, &fake, CRC)),
			Some("RF-PATCH-003")
		);
		let dir = env.core.layout().patches_dir(&env.id);
		assert!(!dir.join("synthetic-x.pnach").exists());
		assert_eq!(PatchIndex::load(&path).expect("index").patches.len(), 255);
	}

	#[test]
	fn a_provider_that_ignores_the_limits_is_still_capped() {
		let env = env();
		set(&env, Some("true"), Some("true"));
		// 64 valid candidates are fine; the cap is on what the core receives.
		let ok: Vec<Candidate> = (0..64)
			.map(|n| candidate(&format!("synthetic-{n:03}.pnach"), b"x\n"))
			.collect();
		let fake = Fake::new(ok);
		let outcome = env
			.core
			.patches()
			.lookup(&env.id, &fake, CRC)
			.expect("lookup");
		assert_eq!(outcome.stored.len(), 64);
	}

	#[test]
	fn provider_errors_map_to_net_codes() {
		let env = env();
		set(&env, Some("true"), Some("true"));
		for (error, expected) in [
			(ProviderError::Unreachable, "RF-NET-002"),
			(ProviderError::BadResponse, "RF-NET-002"),
			(ProviderError::LimitExceeded, "RF-NET-002"),
			(ProviderError::Tls, "RF-NET-003"),
		] {
			let mut fake = Fake::new(vec![]);
			fake.fail = Some(error);
			assert_eq!(
				code(env.core.patches().lookup(&env.id, &fake, CRC)),
				Some(expected),
				"{error:?}"
			);
		}
	}

	#[test]
	fn a_held_game_lock_after_the_provider_call_stores_nothing() {
		let env = env();
		set(&env, Some("true"), Some("true"));
		let fake = Fake::new(vec![candidate("synthetic-a.pnach", b"one\n")]);
		let _held = env
			.core
			.patches()
			.locks()
			.acquire(&crate::LockName::Game(env.id.clone()))
			.expect("lock");
		std::thread::scope(|scope| {
			let result = scope
				.spawn(|| env.core.patches().lookup(&env.id, &fake, CRC))
				.join()
				.expect("thread");
			assert_eq!(code(result), Some("RF-LIB-006"));
		});
		assert_eq!(
			fake.calls.load(Ordering::SeqCst),
			1,
			"the provider call runs without the lock"
		);
		assert!(
			!env.core
				.layout()
				.patches_dir(&env.id)
				.join("synthetic-a.pnach")
				.exists()
		);
	}
}
