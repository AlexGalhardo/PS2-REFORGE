//! The `.chart` reader (TASK-415). Every input is built here; nothing is a real chart.

use std::fmt::Write as _;

use proptest::prelude::*;
use reforgeon_gh3::chart::{
	Difficulty, FLAG_FORCED, FLAG_TAP, Note, Part, SongChart, StreamRef, StreamRole, match_streams,
	parse_chart,
};
use reforgeon_gh3::limits::{
	CHART_MAX_BYTES, CHART_MAX_HEADER_BYTES, CHART_MAX_LINE_BYTES, CHART_MAX_LINES,
	CHART_MAX_NOTES_PER_TRACK, CHART_MAX_SECTION_EVENTS, CHART_MAX_STREAM_BYTES,
	CHART_MAX_SYNC_EVENTS,
};
use reforgeon_gh3::{GhCode, GhError, PackRejection, Reason};

const SENTINEL: &str = "SENTINEL-TEXT-42";

const HEAD: &str = "[Song]\n{\n  Resolution = 192\n}\n";

fn ok(text: &str) -> SongChart {
	parse_chart(text.as_bytes()).expect("accepted")
}

fn err(bytes: &[u8]) -> PackRejection {
	parse_chart(bytes).expect_err("refused")
}

fn reason(text: &str) -> Reason {
	err(text.as_bytes()).reason
}

fn with_song(rest: &str) -> String {
	format!("{HEAD}{rest}")
}

fn track(body: &str) -> String {
	with_song(&format!("[ExpertSingle]\n{{\n{body}}}\n"))
}

#[test]
fn a_synthetic_chart_round_trips_to_the_expected_model() {
	let text = "[Song]\n{\n  Name = \"Fixture\"\n  Resolution = 192\n  Offset = 0\n  MusicStream = \"song.ogg\"\n  GuitarStream = \"guitar.ogg\"\n}\n\
[SyncTrack]\n{\n  768 = B 140000\n  0 = TS 4\n  0 = B 120000\n  384 = TS 3 3\n  0 = A 1\n}\n\
[Events]\n{\n  768 = E \"section Verse\"\n  0 = E \"section Intro\"\n  100 = E \"lighting (flare)\"\n}\n\
[ExpertSingle]\n{\n  768 = N 2 0\n  0 = N 1 96\n  0 = N 0 0\n  0 = N 5 0\n  768 = N 6 0\n  768 = N 7 0\n  1000 = N 6 0\n  384 = S 2 192\n  400 = E solo\n}\n\
[EasyDrums]\n{\n  0 = N 5 0\n  0 = N 6 0\n}\n[Unknown_Section]\n{\n  0 = N 0 0\n}\n";
	let chart = ok(text);
	assert_eq!(chart.resolution, 192);
	assert_eq!(chart.tempo, [(0, 120_000), (768, 140_000)]);
	assert_eq!(chart.signatures, [(0, 4, 2), (384, 3, 3)]);
	assert_eq!(
		chart.sections,
		[(0, "Intro".to_owned()), (768, "Verse".to_owned())]
	);
	assert_eq!(
		chart.tracks[&(Difficulty::Expert, Part::Single)],
		[
			Note {
				tick: 0,
				lane: 0,
				length: 0,
				flags: FLAG_FORCED
			},
			Note {
				tick: 0,
				lane: 1,
				length: 96,
				flags: FLAG_FORCED
			},
			Note {
				tick: 768,
				lane: 2,
				length: 0,
				flags: FLAG_TAP
			},
			Note {
				tick: 768,
				lane: 7,
				length: 0,
				flags: FLAG_TAP
			},
		]
	);
	assert_eq!(
		chart.tracks[&(Difficulty::Easy, Part::Drums)],
		[Note {
			tick: 0,
			lane: 5,
			length: 0,
			flags: 0
		}]
	);
	assert_eq!(
		chart.streams,
		[
			StreamRef {
				role: StreamRole::Song,
				name: "song.ogg".into()
			},
			StreamRef {
				role: StreamRole::Guitar,
				name: "guitar.ogg".into()
			},
		]
	);
	// Name, Offset, A, lighting event, S, E solo, drum lane 6, the tap marker at tick 1000,
	// and the unknown section's entry.
	assert_eq!(chart.ignored, 9);
}

#[test]
fn encoding_rules() {
	let mut bom = vec![0xEF, 0xBB, 0xBF];
	bom.extend_from_slice(HEAD.as_bytes());
	assert!(parse_chart(&bom).is_ok());
	let mut twice = vec![0xEF, 0xBB, 0xBF];
	twice.extend_from_slice(&bom);
	assert_eq!(err(&twice).reason, Reason::SecondBom);

	let mut utf16 = vec![0xFF, 0xFE];
	utf16.extend(HEAD.bytes().flat_map(|b| [b, 0]));
	assert_eq!(err(&utf16).reason, Reason::Utf16Bom);
	assert_eq!(err(&[0xFF, 0xFE, 0, 0, b'[']).reason, Reason::Utf32Bom);
	assert_eq!(
		err(b"[Song]\n{\n Resolution = 1\0\n}\n").reason,
		Reason::NulByte
	);
	assert_eq!(
		err(b"[Song]\n{\n Resolution = \xC3\x28\n}\n").reason,
		Reason::InvalidUtf8
	);
}

#[test]
fn structure_rules() {
	assert_eq!(reason(&format!("{HEAD}{HEAD}")), Reason::DuplicateSection);
	assert_eq!(
		reason("[Song]\n{\n Resolution = 192\n"),
		Reason::Unterminated
	);
	assert_eq!(
		reason("[Song]\n{\n Resolution = 192\n[Events]\n{\n}\n"),
		Reason::Unterminated
	);
	assert_eq!(reason("[Song]\n Resolution = 192\n"), Reason::MissingBrace);
	assert_eq!(reason("[Song]\n"), Reason::MissingBrace);
	assert_eq!(reason("Resolution = 192\n"), Reason::TextOutsideSection);
	assert_eq!(
		reason(&format!("{HEAD}stray\n")),
		Reason::TextOutsideSection
	);
	assert_eq!(reason("[Song x]\n{\n}\n"), Reason::BadSectionHeader);
	assert_eq!(reason("[Song]\n{\n  Resolution\n}\n"), Reason::BadEntry);
	assert_eq!(reason("[Song]\n{\n}\n"), Reason::MissingResolution);
	assert_eq!(
		reason("[Song]\n{\n Resolution = 1\n Resolution = 2\n}\n"),
		Reason::DuplicateKey
	);
}

#[test]
fn resolution_range() {
	for bad in ["0", "65536", "-1", "1.5", "abc", ""] {
		let r = reason(&format!("[Song]\n{{\n Resolution = {bad}\n}}\n"));
		assert!(
			matches!(r, Reason::NumberOutOfRange | Reason::BadNumber),
			"{bad:?} gave {r:?}"
		);
	}
	for good in ["1", "65535", "\"480\""] {
		assert!(parse_chart(format!("[Song]\n{{\n Resolution = {good}\n}}\n").as_bytes()).is_ok());
	}
}

#[test]
fn ticks_lengths_and_lanes() {
	assert_eq!(reason(&track("  4294967296 = N 0 0\n")), Reason::BadTick);
	assert_eq!(reason(&track("  -1 = N 0 0\n")), Reason::BadTick);
	assert_eq!(reason(&track("  1.5 = N 0 0\n")), Reason::BadTick);
	assert!(parse_chart(track("  4294967295 = N 0 0\n").as_bytes()).is_ok());
	assert_eq!(
		reason(&track("  4294967295 = N 0 1\n")),
		Reason::TickOverflow
	);
	assert_eq!(
		reason(&track("  0 = N 0 4294967296\n")),
		Reason::NumberOutOfRange
	);
	assert_eq!(reason(&track("  0 = N 8 0\n")), Reason::BadLane);
	assert_eq!(reason(&track("  0 = N x 0\n")), Reason::BadLane);
	assert_eq!(reason(&track("  0 = N 1\n")), Reason::BadEntry);
	assert_eq!(reason(&track("  0 = N 1 2 3\n")), Reason::BadEntry);
	assert_eq!(
		reason(&with_song("[SyncTrack]\n{\n 0 = B 0\n}\n")),
		Reason::NumberOutOfRange
	);
	assert_eq!(
		reason(&with_song("[SyncTrack]\n{\n 0 = TS 0\n}\n")),
		Reason::NumberOutOfRange
	);
	assert_eq!(
		reason(&with_song("[SyncTrack]\n{\n 0 = TS 4 8\n}\n")),
		Reason::NumberOutOfRange
	);
	assert_eq!(
		reason(&with_song("[SyncTrack]\n{\n 0 = B\n}\n")),
		Reason::BadEntry
	);
}

#[test]
fn counts_and_caps() {
	let notes = |n: usize| -> String {
		let mut body = String::new();
		for i in 0..n {
			writeln!(body, "{i} = N 0 0").expect("write");
		}
		track(&body)
	};
	let at_cap = parse_chart(notes(CHART_MAX_NOTES_PER_TRACK).as_bytes()).expect("at the cap");
	assert_eq!(
		at_cap.tracks[&(Difficulty::Expert, Part::Single)].len(),
		CHART_MAX_NOTES_PER_TRACK
	);
	assert_eq!(
		reason(&notes(CHART_MAX_NOTES_PER_TRACK + 1)),
		Reason::TooManyNotes
	);

	let sync = |n: usize| -> String {
		let mut body = String::from("[SyncTrack]\n{\n");
		for i in 0..n {
			writeln!(body, "{i} = B 120000").expect("write");
		}
		body.push_str("}\n");
		with_song(&body)
	};
	assert!(parse_chart(sync(CHART_MAX_SYNC_EVENTS).as_bytes()).is_ok());
	assert_eq!(
		reason(&sync(CHART_MAX_SYNC_EVENTS + 1)),
		Reason::TooManyEvents
	);

	let mut padded = HEAD.to_owned();
	let have = padded.lines().count();
	padded.push_str(&"\n".repeat(CHART_MAX_LINES - have));
	assert!(
		parse_chart(padded.as_bytes()).is_ok(),
		"exactly the line cap"
	);
	padded.push('\n');
	let rejection = err(padded.as_bytes());
	assert_eq!(rejection.reason, Reason::TooManyLines);
	assert_eq!(rejection.line, Some(CHART_MAX_LINES + 1));

	let long = format!(
		"[Song]\n{{\n Resolution = 192\n Name = {}\n}}\n",
		"a".repeat(CHART_MAX_LINE_BYTES)
	);
	assert_eq!(reason(&long), Reason::LineTooLong);
}

#[test]
fn names_and_text_rule() {
	let section = |name: &str| with_song(&format!("[Events]\n{{\n 0 = E \"section {name}\"\n}}\n"));
	assert!(parse_chart(section(&"a".repeat(100)).as_bytes()).is_ok());
	assert_eq!(reason(&section(&"a".repeat(101))), Reason::TextTooLong);
	assert_eq!(reason(&section("a\u{202E}b")), Reason::BadText);
	assert_eq!(reason(&section("a\u{7}b")), Reason::BadText);
}

#[test]
fn stream_names_are_labels_never_paths() {
	let chart = ok(
		"[Song]\n{\n Resolution = 192\n MusicStream = \"../../x.ogg\"\n GuitarStream = \"C:\\x.ogg\"\n RhythmStream = \"rhythm.ogg\"\n DrumStream = \"drums.ogg\"\n}\n",
	);
	assert_eq!(chart.streams.len(), 4);
	let accepted = ["rhythm.ogg", "song.ogg"];
	let matched = match_streams(&chart.streams, &accepted);
	assert_eq!(matched.matched, [(StreamRole::Rhythm, 0)]);
	assert_eq!(
		matched.unmatched,
		[StreamRole::Song, StreamRole::Guitar, StreamRole::Drums]
	);

	// Even when such a name is in the list, it is not trusted as a file name.
	let hostile = ["../../x.ogg", "C:\\x.ogg", "a/b.ogg"];
	let result = match_streams(&chart.streams, &hostile);
	assert_eq!(result.matched, []);
}

#[test]
fn messages_never_carry_input_text() {
	let inputs = [
		format!("[Song]\n{{\n Resolution = {SENTINEL}\n}}\n"),
		format!("{HEAD}{SENTINEL}\n"),
		format!("{HEAD}[{SENTINEL}\n{{\n}}\n"),
		format!("{HEAD}[Events]\n{{\n {SENTINEL} = E x\n}}\n"),
		format!(
			"{HEAD}[Events]\n{{\n 0 = E \"section {}\"\n}}\n",
			SENTINEL.repeat(10)
		),
		format!("{HEAD}[ExpertSingle]\n{{\n 0 = N {SENTINEL} 0\n}}\n"),
		format!("{HEAD}[{SENTINEL}]\n{{\n}}\n[{SENTINEL}]\n{{\n}}\n"),
		format!("{HEAD}[Events]\n{{\n 0 = E \"section a\u{7}{SENTINEL}\"\n}}\n"),
	];
	for input in inputs {
		let rejection = err(input.as_bytes());
		let ge: GhError = rejection.into();
		assert_eq!(ge.code, GhCode::PackRejected);
		for text in [
			rejection.to_string(),
			ge.to_string(),
			format!("{rejection:?}"),
		] {
			assert!(!text.contains("SENTINEL"), "{text}");
		}
		assert!(rejection.to_string().starts_with("chart: "));
	}
}

#[test]
fn byte_cap_has_a_boundary_at_and_past_it() {
	// Lines of spaces stay under the line cap and the line cap, so only the byte cap bites.
	let mut text = HEAD.to_owned();
	let filler = " ".repeat(CHART_MAX_LINE_BYTES - 1);
	while text.len() + filler.len() < CHART_MAX_BYTES {
		text.push_str(&filler);
		text.push('\n');
	}
	let pad = CHART_MAX_BYTES - text.len();
	text.push_str(&" ".repeat(pad));
	assert_eq!(text.len(), CHART_MAX_BYTES);
	assert!(
		parse_chart(text.as_bytes()).is_ok(),
		"exactly at the byte cap"
	);
	text.push(' ');
	assert_eq!(reason(&text), Reason::TooLarge);
}

#[test]
fn line_byte_cap_has_a_boundary_at_and_past_it() {
	let line = |n: usize| {
		with_song(&format!(
			"[Events]\n{{\n0 = E {}\n}}\n",
			"a".repeat(n - "0 = E ".len())
		))
	};
	assert!(
		parse_chart(line(CHART_MAX_LINE_BYTES).as_bytes()).is_ok(),
		"4,096 bytes"
	);
	assert_eq!(reason(&line(CHART_MAX_LINE_BYTES + 1)), Reason::LineTooLong);
}

#[test]
fn header_and_stream_name_bounds() {
	let header = |n: usize| format!("{HEAD}[{}]\n{{\n}}\n", "a".repeat(n));
	assert!(parse_chart(header(CHART_MAX_HEADER_BYTES).as_bytes()).is_ok());
	assert_eq!(
		reason(&header(CHART_MAX_HEADER_BYTES + 1)),
		Reason::BadSectionHeader
	);

	let stream =
		|name: &str| format!("[Song]\n{{\n Resolution = 192\n MusicStream = \"{name}\"\n}}\n");
	assert_eq!(
		ok(&stream(&"a".repeat(CHART_MAX_STREAM_BYTES)))
			.streams
			.len(),
		1
	);
	assert_eq!(
		reason(&stream(&"a".repeat(CHART_MAX_STREAM_BYTES + 1))),
		Reason::TextTooLong
	);
	// The cap is in bytes: 128 two-byte characters are 256 bytes.
	assert_eq!(reason(&stream(&"\u{e9}".repeat(128))), Reason::TextTooLong);
	assert_eq!(reason(&stream("a\u{202E}b")), Reason::BadText);
}

#[test]
fn section_event_cap_has_a_boundary_at_and_past_it() {
	let events = |n: usize| -> String {
		let mut body = String::from("[Events]\n{\n");
		for i in 0..n {
			writeln!(body, "{i} = E \"section s\"").expect("write");
		}
		body.push_str("}\n");
		with_song(&body)
	};
	assert_eq!(
		ok(&events(CHART_MAX_SECTION_EVENTS)).sections.len(),
		CHART_MAX_SECTION_EVENTS
	);
	assert_eq!(
		reason(&events(CHART_MAX_SECTION_EVENTS + 1)),
		Reason::TooManyEvents
	);
}

#[test]
fn tempo_and_signature_events_share_one_cap() {
	let mut body = String::from("[SyncTrack]\n{\n");
	for i in 0..CHART_MAX_SYNC_EVENTS - 1 {
		writeln!(body, "{i} = B 120000").expect("write");
	}
	let at_cap = format!("{body}0 = TS 4\n}}\n");
	assert!(
		parse_chart(with_song(&at_cap).as_bytes()).is_ok(),
		"exactly at the cap"
	);
	let over = format!("{body}0 = TS 4\n0 = TS 3\n}}\n");
	assert_eq!(reason(&with_song(&over)), Reason::TooManyEvents);
}

#[test]
fn markers_count_toward_the_note_cap_and_each_track_has_its_own_cap() {
	let mut body = String::new();
	for i in 0..CHART_MAX_NOTES_PER_TRACK {
		writeln!(body, "{i} = N {} 0", if i == 0 { 5 } else { 0 }).expect("write");
	}
	assert!(parse_chart(track(&body).as_bytes()).is_ok());
	body.push_str("0 = N 6 0\n");
	assert_eq!(reason(&track(&body)), Reason::TooManyNotes);

	let mut two = String::new();
	for i in 0..CHART_MAX_NOTES_PER_TRACK {
		writeln!(two, "{i} = N 0 0").expect("write");
	}
	let both = with_song(&format!(
		"[ExpertSingle]\n{{\n{two}}}\n[HardSingle]\n{{\n{two}}}\n"
	));
	assert_eq!(ok(&both).tracks.len(), 2);
}

#[test]
fn many_markers_on_the_tick_of_many_notes_stay_fast() {
	let half = CHART_MAX_NOTES_PER_TRACK / 2;
	let mut body = String::new();
	for lane in 0..half {
		writeln!(body, "0 = N {} 0", lane % 5).expect("write");
		writeln!(body, "0 = N {} 0", 5 + lane % 2).expect("write");
	}
	let started = std::time::Instant::now();
	let chart = ok(&track(&body));
	let notes = &chart.tracks[&(Difficulty::Expert, Part::Single)];
	assert_eq!(notes.len(), half);
	assert!(notes.iter().all(|n| n.flags == FLAG_FORCED | FLAG_TAP));
	// The merge is linear; a pairwise walk takes billions of steps here.
	assert!(
		started.elapsed() < std::time::Duration::from_secs(20),
		"{:?}",
		started.elapsed()
	);
}

#[test]
fn markers_without_a_note_are_counted_once_each() {
	let chart = ok(&track("0 = N 5 0\n0 = N 6 0\n10 = N 6 0\n20 = N 1 0\n"));
	assert_eq!(chart.ignored, 3);
	assert_eq!(chart.tracks[&(Difficulty::Expert, Part::Single)].len(), 1);
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(512))]

	#[test]
	fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
		let _ = parse_chart(&bytes);
	}

	#[test]
	fn random_chart_shaped_text_never_panics(
		sections in proptest::collection::vec(
			("[A-Za-z]{0,12}", proptest::collection::vec("[ -~]{0,30}", 0..12)),
			0..8,
		),
	) {
		let mut text = String::new();
		for (name, entries) in sections {
			writeln!(text, "[{name}]\n{{").expect("write");
			for entry in entries {
				text.push_str(&entry);
				text.push('\n');
			}
			text.push_str("}\n");
		}
		let _ = parse_chart(text.as_bytes());
	}

	#[test]
	fn random_entries_in_known_sections_never_panic(
		entries in proptest::collection::vec("[0-9]{0,11} = [A-Z]{1,2}( [0-9-]{0,11}){0,3}", 0..40),
	) {
		for section in ["SyncTrack", "Events", "ExpertSingle", "HardDrums"] {
			let text = format!("{HEAD}[{section}]\n{{\n{}\n}}\n", entries.join("\n"));
			let _ = parse_chart(text.as_bytes());
		}
	}

	#[test]
	fn oversized_input_is_always_refused(extra in 1usize..64) {
		let bytes = vec![b' '; reforgeon_gh3::limits::CHART_MAX_BYTES + extra];
		prop_assert_eq!(err(&bytes).reason, Reason::TooLarge);
	}
}
