use std::fmt;

use crate::game_id::{GameId, GameIdError};

/// Error produced while parsing `SYSTEM.CNF`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemCnfError {
	/// No `BOOT2` line was found.
	MissingBoot2,
	/// `BOOT2` does not point to a `cdrom0:` path.
	UnsupportedBootDevice(String),
	/// The boot path has no executable file name.
	EmptyBootPath,
	/// The executable name is not a valid disc serial.
	InvalidSerial(GameIdError),
}

impl fmt::Display for SystemCnfError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::MissingBoot2 => f.write_str("SYSTEM.CNF has no BOOT2 entry"),
			Self::UnsupportedBootDevice(v) => write!(f, "BOOT2 is not a cdrom0 path: {v:?}"),
			Self::EmptyBootPath => f.write_str("BOOT2 has no executable name"),
			Self::InvalidSerial(e) => write!(f, "BOOT2 executable is not a disc serial: {e}"),
		}
	}
}

impl std::error::Error for SystemCnfError {
	fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
		match self {
			Self::InvalidSerial(e) => Some(e),
			_ => None,
		}
	}
}

/// Parsed `SYSTEM.CNF` of a PS2 disc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemCnf {
	/// Executable file name as written on the disc, for example `SLUS_216.72`.
	pub boot_file: String,
	/// Canonical game identifier derived from the executable name.
	pub game_id: GameId,
	/// Disc revision (`VER`), if present.
	pub version: Option<String>,
	/// Video mode (`VMODE`), if present.
	pub video_mode: Option<String>,
}

impl SystemCnf {
	/// Parses the text of a `SYSTEM.CNF` file.
	///
	/// Tolerates a UTF-8 BOM, CRLF line endings, tabs and spaces around `=`
	/// and any key case. The first occurrence of a key wins.
	///
	/// # Errors
	///
	/// Returns [`SystemCnfError`] if `BOOT2` is missing or malformed.
	pub fn parse(text: &str) -> Result<Self, SystemCnfError> {
		let text = text.strip_prefix('\u{feff}').unwrap_or(text);
		let (mut boot2, mut version, mut video_mode) = (None, None, None);
		for line in text.lines() {
			let Some((key, value)) = line.split_once('=') else {
				continue;
			};
			let slot = match key.trim().to_ascii_uppercase().as_str() {
				"BOOT2" => &mut boot2,
				"VER" => &mut version,
				"VMODE" => &mut video_mode,
				_ => continue,
			};
			slot.get_or_insert_with(|| value.trim().to_owned());
		}

		let boot2 = boot2.ok_or(SystemCnfError::MissingBoot2)?;
		let boot_file = boot_file_name(&boot2)?;
		let game_id = GameId::from_serial(&boot_file).map_err(SystemCnfError::InvalidSerial)?;
		Ok(Self {
			boot_file,
			game_id,
			version: version.filter(|v| !v.is_empty()),
			video_mode: video_mode.filter(|v| !v.is_empty()),
		})
	}
}

fn boot_file_name(boot2: &str) -> Result<String, SystemCnfError> {
	let rest = ["cdrom0:", "cdrom:"]
		.iter()
		.find_map(|p| {
			let head = boot2.get(..p.len())?;
			head.eq_ignore_ascii_case(p).then(|| &boot2[p.len()..])
		})
		.ok_or_else(|| SystemCnfError::UnsupportedBootDevice(boot2.to_owned()))?;
	let without_revision = rest.split(';').next().unwrap_or(rest);
	let name = without_revision
		.rsplit(['\\', '/'])
		.next()
		.unwrap_or(without_revision)
		.trim();
	if name.is_empty() {
		Err(SystemCnfError::EmptyBootPath)
	} else {
		Ok(name.to_owned())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_typical_file() {
		let t = "BOOT2 = cdrom0:\\SLUS_216.72;1\nVER = 1.00\nVMODE = NTSC\n";
		let cnf = SystemCnf::parse(t).unwrap();
		assert_eq!(cnf.boot_file, "SLUS_216.72");
		assert_eq!(cnf.game_id.as_str(), "SLUS-21672");
		assert_eq!(cnf.version.as_deref(), Some("1.00"));
		assert_eq!(cnf.video_mode.as_deref(), Some("NTSC"));
	}

	#[test]
	fn tolerates_bom_crlf_tabs_and_case() {
		let t = "\u{feff}boot2\t=\tCDROM0:\\scus_974.81;1\r\nver=1.01\r\n\r\nVmode =PAL\r\n";
		let cnf = SystemCnf::parse(t).unwrap();
		assert_eq!(cnf.game_id.as_str(), "SCUS-97481");
		assert_eq!(cnf.version.as_deref(), Some("1.01"));
		assert_eq!(cnf.video_mode.as_deref(), Some("PAL"));
	}

	#[test]
	fn optional_keys_and_forward_slash() {
		let cnf = SystemCnf::parse("BOOT2=cdrom0:/SLUS_213.04;1").unwrap();
		assert_eq!(cnf.game_id.as_str(), "SLUS-21304");
		assert_eq!(cnf.version, None);
		assert_eq!(cnf.video_mode, None);
	}

	#[test]
	fn first_occurrence_wins() {
		let t = "BOOT2 = cdrom0:\\SLUS_216.72;1\nBOOT2 = cdrom0:\\SLUS_213.04;1";
		let cnf = SystemCnf::parse(t).unwrap();
		assert_eq!(cnf.game_id.as_str(), "SLUS-21672");
	}

	#[test]
	fn malformed_inputs() {
		assert_eq!(SystemCnf::parse(""), Err(SystemCnfError::MissingBoot2));
		assert_eq!(
			SystemCnf::parse("VER = 1.00"),
			Err(SystemCnfError::MissingBoot2)
		);
		assert_eq!(
			SystemCnf::parse("garbage without equals"),
			Err(SystemCnfError::MissingBoot2)
		);
		assert!(matches!(
			SystemCnf::parse("BOOT2 = host0:\\SLUS_216.72;1"),
			Err(SystemCnfError::UnsupportedBootDevice(_))
		));
		assert_eq!(
			SystemCnf::parse("BOOT2 = cdrom0:\\;1"),
			Err(SystemCnfError::EmptyBootPath)
		);
		assert_eq!(
			SystemCnf::parse("BOOT2 = cdrom0:"),
			Err(SystemCnfError::EmptyBootPath)
		);
		assert!(matches!(
			SystemCnf::parse("BOOT2 = cdrom0:\\SYSTEM.EXE;1"),
			Err(SystemCnfError::InvalidSerial(_))
		));
		assert!(matches!(
			SystemCnf::parse("BOOT2 = \u{c0}\u{c0}\u{c0}\u{c0}\u{c0}\u{c0}\u{c0}"),
			Err(SystemCnfError::UnsupportedBootDevice(_))
		));
	}
}
