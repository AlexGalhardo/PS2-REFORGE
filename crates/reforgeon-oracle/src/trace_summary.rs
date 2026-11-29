//! Metadata-only trace summary and its classifier (epic 015 D-8, D-9).
//!
//! The summary is a small JSON document that the engine fork writes at the end
//! of a bounded run (`trace-summary.json` in the run's build directory). It is
//! written by an untrusted game process, so it is parsed with hard caps and
//! holds numbers and closed names only: no free text, no memory contents.
//!
//! # Format
//!
//! ```json
//! {
//!   "schema": 1,
//!   "frames": 600,
//!   "wait": { "address": 1060896, "visits": 540 },
//!   "counters": { "sif_rpc_call": 9, "sif_rpc_done": 8 },
//!   "pending": [
//!     { "kind": "sif_rpc", "server_or_object": 7, "function": 3, "age_frames": 90 }
//!   ]
//! }
//! ```
//!
//! | Key | Rule |
//! | --- | --- |
//! | `schema` | required, must be `1` |
//! | `frames` | required, EE frames completed, 0 to 2^64-1 |
//! | `wait` | optional: `address` (0 to 2^32-1) and `visits` (0 to 2^64-1), both required inside |
//! | `counters` | optional object; each of the names in [`COUNTER_NAMES`] is optional, 0 to 2^64-1; an absent counter is "no data" |
//! | `pending` | optional list of at most [`MAX_PENDING`] records, each with `kind` (one of [`PENDING_KINDS`]), `server_or_object`, `function` and `age_frames` (all numbers, 0 to 2^64-1, all required) |
//!
//! The input is at most [`MAX_INPUT_BYTES`]. These are errors: a key that is
//! not listed, a duplicate key, a number that is negative, fractional or past
//! 64 bits, a string where a number is expected, trailing text, and more
//! records than the cap. The record list is cut off at the 33rd record while
//! it is read, so a hostile list is never collected whole. Error messages are
//! fixed texts: they never repeat anything from the input.
//!
//! # Classification (D-9, section 6.4 of the plan)
//!
//! [`classify`] is a pure function. "The wait" below is `wait.visits`, the
//! count of identical visits of the EE wait address, and a pending record is
//! "old" when its `age_frames` is at least that; without a `wait` no record is
//! old. A counter that is absent gives [`Verdict::NoData`] for every rule that
//! reads it. When neither the "supported" nor the "contradicted" column holds,
//! the verdict is also [`Verdict::NoData`]: the summary does not decide.
//!
//! | Hypothesis | Supported when | Contradicted when | Reason |
//! | --- | --- | --- | --- |
//! | H1 [`Hypothesis::SifRpc`] | `sif_rpc_call` > `sif_rpc_done`, and an old pending `sif_rpc` | `sif_rpc_call` = `sif_rpc_done`, and no pending `sif_rpc` | A call that was sent and not completed, and still waiting as long as the EE has waited, is the stuck operation. `sif_rpc_bind` is carried but changes no verdict |
//! | H2 [`Hypothesis::AsyncRead`] | `cdvd_read_request` > `cdvd_read_done`, and a pending `cdvd_read` | `cdvd_read_request` = `cdvd_read_done` | A read that was requested and never completed |
//! | H3 [`Hypothesis::IopObject`] | one complete pair has waits above signals, or alarms set above fired, and an old pending `iop_sema`, `iop_evflg` or `iop_alarm` | all three pairs are present and equal, and none of those kinds is pending | A kernel object that a thread waits on and nobody signals. A pair is complete when both of its counters are present |
//! | H4 [`Hypothesis::SoundStream`] | `spu2_dma_start` > `spu2_dma_done`, or `spu2_irq` = 0 while `spu2_dma_start` > 0 | `spu2_dma_done` = `spu2_dma_start` and `spu2_irq` > 0 | A sound DMA that never finished or never raised its interrupt |
//!
//! The result names the one supported hypothesis as `primary` only when
//! exactly one is supported; with two or more supported, `primary` is `None`
//! and `unclassified` is false. `unclassified` is true when none is supported.
//! A classification names an operation that never completed; it does not name
//! a cause.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;

use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::OracleError;

/// Largest input accepted, in bytes.
pub const MAX_INPUT_BYTES: usize = 64 * 1024;
/// Most pending records accepted.
pub const MAX_PENDING: usize = 32;
/// The only schema number accepted.
pub const SCHEMA: u32 = 1;
/// The closed set of counter names.
pub const COUNTER_NAMES: [&str; 16] = [
	"sif_rpc_bind",
	"sif_rpc_call",
	"sif_rpc_done",
	"cdvd_read_request",
	"cdvd_read_done",
	"iop_sema_wait",
	"iop_sema_signal",
	"iop_evflg_wait",
	"iop_evflg_set",
	"iop_alarm_set",
	"iop_alarm_fired",
	"spu2_dma_start",
	"spu2_dma_done",
	"spu2_irq",
	"ee_vblank_wait",
	"ee_vblank_signal",
];
/// The closed set of pending kinds.
pub const PENDING_KINDS: [&str; 6] = [
	"sif_rpc",
	"cdvd_read",
	"iop_sema",
	"iop_evflg",
	"iop_alarm",
	"spu2_dma",
];

/// The EE wait: an address and how many times it was visited unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wait {
	/// Address of the wait, in the 32-bit guest space.
	pub address: u32,
	/// Count of identical visits.
	pub visits: u64,
}

/// The named counters; an absent one is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
#[allow(missing_docs, reason = "one field per name of COUNTER_NAMES")]
pub struct Counters {
	pub sif_rpc_bind: Option<u64>,
	pub sif_rpc_call: Option<u64>,
	pub sif_rpc_done: Option<u64>,
	pub cdvd_read_request: Option<u64>,
	pub cdvd_read_done: Option<u64>,
	pub iop_sema_wait: Option<u64>,
	pub iop_sema_signal: Option<u64>,
	pub iop_evflg_wait: Option<u64>,
	pub iop_evflg_set: Option<u64>,
	pub iop_alarm_set: Option<u64>,
	pub iop_alarm_fired: Option<u64>,
	pub spu2_dma_start: Option<u64>,
	pub spu2_dma_done: Option<u64>,
	pub spu2_irq: Option<u64>,
	pub ee_vblank_wait: Option<u64>,
	pub ee_vblank_signal: Option<u64>,
}

/// What kind of request is pending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PendingKind {
	/// A SIF RPC call.
	SifRpc,
	/// An asynchronous disc read.
	CdvdRead,
	/// A semaphore wait.
	IopSema,
	/// An event flag wait.
	IopEvflg,
	/// An alarm.
	IopAlarm,
	/// A sound-processor DMA.
	Spu2Dma,
}

/// A request that was started and not completed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pending {
	/// Kind of request.
	pub kind: PendingKind,
	/// Server or object number.
	pub server_or_object: u64,
	/// Function number.
	pub function: u64,
	/// Age in EE frames.
	pub age_frames: u64,
}

/// A parsed trace summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceSummary {
	/// EE frames completed.
	pub frames: u64,
	/// The EE wait, when the summary has one.
	pub wait: Option<Wait>,
	/// The counters.
	pub counters: Counters,
	/// Requests started and not completed.
	pub pending: Vec<Pending>,
}

thread_local! {
	/// Set by the record reader when it stops at the cap. The reader's error
	/// text repeats keys of the input, so it cannot be used to tell this case.
	static PENDING_CAP_HIT: Cell<bool> = const { Cell::new(false) };
}

/// A value that must be written as a JSON object. The derived readers also
/// accept a list for a struct (field by field, in order); this wrapper turns
/// that into an error, so the format has one spelling only.
struct MapOnly<T>(T);

impl<T: Default> Default for MapOnly<T> {
	fn default() -> Self {
		Self(T::default())
	}
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for MapOnly<T> {
	fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		struct Object<T>(PhantomData<T>);

		impl<'de, T: Deserialize<'de>> Visitor<'de> for Object<T> {
			type Value = T;

			fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
				f.write_str("an object")
			}

			fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
				T::deserialize(de::value::MapAccessDeserializer::new(map))
			}
		}

		deserializer.deserialize_map(Object(PhantomData)).map(Self)
	}
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSummary {
	schema: u32,
	frames: u64,
	#[serde(default)]
	wait: Option<MapOnly<Wait>>,
	#[serde(default)]
	counters: MapOnly<Counters>,
	#[serde(default, deserialize_with = "bounded_pending")]
	pending: Vec<Pending>,
}

/// Reads the record list and stops at the first record past the cap, so the
/// list is never collected whole.
fn bounded_pending<'de, D>(deserializer: D) -> Result<Vec<Pending>, D::Error>
where
	D: Deserializer<'de>,
{
	struct Bounded;

	impl<'de> Visitor<'de> for Bounded {
		type Value = Vec<Pending>;

		fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
			f.write_str("a list of pending records")
		}

		fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
		where
			A: SeqAccess<'de>,
		{
			let mut out = Vec::new();
			while let Some(MapOnly(item)) = seq.next_element::<MapOnly<Pending>>()? {
				if out.len() >= MAX_PENDING {
					PENDING_CAP_HIT.with(|hit| hit.set(true));
					return Err(de::Error::custom("too many pending records"));
				}
				out.push(item);
			}
			Ok(out)
		}
	}

	deserializer.deserialize_seq(Bounded)
}

/// Turns a reader error into one with a fixed text: the reader's own text can
/// repeat a key or a value of the input.
fn read_error(error: &serde_json::Error) -> OracleError {
	if PENDING_CAP_HIT.with(Cell::get) {
		return OracleError::Limit("the trace summary has too many pending records".into());
	}
	if error.is_data() {
		OracleError::Source(
			"the trace summary has an unknown key, a value of the wrong type or a number out of range"
				.into(),
		)
	} else {
		OracleError::Source("the trace summary is not valid JSON".into())
	}
}

impl TraceSummary {
	/// Parses a summary.
	///
	/// # Errors
	///
	/// [`OracleError::Limit`] for input above [`MAX_INPUT_BYTES`], checked
	/// before any parsing, or for more than [`MAX_PENDING`] pending records.
	/// [`OracleError::Source`] for anything else that breaks the format; the
	/// message is fixed and holds no part of the input.
	pub fn parse(bytes: &[u8]) -> Result<Self, OracleError> {
		if bytes.len() > MAX_INPUT_BYTES {
			return Err(OracleError::Limit(
				"the trace summary is larger than the cap".into(),
			));
		}
		PENDING_CAP_HIT.with(|hit| hit.set(false));
		let MapOnly(raw): MapOnly<RawSummary> =
			serde_json::from_slice(bytes).map_err(|e| read_error(&e))?;
		if raw.schema != SCHEMA {
			return Err(OracleError::Source(
				"the trace summary has an unsupported schema".into(),
			));
		}
		Ok(Self {
			frames: raw.frames,
			wait: raw.wait.map(|MapOnly(wait)| wait),
			counters: raw.counters.0,
			pending: raw.pending,
		})
	}
}

/// The four hypotheses of the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hypothesis {
	/// H1: a SIF RPC completion.
	SifRpc,
	/// H2: an asynchronous read completion.
	AsyncRead,
	/// H3: an IOP kernel object never signalled.
	IopObject,
	/// H4: the sound stream callback never fires.
	SoundStream,
}

impl Hypothesis {
	/// The name used in the JSON of a classification.
	#[must_use]
	pub const fn name(self) -> &'static str {
		match self {
			Self::SifRpc => "sif_rpc",
			Self::AsyncRead => "async_read",
			Self::IopObject => "iop_object",
			Self::SoundStream => "sound_stream",
		}
	}
}

/// What the summary says about one hypothesis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
	/// The counters and pending records support it.
	Supported,
	/// They contradict it.
	Contradicted,
	/// They do not decide.
	NoData,
}

impl Verdict {
	/// The name used in the JSON of a classification.
	#[must_use]
	pub const fn name(self) -> &'static str {
		match self {
			Self::Supported => "supported",
			Self::Contradicted => "contradicted",
			Self::NoData => "no_data",
		}
	}
}

/// The result of [`classify`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classification {
	/// The one supported hypothesis, when there is exactly one.
	pub primary: Option<Hypothesis>,
	/// One verdict per hypothesis, in the order H1 to H4.
	pub verdicts: Vec<(Hypothesis, Verdict)>,
	/// No hypothesis is supported.
	pub unclassified: bool,
}

impl Classification {
	/// The classification as one line of JSON: the primary hypothesis or
	/// `null`, one verdict word per hypothesis, and whether it is
	/// unclassified. Closed words only.
	#[must_use]
	pub fn to_json(&self) -> String {
		let verdicts: BTreeMap<&str, &str> = self
			.verdicts
			.iter()
			.map(|(h, v)| (h.name(), v.name()))
			.collect();
		serde_json::json!({
			"primary": self.primary.map(Hypothesis::name),
			"verdicts": verdicts,
			"unclassified": self.unclassified,
		})
		.to_string()
	}
}

fn any_pending(summary: &TraceSummary, kinds: &[PendingKind]) -> bool {
	summary.pending.iter().any(|p| kinds.contains(&p.kind))
}

/// A pending record of one of `kinds` that is at least as old as the wait.
fn old_pending(summary: &TraceSummary, kinds: &[PendingKind]) -> bool {
	summary.wait.is_some_and(|wait| {
		summary
			.pending
			.iter()
			.any(|p| kinds.contains(&p.kind) && p.age_frames >= wait.visits)
	})
}

fn sif_rpc(s: &TraceSummary) -> Verdict {
	let (Some(call), Some(done)) = (s.counters.sif_rpc_call, s.counters.sif_rpc_done) else {
		return Verdict::NoData;
	};
	let kinds = [PendingKind::SifRpc];
	if call > done && old_pending(s, &kinds) {
		Verdict::Supported
	} else if call == done && !any_pending(s, &kinds) {
		Verdict::Contradicted
	} else {
		Verdict::NoData
	}
}

fn async_read(s: &TraceSummary) -> Verdict {
	let (Some(request), Some(done)) = (s.counters.cdvd_read_request, s.counters.cdvd_read_done)
	else {
		return Verdict::NoData;
	};
	if request > done && any_pending(s, &[PendingKind::CdvdRead]) {
		Verdict::Supported
	} else if request == done {
		Verdict::Contradicted
	} else {
		Verdict::NoData
	}
}

fn iop_object(s: &TraceSummary) -> Verdict {
	let c = &s.counters;
	let pairs: Vec<(u64, u64)> = [
		(c.iop_sema_wait, c.iop_sema_signal),
		(c.iop_evflg_wait, c.iop_evflg_set),
		(c.iop_alarm_set, c.iop_alarm_fired),
	]
	.into_iter()
	.filter_map(|(a, b)| a.zip(b))
	.collect();
	let kinds = [
		PendingKind::IopSema,
		PendingKind::IopEvflg,
		PendingKind::IopAlarm,
	];
	if pairs.iter().any(|(a, b)| a > b) && old_pending(s, &kinds) {
		Verdict::Supported
	} else if pairs.len() == 3 && pairs.iter().all(|(a, b)| a == b) && !any_pending(s, &kinds) {
		Verdict::Contradicted
	} else {
		Verdict::NoData
	}
}

fn sound_stream(s: &TraceSummary) -> Verdict {
	let Some(start) = s.counters.spu2_dma_start else {
		return Verdict::NoData;
	};
	let (done, irq) = (s.counters.spu2_dma_done, s.counters.spu2_irq);
	if done.is_some_and(|d| start > d) || (start > 0 && irq == Some(0)) {
		Verdict::Supported
	} else if done == Some(start) && irq.is_some_and(|i| i > 0) {
		Verdict::Contradicted
	} else {
		Verdict::NoData
	}
}

/// Classifies a summary: one verdict per hypothesis, in the order H1 to H4.
#[must_use]
pub fn classify(summary: &TraceSummary) -> Classification {
	let verdicts = vec![
		(Hypothesis::SifRpc, sif_rpc(summary)),
		(Hypothesis::AsyncRead, async_read(summary)),
		(Hypothesis::IopObject, iop_object(summary)),
		(Hypothesis::SoundStream, sound_stream(summary)),
	];
	let supported: Vec<Hypothesis> = verdicts
		.iter()
		.filter(|(_, v)| *v == Verdict::Supported)
		.map(|(h, _)| *h)
		.collect();
	Classification {
		primary: match supported.as_slice() {
			[only] => Some(*only),
			_ => None,
		},
		unclassified: supported.is_empty(),
		verdicts,
	}
}
