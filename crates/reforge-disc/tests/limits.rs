//! One test at each `DiscLimits` bound (passes) and one above it (`RF-DISC-007`).

#[cfg(test)]
mod suite {
	use std::fs;
	use std::path::PathBuf;
	use std::sync::atomic::AtomicBool;
	use std::time::{Duration, Instant};

	use reforge_disc::test_support::{ChdCorruption, ChdWriter, Corruption, IsoBuilder};
	use reforge_disc::{DiscError, DiscImage, DiscLimits};

	struct Fixture {
		_dir: tempfile::TempDir,
		path: PathBuf,
	}

	fn fixture(bytes: &[u8]) -> Fixture {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("disc.img");
		fs::write(&path, bytes).unwrap();
		Fixture { _dir: dir, path }
	}

	fn open(f: &Fixture, limits: &DiscLimits) -> Result<DiscImage, DiscError> {
		DiscImage::open(&f.path, limits)
	}

	fn code<T>(r: Result<T, DiscError>) -> Option<&'static str> {
		r.err().and_then(|e| e.code())
	}

	/// Asserts the call passes at `at` and fails with `RF-DISC-007` at `at - 1`.
	fn boundary(
		at: u64,
		set: impl Fn(&mut DiscLimits, u64),
		run: impl Fn(&DiscLimits) -> Result<(), DiscError>,
	) {
		let mut limits = DiscLimits::default();
		set(&mut limits, at);
		run(&limits).unwrap();
		set(&mut limits, at - 1);
		assert_eq!(
			code(run(&limits)),
			Some("RF-DISC-007"),
			"limit {} must fail",
			at - 1
		);
	}

	fn to_u32(v: u64) -> u32 {
		u32::try_from(v).unwrap()
	}

	#[test]
	fn max_logical_bytes() {
		let img = IsoBuilder::new().build();
		let f = fixture(&img);
		boundary(
			img.len() as u64,
			|l, v| l.max_logical_bytes = v,
			|l| open(&f, l).map(|_| ()),
		);
	}

	#[test]
	fn max_dir_depth() {
		let f = fixture(
			&IsoBuilder::new()
				.file_in(&["A", "B", "C"], "F.BIN", vec![1])
				.build(),
		);
		boundary(
			4,
			|l, v| l.max_dir_depth = u8::try_from(v).unwrap(),
			|l| open(&f, l)?.read_file("A/B/C/F.BIN", 10).map(|_| ()),
		);
	}

	#[test]
	fn max_dir_extent_bytes() {
		let img = IsoBuilder::new()
			.corrupt(Corruption::ManyEntries(100))
			.build();
		let root_len = u64::from(u32::from_le_bytes(
			img[16 * 2048 + 156 + 10..16 * 2048 + 156 + 14]
				.try_into()
				.unwrap(),
		));
		assert!(root_len > 2048 && root_len % 2048 == 0);
		let f = fixture(&img);
		boundary(
			root_len,
			|l, v| l.max_dir_extent_bytes = to_u32(v),
			|l| open(&f, l)?.list_dir("/").map(|_| ()),
		);
	}

	#[test]
	fn max_entries_per_dir() {
		let f = fixture(
			&IsoBuilder::new()
				.corrupt(Corruption::ManyEntries(50))
				.build(),
		);
		// ".", "..", SYSTEM.CNF, the boot file and 50 extra files.
		boundary(
			54,
			|l, v| l.max_entries_per_dir = to_u32(v),
			|l| open(&f, l)?.list_dir("/").map(|_| ()),
		);
	}

	#[test]
	fn max_entries_visited() {
		let f = fixture(
			&IsoBuilder::new()
				.corrupt(Corruption::ManyEntries(50))
				.build(),
		);
		boundary(
			54,
			|l, v| l.max_entries_visited = to_u32(v),
			|l| open(&f, l)?.read_file("SYSTEM.CNF", 1 << 20).map(|_| ()),
		);
	}

	#[test]
	fn max_volume_descriptors() {
		let f = fixture(&IsoBuilder::new().build());
		// The primary descriptor and the terminator.
		boundary(
			2,
			|l, v| l.max_volume_descriptors = u8::try_from(v).unwrap(),
			|l| open(&f, l).map(|_| ()),
		);
	}

	#[test]
	fn max_system_cnf_bytes() {
		let f = fixture(&IsoBuilder::new().build());
		let size = open(&f, &DiscLimits::default())
			.unwrap()
			.read_file("SYSTEM.CNF", 1 << 20)
			.unwrap()
			.len() as u64;
		boundary(
			size,
			|l, v| l.max_system_cnf_bytes = to_u32(v),
			|l| open(&f, l)?.identify().map(|_| ()),
		);
	}

	#[test]
	fn max_read_file_bytes() {
		let f = fixture(&IsoBuilder::new().boot_bytes(vec![5; 3000]).build());
		boundary(
			3000,
			|l, v| l.max_read_file_bytes = v,
			|l| open(&f, l)?.read_file("SLUS_216.72", u64::MAX).map(|_| ()),
		);
	}

	#[test]
	fn max_chd_hunk_bytes() {
		let f = fixture(&ChdWriter::new(IsoBuilder::new().build()).build());
		boundary(
			4096,
			|l, v| l.max_chd_hunk_bytes = to_u32(v),
			|l| open(&f, l).map(|_| ()),
		);
	}

	#[test]
	fn chd_cache_bytes_bounds_memory_without_failing() {
		let f = fixture(&ChdWriter::new(IsoBuilder::new().build()).build());
		for bytes in [0, 4096, 1 << 20] {
			let limits = DiscLimits {
				chd_cache_bytes: bytes,
				..DiscLimits::default()
			};
			assert!(open(&f, &limits).unwrap().identify().is_ok(), "{bytes}");
		}
	}

	#[test]
	fn zero_length_record_storm_is_bounded() {
		// 2048 zero sectors is exactly the default 4 MiB directory cap.
		let f = fixture(
			&IsoBuilder::new()
				.corrupt(Corruption::ZeroRecordStorm(2047))
				.build(),
		);
		let start = Instant::now();
		let image = open(&f, &DiscLimits::default()).unwrap();
		assert_eq!(image.list_dir("/").unwrap().len(), 2);
		assert!(start.elapsed() < Duration::from_secs(5));
		let f = fixture(
			&IsoBuilder::new()
				.corrupt(Corruption::ZeroRecordStorm(2048))
				.build(),
		);
		let e = open(&f, &DiscLimits::default()).unwrap().list_dir("/");
		assert_eq!(code(e), Some("RF-DISC-007"));
	}

	#[test]
	fn truncated_images_fail_without_panicking() {
		let img = IsoBuilder::new().boot_bytes(vec![7; 20_000]).build();
		for cut in [1, 100, 2048, 10_000, 19_000] {
			let f = fixture(&img[..img.len() - cut]);
			match open(&f, &DiscLimits::default()) {
				Ok(image) => {
					let r = image.read_file("SLUS_216.72", 1 << 20);
					assert_eq!(code(r), Some("RF-DISC-004"), "cut {cut}");
					let _ = image.identify();
					let sink =
						image.export_iso(&mut Vec::new(), &mut |_, _| {}, &AtomicBool::new(false));
					assert!(sink.is_ok(), "export copies the bytes that exist");
				}
				Err(e) => assert!(e.code().is_some(), "cut {cut}"),
			}
		}
		let f = fixture(&img[..16 * 2048 + 3]);
		assert!(code(open(&f, &DiscLimits::default())).is_some());
	}

	#[test]
	fn identify_on_a_2_gib_sparse_image_is_fast() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("big.iso");
		fs::write(&path, IsoBuilder::new().build()).unwrap();
		let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
		file.set_len(2 * 1024 * 1024 * 1024).unwrap();
		drop(file);
		let start = Instant::now();
		let image = DiscImage::open(&path, &DiscLimits::default()).unwrap();
		let identity = image.identify().unwrap();
		assert!(
			start.elapsed() < Duration::from_secs(1),
			"took {:?}",
			start.elapsed()
		);
		assert_eq!(identity.image_size_bytes, 2 * 1024 * 1024 * 1024);
	}

	fn everything_maxed() -> DiscLimits {
		DiscLimits {
			max_logical_bytes: u64::MAX,
			max_dir_depth: u8::MAX,
			max_dir_extent_bytes: u32::MAX,
			max_entries_per_dir: u32::MAX,
			max_entries_visited: u32::MAX,
			max_volume_descriptors: u8::MAX,
			max_system_cnf_bytes: u32::MAX,
			max_read_file_bytes: u64::MAX,
			max_chd_hunk_bytes: u32::MAX,
			chd_cache_bytes: u64::MAX,
		}
	}

	#[test]
	fn limits_set_to_the_maximum_are_clamped_to_a_hard_ceiling() {
		let f = fixture(
			&ChdWriter::new(IsoBuilder::new().build())
				.corrupt(ChdCorruption::HugeLogicalBytes)
				.build(),
		);
		assert_eq!(code(open(&f, &everything_maxed())), Some("RF-DISC-007"));

		let ok = fixture(&ChdWriter::new(IsoBuilder::new().build()).build());
		let image = open(&ok, &everything_maxed()).unwrap();
		assert!(image.identify().is_ok());
	}
}
