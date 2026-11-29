//! `tools/audio_onsets.py` (epic 015 `TASK-276`, decision D-12): the local
//! onset extractor. The script is run as a separate process on WAV files that
//! this test synthesises: silence, clicks at made-up times, and files that
//! must be refused. No audio of any game is involved.
//!
//! The tests need a Python 3 interpreter. When none is found each test says so
//! on the real standard error (not the captured one, so that `cargo test`
//! shows it) and returns: a recorded gap, not a pass of the extractor.

#![expect(
	clippy::expect_used,
	reason = "test helpers outside #[test] functions fail the test by panicking"
)]
#![expect(
	clippy::cast_possible_truncation,
	clippy::cast_sign_loss,
	clippy::cast_precision_loss,
	reason = "synthetic audio is built from small made-up numbers"
)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/audio_onsets.py");
const MIB: u32 = 1024 * 1024;

#[derive(Clone)]
struct Python {
	program: &'static str,
	prefix: &'static [&'static str],
}

fn python() -> Option<Python> {
	static FOUND: OnceLock<Option<Python>> = OnceLock::new();
	let found = FOUND.get_or_init(|| {
		let candidates: [(&str, &[&str]); 3] = [("python3", &[]), ("python", &[]), ("py", &["-3"])];
		for (program, prefix) in candidates {
			let ok = Command::new(program)
				.args(prefix)
				.args([
					"-c",
					"import sys; sys.exit(0 if sys.version_info[0] == 3 else 1)",
				])
				.output()
				.is_ok_and(|o| o.status.success());
			if ok {
				return Some(Python { program, prefix });
			}
		}
		None
	});
	if found.is_none() {
		static SAID: Once = Once::new();
		SAID.call_once(|| {
			// The handle is not captured by the test harness, so the message shows.
			let _ = std::io::stderr().write_all(
				b"SKIPPED audio_onsets: no Python 3 interpreter found (tried python3, python, py -3); the onset extractor was not tested\n",
			);
		});
	}
	found.clone()
}

struct Run {
	code: Option<i32>,
	stdout: String,
	stderr: String,
	elapsed: Duration,
}

fn run(py: &Python, args: &[&Path]) -> Run {
	let started = Instant::now();
	let output = Command::new(py.program)
		.args(py.prefix)
		.args(["-I", "-B", SCRIPT])
		.args(args)
		.output()
		.expect("start the interpreter");
	Run {
		code: output.status.code(),
		stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
		stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
		elapsed: started.elapsed(),
	}
}

/// The leak check folder: its name must never come back in any output.
const LEAK_MARK: &str = "onsets-leak-check-";

fn workdir() -> tempfile::TempDir {
	tempfile::Builder::new()
		.prefix(LEAK_MARK)
		.tempdir()
		.expect("temporary folder")
}

fn put(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> PathBuf {
	let path = dir.path().join(name);
	std::fs::write(&path, bytes).expect("write the file");
	path
}

/// The 16-byte PCM format fields (without the chunk header).
fn fmt_fields(tag: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
	let align = channels.wrapping_mul(bits / 8);
	let mut f = Vec::new();
	f.extend_from_slice(&tag.to_le_bytes());
	f.extend_from_slice(&channels.to_le_bytes());
	f.extend_from_slice(&rate.to_le_bytes());
	f.extend_from_slice(&rate.wrapping_mul(u32::from(align)).to_le_bytes());
	f.extend_from_slice(&align.to_le_bytes());
	f.extend_from_slice(&bits.to_le_bytes());
	f
}

fn chunk(id: &[u8], size: u32, body: &[u8]) -> Vec<u8> {
	let mut c = id.to_vec();
	c.extend_from_slice(&size.to_le_bytes());
	c.extend_from_slice(body);
	if body.len() % 2 == 1 {
		c.push(0);
	}
	c
}

fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
	let body: Vec<u8> = chunks.concat();
	let mut out = b"RIFF".to_vec();
	out.extend_from_slice(&u32::try_from(body.len() + 4).expect("small").to_le_bytes());
	out.extend_from_slice(b"WAVE");
	out.extend_from_slice(&body);
	out
}

fn wav(tag: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
	let fmt = fmt_fields(tag, channels, rate, bits);
	let size = u32::try_from(data.len()).expect("small");
	riff(&[chunk(b"fmt ", 16, &fmt), chunk(b"data", size, data)])
}

/// PCM with a data chunk that claims `declared` bytes while holding `data`.
fn wav_declaring(channels: u16, rate: u32, bits: u16, declared: u32, data: &[u8]) -> Vec<u8> {
	let fmt = fmt_fields(1, channels, rate, bits);
	riff(&[chunk(b"fmt ", 16, &fmt), chunk(b"data", declared, data)])
}

fn encode(bits: u16, value: f64, out: &mut Vec<u8>) {
	let v = value.clamp(-1.0, 1.0);
	match bits {
		8 => out.push(u8::try_from((128.0 + v * 127.0).round() as i32).expect("byte")),
		16 => out.extend_from_slice(&((v * 32767.0).round() as i16).to_le_bytes()),
		24 => {
			let n = (v * 8_388_607.0).round() as i32;
			out.extend_from_slice(&n.to_le_bytes()[..3]);
		}
		_ => out.extend_from_slice(&((v * 2_147_483_647.0).round() as i32).to_le_bytes()),
	}
}

/// A deterministic made-up pseudo-random value in `[-1, 1)`.
fn noise(state: &mut u32) -> f64 {
	*state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
	f64::from(*state >> 8) / f64::from(1_u32 << 23) - 1.0
}

/// A short decaying burst of alternating samples at each click time.
fn click_signal(rate: u32, times_ms: &[f64], total_ms: f64, floor: f64) -> Vec<f64> {
	let frames = (total_ms * f64::from(rate) / 1000.0) as usize;
	let mut signal = vec![0.0; frames];
	let mut state = 7_u32;
	if floor > 0.0 {
		for s in &mut signal {
			*s = noise(&mut state) * floor;
		}
	}
	for t in times_ms {
		let start = (t * f64::from(rate) / 1000.0).round() as usize;
		for k in 0..40_usize {
			let decay = 1.0 - k as f64 / 40.0;
			let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
			if let Some(s) = signal.get_mut(start + k) {
				*s = 0.8 * decay * sign;
			}
		}
	}
	signal
}

fn pcm(bits: u16, channels: u16, signal: &[f64]) -> Vec<u8> {
	let mut out = Vec::new();
	for v in signal {
		for c in 0..channels {
			// The second channel is quieter, so a mix-down would still be found.
			let scale = if c == 0 { 1.0 } else { 0.5 };
			encode(bits, v * scale, &mut out);
		}
	}
	out
}

fn forty_times() -> Vec<f64> {
	(0..40_u32)
		.map(|i| 300.0 + f64::from(i) * 410.0 + f64::from(i % 7) * 13.7)
		.collect()
}

fn onsets_of(run: &Run) -> Vec<f64> {
	assert_eq!(run.code, Some(0), "stderr: {}", run.stderr);
	let value: Value = serde_json::from_str(&run.stdout).expect("a JSON document");
	let object = value.as_object().expect("an object");
	let keys: Vec<&str> = object.keys().map(String::as_str).collect();
	assert_eq!(keys.len(), 2, "keys: {keys:?}");
	assert!(
		keys.contains(&"onsets_ms") && keys.contains(&"count"),
		"{keys:?}"
	);
	let list = object
		.get("onsets_ms")
		.and_then(Value::as_array)
		.expect("a list");
	let onsets: Vec<f64> = list.iter().map(|v| v.as_f64().expect("a number")).collect();
	let count = object
		.get("count")
		.and_then(Value::as_u64)
		.expect("a count");
	assert_eq!(count, onsets.len() as u64);
	onsets
}

fn assert_found_within_5_ms(onsets: &[f64], wanted: &[f64]) {
	assert_eq!(onsets.len(), wanted.len(), "onsets: {onsets:?}");
	for (got, want) in onsets.iter().zip(wanted) {
		assert!((got - want).abs() <= 5.0, "found {got}, expected {want}");
	}
}

#[test]
fn forty_clicks_are_found_within_5_ms() {
	let Some(py) = python() else { return };
	let dir = workdir();
	let times = forty_times();
	let signal = click_signal(22_050, &times, 17_500.0, 0.0);
	let file = put(
		&dir,
		"clicks.wav",
		&wav(1, 1, 22_050, 16, &pcm(16, 1, &signal)),
	);
	let result = run(&py, &[&file]);
	assert_found_within_5_ms(&onsets_of(&result), &times);
	assert!(
		result.stdout.len() < 2048,
		"the output is longer than a list of times"
	);
	assert!(result.elapsed < Duration::from_secs(60));
}

#[test]
fn every_pcm_depth_and_channel_count_finds_the_same_clicks() {
	let Some(py) = python() else { return };
	let dir = workdir();
	let times: Vec<f64> = forty_times().into_iter().take(12).collect();
	for (bits, channels, rate) in [
		(8_u16, 1_u16, 8_000_u32),
		(16, 2, 44_100),
		(24, 1, 48_000),
		(32, 2, 32_000),
		(16, 1, 11_025),
	] {
		let signal = click_signal(rate, &times, 5_600.0, 0.0);
		let file = put(
			&dir,
			"depth.wav",
			&wav(1, channels, rate, bits, &pcm(bits, channels, &signal)),
		);
		let result = run(&py, &[&file]);
		assert_found_within_5_ms(&onsets_of(&result), &times);
	}
}

#[test]
fn the_extensible_pcm_header_is_accepted() {
	let Some(py) = python() else { return };
	let dir = workdir();
	let times: Vec<f64> = forty_times().into_iter().take(8).collect();
	let signal = click_signal(22_050, &times, 3_800.0, 0.0);
	let data = pcm(16, 1, &signal);
	let mut fmt = fmt_fields(0xFFFE, 1, 22_050, 16);
	fmt.extend_from_slice(&22_u16.to_le_bytes());
	fmt.extend_from_slice(&16_u16.to_le_bytes());
	fmt.extend_from_slice(&4_u32.to_le_bytes());
	fmt.extend_from_slice(&[
		1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
	]);
	let size = u32::try_from(data.len()).expect("small");
	let file = put(
		&dir,
		"ext.wav",
		&riff(&[chunk(b"fmt ", 40, &fmt), chunk(b"data", size, &data)]),
	);
	assert_found_within_5_ms(&onsets_of(&run(&py, &[&file])), &times);
}

#[test]
fn an_extra_chunk_before_the_data_is_skipped() {
	let Some(py) = python() else { return };
	let dir = workdir();
	let times: Vec<f64> = forty_times().into_iter().take(6).collect();
	let signal = click_signal(22_050, &times, 2_900.0, 0.0);
	let data = pcm(16, 1, &signal);
	let size = u32::try_from(data.len()).expect("small");
	let file = put(
		&dir,
		"extra.wav",
		&riff(&[
			chunk(b"fmt ", 16, &fmt_fields(1, 1, 22_050, 16)),
			chunk(b"LIST", 5, b"abcde"),
			chunk(b"data", size, &data),
		]),
	);
	assert_found_within_5_ms(&onsets_of(&run(&py, &[&file])), &times);
}

#[test]
fn a_click_below_a_quarter_of_the_loudest_and_a_repeat_within_50_ms_are_not_onsets() {
	let Some(py) = python() else { return };
	let dir = workdir();
	let rate = 22_050_u32;
	let loud = [500.0, 1_500.0, 2_500.0, 3_500.0, 3_580.0];
	let mut signal = click_signal(rate, &loud, 5_000.0, 0.0);
	// A click at 0.15 is below a quarter of the loudest (0.8) and one at 0.3 is above it.
	for (time, amplitude) in [(1_000.0_f64, 0.15), (1_500.0, 0.3)] {
		let start = (time * f64::from(rate) / 1000.0).round() as usize;
		for k in 0..40_usize {
			let decay = 1.0 - k as f64 / 40.0;
			let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
			signal[start + k] = amplitude * decay * sign;
		}
	}
	// A second click 20 ms after the one at 2500 ms: inside the refractory time.
	let start = (2_520.0 * f64::from(rate) / 1000.0).round() as usize;
	for k in 0..40_usize {
		let decay = 1.0 - k as f64 / 40.0;
		let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
		signal[start + k] = 0.8 * decay * sign;
	}
	let file = put(
		&dir,
		"levels.wav",
		&wav(1, 1, rate, 16, &pcm(16, 1, &signal)),
	);
	let found = onsets_of(&run(&py, &[&file]));
	assert_found_within_5_ms(&found, &[500.0, 1_500.0, 2_500.0, 3_500.0, 3_580.0]);
}

#[test]
fn silence_and_very_quiet_noise_give_an_empty_list() {
	let Some(py) = python() else { return };
	let dir = workdir();
	let silent = vec![0.0; 44_100];
	let file = put(
		&dir,
		"silent.wav",
		&wav(1, 1, 22_050, 16, &pcm(16, 1, &silent)),
	);
	let result = run(&py, &[&file]);
	assert_eq!(onsets_of(&result), Vec::<f64>::new());
	assert_eq!(result.stdout.trim(), r#"{"onsets_ms": [], "count": 0}"#);
	let quiet = click_signal(22_050, &[], 2_000.0, 0.02);
	let file = put(
		&dir,
		"quiet.wav",
		&wav(1, 1, 22_050, 16, &pcm(16, 1, &quiet)),
	);
	assert_eq!(onsets_of(&run(&py, &[&file])), Vec::<f64>::new());
	let empty = put(&dir, "empty.wav", &wav(1, 1, 22_050, 16, &[]));
	assert_eq!(onsets_of(&run(&py, &[&empty])), Vec::<f64>::new());
}

#[test]
fn a_600_mib_header_is_refused_before_anything_is_read() {
	let Some(py) = python() else { return };
	let dir = workdir();
	let file = put(
		&dir,
		"huge.wav",
		&wav_declaring(2, 44_100, 16, 600 * MIB, &[0; 4000]),
	);
	let result = run(&py, &[&file]);
	assert_eq!(result.code, Some(1), "{}", result.stderr);
	assert_eq!(result.stdout, "");
	assert!(result.stderr.contains("too large"), "{}", result.stderr);
	assert!(result.elapsed < Duration::from_secs(30), "it read the data");
	for declared in [u32::MAX, 256 * MIB + 4] {
		let file = put(
			&dir,
			"huge2.wav",
			&wav_declaring(2, 44_100, 16, declared, &[0; 400]),
		);
		let result = run(&py, &[&file]);
		assert_eq!(result.code, Some(1));
		assert!(result.stderr.contains("too large"), "{}", result.stderr);
	}
}

#[test]
fn a_recording_longer_than_an_hour_is_refused() {
	let Some(py) = python() else { return };
	let dir = workdir();
	// 8 kHz mono 8-bit: 3601 seconds are 28 808 000 bytes, under the size cap.
	let file = put(
		&dir,
		"long.wav",
		&wav_declaring(1, 8_000, 8, 28_808_000, &[128; 100]),
	);
	let result = run(&py, &[&file]);
	assert_eq!(result.code, Some(1), "{}", result.stderr);
	assert_eq!(result.stdout, "");
	assert!(result.stderr.contains("too long"), "{}", result.stderr);
}

#[test]
fn input_that_is_not_pcm_is_refused() {
	let Some(py) = python() else { return };
	let dir = workdir();
	let floats = [0_u8; 400];
	let mut cases: Vec<(&str, Vec<u8>)> = vec![
		("float", wav(3, 1, 44_100, 32, &floats)),
		("adpcm", wav(2, 1, 22_050, 16, &floats)),
		("mp3", wav(0x55, 2, 44_100, 16, &floats)),
	];
	let mut fmt = fmt_fields(0xFFFE, 1, 44_100, 32);
	fmt.extend_from_slice(&22_u16.to_le_bytes());
	fmt.extend_from_slice(&32_u16.to_le_bytes());
	fmt.extend_from_slice(&4_u32.to_le_bytes());
	fmt.extend_from_slice(&[
		3, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
	]);
	cases.push((
		"extensible float",
		riff(&[chunk(b"fmt ", 40, &fmt), chunk(b"data", 400, &floats)]),
	));
	for (name, bytes) in cases {
		let file = put(&dir, "np.wav", &bytes);
		let result = run(&py, &[&file]);
		assert_eq!(result.code, Some(1), "{name}: {}", result.stderr);
		assert_eq!(result.stdout, "", "{name}");
		assert!(
			result.stderr.contains("not PCM"),
			"{name}: {}",
			result.stderr
		);
	}
}

#[test]
fn damaged_headers_are_refused_with_no_output_and_no_path() {
	let Some(py) = python() else { return };
	let dir = workdir();
	let data = [0_u8; 200];
	let good = wav(1, 1, 22_050, 16, &data);
	let mut not_riff = good.clone();
	not_riff[0] = b'X';
	let mut not_wave = good.clone();
	not_wave[8] = b'X';
	let fmt = fmt_fields(1, 1, 22_050, 16);
	let mut bad_align = fmt.clone();
	bad_align[12] = 7;
	let cases: Vec<(&str, Vec<u8>)> = vec![
		("empty file", Vec::new()),
		("short file", good[..20].to_vec()),
		("not riff", not_riff),
		("not wave", not_wave),
		("no channels", wav(1, 0, 22_050, 16, &data)),
		("nine channels", wav(1, 9, 22_050, 16, &data)),
		("tiny rate", wav(1, 1, 100, 16, &data)),
		("huge rate", wav(1, 1, 4_000_000, 16, &data)),
		("12 bits", wav(1, 1, 22_050, 12, &data)),
		("64 bits", wav(1, 1, 22_050, 64, &data)),
		(
			"block align",
			riff(&[chunk(b"fmt ", 16, &bad_align), chunk(b"data", 200, &data)]),
		),
		("no data chunk", riff(&[chunk(b"fmt ", 16, &fmt)])),
		("no format chunk", riff(&[chunk(b"data", 200, &data)])),
		(
			"data before format",
			riff(&[chunk(b"data", 200, &data), chunk(b"fmt ", 16, &fmt)]),
		),
		("truncated data", wav_declaring(1, 22_050, 16, 4_000, &data)),
		(
			"chunk size past the file",
			riff(&[chunk(b"JUNK", 0x7FFF_0000, &[]), chunk(b"fmt ", 16, &fmt)]),
		),
	];
	for (name, bytes) in cases {
		let file = put(&dir, "bad.wav", &bytes);
		let result = run(&py, &[&file]);
		assert_eq!(result.code, Some(1), "{name}: {}", result.stderr);
		assert_eq!(result.stdout, "", "{name}");
		assert!(!result.stderr.is_empty(), "{name}: say why");
		assert!(
			!result.stderr.contains(LEAK_MARK) && !result.stdout.contains(LEAK_MARK),
			"{name}: a path came back"
		);
		assert!(
			!result.stderr.contains("Traceback"),
			"{name}: {}",
			result.stderr
		);
	}
}

#[test]
fn a_missing_file_and_wrong_usage_are_reported_without_the_path() {
	let Some(py) = python() else { return };
	let dir = workdir();
	let missing = dir.path().join("not-there.wav");
	let result = run(&py, &[&missing]);
	assert_eq!(result.code, Some(1));
	assert_eq!(result.stdout, "");
	assert!(!result.stderr.contains(LEAK_MARK), "{}", result.stderr);
	assert!(!result.stderr.contains("Traceback"), "{}", result.stderr);

	let none = run(&py, &[]);
	assert_eq!(none.code, Some(2));
	assert_eq!(none.stdout, "");
	assert!(none.stderr.contains("usage"));
	let a = put(&dir, "a.wav", &wav(1, 1, 22_050, 16, &[0; 100]));
	let two = run(&py, &[&a, &a]);
	assert_eq!(two.code, Some(2));
	assert_eq!(two.stdout, "");
	assert!(!two.stderr.contains(LEAK_MARK), "{}", two.stderr);
	let folder = run(&py, &[dir.path()]);
	assert_eq!(folder.code, Some(1));
	assert!(!folder.stderr.contains(LEAK_MARK), "{}", folder.stderr);
}

#[test]
fn the_output_holds_times_and_a_count_and_never_samples() {
	let Some(py) = python() else { return };
	let dir = workdir();
	let times = forty_times();
	let signal = click_signal(22_050, &times, 17_500.0, 0.0);
	let file = put(
		&dir,
		"clicks.wav",
		&wav(1, 1, 22_050, 16, &pcm(16, 1, &signal)),
	);
	let result = run(&py, &[&file]);
	assert_eq!(result.stdout.lines().count(), 1);
	assert!(
		result.stdout.starts_with(r#"{"onsets_ms": ["#),
		"{}",
		result.stdout
	);
	assert!(result.stdout.trim_end().ends_with(r#""count": 40}"#));
	let bare = result.stdout.replace("onsets_ms", "").replace("count", "");
	assert!(
		bare.chars().all(|c| c.is_ascii_digit()
			|| " .,:[]{}\"
"
			.contains(c)),
		"unexpected character in {}",
		result.stdout
	);
	let onsets = onsets_of(&result);
	assert!(onsets.windows(2).all(|w| matches!(w, [a, b] if a < b)));
	assert!(onsets.iter().all(|t| t.is_finite() && *t >= 0.0));
	assert_eq!(result.stderr, "");
}
