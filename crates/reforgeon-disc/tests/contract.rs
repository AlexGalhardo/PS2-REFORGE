//! The public contract of EPIC-002 section 7, used end to end and nothing else.

#[cfg(test)]
mod suite {
	use std::io::Write;
	use std::path::Path;
	use std::sync::atomic::AtomicBool;

	use reforgeon_disc::test_support::IsoBuilder;
	use reforgeon_disc::{
		BootExecutable, DirEntry, DiscError, DiscImage, DiscLimits, ExportReport, GameId, Identity,
		ImageFormat, Media, Region, Sha256Hex, parse_system_cnf,
	};

	type HashFn =
		fn(&DiscImage, &mut dyn FnMut(u64, u64), &AtomicBool) -> Result<Sha256Hex, DiscError>;
	type ExportFn = fn(
		&DiscImage,
		&mut dyn Write,
		&mut dyn FnMut(u64, u64),
		&AtomicBool,
	) -> Result<ExportReport, DiscError>;

	/// Fails to compile if any signature of section 7 drifts.
	#[test]
	fn signatures_match_the_contract() {
		let _: fn(&Path, &DiscLimits) -> Result<DiscImage, DiscError> = DiscImage::open;
		let _: fn(&DiscImage) -> ImageFormat = DiscImage::format;
		let _: fn(&DiscImage) -> u64 = DiscImage::file_size;
		let _: fn(&DiscImage) -> u64 = DiscImage::logical_sectors;
		let _: fn(&DiscImage) -> Result<Identity, DiscError> = DiscImage::identify;
		let _: fn(&DiscImage, &str) -> Result<Vec<DirEntry>, DiscError> = DiscImage::list_dir;
		let _: fn(&DiscImage, &str, u64) -> Result<Vec<u8>, DiscError> = DiscImage::read_file;
		let _: HashFn = DiscImage::sha256;
		let _: ExportFn = DiscImage::export_iso;
		let _: fn(&[u8]) -> Result<reforgeon_disc::SystemCnf, DiscError> = parse_system_cnf;
		let _: fn(&DiscError) -> Option<&'static str> = DiscError::code;
		let _: fn(Region) -> &'static str = Region::as_str;
		let _: fn(Media) -> &'static str = Media::as_str;
		let _ = DiscLimits::default();
		let boot = BootExecutable {
			name: String::new(),
			size_bytes: 0,
		};
		assert_eq!(boot.size_bytes, 0);
	}

	#[test]
	fn open_identify_hash_and_export_end_to_end() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("game.iso");
		IsoBuilder::new()
			.serial("SCUS_974.81")
			.version(Some("1.01"))
			.video_mode(Some("NTSC"))
			.boot_bytes(vec![0x5a; 6000])
			.volume_id("CONTRACT")
			.write_to(&path)
			.unwrap();

		let image = DiscImage::open(&path, &DiscLimits::default()).unwrap();
		assert_eq!(image.format(), ImageFormat::Iso);
		assert_eq!(image.file_size(), std::fs::metadata(&path).unwrap().len());
		assert_eq!(image.logical_sectors() * 2048, image.file_size());

		let id = image.identify().unwrap();
		assert_eq!(id.game_id, GameId::new("SCUS-97481").unwrap());
		assert_eq!(id.serial_raw, "SCUS_974.81");
		assert_eq!(id.region, Region::NtscU);
		assert_eq!(id.region.as_str(), "NTSC-U");
		assert_eq!(id.disc_version.as_deref(), Some("1.01"));
		assert_eq!(id.video_mode.as_deref(), Some("NTSC"));
		assert_eq!(id.boot_executable.name, "SCUS_974.81");
		assert_eq!(id.boot_executable.size_bytes, 6000);
		assert_eq!(id.volume_id, "CONTRACT");
		assert_eq!(id.media, Media::Cd);
		assert_eq!(id.media.as_str(), "cd");
		assert_eq!(id.image_format, ImageFormat::Iso);
		assert_eq!(id.image_size_bytes, image.file_size());

		let names: Vec<DirEntry> = image.list_dir("/").unwrap();
		assert!(names.iter().any(|e| e.name == "SYSTEM.CNF" && !e.is_dir));
		let boot = image.read_file("SCUS_974.81", 1 << 20).unwrap();
		assert_eq!(boot, vec![0x5a; 6000]);
		let cnf = image.read_file("SYSTEM.CNF", 1 << 14).unwrap();
		assert_eq!(parse_system_cnf(&cnf).unwrap().game_id, id.game_id);

		let cancel = AtomicBool::new(false);
		let mut progress = Vec::new();
		let hash = image
			.sha256(&mut |d, t| progress.push((d, t)), &cancel)
			.unwrap();
		assert_eq!(hash.as_str().len(), 64);
		assert_eq!(hash.as_str().parse::<Sha256Hex>().unwrap(), hash);
		assert_eq!(progress.last().map(|p| p.0 == p.1), Some(true));

		let mut out = Vec::new();
		let report = image.export_iso(&mut out, &mut |_, _| {}, &cancel).unwrap();
		assert_eq!(out, std::fs::read(&path).unwrap());
		assert_eq!(report.bytes_written, out.len() as u64);
		assert_eq!(report.sha256, hash);
	}

	#[test]
	fn errors_carry_stable_codes_and_no_paths() {
		let dir = tempfile::tempdir().unwrap();
		let missing = dir.path().join("secret-name.iso");
		let e = DiscImage::open(&missing, &DiscLimits::default())
			.err()
			.unwrap();
		assert_eq!(e.code(), Some("RF-DISC-001"));
		assert!(!e.to_string().contains("secret-name"));
		let cancelled = AtomicBool::new(true);
		let path = dir.path().join("ok.iso");
		IsoBuilder::new().write_to(&path).unwrap();
		let image = DiscImage::open(&path, &DiscLimits::default()).unwrap();
		let e = image.sha256(&mut |_, _| {}, &cancelled).unwrap_err();
		assert_eq!(e.code(), None);
	}
}
