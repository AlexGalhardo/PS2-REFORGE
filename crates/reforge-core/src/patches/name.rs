//! The canonical patch file name rule (EPIC-011 section 6.4), used on add, on lookup storage,
//! on index load and on every command argument.

use super::{PatchRejection, RejectReason};

const EXTENSION: &str = ".pnach";
const MIN_NAME_BYTES: usize = 7;
const MAX_NAME_BYTES: usize = 96;

/// Checks a name in its stored form: `^[A-Za-z0-9][A-Za-z0-9._-]{0,89}\.pnach$`, 7 to 96
/// bytes, no `..`, and a part before the first dot that is no Windows device name.
///
/// # Errors
/// A [`PatchRejection`] naming the first rule the name breaks.
pub fn validate_patch_name(name: &str) -> Result<(), PatchRejection> {
	if !(MIN_NAME_BYTES..=MAX_NAME_BYTES).contains(&name.len()) {
		return Err(PatchRejection::new(RejectReason::NameLength));
	}
	let first_ok = name
		.bytes()
		.next()
		.is_some_and(|b| b.is_ascii_alphanumeric());
	if !first_ok || !name.bytes().all(allowed_byte) {
		return Err(PatchRejection::new(RejectReason::NameCharacter));
	}
	if name.contains("..") {
		return Err(PatchRejection::new(RejectReason::NameDots));
	}
	if !name.ends_with(EXTENSION) {
		return Err(PatchRejection::new(RejectReason::NameExtension));
	}
	let stem = name.split('.').next().unwrap_or_default();
	if is_device_name(stem) {
		return Err(PatchRejection::new(RejectReason::NameDevice));
	}
	Ok(())
}

/// Lower-cases a `.pnach` extension written in any case, then applies
/// [`validate_patch_name`]. `A.PNACH` becomes `A.pnach`; the rest of the name keeps its case.
///
/// # Errors
/// As [`validate_patch_name`].
pub(crate) fn normalize_patch_name(name: &str) -> Result<String, PatchRejection> {
	let mut out = name.to_owned();
	if let Some(cut) = out.len().checked_sub(EXTENSION.len())
		&& out
			.get(cut..)
			.is_some_and(|tail| tail.eq_ignore_ascii_case(EXTENSION))
	{
		out.truncate(cut);
		out.push_str(EXTENSION);
	}
	validate_patch_name(&out)?;
	Ok(out)
}

/// The key under which two names collide: names equal when ASCII case is ignored.
pub(crate) fn collision_key(name: &str) -> String {
	name.to_ascii_lowercase()
}

/// Eight hexadecimal digits after a final `_` of the stem, lower-cased; informational only.
pub(crate) fn declared_crc(name: &str) -> Option<String> {
	let stem = name.strip_suffix(EXTENSION)?;
	let (_, tail) = stem.rsplit_once('_')?;
	(tail.len() == 8 && tail.bytes().all(|b| b.is_ascii_hexdigit()))
		.then(|| tail.to_ascii_lowercase())
}

fn allowed_byte(b: u8) -> bool {
	b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')
}

fn is_device_name(stem: &str) -> bool {
	let upper = stem.to_ascii_uppercase();
	if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
		return true;
	}
	let numbered = upper
		.strip_prefix("COM")
		.or_else(|| upper.strip_prefix("LPT"));
	numbered.is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn ok(name: &str) -> bool {
		validate_patch_name(name).is_ok()
	}

	fn reason(name: &str) -> Option<RejectReason> {
		validate_patch_name(name).err().map(|r| r.reason)
	}

	/// Test names write a backslash as `~` so no escape sequence has to survive an editor.
	fn bs(text: &str) -> String {
		text.replace('~', "\u{5c}")
	}

	#[test]
	fn the_shortest_and_longest_stored_names_are_accepted() {
		assert!(ok("a.pnach"));
		let longest = format!("{}.pnach", "a".repeat(90));
		assert_eq!(longest.len(), 96);
		assert!(ok(&longest));
		let too_long = format!("{}.pnach", "a".repeat(91));
		assert_eq!(too_long.len(), 97);
		assert_eq!(reason(&too_long), Some(RejectReason::NameLength));
		assert_eq!(reason(".pnach"), Some(RejectReason::NameLength));
		assert_eq!(reason(""), Some(RejectReason::NameLength));
	}

	#[test]
	fn dots_separators_streams_and_drives_are_refused() {
		for bad in [
			"a..pnach",
			"..a.pnach",
			"a/b.pnach",
			"a~b.pnach",
			"C:a.pnach",
			"a.pnach:s",
			"a:s.pnach",
			"..~x.pnach",
			"./a.pnach",
			" a.pnach",
			"a b.pnach",
			"a.pnach.",
			"a.pnach ",
			"-ab.pnach",
			"_ab.pnach",
			".ab.pnach",
			"\u{e9}ab.pnach",
			"ab\u{202e}.pnach",
			"ab\0.pnach",
		] {
			let bad = bs(bad);
			assert!(!ok(&bad), "{bad:?} must be refused");
		}
		assert_eq!(reason("a..pnach"), Some(RejectReason::NameDots));
		assert_eq!(reason("a/b.pnach"), Some(RejectReason::NameCharacter));
	}

	#[test]
	fn the_extension_must_be_exactly_lower_case_pnach() {
		assert_eq!(reason("abcdefg.PNACH"), Some(RejectReason::NameExtension));
		assert_eq!(reason("abcdefg.txt"), Some(RejectReason::NameExtension));
		assert_eq!(reason("abcdefghij"), Some(RejectReason::NameExtension));
	}

	#[test]
	fn device_names_are_refused_in_any_case() {
		for bad in [
			"CON.pnach",
			"con.pnach",
			"com1.PNACH",
			"COM0.pnach",
			"COM9.pnach",
			"lpt0.pnach",
			"LPT9.pnach",
			"Nul.pnach",
			"aux.x.pnach",
			"PRN.pnach",
		] {
			let reason = normalize_patch_name(bad).err().map(|r| r.reason);
			assert_eq!(reason, Some(RejectReason::NameDevice), "{bad}");
		}
		assert!(ok("COM10.pnach"));
		assert!(ok("console.pnach"));
		assert!(ok("lpt.pnach"));
	}

	#[test]
	fn normalising_lowers_only_the_extension() {
		assert_eq!(normalize_patch_name("A.PNACH").as_deref(), Ok("A.pnach"));
		assert_eq!(
			normalize_patch_name("Game_ABCDEF12.PnAcH").as_deref(),
			Ok("Game_ABCDEF12.pnach")
		);
		assert!(
			normalize_patch_name("A.pnach").is_ok(),
			"7 bytes is the minimum"
		);
		assert!(normalize_patch_name("Ab.pnach").is_ok());
		assert!(normalize_patch_name("A.txt").is_err());
		assert!(normalize_patch_name("\u{e9}").is_err());
		assert!(normalize_patch_name("").is_err());
	}

	#[test]
	fn a_stored_name_with_an_upper_case_extension_is_refused_on_load() {
		assert!(validate_patch_name("Abc.PNACH").is_err());
	}

	#[test]
	fn names_collide_when_case_is_ignored() {
		assert_eq!(collision_key("Ab.pnach"), collision_key("aB.pnach"));
		assert_ne!(collision_key("ab.pnach"), collision_key("ac.pnach"));
	}

	#[test]
	fn the_crc_suffix_needs_exactly_eight_hex_digits_after_an_underscore() {
		assert_eq!(
			declared_crc("game_ABCDEF12.pnach").as_deref(),
			Some("abcdef12")
		);
		assert_eq!(declared_crc("game_ABCDEF1.pnach"), None);
		assert_eq!(declared_crc("game_ABCDEF123.pnach"), None);
		assert_eq!(declared_crc("game_ABCDEFG1.pnach"), None);
		assert_eq!(declared_crc("gameABCDEF12.pnach"), None);
		assert_eq!(declared_crc("a.pnach"), None);
	}

	#[test]
	fn rejections_display_without_the_name() {
		let r = validate_patch_name("../secret.pnach").expect_err("refused");
		assert!(!r.to_string().contains("secret"));
	}

	mod prop {
		use proptest::prelude::*;

		use super::*;

		proptest! {
			#[test]
			fn accepted_names_hold_no_separator_dots_colon_or_device(name in ".{0,120}") {
				if validate_patch_name(&name).is_ok() {
					let has_separator = name.contains(['/', char::from(92), ':']);
					prop_assert!(!has_separator);
					let has_dots = name.contains("..");
					prop_assert!(!has_dots);
					prop_assert!(name.is_ascii());
					let stem = name.split('.').next().unwrap_or_default();
					prop_assert!(!is_device_name(stem));
				}
			}

			#[test]
			fn normalising_never_panics_and_its_output_validates(name in ".{0,120}") {
				if let Ok(n) = normalize_patch_name(&name) {
					prop_assert!(validate_patch_name(&n).is_ok());
				}
			}
		}
	}
}
