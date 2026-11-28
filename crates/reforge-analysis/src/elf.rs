use crate::error::ElfError;
use crate::reader::Reader;

/// `e_machine` value for MIPS.
pub const EM_MIPS: u16 = 8;

const HEADER_LEN: usize = 52;
const MAGIC: &[u8; 4] = b"\x7fELF";
const CLASS_32: u8 = 1;
const DATA_LITTLE_ENDIAN: u8 = 1;

/// Fields of an ELF32 little-endian MIPS file header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElfHeader {
	/// Object file type (`e_type`).
	pub file_type: u16,
	/// Entry point address.
	pub entry: u32,
	/// Program header table offset.
	pub program_header_offset: u32,
	/// Section header table offset.
	pub section_header_offset: u32,
	/// Processor flags.
	pub flags: u32,
	/// Size of one program header entry.
	pub program_header_entry_size: u16,
	/// Number of program headers.
	pub program_header_count: u16,
	/// Size of one section header entry.
	pub section_header_entry_size: u16,
	/// Number of section headers.
	pub section_header_count: u16,
	/// Section name string table index.
	pub section_name_index: u16,
}

impl ElfHeader {
	/// Reads the header from the start of `bytes`.
	///
	/// # Errors
	///
	/// Returns [`ElfError`] if the input is truncated or is not an ELF32
	/// little-endian MIPS file.
	pub fn parse(bytes: &[u8]) -> Result<Self, ElfError> {
		let truncated = ElfError::Truncated {
			needed: HEADER_LEN,
			got: bytes.len(),
		};
		let prefix = bytes.get(..MAGIC.len()).unwrap_or(bytes);
		if MAGIC.get(..prefix.len()) != Some(prefix) {
			return Err(ElfError::BadMagic);
		}
		if bytes.len() < HEADER_LEN {
			return Err(truncated);
		}
		let mut r = Reader::new(bytes);
		let header = (|| -> Result<Self, ElfError> {
			r.skip(4)?;
			let class = r.u8()?;
			if class != CLASS_32 {
				return Err(ElfError::UnsupportedClass(class));
			}
			let data = r.u8()?;
			if data != DATA_LITTLE_ENDIAN {
				return Err(ElfError::UnsupportedEndianness(data));
			}
			r.skip(10)?;
			let file_type = r.u16()?;
			let machine = r.u16()?;
			if machine != EM_MIPS {
				return Err(ElfError::UnsupportedMachine(machine));
			}
			r.skip(4)?;
			let entry = r.u32()?;
			let program_header_offset = r.u32()?;
			let section_header_offset = r.u32()?;
			let flags = r.u32()?;
			r.skip(2)?;
			Ok(Self {
				file_type,
				entry,
				program_header_offset,
				section_header_offset,
				flags,
				program_header_entry_size: r.u16()?,
				program_header_count: r.u16()?,
				section_header_entry_size: r.u16()?,
				section_header_count: r.u16()?,
				section_name_index: r.u16()?,
			})
		})();
		header.map_err(|e| match e {
			ElfError::OutOfRange { .. } => truncated,
			other => other,
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn sample() -> Vec<u8> {
		let mut b = vec![0u8; HEADER_LEN];
		b[..4].copy_from_slice(MAGIC);
		b[4] = 1;
		b[5] = 1;
		b[6] = 1;
		b[16..18].copy_from_slice(&2u16.to_le_bytes());
		b[18..20].copy_from_slice(&EM_MIPS.to_le_bytes());
		b[24..28].copy_from_slice(&0x0010_0008u32.to_le_bytes());
		b[28..32].copy_from_slice(&52u32.to_le_bytes());
		b[32..36].copy_from_slice(&0x1234u32.to_le_bytes());
		b[36..40].copy_from_slice(&0x2000_0000u32.to_le_bytes());
		b[42..44].copy_from_slice(&32u16.to_le_bytes());
		b[44..46].copy_from_slice(&3u16.to_le_bytes());
		b[46..48].copy_from_slice(&40u16.to_le_bytes());
		b[48..50].copy_from_slice(&7u16.to_le_bytes());
		b[50..52].copy_from_slice(&6u16.to_le_bytes());
		b
	}

	#[test]
	fn parses_valid_header() {
		let h = ElfHeader::parse(&sample()).unwrap();
		assert_eq!(h.file_type, 2);
		assert_eq!(h.entry, 0x0010_0008);
		assert_eq!(h.program_header_offset, 52);
		assert_eq!(h.section_header_offset, 0x1234);
		assert_eq!(h.flags, 0x2000_0000);
		assert_eq!(h.program_header_entry_size, 32);
		assert_eq!(h.program_header_count, 3);
		assert_eq!(h.section_header_entry_size, 40);
		assert_eq!(h.section_header_count, 7);
		assert_eq!(h.section_name_index, 6);
	}

	#[test]
	fn every_truncation_is_an_error_not_a_panic() {
		let full = sample();
		for len in 0..HEADER_LEN {
			assert!(ElfHeader::parse(&full[..len]).is_err(), "len {len}");
		}
		assert_eq!(
			ElfHeader::parse(&full[..10]),
			Err(ElfError::Truncated {
				needed: 52,
				got: 10
			})
		);
		assert_eq!(
			ElfHeader::parse(&[]),
			Err(ElfError::Truncated { needed: 52, got: 0 })
		);
	}

	#[test]
	fn rejects_wrong_files() {
		let mut b = sample();
		b[0] = 0;
		assert_eq!(ElfHeader::parse(&b), Err(ElfError::BadMagic));
		let mut b = sample();
		b[4] = 2;
		assert_eq!(ElfHeader::parse(&b), Err(ElfError::UnsupportedClass(2)));
		let mut b = sample();
		b[5] = 2;
		assert_eq!(
			ElfHeader::parse(&b),
			Err(ElfError::UnsupportedEndianness(2))
		);
		let mut b = sample();
		b[18..20].copy_from_slice(&62u16.to_le_bytes());
		assert_eq!(ElfHeader::parse(&b), Err(ElfError::UnsupportedMachine(62)));
		assert_eq!(ElfHeader::parse(b"MZ"), Err(ElfError::BadMagic));
	}
}
