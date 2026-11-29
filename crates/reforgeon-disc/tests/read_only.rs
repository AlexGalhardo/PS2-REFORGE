//! The source image is never modified and no sibling file appears, on any path.

#[cfg(test)]
mod suite {
	use std::fs;
	use std::path::Path;
	use std::sync::atomic::AtomicBool;
	use std::time::SystemTime;

	use reforgeon_disc::test_support::{CdTrack, ChdCorruption, ChdWriter, Corruption, IsoBuilder};
	use reforgeon_disc::{DiscImage, DiscLimits};

	#[derive(Debug, PartialEq, Eq)]
	struct Snapshot {
		size: u64,
		modified: SystemTime,
		content: Vec<u8>,
		siblings: Vec<String>,
	}

	fn snapshot(path: &Path) -> Snapshot {
		let meta = fs::metadata(path).unwrap();
		let mut siblings: Vec<String> = fs::read_dir(path.parent().unwrap())
			.unwrap()
			.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
			.collect();
		siblings.sort();
		Snapshot {
			size: meta.len(),
			modified: meta.modified().unwrap(),
			content: fs::read(path).unwrap(),
			siblings,
		}
	}

	/// Calls every public operation; returns how many of them succeeded.
	fn exercise(path: &Path) -> usize {
		let limits = DiscLimits::default();
		let Ok(image) = DiscImage::open(path, &limits) else {
			return 0;
		};
		let cancel = AtomicBool::new(false);
		let mut ok = 1;
		ok += usize::from(image.identify().is_ok());
		ok += usize::from(image.list_dir("/").is_ok());
		ok += usize::from(image.list_dir("SUB").is_ok());
		ok += usize::from(image.list_dir("LOOP").is_ok());
		ok += usize::from(image.read_file("SYSTEM.CNF", 1 << 20).is_ok());
		ok += usize::from(image.read_file("SLUS_216.72", 1 << 20).is_ok());
		ok += usize::from(image.read_file("MISSING", 1 << 20).is_ok());
		ok += usize::from(image.sha256(&mut |_, _| {}, &cancel).is_ok());
		ok += usize::from(
			image
				.export_iso(&mut Vec::new(), &mut |_, _| {}, &cancel)
				.is_ok(),
		);
		let _ = (image.format(), image.file_size(), image.logical_sectors());
		ok
	}

	fn check(name: &str, bytes: &[u8]) -> usize {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("disc.iso");
		fs::write(&path, bytes).unwrap();
		let before = snapshot(&path);
		let ok = exercise(&path);
		assert_eq!(
			before,
			snapshot(&path),
			"{name}: source or directory changed"
		);
		ok
	}

	#[test]
	fn valid_image_is_untouched_by_every_call() {
		let ok = check("valid", &IsoBuilder::new().build());
		assert_eq!(
			ok, 7,
			"open, identify, list_dir, two read_file, sha256 and export succeed"
		);
	}

	#[test]
	fn every_corrupt_variant_is_untouched() {
		let variants = [
			Corruption::EndianMismatch,
			Corruption::BlockSize4096,
			Corruption::MissingTerminator,
			Corruption::NoPrimaryVolume,
			Corruption::DirectoryLoop,
			Corruption::ExtentBeyondEnd,
			Corruption::ManyEntries(50),
			Corruption::SeparatorNames,
		];
		for c in variants {
			check(&format!("{c:?}"), &IsoBuilder::new().corrupt(c).build());
		}
	}

	#[test]
	fn chd_images_are_untouched() {
		let iso = IsoBuilder::new().build();
		assert_eq!(check("chd dvd", &ChdWriter::new(iso.clone()).build()), 7);
		let cd = ChdWriter::new(iso.clone()).cd_style(CdTrack::Mode2Raw);
		assert_eq!(check("chd cd", &cd.build()), 7);
		for c in [
			ChdCorruption::OversizeHunk,
			ChdCorruption::ImpossibleMap,
			ChdCorruption::Parent,
			ChdCorruption::TruncatedHunks,
		] {
			check(
				&format!("{c:?}"),
				&ChdWriter::new(iso.clone()).corrupt(c).build(),
			);
		}
	}

	#[test]
	fn rejected_inputs_are_untouched() {
		let img = IsoBuilder::new().build();
		check("truncated", &img[..img.len() - 3000]);
		check("garbage", &vec![0xa5; 70_000]);
		check("chd magic", b"MComprHD\0\0\0\0\0\0\0\0");
		check("empty", b"");
	}
}
