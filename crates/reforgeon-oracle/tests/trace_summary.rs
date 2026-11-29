//! Trace summary parser and classifier (epic 015 `TASK-277`, decisions D-8,
//! D-9 and section 6.4). Every summary is made up in this file.

#![expect(
	clippy::expect_used,
	reason = "test helpers outside #[test] functions fail the test by panicking"
)]

use proptest::prelude::*;
use reforgeon_oracle::trace_summary::{
	COUNTER_NAMES, Classification, Counters, Hypothesis, MAX_INPUT_BYTES, MAX_PENDING,
	PENDING_KINDS, Pending, PendingKind, TraceSummary, Verdict, classify,
};
use serde_json::{Value, json};

fn text(value: &Value) -> Vec<u8> {
	value.to_string().into_bytes()
}

fn base(counters: &Value, pending: &Value, wait: Option<(u32, u64)>) -> Value {
	let mut doc = json!({ "schema": 1, "frames": 600, "counters": counters, "pending": pending });
	if let Some((address, visits)) = wait {
		doc["wait"] = json!({ "address": address, "visits": visits });
	}
	doc
}

fn summary(counters: &Value, pending: &Value, wait: Option<(u32, u64)>) -> TraceSummary {
	TraceSummary::parse(&text(&base(counters, pending, wait))).expect("a valid summary")
}

fn verdict_of(classification: &Classification, which: Hypothesis) -> Verdict {
	classification
		.verdicts
		.iter()
		.find(|(h, _)| *h == which)
		.map(|(_, v)| *v)
		.expect("every hypothesis has a verdict")
}

fn pending(kind: &str, age: u64) -> Value {
	json!({ "kind": kind, "server_or_object": 7, "function": 3, "age_frames": age })
}

const WAIT: Option<(u32, u64)> = Some((0x0010_2030, 100));

// ---- parsing -----------------------------------------------------------

#[test]
fn a_full_summary_parses_into_its_fields() {
	let mut counters = serde_json::Map::new();
	for (i, name) in COUNTER_NAMES.iter().enumerate() {
		counters.insert((*name).to_owned(), json!(i as u64 + 1));
	}
	let doc = base(
		&Value::Object(counters),
		&json!([pending("sif_rpc", 90), pending("iop_alarm", 5)]),
		WAIT,
	);
	let parsed = TraceSummary::parse(&text(&doc)).expect("parses");
	assert_eq!(parsed.frames, 600);
	assert_eq!(
		parsed.wait.map(|w| (w.address, w.visits)),
		Some((0x0010_2030, 100))
	);
	assert_eq!(parsed.counters.sif_rpc_bind, Some(1));
	assert_eq!(parsed.counters.spu2_irq, Some(14));
	assert_eq!(parsed.counters.ee_vblank_signal, Some(16));
	assert_eq!(parsed.pending.len(), 2);
	assert_eq!(parsed.pending[0].kind, PendingKind::SifRpc);
	assert_eq!(parsed.pending[0].server_or_object, 7);
	assert_eq!(parsed.pending[0].function, 3);
	assert_eq!(parsed.pending[0].age_frames, 90);
	assert_eq!(parsed.pending[1].kind, PendingKind::IopAlarm);
}

#[test]
fn the_smallest_summary_has_no_wait_no_counters_and_nothing_pending() {
	let parsed = TraceSummary::parse(br#"{"schema":1,"frames":0}"#).expect("parses");
	assert_eq!(parsed.frames, 0);
	assert!(parsed.wait.is_none());
	assert_eq!(parsed.counters, Counters::default());
	assert_eq!(parsed.pending, Vec::<Pending>::new());
	assert_eq!(COUNTER_NAMES.len(), 16);
	assert_eq!(PENDING_KINDS.len(), 6);
}

#[test]
fn every_named_counter_and_kind_is_accepted_and_numbers_reach_64_bits() {
	for name in COUNTER_NAMES {
		let doc = json!({ "schema": 1, "frames": u64::MAX, "counters": { name: u64::MAX } });
		let parsed = TraceSummary::parse(&text(&doc)).expect(name);
		assert_eq!(parsed.frames, u64::MAX);
	}
	for kind in PENDING_KINDS {
		let doc = json!({ "schema": 1, "frames": 1, "pending": [pending(kind, u64::MAX)] });
		let parsed = TraceSummary::parse(&text(&doc)).expect(kind);
		assert_eq!(parsed.pending[0].age_frames, u64::MAX);
	}
}

#[test]
fn input_that_breaks_the_format_is_an_error() {
	let good = base(
		&json!({ "sif_rpc_call": 1 }),
		&json!([pending("sif_rpc", 1)]),
		WAIT,
	);
	let mut cases: Vec<(&str, Vec<u8>)> = Vec::new();
	let mut with = |name: &'static str, edit: &dyn Fn(&mut Value)| {
		let mut doc = good.clone();
		edit(&mut doc);
		cases.push((name, text(&doc)));
	};
	with("unknown top-level key", &|d| {
		d["note"] = json!(1);
	});
	with("unknown counter", &|d| {
		d["counters"]["sif_rpc_calls"] = json!(1);
	});
	with("unknown pending key", &|d| {
		d["pending"][0]["detail"] = json!(1);
	});
	with("unknown wait key", &|d| {
		d["wait"]["extra"] = json!(1);
	});
	with("unknown kind", &|d| {
		d["pending"][0]["kind"] = json!("memory");
	});
	with("schema 2", &|d| {
		d["schema"] = json!(2);
	});
	with("schema 0", &|d| {
		d["schema"] = json!(0);
	});
	with("no schema", &|d| {
		if let Some(o) = d.as_object_mut() {
			o.remove("schema");
		}
	});
	with("no frames", &|d| {
		if let Some(o) = d.as_object_mut() {
			o.remove("frames");
		}
	});
	with("string for a number", &|d| {
		d["counters"]["sif_rpc_call"] = json!("5");
	});
	with("string for frames", &|d| {
		d["frames"] = json!("600");
	});
	with("string for an age", &|d| {
		d["pending"][0]["age_frames"] = json!("1");
	});
	with("negative count", &|d| {
		d["counters"]["sif_rpc_call"] = json!(-1);
	});
	with("negative frames", &|d| {
		d["frames"] = json!(-5);
	});
	with("fraction", &|d| {
		d["counters"]["sif_rpc_call"] = json!(1.5);
	});
	with("exponent", &|d| {
		d["counters"]["sif_rpc_call"] = json!(1.0e3);
	});
	with("boolean", &|d| {
		d["counters"]["sif_rpc_call"] = json!(true);
	});
	with("array for a number", &|d| {
		d["counters"]["sif_rpc_call"] = json!([1]);
	});
	with("address past 32 bits", &|d| {
		d["wait"]["address"] = json!(1_u64 << 32);
	});
	with("counters is a list", &|d| {
		d["counters"] = json!([1, 2]);
	});
	with("pending is an object", &|d| {
		d["pending"] = json!({});
	});
	with("pending item is a number", &|d| {
		d["pending"] = json!([1]);
	});
	with("missing age", &|d| {
		if let Some(o) = d["pending"][0].as_object_mut() {
			o.remove("age_frames");
		}
	});
	with("wait without visits", &|d| {
		if let Some(o) = d["wait"].as_object_mut() {
			o.remove("visits");
		}
	});
	for (name, bytes) in cases {
		assert!(TraceSummary::parse(&bytes).is_err(), "{name} was accepted");
	}
}

#[test]
fn input_that_is_not_a_clean_document_is_an_error() {
	let mut cases: Vec<(&str, Vec<u8>)> = Vec::new();
	let big = "184467440737095516160";
	cases.push((
		"number past 64 bits",
		format!(r#"{{"schema":1,"frames":{big}}}"#).into_bytes(),
	));
	cases.push(("not json", b"frames=1".to_vec()));
	cases.push(("empty", Vec::new()));
	cases.push(("only spaces", b"   ".to_vec()));
	cases.push(("a list", b"[]".to_vec()));
	cases.push(("a number", b"1".to_vec()));
	cases.push(("a list that fills the fields in order", b"[1,0]".to_vec()));
	cases.push((
		"wait as a list",
		br#"{"schema":1,"frames":0,"wait":[1,2]}"#.to_vec(),
	));
	cases.push((
		"pending record as a list",
		br#"{"schema":1,"frames":0,"pending":[["sif_rpc",1,1,1]]}"#.to_vec(),
	));
	cases.push(("null", b"null".to_vec()));
	cases.push(("trailing text", br#"{"schema":1,"frames":0} x"#.to_vec()));
	cases.push((
		"two documents",
		br#"{"schema":1,"frames":0}{"schema":1,"frames":0}"#.to_vec(),
	));
	cases.push((
		"duplicate key",
		br#"{"schema":1,"frames":0,"frames":1}"#.to_vec(),
	));
	cases.push((
		"duplicate counter",
		br#"{"schema":1,"frames":0,"counters":{"spu2_irq":1,"spu2_irq":2}}"#.to_vec(),
	));
	cases.push(("invalid utf-8", vec![b'{', 0xFF, 0xFE, b'}']));
	cases.push((
		"byte order mark",
		[b"\xEF\xBB\xBF".as_slice(), br#"{"schema":1,"frames":0}"#].concat(),
	));
	cases.push(("cut short", br#"{"schema":1,"frames":"#.to_vec()));
	for (name, bytes) in cases {
		let result = TraceSummary::parse(&bytes);
		assert!(result.is_err(), "{name} was accepted");
	}
}

#[test]
fn the_size_cap_is_checked_before_parsing() {
	assert_eq!(MAX_INPUT_BYTES, 64 * 1024);
	let mut exact = br#"{"schema":1,"frames":0}"#.to_vec();
	exact.resize(MAX_INPUT_BYTES, b' ');
	assert!(TraceSummary::parse(&exact).is_ok());
	let mut over = exact;
	over.push(b' ');
	let error = TraceSummary::parse(&over).expect_err("65 KiB and one byte");
	assert_eq!(error.kind(), "limit");
	let huge = vec![b'['; 65 * 1024];
	assert_eq!(
		TraceSummary::parse(&huge).expect_err("65 KiB").kind(),
		"limit"
	);
}

#[test]
fn thirty_two_pending_records_are_the_most() {
	assert_eq!(MAX_PENDING, 32);
	let items: Vec<Value> = (0..32).map(|i| pending("cdvd_read", i)).collect();
	let ok = TraceSummary::parse(&text(
		&json!({ "schema": 1, "frames": 1, "pending": items }),
	))
	.expect("32 records");
	assert_eq!(ok.pending.len(), 32);
	let items: Vec<Value> = (0..33).map(|i| pending("cdvd_read", i)).collect();
	let error = TraceSummary::parse(&text(
		&json!({ "schema": 1, "frames": 1, "pending": items }),
	))
	.expect_err("33 records");
	assert_eq!(error.kind(), "limit");
}

#[test]
fn a_key_that_spells_the_limit_message_is_a_format_error_not_a_limit() {
	let error = TraceSummary::parse(br#"{"schema":1,"frames":1,"too many pending records":1}"#)
		.expect_err("unknown key");
	assert_eq!(error.kind(), "source");
	let error = TraceSummary::parse(
		br#"{"schema":1,"frames":1,"counters":{"too many pending records":1}}"#,
	)
	.expect_err("unknown counter");
	assert_eq!(error.kind(), "source");
}

#[test]
fn the_two_kinds_of_format_error_say_different_things() {
	let syntax = TraceSummary::parse(b"{\"schema\":1,").expect_err("cut off");
	assert!(syntax.to_string().contains("not valid JSON"), "{syntax}");
	let data = TraceSummary::parse(br#"{"schema":1,"frames":1,"nope":1}"#).expect_err("unknown");
	assert!(!data.to_string().contains("not valid JSON"), "{data}");
	assert!(data.to_string().contains("unknown key"), "{data}");
}

#[test]
fn a_flood_of_pending_records_is_stopped_at_the_cap_not_collected() {
	// 6000 small records fit in 64 KiB; the parser must give up at the 33rd.
	let record = r#"{"kind":"cdvd_read","server_or_object":1,"function":1,"age_frames":1},"#;
	let mut input = String::from(r#"{"schema":1,"frames":1,"pending":["#);
	while input.len() + record.len() < MAX_INPUT_BYTES - 200 {
		input.push_str(record);
	}
	input.push_str(r#"{"kind":"cdvd_read","server_or_object":1,"function":1,"age_frames":1}]}"#);
	assert!(input.len() <= MAX_INPUT_BYTES);
	assert_eq!(
		TraceSummary::parse(input.as_bytes())
			.expect_err("flood")
			.kind(),
		"limit"
	);
}

#[test]
fn deep_nesting_is_an_error_not_a_stack_overflow() {
	let mut deep = String::from(r#"{"schema":1,"frames":0,"counters":"#);
	deep.push_str(&"[".repeat(30_000));
	deep.push_str(&"]".repeat(30_000));
	deep.push('}');
	assert!(deep.len() <= MAX_INPUT_BYTES);
	assert!(TraceSummary::parse(deep.as_bytes()).is_err());
	let flat = "[".repeat(60_000);
	assert!(TraceSummary::parse(flat.as_bytes()).is_err());
}

#[test]
fn errors_never_echo_the_input() {
	let marks = [
		"SECRETKEY99",
		"SECRETVALUE77",
		"C:\\Users\\someone",
		"deadbeefcafe",
	];
	let cases: Vec<String> = vec![
		format!(r#"{{"schema":1,"frames":0,"{}":1}}"#, marks[0]),
		format!(r#"{{"schema":1,"frames":"{}"}}"#, marks[1]),
		format!(
			r#"{{"schema":1,"frames":0,"counters":{{"{}":1}}}}"#,
			marks[0]
		),
		format!(
			r#"{{"schema":1,"frames":0,"pending":[{{"kind":"{}","server_or_object":1,"function":1,"age_frames":1}}]}}"#,
			marks[2]
		),
		format!(r#"{{"schema":"{}"}}"#, marks[3]),
		format!("{}{}", marks[0], marks[1]),
		format!(
			r#"{{"schema":1,"frames":0,"wait":{{"address":"{}"}}}}"#,
			marks[2]
		),
	];
	for case in cases {
		let message = TraceSummary::parse(case.as_bytes())
			.expect_err("an error")
			.to_string();
		for mark in marks {
			assert!(!message.contains(mark), "message echoes input: {message}");
		}
		assert!(!message.contains("line "), "{message}");
	}
}

// ---- classification: one test per row of the table ----------------------

fn classified(counters: &Value, pending: &Value, wait: Option<(u32, u64)>) -> Classification {
	classify(&summary(counters, pending, wait))
}

#[test]
fn h1_sif_rpc_is_supported_when_calls_outnumber_completions_and_an_old_one_is_pending() {
	let c = classified(
		&json!({ "sif_rpc_bind": 2, "sif_rpc_call": 9, "sif_rpc_done": 8 }),
		&json!([pending("sif_rpc", 150)]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::SifRpc), Verdict::Supported);
	assert_eq!(c.primary, Some(Hypothesis::SifRpc));
	assert!(!c.unclassified);
	// The age equal to the wait counts as "at least".
	let c = classified(
		&json!({ "sif_rpc_call": 9, "sif_rpc_done": 8 }),
		&json!([pending("sif_rpc", 100)]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::SifRpc), Verdict::Supported);
}

#[test]
fn h1_sif_rpc_is_contradicted_when_calls_equal_completions_and_nothing_is_pending() {
	let c = classified(
		&json!({ "sif_rpc_bind": 2, "sif_rpc_call": 8, "sif_rpc_done": 8 }),
		&json!([pending("cdvd_read", 500)]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::SifRpc), Verdict::Contradicted);
	// A pending call of that kind keeps the equal counters from contradicting it.
	let c = classified(
		&json!({ "sif_rpc_call": 8, "sif_rpc_done": 8 }),
		&json!([pending("sif_rpc", 500)]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::SifRpc), Verdict::NoData);
}

#[test]
fn h1_sif_rpc_has_no_data_when_a_counter_is_missing_or_the_pending_call_is_young() {
	let c = classified(&json!({ "sif_rpc_call": 9 }), &json!([]), WAIT);
	assert_eq!(verdict_of(&c, Hypothesis::SifRpc), Verdict::NoData);
	let c = classified(&json!({ "sif_rpc_done": 9 }), &json!([]), WAIT);
	assert_eq!(verdict_of(&c, Hypothesis::SifRpc), Verdict::NoData);
	let c = classified(
		&json!({ "sif_rpc_call": 9, "sif_rpc_done": 8 }),
		&json!([pending("sif_rpc", 99)]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::SifRpc), Verdict::NoData);
	let c = classified(
		&json!({ "sif_rpc_call": 9, "sif_rpc_done": 8 }),
		&json!([pending("sif_rpc", 5000)]),
		None,
	);
	assert_eq!(verdict_of(&c, Hypothesis::SifRpc), Verdict::NoData);
	let c = classified(
		&json!({ "sif_rpc_call": 3, "sif_rpc_done": 9 }),
		&json!([]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::SifRpc), Verdict::NoData);
}

#[test]
fn h2_async_read_follows_requests_against_completions() {
	let c = classified(
		&json!({ "cdvd_read_request": 5, "cdvd_read_done": 4 }),
		&json!([pending("cdvd_read", 1)]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::AsyncRead), Verdict::Supported);
	assert_eq!(c.primary, Some(Hypothesis::AsyncRead));
	let c = classified(
		&json!({ "cdvd_read_request": 5, "cdvd_read_done": 5 }),
		&json!([]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::AsyncRead), Verdict::Contradicted);
	let c = classified(
		&json!({ "cdvd_read_request": 5, "cdvd_read_done": 4 }),
		&json!([]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::AsyncRead), Verdict::NoData);
	let c = classified(
		&json!({ "cdvd_read_request": 5 }),
		&json!([pending("cdvd_read", 1)]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::AsyncRead), Verdict::NoData);
	let c = classified(&json!({}), &json!([]), None);
	assert_eq!(verdict_of(&c, Hypothesis::AsyncRead), Verdict::NoData);
}

#[test]
fn h3_iop_object_is_supported_by_an_old_pending_item_and_a_surplus_of_waits() {
	for (counters, kind) in [
		(
			json!({ "iop_sema_wait": 4, "iop_sema_signal": 3 }),
			"iop_sema",
		),
		(
			json!({ "iop_evflg_wait": 4, "iop_evflg_set": 3 }),
			"iop_evflg",
		),
		(
			json!({ "iop_alarm_set": 4, "iop_alarm_fired": 3 }),
			"iop_alarm",
		),
	] {
		let c = classified(&counters, &json!([pending(kind, 200)]), WAIT);
		assert_eq!(
			verdict_of(&c, Hypothesis::IopObject),
			Verdict::Supported,
			"{kind}"
		);
		assert_eq!(c.primary, Some(Hypothesis::IopObject));
		// Too young, or of another kind: not supported.
		let young = classified(&counters, &json!([pending(kind, 10)]), WAIT);
		assert_eq!(
			verdict_of(&young, Hypothesis::IopObject),
			Verdict::NoData,
			"{kind}"
		);
		let other = classified(&counters, &json!([pending("sif_rpc", 900)]), WAIT);
		assert_eq!(
			verdict_of(&other, Hypothesis::IopObject),
			Verdict::NoData,
			"{kind}"
		);
	}
}

#[test]
fn h3_iop_object_is_contradicted_when_every_pair_is_balanced_and_nothing_of_that_kind_pends() {
	let balanced = json!({
		"iop_sema_wait": 4, "iop_sema_signal": 4,
		"iop_evflg_wait": 2, "iop_evflg_set": 2,
		"iop_alarm_set": 1, "iop_alarm_fired": 1,
	});
	let c = classified(&balanced, &json!([pending("cdvd_read", 900)]), WAIT);
	assert_eq!(verdict_of(&c, Hypothesis::IopObject), Verdict::Contradicted);
	let c = classified(&balanced, &json!([pending("iop_sema", 900)]), WAIT);
	assert_eq!(verdict_of(&c, Hypothesis::IopObject), Verdict::NoData);
	// A pair that is missing keeps the verdict from being a contradiction.
	let c = classified(
		&json!({ "iop_sema_wait": 4, "iop_sema_signal": 4, "iop_evflg_wait": 2, "iop_evflg_set": 2 }),
		&json!([]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::IopObject), Verdict::NoData);
}

#[test]
fn h3_iop_object_has_no_data_without_a_complete_pair() {
	let c = classified(
		&json!({ "iop_sema_wait": 4 }),
		&json!([pending("iop_sema", 900)]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::IopObject), Verdict::NoData);
	let c = classified(&json!({}), &json!([]), None);
	assert_eq!(verdict_of(&c, Hypothesis::IopObject), Verdict::NoData);
}

#[test]
fn h4_sound_stream_is_supported_by_unfinished_dma_or_no_interrupt_after_a_start() {
	let c = classified(
		&json!({ "spu2_dma_start": 6, "spu2_dma_done": 5, "spu2_irq": 5 }),
		&json!([]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::SoundStream), Verdict::Supported);
	assert_eq!(c.primary, Some(Hypothesis::SoundStream));
	let c = classified(
		&json!({ "spu2_dma_start": 6, "spu2_dma_done": 6, "spu2_irq": 0 }),
		&json!([]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::SoundStream), Verdict::Supported);
	let c = classified(
		&json!({ "spu2_dma_start": 6, "spu2_irq": 0 }),
		&json!([]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::SoundStream), Verdict::Supported);
}

#[test]
fn h4_no_dma_start_is_no_data_even_with_no_interrupts() {
	for counters in [
		json!({ "spu2_dma_start": 0, "spu2_irq": 0 }),
		json!({ "spu2_dma_start": 0, "spu2_dma_done": 0, "spu2_irq": 0 }),
	] {
		let c = classified(&counters, &json!([]), WAIT);
		assert_eq!(verdict_of(&c, Hypothesis::SoundStream), Verdict::NoData);
	}
}

#[test]
fn h4_sound_stream_is_contradicted_when_dma_finished_and_interrupts_were_counted() {
	let c = classified(
		&json!({ "spu2_dma_start": 6, "spu2_dma_done": 6, "spu2_irq": 12 }),
		&json!([]),
		WAIT,
	);
	assert_eq!(
		verdict_of(&c, Hypothesis::SoundStream),
		Verdict::Contradicted
	);
	let c = classified(
		&json!({ "spu2_dma_start": 6, "spu2_dma_done": 6 }),
		&json!([]),
		WAIT,
	);
	assert_eq!(verdict_of(&c, Hypothesis::SoundStream), Verdict::NoData);
	let c = classified(&json!({ "spu2_irq": 3 }), &json!([]), WAIT);
	assert_eq!(verdict_of(&c, Hypothesis::SoundStream), Verdict::NoData);
	let c = classified(&json!({}), &json!([]), None);
	assert_eq!(verdict_of(&c, Hypothesis::SoundStream), Verdict::NoData);
}

#[test]
fn the_primary_is_set_only_when_exactly_one_hypothesis_is_supported() {
	let none = classified(
		&json!({ "sif_rpc_call": 1, "sif_rpc_done": 1 }),
		&json!([]),
		WAIT,
	);
	assert_eq!(none.primary, None);
	assert!(none.unclassified, "nothing is supported");
	let empty = classified(&json!({}), &json!([]), None);
	assert_eq!(empty.primary, None);
	assert!(empty.unclassified);
	let two = classified(
		&json!({
			"cdvd_read_request": 5, "cdvd_read_done": 4,
			"spu2_dma_start": 6, "spu2_dma_done": 5,
		}),
		&json!([pending("cdvd_read", 1)]),
		WAIT,
	);
	assert_eq!(verdict_of(&two, Hypothesis::AsyncRead), Verdict::Supported);
	assert_eq!(
		verdict_of(&two, Hypothesis::SoundStream),
		Verdict::Supported
	);
	assert_eq!(
		two.primary, None,
		"two supported hypotheses name no primary"
	);
	assert!(!two.unclassified, "something is supported");
}

#[test]
fn there_is_always_one_verdict_per_hypothesis_in_the_order_of_the_plan() {
	let order = [
		Hypothesis::SifRpc,
		Hypothesis::AsyncRead,
		Hypothesis::IopObject,
		Hypothesis::SoundStream,
	];
	for doc in [
		json!({ "schema": 1, "frames": 0 }),
		base(
			&json!({ "spu2_irq": 0, "spu2_dma_start": 1 }),
			&json!([]),
			WAIT,
		),
	] {
		let c = classify(&TraceSummary::parse(&text(&doc)).expect("parses"));
		let seen: Vec<Hypothesis> = c.verdicts.iter().map(|(h, _)| *h).collect();
		assert_eq!(seen, order);
	}
}

// ---- privacy of the output ----------------------------------------------

/// Words the serialised classification may hold.
const VOCABULARY: [&str; 13] = [
	"primary",
	"verdicts",
	"unclassified",
	"sif_rpc",
	"async_read",
	"iop_object",
	"sound_stream",
	"supported",
	"contradicted",
	"no_data",
	"true",
	"false",
	"null",
];

fn walk(value: &Value, depth: usize) {
	assert!(depth < 6, "nests too deeply");
	match value {
		Value::Array(items) => {
			assert!(items.len() <= 8, "array too long");
			let small = !items.is_empty()
				&& items
					.iter()
					.all(|i| i.as_u64().is_some_and(|n| u8::try_from(n).is_ok()));
			assert!(!small, "looks like a byte array");
			for item in items {
				walk(item, depth + 1);
			}
		}
		Value::Object(map) => {
			for v in map.values() {
				walk(v, depth + 1);
			}
		}
		Value::Number(_) => assert!(!value.is_number(), "a number in the classification"),
		_ => {}
	}
}

/// The scan of decision D-15 for the one output of this module: no byte
/// array, no run of 8 hexadecimal digits, no instruction-shaped text, no path,
/// no character outside printable ASCII, and every word from a closed list.
fn assert_metadata_only(json: &str) {
	assert!(
		json.chars().all(|c| (' '..='~').contains(&c)),
		"unprintable: {json}"
	);
	let mut run = 0;
	for c in json.chars() {
		run = if c.is_ascii_hexdigit() { run + 1 } else { 0 };
		assert!(run < 8, "a run of 8 hexadecimal digits in {json}");
	}
	assert!(!json.contains(['\\', '/']), "a path separator in {json}");
	let value: Value = serde_json::from_str(json).expect("valid JSON");
	walk(&value, 0);
	for word in json
		.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
		.filter(|w| !w.is_empty())
	{
		assert!(
			VOCABULARY.contains(&word),
			"word {word} is not in the closed list: {json}"
		);
	}
}

#[test]
fn a_serialised_classification_passes_the_privacy_scan() {
	let docs = [
		base(&json!({}), &json!([]), None),
		base(
			&json!({ "sif_rpc_call": 9, "sif_rpc_done": 8, "cdvd_read_request": 3, "cdvd_read_done": 3 }),
			&json!([pending("sif_rpc", 150)]),
			WAIT,
		),
		base(
			&json!({ "spu2_dma_start": 2, "spu2_irq": 0 }),
			&json!([]),
			WAIT,
		),
	];
	for doc in docs {
		let c = classify(&TraceSummary::parse(&text(&doc)).expect("parses"));
		let json = c.to_json();
		assert_metadata_only(&json);
		let value: Value = serde_json::from_str(&json).expect("valid JSON");
		let keys: Vec<&str> = value
			.as_object()
			.expect("an object")
			.keys()
			.map(String::as_str)
			.collect();
		assert_eq!(keys.len(), 3, "{keys:?}");
		assert_eq!(
			value["verdicts"].as_object().map(serde_json::Map::len),
			Some(4)
		);
	}
}

#[test]
fn the_json_of_a_classification_names_hypotheses_and_verdicts_in_words() {
	let c = classified(
		&json!({ "cdvd_read_request": 5, "cdvd_read_done": 4 }),
		&json!([pending("cdvd_read", 1)]),
		WAIT,
	);
	let value: Value = serde_json::from_str(&c.to_json()).expect("valid JSON");
	assert_eq!(value["primary"], json!("async_read"));
	assert_eq!(value["unclassified"], json!(false));
	assert_eq!(value["verdicts"]["async_read"], json!("supported"));
	assert_eq!(value["verdicts"]["sif_rpc"], json!("no_data"));
	let empty = classified(&json!({}), &json!([]), None);
	let value: Value = serde_json::from_str(&empty.to_json()).expect("valid JSON");
	assert_eq!(value["primary"], Value::Null);
	assert_eq!(value["unclassified"], json!(true));
}

// ---- properties ---------------------------------------------------------

fn counter_value() -> impl Strategy<Value = Option<u64>> {
	prop_oneof![
		Just(None),
		Just(Some(0)),
		Just(Some(u64::MAX)),
		(0_u64..50).prop_map(Some)
	]
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(128))]

	#[test]
	fn random_bytes_never_panic_the_parser(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
		let _ = TraceSummary::parse(&bytes);
	}

	#[test]
	fn mutated_documents_never_panic_the_parser(
		position in 0_usize..120,
		replacement in any::<u8>(),
		cut in 0_usize..120,
	) {
		let doc = base(
			&json!({ "sif_rpc_call": 3, "spu2_irq": 1 }),
			&json!([pending("sif_rpc", 9)]),
			WAIT,
		);
		let mut bytes = text(&doc);
		if let Some(b) = bytes.get_mut(position) {
			*b = replacement;
		}
		bytes.truncate(bytes.len().saturating_sub(cut));
		let _ = TraceSummary::parse(&bytes);
	}

	#[test]
	fn classification_never_panics_and_always_has_four_verdicts(
		values in proptest::collection::vec(counter_value(), 16),
		ages in proptest::collection::vec((0_usize..6, any::<u64>()), 0..40),
		wait in proptest::option::of((any::<u32>(), any::<u64>())),
	) {
		let mut counters = serde_json::Map::new();
		for (name, value) in COUNTER_NAMES.iter().zip(&values) {
			if let Some(v) = value {
				counters.insert((*name).to_owned(), json!(v));
			}
		}
		let items: Vec<Value> = ages
			.iter()
			.take(MAX_PENDING)
			.map(|(k, age)| pending(PENDING_KINDS[*k], *age))
			.collect();
		let doc = base(&Value::Object(counters), &Value::Array(items), wait);
		let parsed = TraceSummary::parse(&text(&doc)).expect("a valid summary");
		let c = classify(&parsed);
		prop_assert_eq!(c.verdicts.len(), 4);
		let supported = c.verdicts.iter().filter(|(_, v)| *v == Verdict::Supported).count();
		prop_assert_eq!(c.primary.is_some(), supported == 1);
		prop_assert_eq!(c.unclassified, supported == 0);
		assert_metadata_only(&c.to_json());
	}
}

// ---- the fork request document (TASK-278) ----------------------------------
//
// `docs/research/gh3-fork-request.md` carries a `json schema` block and a
// `json example` block. The tests below check that the schema names exactly the
// keys, counters and kinds that the parser accepts, at every level, and that
// the example parses. The parser's own field names are read from its source
// text and its public constants, so no list of keys is written in this file.

const FORK_REQUEST: &str = "../../docs/research/gh3-fork-request.md";
const PARSER_SOURCE: &str = include_str!("../src/trace_summary.rs");

fn fork_request_text() -> String {
	let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(FORK_REQUEST);
	std::fs::read_to_string(&path).expect("the fork request document is in the repository")
}

/// The lines of the fenced block that opens with three backticks and `info`.
fn fenced_block(text: &str, info: &str) -> Result<String, String> {
	let opening = format!("```{info}");
	let mut inside = false;
	let mut found: Vec<&str> = Vec::new();
	let mut seen = false;
	for line in text.lines() {
		let line = line.trim_end();
		if inside {
			if line == "```" {
				return Ok(found.join("\n"));
			}
			found.push(line);
		} else if line == opening {
			inside = true;
			seen = true;
		}
	}
	Err(if seen {
		format!("the `{info}` block is never closed")
	} else {
		format!("the document has no `{info}` block")
	})
}

/// Replaces the content of the `info` block with `content`.
fn replace_block(text: &str, info: &str, content: &str) -> String {
	let opening = format!("```{info}");
	let mut out: Vec<String> = Vec::new();
	let mut inside = false;
	for line in text.lines() {
		let trimmed = line.trim_end();
		if inside {
			if trimmed == "```" {
				inside = false;
				out.push(content.to_owned());
				out.push(trimmed.to_owned());
			}
		} else {
			out.push(trimmed.to_owned());
			inside = trimmed == opening;
		}
	}
	out.join("\n")
}

/// The field names of `struct name { ... }` in the parser's source.
fn parser_fields(name: &str) -> Result<std::collections::BTreeSet<String>, String> {
	let mut fields = std::collections::BTreeSet::new();
	let mut inside = false;
	let heading = format!("struct {name} {{");
	for line in PARSER_SOURCE.lines() {
		if inside {
			if line == "}" {
				return Ok(fields);
			}
			let trimmed = line.trim();
			let trimmed = trimmed.strip_prefix("pub ").unwrap_or(trimmed);
			if trimmed.starts_with("#[") || trimmed.starts_with("//") {
				continue;
			}
			if let Some((field, _)) = trimmed.split_once(':') {
				fields.insert(field.trim().to_owned());
			}
		} else if line.ends_with(&heading) {
			inside = true;
		}
	}
	Err(format!("the parser has no `{name}` struct in its source"))
}

fn key_set(value: &Value) -> Result<std::collections::BTreeSet<String>, String> {
	value
		.as_object()
		.map(|o| o.keys().cloned().collect())
		.ok_or_else(|| "a level of the schema is not an object".to_owned())
}

fn same_keys(
	level: &str,
	document: &std::collections::BTreeSet<String>,
	parser: &std::collections::BTreeSet<String>,
) -> Result<(), String> {
	if document == parser {
		return Ok(());
	}
	let only_document: Vec<&String> = document.difference(parser).collect();
	let only_parser: Vec<&String> = parser.difference(document).collect();
	Err(format!(
		"{level}: only in the document {only_document:?}, only in the parser {only_parser:?}"
	))
}

fn parses(value: &Value) -> bool {
	TraceSummary::parse(&text(value)).is_ok()
}

/// The text of `value` with its one string `MARK` turned into the bare number.
fn with_number(value: &Value, number: &str) -> Vec<u8> {
	value.to_string().replace("\"MARK\"", number).into_bytes()
}

/// Sets `key` of the object at `path` of the example, then reads it.
fn probe(example: &Value, path: &[&str], key: &str, number: &str) -> bool {
	let mut doc = example.clone();
	let mut at = &mut doc;
	for step in path {
		at = if *step == "0" {
			&mut at[0]
		} else {
			&mut at[*step]
		};
	}
	at[key] = json!("MARK");
	TraceSummary::parse(&with_number(&doc, number)).is_ok()
}

const U64_MAX: &str = "18446744073709551615";
const U64_PAST: &str = "18446744073709551616";
const U32_MAX: &str = "4294967295";
const U32_PAST: &str = "4294967296";

/// Every documented key is accepted with the type the schema gives it, and
/// refused one step past the limit of that type.
fn check_types(
	schema: &Value,
	example: &Value,
	kinds: &std::collections::BTreeSet<String>,
) -> Result<(), String> {
	let items = schema["pending"]
		.as_array()
		.ok_or("pending is not a list")?;
	let limit = |kind: &str| -> Result<(&'static str, &'static str), String> {
		match kind {
			"u64" => Ok((U64_MAX, U64_PAST)),
			"u32" => Ok((U32_MAX, U32_PAST)),
			other => Err(format!("a type in the schema is not known: {other}")),
		}
	};
	for (path, level) in [
		(&["wait"][..], &schema["wait"]),
		(&["counters"], &schema["counters"]),
		(&["pending", "0"], &items[0]),
	] {
		for (key, kind) in level.as_object().into_iter().flatten() {
			let Some(kind) = kind.as_str() else {
				return Err("a type in the schema is not a string".into());
			};
			if kind.contains('|') {
				// A list of names, not a number: the kinds are checked below.
				continue;
			}
			let (max, past) = limit(kind)?;
			if !probe(example, path, key, max) {
				return Err(format!("the parser refuses a documented key as {kind}"));
			}
			if probe(example, path, key, past) {
				return Err(format!("the parser takes a documented key past {kind}"));
			}
		}
	}
	let (frames_max, frames_past) = limit(
		schema["frames"]
			.as_str()
			.ok_or("the type of frames is not a string")?,
	)?;
	if !probe(example, &[], "frames", frames_max) || probe(example, &[], "frames", frames_past) {
		return Err("frames does not have the type the schema gives it".into());
	}
	for kind in kinds {
		let mut doc = example.clone();
		doc["pending"][0]["kind"] = json!(kind);
		if !parses(&doc) {
			return Err("the parser refuses a documented kind".into());
		}
	}
	Ok(())
}

/// Every check that ties the document to the parser.
fn check_document(document: &str) -> Result<(), String> {
	let schema_text = fenced_block(document, "json schema")?;
	let example_text = fenced_block(document, "json example")?;
	let schema: Value = serde_json::from_str(&schema_text)
		.map_err(|_| "the schema block is not valid JSON".to_owned())?;
	let example: Value = serde_json::from_str(&example_text)
		.map_err(|_| "the example block is not valid JSON".to_owned())?;

	// The keys of every level of the schema against the parser's own fields.
	let top = key_set(&schema)?;
	same_keys("top level", &top, &parser_fields("RawSummary")?)?;
	let wait = key_set(&schema["wait"])?;
	same_keys("wait", &wait, &parser_fields("Wait")?)?;
	let counters = key_set(&schema["counters"])?;
	same_keys("counters", &counters, &parser_fields("Counters")?)?;
	let items = schema["pending"]
		.as_array()
		.filter(|a| a.len() == 1)
		.ok_or("pending in the schema is not a list of one record")?;
	let record = key_set(&items[0])?;
	same_keys("pending record", &record, &parser_fields("Pending")?)?;

	// The counters and the kinds against the parser's public lists.
	let named: std::collections::BTreeSet<String> =
		COUNTER_NAMES.iter().map(|n| (*n).to_owned()).collect();
	same_keys("counter names", &counters, &named)?;
	let kinds: std::collections::BTreeSet<String> = items[0]["kind"]
		.as_str()
		.ok_or("the kind of a pending record is not a string")?
		.split('|')
		.map(|k| k.trim().to_owned())
		.collect();
	let accepted: std::collections::BTreeSet<String> =
		PENDING_KINDS.iter().map(|k| (*k).to_owned()).collect();
	same_keys("pending kinds", &kinds, &accepted)?;

	// The example parses, and a key that is not in the schema is refused at
	// every level of it.
	if !parses(&example) {
		return Err("the example does not parse".into());
	}
	for path in [&[][..], &["wait"], &["counters"], &["pending", "0"]] {
		if probe(&example, path, "zz_unknown_key", "1") {
			return Err("the parser accepts a key that nobody listed".into());
		}
	}

	check_types(&schema, &example, &kinds)?;
	// The schema number is required, and only the documented one is accepted.
	let number = schema["schema"]
		.as_str()
		.ok_or("the schema number is not a string")?
		.to_owned();
	let mut other = example.clone();
	other["schema"] = json!(
		number
			.parse::<u64>()
			.map_err(|_| "schema is not a number")?
			+ 1
	);
	if parses(&other) {
		return Err("the parser takes another schema number".into());
	}
	let mut missing = example.clone();
	if let Some(map) = missing.as_object_mut() {
		map.remove("schema");
	}
	if parses(&missing) {
		return Err("the parser takes a summary with no schema number".into());
	}
	Ok(())
}

#[test]
fn fork_request_schema_and_example_agree_with_the_parser() {
	if let Err(why) = check_document(&fork_request_text()) {
		panic!("{why}");
	}
}

#[test]
fn fork_request_is_checked_the_same_with_windows_line_endings() {
	let crlf = fork_request_text().replace('\n', "\r\n");
	assert!(crlf.contains("\r\n"));
	if let Err(why) = check_document(&crlf) {
		panic!("{why}");
	}
}

#[test]
fn fork_request_check_fails_when_a_block_is_missing() {
	let text = fork_request_text();
	let no_schema = text.replace("```json schema", "```json other");
	assert!(
		check_document(&no_schema)
			.expect_err("no schema block")
			.contains("no `json schema`")
	);
	let no_example = text.replace("```json example", "```json other");
	assert!(
		check_document(&no_example)
			.expect_err("no example block")
			.contains("no `json example`")
	);
	let unclosed: String = text
		.lines()
		.take_while(|l| l.trim_end() != "```json example")
		.collect::<Vec<_>>()
		.join("\n")
		+ "\n```json example\n{}\n";
	assert!(
		check_document(&unclosed)
			.expect_err("unclosed")
			.contains("never closed")
	);
}

/// Every object of the schema, as a path of keys and list positions.
fn object_paths(value: &Value, at: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
	match value {
		Value::Object(map) => {
			out.push(at.clone());
			for (key, inner) in map {
				at.push(key.clone());
				object_paths(inner, at, out);
				at.pop();
			}
		}
		Value::Array(items) => {
			for (i, inner) in items.iter().enumerate() {
				at.push(i.to_string());
				object_paths(inner, at, out);
				at.pop();
			}
		}
		_ => {}
	}
}

fn object_at<'a>(value: &'a mut Value, path: &[String]) -> &'a mut serde_json::Map<String, Value> {
	let mut at = value;
	for step in path {
		at = match step.parse::<usize>() {
			Ok(i) => &mut at[i],
			Err(_) => &mut at[step.as_str()],
		};
	}
	at.as_object_mut().expect("an object")
}

#[test]
fn fork_request_check_fails_when_a_key_is_added_or_removed_at_any_level() {
	let text = fork_request_text();
	let schema_text = fenced_block(&text, "json schema").expect("the schema block");
	let schema: Value = serde_json::from_str(&schema_text).expect("a JSON schema");
	let mut paths = Vec::new();
	object_paths(&schema, &mut Vec::new(), &mut paths);
	assert!(paths.len() >= 4, "the schema has {} objects", paths.len());
	for path in &paths {
		let mut added = schema.clone();
		object_at(&mut added, path).insert("zz_added_key".into(), json!("u64"));
		let edited = replace_block(
			&text,
			"json schema",
			&serde_json::to_string_pretty(&added).expect("json"),
		);
		let why = check_document(&edited).expect_err("an added key");
		assert!(why.contains("only in the document"), "{path:?}: {why}");
		assert!(why.contains("zz_added_key"), "{path:?}: {why}");

		let mut removed = schema.clone();
		let map = object_at(&mut removed, path);
		let key = map.keys().next().cloned().expect("a key");
		map.remove(&key);
		let edited = replace_block(
			&text,
			"json schema",
			&serde_json::to_string_pretty(&removed).expect("json"),
		);
		let why = check_document(&edited).expect_err("a removed key");
		assert!(why.contains("only in the parser"), "{path:?}: {why}");
	}
}

#[test]
fn fork_request_check_fails_when_the_example_or_a_type_drifts() {
	let text = fork_request_text();
	let example_text = fenced_block(&text, "json example").expect("the example block");
	let mut example: Value = serde_json::from_str(&example_text).expect("a JSON example");
	example["zz_extra"] = json!(1);
	let edited = replace_block(&text, "json example", &example.to_string());
	assert!(
		check_document(&edited)
			.expect_err("a bad example")
			.contains("example does not parse")
	);

	let schema_text = fenced_block(&text, "json schema").expect("the schema block");
	let narrowed = schema_text
		.replacen("\"u64\"", "\"u32\"", 1)
		.replacen("\"u32\"", "\"u16\"", 1);
	let edited = replace_block(&text, "json schema", &narrowed);
	assert!(
		check_document(&edited).is_err(),
		"a changed type must be caught"
	);
}
