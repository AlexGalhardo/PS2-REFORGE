//! Property tests: codec round trips and no-panic guarantees, diff symmetry
//! and bounds, parser robustness. Every property runs at least 256 cases.

use proptest::collection::vec;
use proptest::prelude::*;
use reforgeon_oracle::checkpoint::{CheckpointFile, MemoryRange};
use reforgeon_oracle::diff::diff_ranges;
use reforgeon_oracle::snapshot::{decode_snapshot, encode_snapshot};
use reforgeon_oracle::wire::{
	EmuStatus, Reply, Request, decode_reply, decode_requests, encode_batch, encode_reply,
	parse_size_header, read_message,
};

fn config() -> ProptestConfig {
	ProptestConfig::with_cases(256)
}

fn read_request() -> impl Strategy<Value = Request> {
	prop_oneof![
		any::<u32>().prop_map(Request::Read8),
		any::<u32>().prop_map(Request::Read16),
		any::<u32>().prop_map(Request::Read32),
		any::<u32>().prop_map(Request::Read64),
	]
}

fn info_request() -> impl Strategy<Value = Request> {
	prop_oneof![
		Just(Request::Version),
		Just(Request::Title),
		Just(Request::GameId),
		Just(Request::Status),
	]
}

/// A read request paired with a reply of the right type.
fn read_pair() -> impl Strategy<Value = (Request, Reply)> {
	prop_oneof![
		(any::<u32>(), any::<u8>()).prop_map(|(a, v)| (Request::Read8(a), Reply::U8(v))),
		(any::<u32>(), any::<u16>()).prop_map(|(a, v)| (Request::Read16(a), Reply::U16(v))),
		(any::<u32>(), any::<u32>()).prop_map(|(a, v)| (Request::Read32(a), Reply::U32(v))),
		(any::<u32>(), any::<u64>()).prop_map(|(a, v)| (Request::Read64(a), Reply::U64(v))),
	]
}

proptest! {
	#![proptest_config(config())]

	#[test]
	fn read_batches_round_trip(reqs in vec(read_request(), 1..64)) {
		let bytes = encode_batch(&reqs).expect("encode");
		prop_assert_eq!(decode_requests(&bytes).expect("decode"), reqs);
	}

	#[test]
	fn single_info_requests_round_trip(req in info_request()) {
		let bytes = encode_batch(&[req]).expect("encode");
		prop_assert_eq!(decode_requests(&bytes).expect("decode"), vec![req]);
	}

	#[test]
	fn replies_round_trip(pairs in vec(read_pair(), 1..32)) {
		let (reqs, replies): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
		let bytes = encode_reply(&replies).expect("encode");
		prop_assert_eq!(decode_reply(&reqs, &bytes).expect("decode"), replies);
	}

	#[test]
	fn status_replies_round_trip(code in 0_u8..3) {
		let status = match code {
			0 => EmuStatus::Running,
			1 => EmuStatus::Paused,
			_ => EmuStatus::Shutdown,
		};
		let bytes = encode_reply(&[Reply::Status(status)]).expect("encode");
		prop_assert_eq!(decode_reply(&[Request::Status], &bytes).expect("decode"), vec![Reply::Status(status)]);
	}

	#[test]
	fn text_replies_round_trip(req in prop_oneof![Just(Request::Version), Just(Request::Title), Just(Request::GameId)], text in "[ -~]{0,64}") {
		let text = text.trim_end_matches('\0').to_owned();
		let bytes = encode_reply(&[Reply::Text(text.clone())]).expect("encode");
		prop_assert_eq!(decode_reply(&[req], &bytes).expect("decode"), vec![Reply::Text(text)]);
	}

	#[test]
	fn codec_never_panics_on_random_bytes(
		bytes in vec(any::<u8>(), 0..2048),
		reqs in vec(prop_oneof![read_request(), info_request()], 0..8),
	) {
		let _ = decode_requests(&bytes);
		let _ = decode_reply(&reqs, &bytes);
		let mut slice: &[u8] = &bytes;
		let _ = read_message(&mut slice);
		if let [a, b, c, d, ..] = bytes[..] {
			let _ = parse_size_header([a, b, c, d]);
		}
	}

	#[test]
	fn well_framed_garbage_never_panics(body in vec(any::<u8>(), 1..512)) {
		let size = u32::try_from(body.len() + 4).expect("small");
		let mut msg = size.to_le_bytes().to_vec();
		msg.extend_from_slice(&body);
		let _ = decode_requests(&msg);
		let _ = decode_reply(&[Request::Read32(0), Request::Read8(1)], &msg);
		let _ = decode_reply(&[Request::Version], &msg);
		let mut slice: &[u8] = &msg;
		prop_assert!(read_message(&mut slice).is_ok());
	}

	#[test]
	fn diff_is_symmetric_and_bounded(
		a in vec(any::<u8>(), 0..600),
		flips in vec((0_usize..600, any::<u8>()), 0..40),
		base in 0_u32..0x1000_0000,
		mask_start in 0_u32..700,
		mask_len in 0_u32..100,
		max_runs in 0_usize..8,
	) {
		let mut b = a.clone();
		for (i, v) in &flips {
			if let Some(slot) = b.get_mut(*i) {
				*slot = v.wrapping_add(1);
			}
		}
		let mask = [MemoryRange { address: base + mask_start, length: mask_len }];
		let forward = diff_ranges(&a, &b, base, &mask, max_runs);
		let backward = diff_ranges(&b, &a, base, &mask, max_runs);
		prop_assert_eq!(&forward, &backward);
		prop_assert!(forward.runs.len() <= max_runs);

		let masked = |i: usize| {
			let addr = u64::from(base) + i as u64;
			addr >= u64::from(base + mask_start) && addr < u64::from(base + mask_start) + u64::from(mask_len)
		};
		let expected: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i] && !masked(i)).collect();
		prop_assert_eq!(forward.mismatch_bytes, expected.len() as u64);
		prop_assert_eq!(
			forward.first_address,
			expected.first().map(|i| base + u32::try_from(*i).expect("small"))
		);
		let recorded: u64 = forward.runs.iter().map(|r| u64::from(r.1)).sum();
		prop_assert!(recorded <= forward.mismatch_bytes);
		prop_assert_eq!(forward.runs_truncated, recorded < forward.mismatch_bytes);
	}

	#[test]
	fn diff_of_equal_inputs_is_empty(a in vec(any::<u8>(), 0..300), base in any::<u32>()) {
		let d = diff_ranges(&a, &a, base, &[], 4);
		prop_assert_eq!(d.mismatch_bytes, 0);
		prop_assert_eq!(d.first_address, None);
	}

	#[test]
	fn checkpoint_parsing_never_panics_on_random_text(text in any::<String>()) {
		let _ = CheckpointFile::from_toml(&text);
	}

	#[test]
	fn checkpoint_parsing_survives_mutated_valid_text(
		cut in 0_usize..140,
		junk in "[ -~]{0,8}",
	) {
		let valid = "[[checkpoint]]\nname = \"boot\"\nranges = [{ address = 0x100000, length = 4096 }, { address = 0x200000, length = 16 }]\n";
		let end = cut.min(valid.len());
		let mutated = format!("{}{junk}{}", &valid[..end], &valid[end..]);
		let _ = CheckpointFile::from_toml(&mutated);
		let _ = CheckpointFile::from_toml(&valid[..end]);
	}

	#[test]
	fn snapshot_decoder_never_panics(bytes in vec(any::<u8>(), 0..512)) {
		let _ = decode_snapshot(&bytes);
		let mut with_magic = b"RFSNAP2\0".to_vec();
		with_magic.extend_from_slice(&bytes);
		let _ = decode_snapshot(&with_magic);
	}

	#[test]
	fn snapshots_round_trip(
		parts in vec(vec(any::<u8>(), 1..64), 1..6),
	) {
		let ranges: Vec<_> = parts
			.into_iter()
			.enumerate()
			.map(|(i, bytes)| {
				let address = u32::try_from(i).expect("small") * 0x1000;
				let length = u32::try_from(bytes.len()).expect("small");
				(MemoryRange { address, length }, bytes)
			})
			.collect();
		let encoded = encode_snapshot("boot", &ranges).expect("encode");
		let decoded = decode_snapshot(&encoded).expect("decode");
		prop_assert_eq!(decoded.checkpoint, "boot");
		prop_assert_eq!(decoded.ranges, ranges);
	}
}
