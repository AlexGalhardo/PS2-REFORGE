//! The `Console` seam: PS2 identification behind it, and a made-up second console that
//! uses nothing but the public container API.

#[cfg(test)]
mod suite {
	use reforgeon_disc::test_support::{FAKE_CONSOLE, IsoBuilder};
	use reforgeon_disc::{
		Console, ConsoleId, DiscError, DiscImage, DiscLimits, ImageFormat, Iso9660, IsoSource,
		Ps2Console, SECTOR_BYTES, SectorSource, TitleId,
	};

	/// A console that does not exist: it recognises a disc by the file `FAKE.ID` in the root.
	struct FakeConsole;

	impl Console for FakeConsole {
		fn id(&self) -> ConsoleId {
			FAKE_CONSOLE
		}

		fn identify(&self, volume: &Iso9660) -> Result<TitleId, DiscError> {
			let text = volume.read_file("FAKE.ID", 64)?;
			let text = std::str::from_utf8(&text)
				.map_err(|_| DiscError::InvalidBootEntry("the identifier is not text"))?;
			TitleId::new(FAKE_CONSOLE, text.trim())
				.map_err(|_| DiscError::InvalidBootEntry("the identifier is not valid"))
		}
	}

	struct MemSource(Vec<u8>);

	impl SectorSource for MemSource {
		fn logical_sectors(&self) -> u64 {
			(self.0.len() as u64).div_ceil(SECTOR_BYTES as u64)
		}

		fn read_sector(&mut self, lba: u64, buf: &mut [u8; SECTOR_BYTES]) -> Result<(), DiscError> {
			let at = usize::try_from(lba)
				.ok()
				.and_then(|l| l.checked_mul(SECTOR_BYTES));
			let chunk = at
				.and_then(|s| s.checked_add(SECTOR_BYTES).map(|e| (s, e)))
				.and_then(|(s, e)| self.0.get(s..e))
				.ok_or(DiscError::MalformedIso(
					"extent beyond the end of the image",
				))?;
			buf.copy_from_slice(chunk);
			Ok(())
		}
	}

	fn volume_of(builder: &IsoBuilder) -> Iso9660 {
		Iso9660::open(Box::new(MemSource(builder.build())), &DiscLimits::default()).unwrap()
	}

	/// A simple stand-in, not the registry (`TASK-614`): the first console that identifies the
	/// volume wins and every error counts as "no". Which errors mean "not recognised" is open
	/// (SDD-000 Q-3).
	fn first_match(
		consoles: &[Box<dyn Console>],
		volume: &Iso9660,
	) -> Option<(ConsoleId, TitleId)> {
		consoles
			.iter()
			.find_map(|c| c.identify(volume).ok().map(|t| (c.id(), t)))
	}

	#[test]
	fn console_ps2_names_its_id() {
		assert_eq!(Ps2Console.id(), ConsoleId::PS2);
	}

	#[test]
	fn console_ps2_title_is_the_game_id_of_the_disc_image() {
		for serial in ["TEST_000.01", "ABCD_123.45", "ZZZZ_999.99"] {
			let builder = IsoBuilder::new().serial(serial);
			let dir = tempfile::tempdir().unwrap();
			let path = dir.path().join("disc.iso");
			builder.write_to(&path).unwrap();
			let image = DiscImage::open(&path, &DiscLimits::default()).unwrap();
			let identity = image.identify().unwrap();
			let title = Ps2Console.identify(&volume_of(&builder)).unwrap();
			assert_eq!(title, TitleId::ps2(&identity.game_id));
			assert_eq!(title.console(), ConsoleId::PS2);
			assert_eq!(title.identifier(), identity.game_id.as_str());
		}
	}

	#[test]
	fn console_ps2_errors_are_those_of_the_disc_image() {
		let cases = [
			IsoBuilder::new().without_system_cnf(),
			IsoBuilder::new().without_boot_file(),
			IsoBuilder::new().system_cnf_bytes(Vec::new()),
			IsoBuilder::new().system_cnf_bytes(b"BOOT = cdrom:\\TEST_000.01;1\r\n".to_vec()),
			IsoBuilder::new().system_cnf_bytes(vec![0xff; 300]),
			IsoBuilder::new().system_cnf_bytes(vec![b'A'; 40_000]),
			IsoBuilder::new().serial("ABC_1.2"),
		];
		for (n, builder) in cases.iter().enumerate() {
			let dir = tempfile::tempdir().unwrap();
			let path = dir.path().join("disc.iso");
			builder.write_to(&path).unwrap();
			let image = DiscImage::open(&path, &DiscLimits::default()).unwrap();
			let want = image.identify().unwrap_err();
			let got = Ps2Console.identify(&volume_of(builder)).unwrap_err();
			assert_eq!(got, want, "case {n}");
			assert_eq!(got.to_string(), want.to_string(), "case {n}");
		}
	}

	#[test]
	fn console_second_console_identifies_through_the_container_api_only() {
		let builder = IsoBuilder::new().file("FAKE.ID", b"FAKE-0001\n".to_vec());
		let volume = volume_of(&builder);
		let title = FakeConsole.identify(&volume).unwrap();
		assert_eq!(title.console(), FAKE_CONSOLE);
		assert_eq!(title.identifier(), "FAKE-0001");
		assert_eq!(title.to_string(), "fake:FAKE-0001");
		assert_ne!(title.console(), ConsoleId::PS2);
		assert!(
			!ConsoleId::all().contains(&FAKE_CONSOLE),
			"the made-up console is not registered"
		);
		assert!("fake:FAKE-0001".parse::<TitleId>().is_err());
	}

	#[test]
	fn console_second_console_refuses_a_disc_that_is_not_its_own() {
		let volume = volume_of(&IsoBuilder::new());
		assert_eq!(
			FakeConsole.identify(&volume).unwrap_err().code(),
			Some("RF-DISC-001")
		);
		let volume = volume_of(&IsoBuilder::new().file("FAKE.ID", vec![0xff; 20]));
		assert_eq!(
			FakeConsole.identify(&volume).unwrap_err().code(),
			Some("RF-DISC-006")
		);
		let volume = volume_of(&IsoBuilder::new().file("FAKE.ID", vec![b'x'; 200]));
		assert_eq!(
			FakeConsole.identify(&volume).unwrap_err().code(),
			Some("RF-DISC-007")
		);
	}

	#[test]
	fn console_detection_order_is_the_registration_order() {
		let both = IsoBuilder::new().file("FAKE.ID", b"FAKE-0001".to_vec());
		let volume = volume_of(&both);
		let ps2_first: Vec<Box<dyn Console>> = vec![Box::new(Ps2Console), Box::new(FakeConsole)];
		let fake_first: Vec<Box<dyn Console>> = vec![Box::new(FakeConsole), Box::new(Ps2Console)];
		assert_eq!(first_match(&ps2_first, &volume).unwrap().0, ConsoleId::PS2);
		assert_eq!(first_match(&fake_first, &volume).unwrap().0, FAKE_CONSOLE);
		let only_ps2 = volume_of(&IsoBuilder::new());
		assert_eq!(
			first_match(&fake_first, &only_ps2).unwrap().0,
			ConsoleId::PS2
		);
		let neither = volume_of(&IsoBuilder::new().without_system_cnf());
		assert!(first_match(&ps2_first, &neither).is_none());
	}

	#[test]
	fn console_detection_does_not_depend_on_the_file_system() {
		let builder = IsoBuilder::new().serial("TEST_000.01");
		let consoles: Vec<Box<dyn Console>> = vec![Box::new(FakeConsole), Box::new(Ps2Console)];
		let dir = tempfile::tempdir().unwrap();
		let mut found = Vec::new();
		for name in [
			"disc.iso",
			"disc.bin",
			"disc.chd",
			"DISC",
			"disc.iso.txt",
			"a b.img",
		] {
			let path = dir.path().join(name);
			builder.write_to(&path).unwrap();
			let source =
				IsoSource::open(std::fs::File::open(&path).unwrap(), &DiscLimits::default())
					.unwrap();
			let volume = Iso9660::open(Box::new(source), &DiscLimits::default()).unwrap();
			found.push(first_match(&consoles, &volume));
		}
		let memory = first_match(&consoles, &volume_of(&builder));
		assert!(found.iter().all(|f| *f == memory), "{found:?}");
		assert_eq!(memory.unwrap().1.identifier(), "TEST-00001");
	}

	#[test]
	fn console_container_api_is_the_same_for_both_formats() {
		let builder = IsoBuilder::new()
			.serial("TEST_000.02")
			.file("FAKE.ID", b"FAKE-0002".to_vec());
		let dir = tempfile::tempdir().unwrap();
		let chd = dir.path().join("disc.chd");
		reforgeon_disc::test_support::ChdWriter::new(builder.build())
			.write_to(&chd)
			.unwrap();
		let image = DiscImage::open(&chd, &DiscLimits::default()).unwrap();
		assert_eq!(image.format(), ImageFormat::Chd);
		let source = reforgeon_disc::ChdSource::open(
			std::fs::File::open(&chd).unwrap(),
			&DiscLimits::default(),
		)
		.unwrap();
		let volume = Iso9660::open(Box::new(source), &DiscLimits::default()).unwrap();
		assert_eq!(
			FakeConsole.identify(&volume).unwrap().identifier(),
			"FAKE-0002"
		);
		assert_eq!(
			Ps2Console.identify(&volume).unwrap().identifier(),
			"TEST-00002"
		);
	}
}
