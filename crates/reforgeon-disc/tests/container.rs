//! The container API: sector sources, the ISO 9660 volume and format detection, used the way a
//! second console would use them, with nothing from the PS2 module.

#[cfg(test)]
mod suite {
	use std::fs::File;

	use proptest::prelude::*;
	use reforgeon_disc::test_support::{ChdWriter, IsoBuilder};
	use reforgeon_disc::{
		ChdSource, DiscError, DiscImage, DiscLimits, ImageFormat, Iso9660, IsoSource, SECTOR_BYTES,
		SectorSource, detect_format,
	};

	/// A source that is not a file: the sectors of a byte vector.
	struct MemSource(Vec<u8>);

	impl SectorSource for MemSource {
		fn logical_sectors(&self) -> u64 {
			(self.0.len() as u64).div_ceil(SECTOR_BYTES as u64)
		}

		fn read_sector(&mut self, lba: u64, buf: &mut [u8; SECTOR_BYTES]) -> Result<(), DiscError> {
			let start = usize::try_from(lba)
				.ok()
				.and_then(|l| l.checked_mul(SECTOR_BYTES));
			let chunk = start
				.and_then(|s| s.checked_add(SECTOR_BYTES).map(|e| (s, e)))
				.and_then(|(s, e)| self.0.get(s..e))
				.ok_or(DiscError::MalformedIso(
					"extent beyond the end of the image",
				))?;
			buf.copy_from_slice(chunk);
			Ok(())
		}
	}

	/// A source whose every read fails the way a broken device does.
	struct Failing;

	impl SectorSource for Failing {
		fn logical_sectors(&self) -> u64 {
			1000
		}

		fn read_sector(
			&mut self,
			_lba: u64,
			_buf: &mut [u8; SECTOR_BYTES],
		) -> Result<(), DiscError> {
			Err(DiscError::Io {
				kind: std::io::ErrorKind::UnexpectedEof,
				context: "reading a sector",
			})
		}
	}

	fn iso_file(builder: &IsoBuilder) -> (tempfile::TempDir, std::path::PathBuf) {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("disc.bin");
		builder.write_to(&path).unwrap();
		(dir, path)
	}

	fn sample() -> IsoBuilder {
		IsoBuilder::new()
			.file("A.TXT", vec![7; 5000])
			.file_in(&["D1", "D2"], "B.BIN", vec![9; 100])
	}

	#[test]
	fn container_sector_size_is_the_iso_logical_sector() {
		assert_eq!(SECTOR_BYTES, 2048);
	}

	#[test]
	fn container_detects_the_format_by_content_and_not_by_name() {
		let (dir, iso) = iso_file(&sample());
		let chd = dir.path().join("disc.iso");
		ChdWriter::new(sample().build()).write_to(&chd).unwrap();
		assert_eq!(
			detect_format(&mut File::open(&iso).unwrap()).unwrap(),
			ImageFormat::Iso
		);
		assert_eq!(
			detect_format(&mut File::open(&chd).unwrap()).unwrap(),
			ImageFormat::Chd
		);
		let junk = dir.path().join("junk.iso");
		std::fs::write(&junk, b"hello").unwrap();
		let e = detect_format(&mut File::open(&junk).unwrap()).unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-002"));
	}

	#[test]
	fn container_iso_source_serves_sectors_and_refuses_beyond_the_end() {
		let image = sample().build();
		let (_dir, path) = iso_file(&sample());
		let mut source =
			IsoSource::open(File::open(&path).unwrap(), &DiscLimits::default()).unwrap();
		assert_eq!(
			source.logical_sectors(),
			(image.len() / SECTOR_BYTES) as u64
		);
		let mut sector = [0u8; SECTOR_BYTES];
		for lba in 0..source.logical_sectors() {
			source.read_sector(lba, &mut sector).unwrap();
			let at = usize::try_from(lba).unwrap() * SECTOR_BYTES;
			assert_eq!(&sector[..], &image[at..at + SECTOR_BYTES], "sector {lba}");
		}
		let e = source
			.read_sector(source.logical_sectors(), &mut sector)
			.unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-004"));
		let e = source.read_sector(u64::MAX, &mut sector).unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-004"));
	}

	#[test]
	fn container_iso_source_applies_the_size_limit_before_anything_is_read() {
		let (_dir, path) = iso_file(&sample());
		let small = DiscLimits {
			max_logical_bytes: 4096,
			..DiscLimits::default()
		};
		let e = IsoSource::open(File::open(&path).unwrap(), &small)
			.err()
			.unwrap();
		assert_eq!(e.code(), Some("RF-DISC-007"));
		let wild = DiscLimits {
			max_logical_bytes: u64::MAX,
			..DiscLimits::default()
		};
		assert!(IsoSource::open(File::open(&path).unwrap(), &wild).is_ok());
	}

	#[test]
	fn container_chd_source_serves_the_same_sectors_as_the_iso() {
		let image = sample().build();
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("disc.chd");
		ChdWriter::new(image.clone()).write_to(&path).unwrap();
		let mut source =
			ChdSource::open(File::open(&path).unwrap(), &DiscLimits::default()).unwrap();
		assert_eq!(
			source.logical_sectors(),
			(image.len() / SECTOR_BYTES) as u64
		);
		let mut sector = [0u8; SECTOR_BYTES];
		for lba in 0..source.logical_sectors() {
			source.read_sector(lba, &mut sector).unwrap();
			let at = usize::try_from(lba).unwrap() * SECTOR_BYTES;
			assert_eq!(&sector[..], &image[at..at + SECTOR_BYTES], "sector {lba}");
		}
		assert!(
			source
				.read_sector(source.logical_sectors(), &mut sector)
				.is_err()
		);
	}

	#[test]
	fn container_chd_source_applies_the_hunk_limit_whatever_the_caller_sets() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("disc.chd");
		ChdWriter::new(sample().build()).write_to(&path).unwrap();
		let tight = DiscLimits {
			max_chd_hunk_bytes: 512,
			..DiscLimits::default()
		};
		let e = ChdSource::open(File::open(&path).unwrap(), &tight)
			.err()
			.unwrap();
		assert_eq!(e.code(), Some("RF-DISC-007"));
		let wild = DiscLimits {
			max_chd_hunk_bytes: u32::MAX,
			chd_cache_bytes: u64::MAX,
			max_logical_bytes: u64::MAX,
			..DiscLimits::default()
		};
		assert!(ChdSource::open(File::open(&path).unwrap(), &wild).is_ok());
	}

	#[test]
	fn container_volume_over_a_source_that_is_not_a_file_matches_the_disc_image() {
		let builder = sample().volume_id("MY_VOLUME");
		let image = builder.build();
		let (_dir, path) = iso_file(&builder);
		let disc = DiscImage::open(&path, &DiscLimits::default()).unwrap();
		let volume = Iso9660::open(Box::new(MemSource(image)), &DiscLimits::default()).unwrap();
		assert_eq!(volume.volume_id(), "MY_VOLUME");
		assert_eq!(volume.logical_sectors(), disc.logical_sectors());
		for dir in ["/", "", "D1", "D1/D2", "d1/d2"] {
			assert_eq!(
				volume.list_dir(dir).unwrap(),
				disc.list_dir(dir).unwrap(),
				"{dir:?}"
			);
		}
		for (file, cap) in [
			("A.TXT", 1 << 20),
			("D1/D2/B.BIN", 1 << 20),
			("SYSTEM.CNF", 1 << 20),
		] {
			assert_eq!(
				volume.read_file(file, cap).unwrap(),
				disc.read_file(file, cap).unwrap(),
				"{file}"
			);
		}
		assert_eq!(
			volume.read_file("A.TXT", 4999).unwrap_err().code(),
			Some("RF-DISC-007")
		);
		assert_eq!(
			volume.read_file("D1", 10).unwrap_err().code(),
			Some("RF-DISC-001")
		);
		assert_eq!(
			volume.read_file("NOPE", 10).unwrap_err().code(),
			Some("RF-DISC-001")
		);
		assert_eq!(
			volume.list_dir("A.TXT").unwrap_err().code(),
			Some("RF-DISC-001")
		);
	}

	#[test]
	fn container_volume_reports_what_the_source_reports() {
		let e = Iso9660::open(Box::new(Failing), &DiscLimits::default())
			.err()
			.unwrap();
		assert_eq!(e.code(), Some("RF-DISC-001"));
		let e = Iso9660::open(
			Box::new(MemSource(vec![0; SECTOR_BYTES * 40])),
			&DiscLimits::default(),
		)
		.err()
		.unwrap();
		assert_eq!(e.code(), Some("RF-DISC-004"));
	}

	/// A valid image whose source reports a chosen number of sectors.
	struct Claims(MemSource, u64);

	impl SectorSource for Claims {
		fn logical_sectors(&self) -> u64 {
			self.1
		}

		fn read_sector(&mut self, lba: u64, buf: &mut [u8; SECTOR_BYTES]) -> Result<(), DiscError> {
			self.0.read_sector(lba, buf)
		}
	}

	#[test]
	fn container_volume_applies_the_size_limit_to_any_source() {
		let image = sample().build();
		let sectors = 2 * (image.len() / SECTOR_BYTES) as u64;
		let open = |claimed: u64, max_logical_bytes: u64| {
			let limits = DiscLimits {
				max_logical_bytes,
				..DiscLimits::default()
			};
			let source = Box::new(Claims(MemSource(image.clone()), claimed));
			Iso9660::open(source, &limits)
				.map(|_| ())
				.map_err(|e| e.code())
		};
		let exact = sectors * SECTOR_BYTES as u64;
		assert_eq!(open(sectors, exact), Ok(()));
		assert_eq!(open(sectors + 1, exact), Err(Some("RF-DISC-007")));
		assert_eq!(
			open(sectors, exact - 1),
			Ok(()),
			"a partial last sector counts as one sector, as in an ISO file"
		);
		let ceiling = reforgeon_disc::ceiling::LOGICAL_BYTES / SECTOR_BYTES as u64;
		assert_eq!(open(ceiling, u64::MAX), Ok(()));
		assert_eq!(open(ceiling + 1, u64::MAX), Err(Some("RF-DISC-007")));
		assert_eq!(open(u64::MAX, u64::MAX), Err(Some("RF-DISC-007")));
	}

	#[test]
	fn container_volume_keeps_the_limits_of_the_disc_crate() {
		let image = IsoBuilder::new().file("A.TXT", vec![1; 5000]).build();
		let small_reads = DiscLimits {
			max_read_file_bytes: 100,
			..DiscLimits::default()
		};
		let volume = Iso9660::open(Box::new(MemSource(image.clone())), &small_reads).unwrap();
		assert_eq!(
			volume.read_file("A.TXT", u64::MAX).unwrap_err().code(),
			Some("RF-DISC-007")
		);
		let cnf = volume.read_file("SYSTEM.CNF", u64::MAX).unwrap();
		assert!(cnf.starts_with(b"BOOT2"));
		let one_entry = DiscLimits {
			max_entries_per_dir: 1,
			..DiscLimits::default()
		};
		let volume = Iso9660::open(Box::new(MemSource(image.clone())), &one_entry).unwrap();
		assert_eq!(
			volume.list_dir("/").unwrap_err().code(),
			Some("RF-DISC-007")
		);
		let few = DiscLimits {
			max_volume_descriptors: 1,
			..DiscLimits::default()
		};
		let e = Iso9660::open(Box::new(MemSource(image.clone())), &few)
			.err()
			.unwrap();
		assert_eq!(e.code(), Some("RF-DISC-007"));
		let wild = DiscLimits {
			max_read_file_bytes: u64::MAX,
			max_dir_extent_bytes: u32::MAX,
			..DiscLimits::default()
		};
		let volume = Iso9660::open(Box::new(MemSource(image)), &wild).unwrap();
		assert_eq!(volume.read_file("A.TXT", u64::MAX).unwrap().len(), 5000);
	}

	proptest! {
		#![proptest_config(ProptestConfig::with_cases(128))]

		#[test]
		fn container_volume_never_panics_on_arbitrary_sectors(
			head in prop::collection::vec(any::<u8>(), 0..4096),
			pad in 0usize..40,
		) {
			let mut bytes = vec![0u8; SECTOR_BYTES * 16];
			bytes.extend_from_slice(&head);
			bytes.resize(bytes.len() + pad * SECTOR_BYTES, 0);
			if let Ok(volume) = Iso9660::open(Box::new(MemSource(bytes)), &DiscLimits::default()) {
				let _ = volume.list_dir("/");
				let _ = volume.list_dir("A/B/C");
				let _ = volume.read_file("SYSTEM.CNF", 1 << 20);
			}
		}

		#[test]
		fn container_volume_survives_single_byte_damage_of_a_valid_image(at in 0usize..60_000, value in any::<u8>()) {
			let mut image = sample().build();
			let at = at % image.len();
			image[at] = value;
			if let Ok(volume) = Iso9660::open(Box::new(MemSource(image)), &DiscLimits::default()) {
				let _ = volume.list_dir("/");
				let _ = volume.list_dir("D1/D2");
				let _ = volume.read_file("A.TXT", 1 << 20);
			}
		}
	}
}
