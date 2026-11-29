use std::fmt;
use std::str::FromStr;

/// Error returned when a string is not a valid game identifier or disc serial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameIdError {
	input: String,
}

impl GameIdError {
	/// The rejected input.
	#[must_use]
	pub fn input(&self) -> &str {
		&self.input
	}
}

impl fmt::Display for GameIdError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "invalid game id or disc serial: {:?}", self.input)
	}
}

impl std::error::Error for GameIdError {}

/// Disc serial in canonical form: four uppercase letters, a dash and five
/// digits, for example `SLUS-21672`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GameId(String);

impl GameId {
	/// Validates a string that is already in canonical form.
	///
	/// # Errors
	///
	/// Returns [`GameIdError`] if the input is not `AAAA-DDDDD`.
	pub fn new(canonical: &str) -> Result<Self, GameIdError> {
		let b = canonical.as_bytes();
		let ok = b.len() == 10
			&& b[..4].iter().all(u8::is_ascii_uppercase)
			&& b[4] == b'-'
			&& b[5..].iter().all(u8::is_ascii_digit);
		if ok {
			Ok(Self(canonical.to_owned()))
		} else {
			Err(GameIdError {
				input: canonical.to_owned(),
			})
		}
	}

	/// Normalises a raw disc serial such as `SLUS_216.72` (the form used in
	/// `SYSTEM.CNF`) into the canonical identifier `SLUS-21672`.
	///
	/// # Errors
	///
	/// Returns [`GameIdError`] if the serial does not match a known shape.
	pub fn from_serial(raw: &str) -> Result<Self, GameIdError> {
		let err = || GameIdError {
			input: raw.to_owned(),
		};
		let upper = raw.trim().to_ascii_uppercase();
		if !upper.is_ascii() {
			return Err(err());
		}
		let b = upper.as_bytes();
		if b.len() < 10 || !matches!(b[4], b'_' | b'-') {
			return Err(err());
		}
		let digits: String = match b.len() {
			11 if b[8] == b'.' => format!("{}{}", &upper[5..8], &upper[9..]),
			10 => upper[5..].to_owned(),
			_ => return Err(err()),
		};
		Self::new(&format!("{}-{digits}", &upper[..4])).map_err(|_| err())
	}

	/// The canonical string.
	#[must_use]
	pub fn as_str(&self) -> &str {
		&self.0
	}
}

impl fmt::Display for GameId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

impl FromStr for GameId {
	type Err = GameIdError;

	fn from_str(s: &str) -> Result<Self, Self::Err> {
		Self::new(s)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn normalises_serials() {
		for (raw, want) in [
			("SLUS_216.72", "SLUS-21672"),
			("scus_974.81", "SCUS-97481"),
			("SLUS-21304", "SLUS-21304"),
			("SLES_555.01", "SLES-55501"),
			("  SLUS_216.72 ", "SLUS-21672"),
		] {
			assert_eq!(GameId::from_serial(raw).unwrap().as_str(), want, "{raw}");
		}
	}

	#[test]
	fn rejects_bad_serials() {
		for raw in [
			"",
			"SLUS",
			"SLUS_21672.",
			"SLUS_2167.2",
			"SL_US_216.72",
			"SLUS_ABC.DE",
			"SLUS 216.72",
			"SLUS_216.723",
			"\u{c0}LUS_216.72",
			"1234_216.72",
		] {
			assert!(GameId::from_serial(raw).is_err(), "{raw:?}");
		}
	}

	#[test]
	fn canonical_validation_and_roundtrip() {
		let id: GameId = "SLUS-21672".parse().unwrap();
		assert_eq!(id.to_string(), "SLUS-21672");
		for bad in ["slus-21672", "SLUS_21672", "SLUS-2167", "SLUS-216720", ""] {
			assert!(bad.parse::<GameId>().is_err(), "{bad:?}");
		}
	}
}
