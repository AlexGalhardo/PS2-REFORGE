//! Resource bounds applied to every image before any allocation.

/// Bounds on everything an image can make this crate read, walk or allocate.
///
/// Defaults follow SDD-010 section 4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscLimits {
	/// Largest accepted logical image size in bytes.
	pub max_logical_bytes: u64,
	/// Deepest accepted directory nesting.
	pub max_dir_depth: u8,
	/// Largest accepted size of one directory extent in bytes.
	pub max_dir_extent_bytes: u32,
	/// Most records read from one directory.
	pub max_entries_per_dir: u32,
	/// Most records read over the lifetime of one open image.
	pub max_entries_visited: u32,
	/// Most volume descriptors scanned.
	pub max_volume_descriptors: u8,
	/// Largest accepted `SYSTEM.CNF` in bytes.
	pub max_system_cnf_bytes: u32,
	/// Largest file `read_file` may be asked to return.
	pub max_read_file_bytes: u64,
	/// Largest accepted CHD hunk in bytes.
	pub max_chd_hunk_bytes: u32,
	/// Upper bound of the decoded CHD hunk cache in bytes.
	pub chd_cache_bytes: u64,
}

/// Hard ceilings applied by [`DiscLimits::clamped`], whatever a caller sets.
///
/// The `chd` crate adds image sizes and hunk sizes without overflow checks and sizes buffers
/// from them, so a limit near `u64::MAX` would reopen those overflows. Each ceiling is far
/// above any real PS2 disc (a dual-layer DVD is under 9 GiB) and above every default.
pub mod ceiling {
	const MIB: u64 = 1024 * 1024;
	/// Largest logical image size ever accepted: 1 TiB.
	pub const LOGICAL_BYTES: u64 = 1024 * 1024 * MIB;
	/// Largest directory extent ever accepted: 64 MiB.
	pub const DIR_EXTENT_BYTES: u32 = 64 * 1024 * 1024;
	/// Largest `SYSTEM.CNF` ever accepted: 1 MiB.
	pub const SYSTEM_CNF_BYTES: u32 = 1024 * 1024;
	/// Largest file `read_file` may ever return: 4 GiB.
	pub const READ_FILE_BYTES: u64 = 4 * 1024 * MIB;
	/// Largest CHD hunk ever accepted: 64 MiB.
	pub const CHD_HUNK_BYTES: u32 = 64 * 1024 * 1024;
	/// Largest CHD hunk cache ever kept: 4 GiB.
	pub const CHD_CACHE_BYTES: u64 = 4 * 1024 * MIB;
}

impl DiscLimits {
	/// Returns a copy with every byte-size limit lowered to its hard [`ceiling`].
	///
	/// Values at or below the ceiling are unchanged, so the defaults are unaffected. The
	/// count and depth limits need no ceiling: they bound loops, not sizes.
	#[must_use]
	pub fn clamped(&self) -> Self {
		Self {
			max_logical_bytes: self.max_logical_bytes.min(ceiling::LOGICAL_BYTES),
			max_dir_extent_bytes: self.max_dir_extent_bytes.min(ceiling::DIR_EXTENT_BYTES),
			max_system_cnf_bytes: self.max_system_cnf_bytes.min(ceiling::SYSTEM_CNF_BYTES),
			max_read_file_bytes: self.max_read_file_bytes.min(ceiling::READ_FILE_BYTES),
			max_chd_hunk_bytes: self.max_chd_hunk_bytes.min(ceiling::CHD_HUNK_BYTES),
			chd_cache_bytes: self.chd_cache_bytes.min(ceiling::CHD_CACHE_BYTES),
			..self.clone()
		}
	}
}

impl Default for DiscLimits {
	fn default() -> Self {
		const MIB: u64 = 1024 * 1024;
		Self {
			max_logical_bytes: 16 * 1024 * MIB,
			max_dir_depth: 32,
			max_dir_extent_bytes: 4 * 1024 * 1024,
			max_entries_per_dir: 32_768,
			max_entries_visited: 250_000,
			max_volume_descriptors: 32,
			max_system_cnf_bytes: 16 * 1024,
			max_read_file_bytes: 128 * MIB,
			max_chd_hunk_bytes: 8 * 1024 * 1024,
			chd_cache_bytes: 64 * MIB,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn defaults_match_the_sdd() {
		let d = DiscLimits::default();
		assert_eq!(d.max_logical_bytes, 16 << 30);
		assert_eq!(d.max_dir_depth, 32);
		assert_eq!(d.max_entries_per_dir, 32_768);
		assert_eq!(d.max_volume_descriptors, 32);
		assert_eq!(d.max_chd_hunk_bytes, 8 << 20);
		assert_eq!(d.chd_cache_bytes, 64 << 20);
	}

	#[test]
	fn clamping_leaves_the_defaults_alone_and_lowers_the_rest() {
		let d = DiscLimits::default();
		assert_eq!(d.clamped(), d);
		let c = DiscLimits {
			max_logical_bytes: u64::MAX,
			max_dir_extent_bytes: u32::MAX,
			max_system_cnf_bytes: u32::MAX,
			max_read_file_bytes: u64::MAX,
			max_chd_hunk_bytes: u32::MAX,
			chd_cache_bytes: u64::MAX,
			..d
		}
		.clamped();
		assert_eq!(c.max_logical_bytes, ceiling::LOGICAL_BYTES);
		assert_eq!(c.max_dir_extent_bytes, ceiling::DIR_EXTENT_BYTES);
		assert_eq!(c.max_system_cnf_bytes, ceiling::SYSTEM_CNF_BYTES);
		assert_eq!(c.max_read_file_bytes, ceiling::READ_FILE_BYTES);
		assert_eq!(c.max_chd_hunk_bytes, ceiling::CHD_HUNK_BYTES);
		assert_eq!(c.chd_cache_bytes, ceiling::CHD_CACHE_BYTES);
	}
}
