//! Parts of the neutral song model that are not read from a text file (EPIC-020 section 6.3).

/// Role of an audio file of a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AudioRole {
	Song,
	Guitar,
	Rhythm,
	Drums,
	Vocals,
	Crowd,
	Preview,
	Other,
}

/// Kind of an audio file, from its leading bytes. The audio is never decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioKind {
	Ogg,
	Opus,
	Mp3,
	Wav,
}

/// An audio file of a validated pack: a name the validator accepted, its size and hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioRef {
	pub role: AudioRole,
	/// A file name inside the pack folder, already validated; never a path.
	pub file_name: String,
	pub size: u64,
	/// Lower-case hexadecimal SHA-256 of the file.
	pub sha256: String,
	pub kind: AudioKind,
}
