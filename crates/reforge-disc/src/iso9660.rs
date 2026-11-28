//! ISO 9660 structures: volume descriptors and (later) directory records.

use crate::error::{DiscError, NotPs2Reason};
use crate::limits::DiscLimits;
use crate::source::{SECTOR, SectorSource};

const FIRST_DESCRIPTOR: u64 = 16;

/// A directory extent as stored in a directory record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Extent {
	pub(crate) lba: u32,
	pub(crate) len: u32,
}

/// The fields of the primary volume descriptor this crate uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pvd {
	pub(crate) volume_id: String,
	pub(crate) volume_sectors: u32,
	pub(crate) root: Extent,
}

fn bytes<const N: usize>(sector: &[u8; SECTOR], at: usize) -> Option<[u8; N]> {
	sector.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn both_u32(sector: &[u8], at: usize) -> Result<u32, DiscError> {
	let le = sector
		.get(at..at + 4)
		.and_then(|b| <[u8; 4]>::try_from(b).ok());
	let be = sector
		.get(at + 4..at + 8)
		.and_then(|b| <[u8; 4]>::try_from(b).ok());
	match (le, be) {
		(Some(l), Some(b)) if u32::from_le_bytes(l) == u32::from_be_bytes(b) => {
			Ok(u32::from_le_bytes(l))
		}
		_ => Err(DiscError::MalformedIso(
			"both-endian fields of a descriptor disagree",
		)),
	}
}

fn both_u16(sector: &[u8; SECTOR], at: usize) -> Result<u16, DiscError> {
	match (bytes::<2>(sector, at), bytes::<2>(sector, at + 2)) {
		(Some(l), Some(b)) if u16::from_le_bytes(l) == u16::from_be_bytes(b) => {
			Ok(u16::from_le_bytes(l))
		}
		_ => Err(DiscError::MalformedIso(
			"both-endian fields of a descriptor disagree",
		)),
	}
}

/// Printable ASCII only, at most 32 characters, trailing padding removed.
fn sanitise_volume_id(raw: &[u8]) -> String {
	let text: String = raw
		.iter()
		.take(32)
		.map(|&b| {
			if (0x20..0x7f).contains(&b) {
				char::from(b)
			} else {
				'?'
			}
		})
		.collect();
	text.trim_end().to_owned()
}

/// Scans the volume descriptor sequence and parses the primary volume descriptor.
pub(crate) fn read_pvd(
	source: &mut dyn SectorSource,
	limits: &DiscLimits,
) -> Result<Pvd, DiscError> {
	let mut sector = [0u8; SECTOR];
	let mut pvd = None;
	for i in 0..u64::from(limits.max_volume_descriptors) {
		source.read_sector(FIRST_DESCRIPTOR + i, &mut sector)?;
		if sector.get(1..6) != Some(b"CD001".as_slice()) {
			return Err(DiscError::MalformedIso("bad volume descriptor identifier"));
		}
		match sector.first() {
			Some(255) => {
				return pvd.ok_or(DiscError::NotPs2Disc(NotPs2Reason::NoPrimaryVolume));
			}
			Some(1) if pvd.is_none() => pvd = Some(parse_pvd(&sector, limits)?),
			_ => {}
		}
	}
	Err(DiscError::LimitExceeded(
		"volume descriptor sequence has no terminator within the limit",
	))
}

fn parse_pvd(sector: &[u8; SECTOR], limits: &DiscLimits) -> Result<Pvd, DiscError> {
	if sector.get(6) != Some(&1) {
		return Err(DiscError::MalformedIso(
			"unsupported volume descriptor version",
		));
	}
	let volume_sectors = both_u32(sector, 80)?;
	if both_u16(sector, 128)? != 2048 {
		return Err(DiscError::MalformedIso("logical block size is not 2048"));
	}
	if u64::from(volume_sectors) * 2048 > limits.max_logical_bytes {
		return Err(DiscError::LimitExceeded("volume exceeds the size limit"));
	}
	let rec = sector
		.get(156..190)
		.ok_or(DiscError::MalformedIso("root record missing"))?;
	if rec.first().is_none_or(|&l| l < 34) || rec.get(25).is_none_or(|f| f & 2 == 0) {
		return Err(DiscError::MalformedIso("root directory record is invalid"));
	}
	Ok(Pvd {
		volume_id: sanitise_volume_id(sector.get(40..72).unwrap_or_default()),
		volume_sectors,
		root: Extent {
			lba: both_u32(rec, 2)?,
			len: both_u32(rec, 10)?,
		},
	})
}

#[cfg(test)]
mod pvd {
	use super::*;
	use crate::source::MemSource;
	use crate::test_support::{Corruption, IsoBuilder};

	fn parse(img: Vec<u8>) -> Result<Pvd, DiscError> {
		read_pvd(&mut MemSource::new(img), &DiscLimits::default())
	}

	#[test]
	fn valid_image() {
		let img = IsoBuilder::new().volume_id("MY_DISC").build();
		let sectors = img.len() / SECTOR;
		let p = parse(img).unwrap();
		assert_eq!(p.volume_id, "MY_DISC");
		assert_eq!(p.volume_sectors as usize, sectors);
		assert_eq!(p.root.lba, 18);
		assert_eq!(p.root.len, 2048);
	}

	#[test]
	fn endian_mismatch_is_malformed() {
		let e = parse(
			IsoBuilder::new()
				.corrupt(Corruption::EndianMismatch)
				.build(),
		)
		.unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-004"));
	}

	#[test]
	fn block_size_4096_is_malformed() {
		let e = parse(IsoBuilder::new().corrupt(Corruption::BlockSize4096).build()).unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-004"));
	}

	#[test]
	fn missing_terminator_hits_the_bound() {
		let e = parse(
			IsoBuilder::new()
				.corrupt(Corruption::MissingTerminator)
				.build(),
		)
		.unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-007"));
		let wide = DiscLimits {
			max_volume_descriptors: 100,
			..DiscLimits::default()
		};
		let img = IsoBuilder::new()
			.corrupt(Corruption::MissingTerminator)
			.build();
		let e = read_pvd(&mut MemSource::new(img), &wide).unwrap_err();
		assert_eq!(
			e.code(),
			Some("RF-DISC-004"),
			"a non-descriptor sector follows"
		);
	}

	#[test]
	fn no_primary_descriptor_is_not_ps2() {
		let e = parse(
			IsoBuilder::new()
				.corrupt(Corruption::NoPrimaryVolume)
				.build(),
		)
		.unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-003"));
	}

	#[test]
	fn volume_beyond_size_limit_is_rejected() {
		let limits = DiscLimits {
			max_logical_bytes: 4096,
			..DiscLimits::default()
		};
		let e = read_pvd(&mut MemSource::new(IsoBuilder::new().build()), &limits).unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-007"));
	}
}
