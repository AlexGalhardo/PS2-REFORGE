//! Assembling and classifying engine output lines.

use crate::stage::StageLine;

/// Longest line handed out, marker included.
pub const MAX_LINE_BYTES: usize = 64 * 1024;

/// Appended to a line that was cut at [`MAX_LINE_BYTES`].
pub const TRUNCATION_MARKER: &str = " [truncated]";

const KEEP_BYTES: usize = MAX_LINE_BYTES - TRUNCATION_MARKER.len();

/// Turns arbitrary byte chunks into lines.
///
/// Tolerates fragments split anywhere, `\n`, `\r\n` and lone `\r` terminators, and
/// invalid UTF-8. Memory is bounded by [`MAX_LINE_BYTES`].
#[derive(Debug, Default)]
pub struct LineAssembler {
	buf: Vec<u8>,
	cut: bool,
	after_cr: bool,
}

impl LineAssembler {
	/// Creates an empty assembler.
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	fn emit(&mut self, out: &mut Vec<String>) {
		let mut line = String::from_utf8_lossy(&self.buf).into_owned();
		let mut cut = self.cut;
		if line.len() > KEEP_BYTES {
			// Invalid bytes expand to three bytes each when decoded.
			let mut end = KEEP_BYTES;
			while !line.is_char_boundary(end) {
				end -= 1;
			}
			line.truncate(end);
			cut = true;
		}
		if cut {
			line.push_str(TRUNCATION_MARKER);
		}
		out.push(line);
		self.buf.clear();
		self.cut = false;
	}

	/// Feeds a chunk; completed lines are appended to `out`.
	pub fn push(&mut self, chunk: &[u8], out: &mut Vec<String>) {
		for &b in chunk {
			if self.after_cr {
				self.after_cr = false;
				if b == b'\n' {
					continue;
				}
			}
			match b {
				b'\n' => self.emit(out),
				b'\r' => {
					self.emit(out);
					self.after_cr = true;
				}
				_ if self.buf.len() < KEEP_BYTES => self.buf.push(b),
				_ => self.cut = true,
			}
		}
	}

	/// Flushes an unterminated last line.
	pub fn finish(&mut self, out: &mut Vec<String>) {
		if !self.buf.is_empty() || self.cut {
			self.emit(out);
		}
		self.after_cr = false;
	}
}

/// What one output line means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputItem {
	/// `== [n/6] title` with `n` in 1 to 6.
	Stage(StageLine),
	/// A stage line with a number or total outside the six known stages; a warning.
	UnexpectedStage(StageLine),
	/// `[port] testing round R of at most M`.
	RoundStart {
		/// Round about to run.
		round: u32,
		/// Maximum rounds.
		max: u32,
	},
	/// `round N: <reason>, A new entry points, C new window images`.
	RoundResult {
		/// Round number.
		round: u32,
		/// Why the round ended.
		reason: String,
		/// New entry points found.
		new_entry_points: u32,
		/// New window images found.
		new_window_images: u32,
	},
	/// `[port] ps2run exited with code C`.
	Ps2RunExit {
		/// Exit code.
		code: i32,
	},
	/// `boots <name>`.
	Boots(String),
	/// The executable CRC from the `_<crc>.pnach` hint.
	PnachCrc(String),
	/// Anything else.
	Other,
}

fn round_result(line: &str) -> Option<OutputItem> {
	let rest = line.strip_prefix("round ")?;
	let (n, rest) = rest.split_once(':')?;
	let round = n.trim().parse().ok()?;
	let (head, windows) = rest.trim().rsplit_once(", ")?;
	let (reason, entries) = head.rsplit_once(", ")?;
	let new_window_images = windows
		.strip_suffix(" new window images")?
		.trim()
		.parse()
		.ok()?;
	let new_entry_points = entries
		.strip_suffix(" new entry points")?
		.trim()
		.parse()
		.ok()?;
	Some(OutputItem::RoundResult {
		round,
		reason: reason.trim().to_owned(),
		new_entry_points,
		new_window_images,
	})
}

fn pnach_crc(line: &str) -> Option<String> {
	let rest = line.split_once("end in _")?.1;
	let crc = rest.split_once(".pnach")?.0;
	(!crc.is_empty() && crc.len() <= 16 && crc.bytes().all(|b| b.is_ascii_hexdigit()))
		.then(|| crc.to_owned())
}

/// Classifies one line of engine output.
#[must_use]
pub fn classify(line: &str) -> OutputItem {
	if let Some(stage) = StageLine::parse(line) {
		return if stage.total == 6 && (1..=6).contains(&stage.index) {
			OutputItem::Stage(stage)
		} else {
			OutputItem::UnexpectedStage(stage)
		};
	}
	let line = line.trim();
	if let Some(rest) = line.strip_prefix("[port] testing round ")
		&& let Some((r, m)) = rest.split_once(" of at most ")
		&& let (Ok(round), Ok(max)) = (r.trim().parse(), m.trim().parse())
	{
		return OutputItem::RoundStart { round, max };
	}
	if let Some(item) = round_result(line) {
		return item;
	}
	if let Some(rest) = line.strip_prefix("[port] ps2run exited with code ")
		&& let Ok(code) = rest.trim().parse()
	{
		return OutputItem::Ps2RunExit { code };
	}
	let boots = line.strip_prefix("[port] ").unwrap_or(line);
	if let Some(name) = boots.strip_prefix("boots ")
		&& !name.trim().is_empty()
	{
		return OutputItem::Boots(name.trim().to_owned());
	}
	if let Some(crc) = pnach_crc(line) {
		return OutputItem::PnachCrc(crc);
	}
	OutputItem::Other
}

#[cfg(test)]
mod tests {
	use super::*;
	use proptest::prelude::*;

	fn assemble(chunks: &[&[u8]]) -> Vec<String> {
		let mut a = LineAssembler::new();
		let mut out = Vec::new();
		for c in chunks {
			a.push(c, &mut out);
		}
		a.finish(&mut out);
		out
	}

	#[test]
	fn splits_on_all_terminators() {
		assert_eq!(assemble(&[b"a\nb\r\nc\rd"]), ["a", "b", "c", "d"]);
		assert_eq!(assemble(&[b"a\r\n\r\nb\n"]), ["a", "", "b"]);
	}

	#[test]
	fn fragments_and_split_crlf_are_joined() {
		assert_eq!(
			assemble(&[b"he", b"llo\r", b"\nwor", b"ld"]),
			["hello", "world"]
		);
		assert_eq!(assemble(&[b"a\r", b"\r", b"\nb"]), ["a", "", "b"]);
	}

	#[test]
	fn long_lines_are_capped_with_a_marker() {
		let long = vec![b'x'; MAX_LINE_BYTES * 3];
		let out = assemble(&[&long, b"\nnext\n"]);
		assert_eq!(out.len(), 2);
		assert_eq!(out[0].len(), MAX_LINE_BYTES);
		assert!(out[0].ends_with(TRUNCATION_MARKER));
		assert_eq!(out[1], "next");
	}

	#[test]
	fn invalid_utf8_never_exceeds_the_cap() {
		let bad = vec![0xff_u8; MAX_LINE_BYTES];
		let out = assemble(&[&bad]);
		assert_eq!(out.len(), 1);
		assert!(out[0].len() <= MAX_LINE_BYTES);
		assert!(out[0].ends_with(TRUNCATION_MARKER));
	}

	#[test]
	fn classifies_realistic_output() {
		let table: [(&str, OutputItem); 12] = [
			(
				"== [3/6] machine code to C++",
				OutputItem::Stage(StageLine {
					index: 3,
					total: 6,
					name: "machine code to C++".into(),
				}),
			),
			(
				"== [7/7] future stage",
				OutputItem::UnexpectedStage(StageLine {
					index: 7,
					total: 7,
					name: "future stage".into(),
				}),
			),
			(
				"[port] testing round 2 of at most 8",
				OutputItem::RoundStart { round: 2, max: 8 },
			),
			(
				"round 2: no new code, 3 new entry points, 1 new window images",
				OutputItem::RoundResult {
					round: 2,
					reason: "no new code".into(),
					new_entry_points: 3,
					new_window_images: 1,
				},
			),
			(
				"[port] ps2run exited with code 139",
				OutputItem::Ps2RunExit { code: 139 },
			),
			(
				"[port] ps2run exited with code -1",
				OutputItem::Ps2RunExit { code: -1 },
			),
			("boots SCUS_974.81", OutputItem::Boots("SCUS_974.81".into())),
			(
				"[port] boots SCUS_974.81",
				OutputItem::Boots("SCUS_974.81".into()),
			),
			(
				"PCSX2 patch files for it end in _1A2B3C4D.pnach",
				OutputItem::PnachCrc("1A2B3C4D".into()),
			),
			("round x: nope", OutputItem::Other),
			("compiling foo.cpp", OutputItem::Other),
			("", OutputItem::Other),
		];
		for (line, want) in table {
			let got = classify(line);
			assert_eq!(got, want, "{line:?}");
		}
	}

	#[test]
	fn unknown_stage_totals_are_warnings() {
		assert!(matches!(
			classify("== [1/7] x"),
			OutputItem::UnexpectedStage(_)
		));
	}

	#[test]
	fn malformed_variants_fall_through_to_other() {
		for l in [
			"round 1: reason, x new entry points, 2 new window images",
			"round 1: reason, 2 new entry points",
			"[port] testing round a of at most 8",
			"[port] ps2run exited with code x",
			"boots ",
			"end in _.pnach",
			"end in _zz.pnach",
			"end in _123456789012345678.pnach",
		] {
			assert_eq!(classify(l), OutputItem::Other, "{l:?}");
		}
	}

	#[test]
	fn ten_mebibytes_parse_quickly() {
		let line = b"round 3: no new code, 12 new entry points, 4 new window images\r\n";
		let mut stream = Vec::new();
		while stream.len() < 10 * 1024 * 1024 {
			stream.extend_from_slice(line);
		}
		let start = std::time::Instant::now();
		let mut a = LineAssembler::new();
		let mut out = Vec::new();
		let mut results = 0_usize;
		for chunk in stream.chunks(4096) {
			a.push(chunk, &mut out);
			for l in out.drain(..) {
				if matches!(classify(&l), OutputItem::RoundResult { .. }) {
					results += 1;
				}
			}
		}
		assert!(results > 100_000);
		assert!(start.elapsed() < std::time::Duration::from_secs(5));
	}

	proptest! {
		#[test]
		fn assembler_never_panics_and_respects_the_cap(
			data in proptest::collection::vec(any::<u8>(), 0..2048),
			cut in 1_usize..64,
		) {
			let mut a = LineAssembler::new();
			let mut out = Vec::new();
			for chunk in data.chunks(cut) {
				a.push(chunk, &mut out);
			}
			a.finish(&mut out);
			for l in &out {
				prop_assert!(l.len() <= MAX_LINE_BYTES);
				let _ = classify(l);
			}
		}

		#[test]
		fn chunking_does_not_change_the_lines(
			data in proptest::collection::vec(prop_oneof![Just(b'\r'), Just(b'\n'), Just(b'a'), any::<u8>()], 0..512),
			cut in 1_usize..16,
		) {
			let whole = assemble(&[&data]);
			let mut a = LineAssembler::new();
			let mut parts = Vec::new();
			for chunk in data.chunks(cut) {
				a.push(chunk, &mut parts);
			}
			a.finish(&mut parts);
			prop_assert_eq!(whole, parts);
		}

		#[test]
		fn long_lines_stay_capped(extra in 0_usize..4096) {
			let data = vec![b'q'; MAX_LINE_BYTES + extra];
			let out = assemble(&[&data]);
			prop_assert_eq!(out.len(), 1);
			prop_assert!(out[0].len() <= MAX_LINE_BYTES);
		}
	}
}
