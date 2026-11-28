//! Hostile-input limits (EPIC-020 D-8). Raised only by a reviewed change, never by a flag.

/// `song.ini`: bytes, lines, bytes per line.
pub const INI_MAX_BYTES: usize = 64 * 1024;
pub const INI_MAX_LINES: usize = 512;
pub const INI_MAX_LINE_BYTES: usize = 1024;

/// `.chart`: bytes, lines, bytes per line.
pub const CHART_MAX_BYTES: usize = 8 * 1024 * 1024;
pub const CHART_MAX_LINES: usize = 400_000;
pub const CHART_MAX_LINE_BYTES: usize = 4096;
/// Note entries per difficulty and part.
pub const CHART_MAX_NOTES_PER_TRACK: usize = 100_000;
/// Tempo and time-signature events together.
pub const CHART_MAX_SYNC_EVENTS: usize = 20_000;
/// Section events of the events track.
pub const CHART_MAX_SECTION_EVENTS: usize = 20_000;
/// Characters of a section or event name.
pub const CHART_MAX_NAME_CHARS: usize = 100;
/// Resolution range (ticks per beat).
pub const CHART_MIN_RESOLUTION: u32 = 1;
pub const CHART_MAX_RESOLUTION: u32 = 65_535;
/// Bytes of a section header name and of a stream file name.
pub const CHART_MAX_HEADER_BYTES: usize = 64;
pub const CHART_MAX_STREAM_BYTES: usize = 255;

/// Characters of a `song.ini` text field.
pub const INI_MAX_TEXT_CHARS: usize = 128;
/// Bytes of a key name.
pub const MAX_KEY_BYTES: usize = 64;
/// Digits of any decimal number the readers accept.
pub const MAX_NUMBER_DIGITS: usize = 10;
/// `song.ini` numeric ranges: milliseconds.
pub const LENGTH_MS_MAX: u32 = 86_400_000;
pub const DELAY_MS_MAX: i32 = 60_000;
