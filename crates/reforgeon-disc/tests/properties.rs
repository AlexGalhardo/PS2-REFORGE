//! Round trips and totality: whatever the bytes, nothing panics.

#[cfg(test)]
mod suite {
	use std::sync::atomic::AtomicBool;

	use proptest::prelude::*;
	use reforgeon_disc::test_support::{ChdWriter, IsoBuilder};
	use reforgeon_disc::{DiscImage, DiscLimits, GameId, parse_system_cnf};

	const CASES: u32 = 256;

	fn exercise(bytes: &[u8]) {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("fuzz.iso");
		std::fs::write(&path, bytes).unwrap();
		let limits = DiscLimits {
			max_logical_bytes: 64 * 1024 * 1024,
			..DiscLimits::default()
		};
		let Ok(image) = DiscImage::open(&path, &limits) else {
			return;
		};
		let _ = image.identify();
		let _ = image.list_dir("/");
		let _ = image.list_dir("A/B");
		let _ = image.read_file("SYSTEM.CNF", 1 << 20);
		let _ = image.read_file("SLUS_216.72", 1 << 20);
		let _ = image.sha256(&mut |_, _| {}, &AtomicBool::new(false));
		let _ = image.export_iso(&mut Vec::new(), &mut |_, _| {}, &AtomicBool::new(false));
	}

	proptest! {
		#![proptest_config(ProptestConfig::with_cases(CASES))]

		#[test]
		fn valid_serials_are_accepted_and_round_trip(
			prefix in "[A-Z]{4}",
			digits in "[0-9]{5}",
			sep in prop::sample::select(vec!['_', '-']),
			lower in any::<bool>(),
		) {
			let canonical = format!("{prefix}-{digits}");
			let dotted = format!("{prefix}{sep}{}.{}", &digits[..3], &digits[3..]);
			let plain = format!("{prefix}{sep}{digits}");
			for raw in [dotted, plain] {
				let raw = if lower { raw.to_ascii_lowercase() } else { raw };
				let id = GameId::from_serial(&raw).unwrap();
				prop_assert_eq!(id.as_str(), canonical.as_str());
				prop_assert_eq!(GameId::new(id.as_str()).unwrap(), id.clone());
				prop_assert_eq!(id.as_str().parse::<GameId>().unwrap(), id);
			}
		}

		#[test]
		fn built_images_identify_back_to_their_inputs(
			prefix in "[A-Z]{4}",
			digits in "[0-9]{5}",
			version in "[0-9]{1,2}\\.[0-9]{2}",
			mode in prop::sample::select(vec!["NTSC", "PAL"]),
			boot_len in 0usize..9000,
		) {
			let serial = format!("{prefix}_{}.{}", &digits[..3], &digits[3..]);
			let img = IsoBuilder::new()
				.serial(&serial)
				.version(Some(&version))
				.video_mode(Some(mode))
				.boot_bytes(vec![0xab; boot_len])
				.build();
			let dir = tempfile::tempdir().unwrap();
			let path = dir.path().join("p.iso");
			std::fs::write(&path, &img).unwrap();
			let id = DiscImage::open(&path, &DiscLimits::default()).unwrap().identify().unwrap();
			prop_assert_eq!(id.game_id.as_str(), format!("{prefix}-{digits}"));
			prop_assert_eq!(id.serial_raw, serial);
			prop_assert_eq!(id.disc_version.as_deref(), Some(version.as_str()));
			prop_assert_eq!(id.video_mode.as_deref(), Some(mode));
			prop_assert_eq!(id.boot_executable.size_bytes, boot_len as u64);
		}

		#[test]
		fn random_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..70_000)) {
			exercise(&bytes);
		}

		#[test]
		fn mutated_images_never_panic(
			edits in prop::collection::vec((0usize..60_000, any::<u8>()), 1..24),
			cut in 0usize..4096,
		) {
			let mut img = IsoBuilder::new().file_in(&["A"], "B", vec![1; 3000]).build();
			for (at, value) in edits {
				let len = img.len();
				if let Some(b) = img.get_mut(at % len) {
					*b = value;
				}
			}
			img.truncate(img.len().saturating_sub(cut));
			exercise(&img);
		}

		#[test]
		fn mutated_chd_headers_and_maps_never_panic_or_balloon(
			edits in prop::collection::vec(
				(prop_oneof![0usize..124, 32usize..48, 124usize..144],
					prop_oneof![any::<u8>(), Just(0xff), Just(0xf0)]),
				1..12,
			),
			wide in (
				prop::sample::select(vec![8usize, 32, 40, 56, 60, 124]),
				prop_oneof![
					Just([0xffu8; 8]),
					Just([0, 0, 0, 0, 0xff, 0xff, 0xff, 0xf0]),
					any::<[u8; 8]>()
				],
			),
			zlib_map in any::<bool>(),
			cut in 0usize..300,
		) {
			let mut chd = ChdWriter::new(IsoBuilder::new().build()).build();
			if zlib_map {
				chd[16..20].copy_from_slice(b"zlib");
			}
			for (at, value) in edits {
				if let Some(b) = chd.get_mut(at) {
					*b = value;
				}
			}
			let (at, bytes) = wide;
			if let Some(field) = chd.get_mut(at..at + 8) {
				field.copy_from_slice(&bytes);
			}
			chd.truncate(chd.len().saturating_sub(cut));
			let started = std::time::Instant::now();
			exercise(&chd);
			// A map length or hunk count trusted from the file would allocate gigabytes
			// and take far longer than this on every case.
			prop_assert!(started.elapsed() < std::time::Duration::from_secs(5));
		}

		#[test]
		fn random_system_cnf_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..20_000)) {
			let _ = parse_system_cnf(&bytes);
		}

		#[test]
		fn structured_system_cnf_text_never_panics(
			text in "([A-Za-z0-9_.:;\\\\/\\[\\]*? =\\t\\r\\n-]|\\x{feff}){0,600}",
		) {
			let _ = parse_system_cnf(text.as_bytes());
		}
	}
}
