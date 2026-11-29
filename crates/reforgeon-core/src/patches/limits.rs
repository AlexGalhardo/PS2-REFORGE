//! Caps on patch files, stores and lookups (EPIC-011 section 6.1, proposed for SDD-040 8.2).

/// Largest patch file, in bytes.
pub const MAX_PATCH_BYTES: u64 = 1_048_576;
/// Most lines in one patch file.
pub const MAX_PATCH_LINES: u32 = 20_000;
/// Longest line of a patch file, in bytes, without its line ending.
pub const MAX_LINE_BYTES: usize = 2_048;
/// Most patches stored for one game.
pub const MAX_PATCHES_PER_GAME: usize = 256;
/// Most bytes of patch files stored for one game.
pub const MAX_STORED_BYTES: u64 = 16_777_216;
/// Most candidates one lookup may return.
pub const MAX_CANDIDATES: usize = 64;
/// Most bytes one lookup may return in total.
pub const MAX_LOOKUP_BYTES: u64 = 8_388_608;
/// Largest `patches/index.json`, in bytes.
pub const MAX_INDEX_BYTES: u64 = 1_048_576;
/// Most characters of a description.
pub const MAX_DESCRIPTION_CHARS: usize = 200;
/// Most characters of an author.
pub const MAX_AUTHOR_CHARS: usize = 100;
