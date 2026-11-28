use std::fmt;

use crate::error::{DiscError, NotPs2Reason};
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
	/// Disc revision (`VER`), if present and printable ASCII of at most 16 characters.
	pub version: Option<String>,
	/// Video mode (`VMODE`), `NTSC` or `PAL` (upper case), otherwise `None`.
	pub video_mode: Option<String>,
}

/// Longest `VER` value kept, in characters (real discs use `1.00` style values).
pub(crate) const MAX_VERSION_CHARS: usize = 16;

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
		for line in text.split(['\r', '\n']) {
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

		Self::from_fields(boot2, version, video_mode)
	}

	fn from_fields(
		boot2: Option<String>,
		version: Option<String>,
		video_mode: Option<String>,
	) -> Result<Self, SystemCnfError> {
		let boot2 = boot2.ok_or(SystemCnfError::MissingBoot2)?;
		let boot_file = boot_file_name(&boot2)?;
		let game_id = GameId::from_serial(&boot_file).map_err(SystemCnfError::InvalidSerial)?;
		Ok(Self {
			boot_file,
			game_id,
			version: version.filter(|v| valid_version(v)),
			video_mode: video_mode.and_then(|v| canonical_video_mode(&v)),
		})
	}
}

/// Short printable ASCII without spaces; anything else is dropped, never an error.
fn valid_version(v: &str) -> bool {
	!v.is_empty()
		&& v.chars().count() <= MAX_VERSION_CHARS
		&& v.chars().all(|c| c.is_ascii_graphic())
}

fn canonical_video_mode(v: &str) -> Option<String> {
	["NTSC", "PAL"]
		.into_iter()
		.find(|m| v.eq_ignore_ascii_case(m))
		.map(str::to_owned)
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

const DEFAULT_MAX_BYTES: usize = 16 * 1024;
const MAX_LINES: usize = 64;
const MAX_LINE_BYTES: usize = 1024;

/// Parses the raw bytes of a `SYSTEM.CNF` under size, line-count and line-length caps.
///
/// Maps failures to `RF-DISC-003` (PS1 disc: `BOOT` without `BOOT2`),
/// `RF-DISC-006` (no usable boot entry) and `RF-DISC-007` (a cap exceeded).
///
/// # Errors
///
/// Returns [`DiscError`] as described above.
pub fn parse_system_cnf(bytes: &[u8]) -> Result<SystemCnf, DiscError> {
	parse_system_cnf_capped(bytes, DEFAULT_MAX_BYTES)
}

pub(crate) fn parse_system_cnf_capped(
	bytes: &[u8],
	max_bytes: usize,
) -> Result<SystemCnf, DiscError> {
	if bytes.len() > max_bytes {
		return Err(DiscError::LimitExceeded(
			"SYSTEM.CNF exceeds the size limit",
		));
	}
	let text = String::from_utf8_lossy(bytes);
	let (mut lines, mut has_boot) = (0usize, false);
	let (mut boot2, mut version, mut video_mode) = (None::<String>, None::<String>, None::<String>);
	for line in text.split(['\r', '\n']).filter(|l| !l.is_empty()) {
		lines += 1;
		if lines > MAX_LINES || line.len() > MAX_LINE_BYTES {
			return Err(DiscError::LimitExceeded(
				"SYSTEM.CNF has too many lines or a line is too long",
			));
		}
		if let Some((key, value)) = line.split_once('=') {
			match key
				.trim()
				.trim_start_matches('\u{feff}')
				.to_ascii_uppercase()
				.as_str()
			{
				"BOOT2" => {
					boot2.get_or_insert_with(|| value.trim().to_owned());
				}
				"VER" => {
					version.get_or_insert_with(|| value.trim().to_owned());
				}
				"VMODE" => {
					video_mode.get_or_insert_with(|| value.trim().to_owned());
				}
				"BOOT" => has_boot = true,
				_ => {}
			}
		}
	}
	let Some(boot2_text) = boot2.as_deref() else {
		return Err(if has_boot {
			DiscError::NotPs2Disc(NotPs2Reason::Ps1Disc)
		} else {
			DiscError::InvalidBootEntry("SYSTEM.CNF has no BOOT2 entry")
		});
	};
	if !boot_name_is_plain(boot2_text) {
		return Err(DiscError::InvalidBootEntry(
			"boot name holds wildcard or path characters",
		));
	}
	SystemCnf::from_fields(boot2, version, video_mode).map_err(|e| {
		DiscError::InvalidBootEntry(match e {
			SystemCnfError::MissingBoot2 => "SYSTEM.CNF has no BOOT2 entry",
			SystemCnfError::UnsupportedBootDevice(_) => "BOOT2 is not a cdrom0 path",
			SystemCnfError::EmptyBootPath => "BOOT2 has no executable name",
			SystemCnfError::InvalidSerial(_) => "boot name is not a disc serial",
		})
	})
}

/// True unless the part after the device holds wildcard or directory characters.
fn boot_name_is_plain(boot2: &str) -> bool {
	let rest = ["cdrom0:", "cdrom:"]
		.iter()
		.find_map(|p| {
			let head = boot2.get(..p.len())?;
			head.eq_ignore_ascii_case(p).then(|| boot2.get(p.len()..))?
		})
		.unwrap_or(boot2);
	let rest = rest.strip_prefix(['\\', '/']).unwrap_or(rest);
	let name = rest.split(';').next().unwrap_or(rest);
	!name.contains(['*', '?', '[', '/', '\\'])
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_mid_file_bom_line_is_the_one_validated_and_used() {
		let t = "VER=1.00\n\u{feff}BOOT2 = cdrom0:\\SLUS_*.72\nBOOT2 = cdrom0:\\SLUS_216.72;1\n";
		assert!(parse_system_cnf(t.as_bytes()).is_err());
		let t =
			"VER=1.00\n\u{feff}BOOT2 = cdrom0:\\SLUS_216.72;1\nBOOT2 = cdrom0:\\SCUS_974.81;1\n";
		let cnf = parse_system_cnf(t.as_bytes()).unwrap();
		assert_eq!(cnf.game_id.as_str(), "SLUS-21672");
	}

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

	fn code(r: Result<SystemCnf, DiscError>) -> Option<&'static str> {
		r.err().and_then(|e| e.code())
	}

	#[test]
	fn bytes_accept_every_line_ending_and_bom() {
		for sep in ["\r\n", "\n", "\r"] {
			let text =
				format!("BOOT2 = cdrom0:\\SLUS_216.72;1{sep}VER = 1.00{sep}VMODE = NTSC{sep}");
			let cnf = parse_system_cnf(text.as_bytes()).unwrap();
			assert_eq!(cnf.game_id.as_str(), "SLUS-21672", "{sep:?}");
			assert_eq!(cnf.version.as_deref(), Some("1.00"));
			assert_eq!(cnf.video_mode.as_deref(), Some("NTSC"));
		}
		let mut bom = vec![0xef, 0xbb, 0xbf];
		bom.extend_from_slice(b"boot2\t=\tcdrom0:\\scus_974.81;1\r\n");
		assert_eq!(
			parse_system_cnf(&bom).unwrap().game_id.as_str(),
			"SCUS-97481"
		);
	}

	#[test]
	fn bytes_map_failures_to_codes() {
		assert_eq!(
			code(parse_system_cnf(b"BOOT = cdrom0:\\SLUS_000.01;1\r\n")),
			Some("RF-DISC-003")
		);
		assert_eq!(
			code(parse_system_cnf(b"VER = 1.00\r\n")),
			Some("RF-DISC-006")
		);
		assert_eq!(code(parse_system_cnf(b"")), Some("RF-DISC-006"));
		for bad in [
			"BOOT2 = cdrom0:\\SLUS_*.72;1",
			"BOOT2 = cdrom0:\\SLUS_2?6.72;1",
			"BOOT2 = cdrom0:\\DIR\\SLUS_216.72;1",
			"BOOT2 = cdrom0:\\SLUS_216.72[1];1",
			"BOOT2 = host0:\\SLUS_216.72;1",
			"BOOT2 = cdrom0:\\SYSTEM.EXE;1",
		] {
			assert_eq!(
				code(parse_system_cnf(bad.as_bytes())),
				Some("RF-DISC-006"),
				"{bad}"
			);
		}
	}

	#[test]
	fn bytes_enforce_caps() {
		let long = format!(
			"BOOT2 = cdrom0:\\SLUS_216.72;1\r\nNOTE = {}\r\n",
			"x".repeat(2000)
		);
		assert_eq!(code(parse_system_cnf(long.as_bytes())), Some("RF-DISC-007"));
		let big = format!(
			"BOOT2 = cdrom0:\\SLUS_216.72;1\r\n{}",
			"A=1\r\n".repeat(4000)
		);
		assert!(big.len() > 17 * 1024 - 100 && big.len() < 17 * 1024 + 4000);
		let seventeen_kib = vec![b' '; 17 * 1024];
		assert_eq!(code(parse_system_cnf(&seventeen_kib)), Some("RF-DISC-007"));
		assert_eq!(code(parse_system_cnf(big.as_bytes())), Some("RF-DISC-007"));
		let many = format!("BOOT2 = cdrom0:\\SLUS_216.72;1\n{}", "A=1\n".repeat(63));
		assert!(parse_system_cnf(many.as_bytes()).is_ok());
		let many = format!("{many}A=1\n");
		assert_eq!(code(parse_system_cnf(many.as_bytes())), Some("RF-DISC-007"));
	}

	#[test]
	fn bytes_survive_binary_garbage() {
		let junk: Vec<u8> = (0..=255u8).cycle().take(3000).collect();
		assert_eq!(code(parse_system_cnf(&junk)), Some("RF-DISC-006"));
	}

	fn cnf_values(ver: &str, vmode: &str) -> (Option<String>, Option<String>) {
		let text = format!("BOOT2 = cdrom0:\\SLUS_216.72;1\nVER = {ver}\nVMODE = {vmode}\n");
		let a = SystemCnf::parse(&text).unwrap();
		let b = parse_system_cnf(text.as_bytes()).unwrap();
		assert_eq!(a, b);
		(a.version, a.video_mode)
	}

	#[test]
	fn valid_version_and_video_mode_are_unchanged() {
		assert_eq!(
			cnf_values("1.00", "NTSC"),
			(Some("1.00".into()), Some("NTSC".into()))
		);
		assert_eq!(
			cnf_values("12.34-a_b", "PAL"),
			(Some("12.34-a_b".into()), Some("PAL".into()))
		);
	}

	#[test]
	fn version_with_nul_or_control_characters_is_dropped() {
		for bad in [
			"\0\0\0abc",
			"1.\x0100",
			"1.0\x7f",
			"1.\0",
			"\u{e9}1.0",
			"1 .0",
		] {
			assert_eq!(cnf_values(bad, "NTSC").0, None, "{bad:?}");
		}
	}

	#[test]
	fn over_long_version_is_dropped_and_the_cap_is_accepted() {
		assert_eq!(
			cnf_values(&"1".repeat(MAX_VERSION_CHARS + 1), "NTSC").0,
			None
		);
		let ok = "1".repeat(MAX_VERSION_CHARS);
		assert_eq!(cnf_values(&ok, "NTSC").0, Some(ok));
	}

	#[test]
	fn video_mode_is_only_ntsc_or_pal_in_upper_case() {
		assert_eq!(cnf_values("1.00", "BOGUS").1, None);
		assert_eq!(cnf_values("1.00", "NTSC2").1, None);
		assert_eq!(cnf_values("1.00", "").1, None);
		assert_eq!(cnf_values("1.00", "pal").1.as_deref(), Some("PAL"));
		assert_eq!(cnf_values("1.00", "Ntsc").1.as_deref(), Some("NTSC"));
	}
}
