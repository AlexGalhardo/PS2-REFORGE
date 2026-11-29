//! A minimal synthetic ISO 9660 image: `SYSTEM.CNF` and one boot file. Written here so that the
//! CLI tests need no dependency on `reforgeon-disc`. Every byte comes from the arguments.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

const SECTOR: usize = 2048;

fn both32(v: u32) -> [u8; 8] {
	let (l, b) = (v.to_le_bytes(), v.to_be_bytes());
	[l[0], l[1], l[2], l[3], b[0], b[1], b[2], b[3]]
}

fn both16(v: u16) -> [u8; 4] {
	let (l, b) = (v.to_le_bytes(), v.to_be_bytes());
	[l[0], l[1], b[0], b[1]]
}

fn put(img: &mut [u8], at: usize, bytes: &[u8]) {
	img[at..at + bytes.len()].copy_from_slice(bytes);
}

fn u32_of(v: usize) -> u32 {
	u32::try_from(v).expect("small image")
}

fn record(name: &[u8], extent: usize, len: usize, dir: bool) -> Vec<u8> {
	let raw = 33 + name.len();
	let total = raw + raw % 2;
	let mut r = vec![0u8; total];
	r[0] = u8::try_from(total).expect("short record");
	put(&mut r, 2, &both32(u32_of(extent)));
	put(&mut r, 10, &both32(u32_of(len)));
	r[25] = if dir { 2 } else { 0 };
	put(&mut r, 28, &both16(1));
	r[32] = u8::try_from(name.len()).expect("short name");
	put(&mut r, 33, name);
	r
}

/// An image whose boot entry is `serial_file` (for example `SLUS_216.72`); `boot` is the content
/// of the boot file. `with_cnf = false` leaves `SYSTEM.CNF` out (a disc that is not a PS2 disc).
pub fn iso(serial_file: &str, boot: &[u8], with_cnf: bool) -> Vec<u8> {
	let cnf = format!("BOOT2 = cdrom0:\\{serial_file};1\r\nVER = 1.00\r\nVMODE = NTSC\r\n");
	let boot_sectors = boot.len().div_ceil(SECTOR).max(1);
	let (root, cnf_at, boot_at) = (18, 19, 20);
	let total = boot_at + boot_sectors;
	let mut img = vec![0u8; total * SECTOR];

	let mut dir = Vec::new();
	dir.extend(record(&[0], root, SECTOR, true));
	dir.extend(record(&[1], root, SECTOR, true));
	if with_cnf {
		dir.extend(record(b"SYSTEM.CNF;1", cnf_at, cnf.len(), false));
		put(&mut img, cnf_at * SECTOR, cnf.as_bytes());
	}
	dir.extend(record(
		format!("{serial_file};1").as_bytes(),
		boot_at,
		boot.len(),
		false,
	));
	put(&mut img, boot_at * SECTOR, boot);
	put(&mut img, root * SECTOR, &dir);

	let mut pvd = vec![0u8; SECTOR];
	pvd[0] = 1;
	put(&mut pvd, 1, b"CD001");
	pvd[6] = 1;
	put(&mut pvd, 8, &[b' '; 32]);
	let mut volume = [b' '; 32];
	volume[..9].copy_from_slice(b"SYNTHETIC");
	put(&mut pvd, 40, &volume);
	put(&mut pvd, 80, &both32(u32_of(total)));
	put(&mut pvd, 120, &both16(1));
	put(&mut pvd, 124, &both16(1));
	put(&mut pvd, 128, &both16(2048));
	put(&mut pvd, 156, &record(&[0], root, SECTOR, true)[..34]);
	pvd[881] = 1;
	put(&mut img, 16 * SECTOR, &pvd);
	img[17 * SECTOR] = 255;
	put(&mut img, 17 * SECTOR + 1, b"CD001");
	img[17 * SECTOR + 6] = 1;
	img
}

/// A valid image for the game `SLUS-21672`.
pub fn game_iso() -> Vec<u8> {
	iso("SLUS_216.72", &[7u8; 4096], true)
}

/// A raw 2352-byte-per-sector dump (unsupported format).
pub fn raw_dump() -> Vec<u8> {
	let mut raw = vec![0u8; 17 * 2352 + 64];
	raw[1..11].fill(255);
	raw[16 * 2352 + 17..16 * 2352 + 22].copy_from_slice(b"CD001");
	raw
}
