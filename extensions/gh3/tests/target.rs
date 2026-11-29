//! The target-writer contract (TASK-420).
//!
//! The neutral writer, when it exists, is not a game format. Nothing here is real data.

mod support;

use std::fs;

use reforgeon_gh3::GhCode;
use reforgeon_gh3::chart::{Difficulty, Note, Part, SongChart};
use reforgeon_gh3::ini::SongMeta;
use reforgeon_gh3::model::{AudioKind, AudioRef, AudioRole};
use reforgeon_gh3::target::{DirOutput, OutputDir, convert, default_writer};

fn song() -> (SongChart, SongMeta, Vec<AudioRef>) {
	let mut chart = SongChart {
		resolution: 192,
		..SongChart::default()
	};
	chart.tracks.insert(
		(Difficulty::Expert, Part::Single),
		vec![
			Note {
				tick: 0,
				lane: 0,
				length: 0,
				flags: 0,
			},
			Note {
				tick: 192,
				lane: 1,
				length: 96,
				flags: 0,
			},
		],
	);
	let meta = SongMeta {
		name: "Synthetic".into(),
		..SongMeta::default()
	};
	let audio = vec![AudioRef {
		role: AudioRole::Song,
		file_name: "song.ogg".into(),
		size: 4,
		sha256: "0".repeat(64),
		kind: AudioKind::Ogg,
	}];
	(chart, meta, audio)
}

#[cfg(not(feature = "test-support"))]
#[test]
fn the_shipping_build_has_no_writer_and_convert_says_so() {
	assert!(default_writer().is_none());
	let dir = tempfile::tempdir().expect("tempdir");
	let mut out = DirOutput::new(dir.path());
	let (chart, meta, audio) = song();
	let error = convert(None, &chart, &meta, &audio, &mut out).expect_err("no writer");
	assert_eq!(error.code, GhCode::NoTargetFormat);
	assert_eq!(error.code.exit_code(), 1);
	assert_eq!(
		fs::read_dir(dir.path()).expect("dir").count(),
		0,
		"nothing written"
	);
}

#[cfg(feature = "test-support")]
#[test]
fn the_neutral_writer_writes_inside_the_confined_directory() {
	use reforgeon_gh3::target::{NEUTRAL_FILE, TargetWriter};

	println!("the neutral target is NOT a game format; it only tests the writer contract");
	let writer = default_writer().expect("the test-support build has the neutral writer");
	assert!(!writer.is_game_format());
	assert!(writer.name().contains("neutral"), "{}", writer.name());

	let dir = tempfile::tempdir().expect("tempdir");
	let mut out = DirOutput::new(dir.path());
	let (chart, meta, audio) = song();
	let files = convert(Some(writer.as_ref()), &chart, &meta, &audio, &mut out).expect("written");
	assert_eq!(files.len(), 1);
	assert_eq!(files[0].relative, NEUTRAL_FILE);
	assert!(NEUTRAL_FILE.contains("neutral") && NEUTRAL_FILE.contains("test-only"));

	let text = fs::read_to_string(dir.path().join(NEUTRAL_FILE)).expect("file");
	let json: serde_json::Value = serde_json::from_str(&text).expect("json");
	assert_eq!(json["is_game_format"], false);
	assert_eq!(json["notes"], 2);
	assert_eq!(json["audio_files"], 1);
	assert_eq!(files[0].bytes, text.len() as u64);

	let writer_ref: &dyn TargetWriter = writer.as_ref();
	assert!(!writer_ref.is_game_format());
}

#[test]
fn output_paths_cannot_leave_the_directory() {
	let dir = tempfile::tempdir().expect("tempdir");
	let inner = dir.path().join("out");
	fs::create_dir(&inner).expect("out");
	let mut out = DirOutput::new(&inner);
	for bad in [
		"",
		"../escape.json",
		"a/../../escape.json",
		"/abs.json",
		"C:/x.json",
		"c:x.json",
		"a\\b.json",
		"a//b.json",
		"./a.json",
		".hidden",
		"a/.",
		"trailing.",
		"UPPER.json",
		"a b.json",
		"nul\0.json",
	] {
		let error = out.write_file(bad, b"x").expect_err(bad);
		assert_eq!(error.code, GhCode::InvalidValue, "{bad:?}");
	}
	assert!(!dir.path().join("escape.json").exists());
	assert_eq!(fs::read_dir(&inner).expect("dir").count(), 0);

	let file = out
		.write_file("sub/dir/ok-1_a.json", b"hello")
		.expect("plain nested name");
	assert_eq!(
		(file.relative.as_str(), file.bytes),
		("sub/dir/ok-1_a.json", 5)
	);
	assert_eq!(
		fs::read(inner.join("sub").join("dir").join("ok-1_a.json")).expect("read"),
		b"hello"
	);
}

#[test]
fn an_output_name_that_is_a_link_is_refused() {
	let dir = tempfile::tempdir().expect("tempdir");
	let outside = dir.path().join("outside.txt");
	fs::write(&outside, b"keep").expect("outside");
	let inner = dir.path().join("out");
	fs::create_dir(&inner).expect("out");
	if !support::link_made_or_skip(support::symlink_file(&outside, &inner.join("a.json"))) {
		return;
	}
	let mut out = DirOutput::new(&inner);
	let error = out.write_file("a.json", b"changed").expect_err("link");
	assert_eq!(error.code, GhCode::InvalidValue);
	assert_eq!(fs::read(&outside).expect("read"), b"keep");
}
