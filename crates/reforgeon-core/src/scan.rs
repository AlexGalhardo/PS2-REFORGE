//! Bounded listing of one library directory for `library scan`.
//!
//! This module knows nothing about disc images: it lists the names of regular files and links
//! of one directory (not recursive), applies the extension prefilter and detects links. What an
//! image is, is decided later by the identify path. Names come from the listing and are
//! joined to the directory as one component by the caller, never parsed as paths.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};

/// `paths.library_dirs` entries processed per scan; the rest are not read.
pub const SCAN_MAX_DIRECTORIES: usize = 32;
/// Directory entries kept per directory (the smallest names by byte order).
pub const SCAN_MAX_ENTRIES: usize = 10_000;
/// Image candidates identified (hashed) per scan, across all directories.
pub const SCAN_MAX_IDENTIFIED: usize = 200;
/// Skipped files listed in the result; further skips are only counted.
pub const SCAN_MAX_REPORTED_SKIPS: usize = 1_000;
/// Names streamed from one directory before the listing gives up.
pub const SCAN_NAME_CEILING: usize = 1_000_000;

/// What the file system says an entry is, before the extension is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
	File,
	/// A symbolic link, or on Windows any reparse point (D-12).
	Link,
	/// A directory, device, socket or anything else: not an entry of the scan.
	Other,
}

/// Why the prefilter set an entry aside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipKind {
	/// The extension is neither `iso` nor `chd`.
	Extension,
	Link,
}

/// What the listing decided about one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
	/// An image candidate: identify decides.
	Candidate,
	Skip(SkipKind),
}

/// One kept directory entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanEntry {
	/// File name, one component.
	pub name: OsString,
	pub class: Class,
}

/// The kept entries of one directory, sorted by the encoded bytes of the name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
	pub entries: Vec<ScanEntry>,
	/// Entries were left out because of `limit` or the name ceiling.
	pub truncated: bool,
}

/// The kind of an entry from what the metadata says. `reparse_point` is only ever true on
/// Windows.
#[must_use]
pub fn kind_of(is_symlink: bool, reparse_point: bool, is_file: bool) -> EntryKind {
	if is_symlink || reparse_point {
		EntryKind::Link
	} else if is_file {
		EntryKind::File
	} else {
		EntryKind::Other
	}
}

/// True when `meta` (from `symlink_metadata`) describes a link or a Windows reparse point.
#[must_use]
pub fn is_link(meta: &fs::Metadata) -> bool {
	kind_of(
		meta.file_type().is_symlink(),
		is_reparse_point(meta),
		meta.is_file(),
	) == EntryKind::Link
}

/// True when an opened handle is the file its pre-check saw. On Unix an open follows links and
/// `fstat` never reports one, so the device and the inode are compared. On Windows the callers
/// open a reparse point as itself and [`is_link`] on the handle finds a swapped link.
#[cfg(unix)]
pub(crate) fn is_same_file(before: &fs::Metadata, opened: &fs::Metadata) -> bool {
	use std::os::unix::fs::MetadataExt;
	(before.dev(), before.ino()) == (opened.dev(), opened.ino())
}

#[cfg(not(unix))]
pub(crate) fn is_same_file(_before: &fs::Metadata, _opened: &fs::Metadata) -> bool {
	true
}

#[cfg(windows)]
fn is_reparse_point(meta: &fs::Metadata) -> bool {
	use std::os::windows::fs::MetadataExt;
	const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
	meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_: &fs::Metadata) -> bool {
	false
}

fn has_image_extension(name: &OsStr) -> bool {
	Path::new(name)
		.extension()
		.and_then(OsStr::to_str)
		.is_some_and(|e| e.eq_ignore_ascii_case("iso") || e.eq_ignore_ascii_case("chd"))
}

/// The class of an entry, or `None` for an entry that is not part of the scan. The extension
/// is checked first: a link that could never be an image is reported as `Extension`.
#[must_use]
pub fn classify(kind: EntryKind, name: &OsStr) -> Option<Class> {
	match kind {
		EntryKind::Other => None,
		_ if !has_image_extension(name) => Some(Class::Skip(SkipKind::Extension)),
		EntryKind::Link => Some(Class::Skip(SkipKind::Link)),
		EntryKind::File => Some(Class::Candidate),
	}
}

/// A max-heap key: the largest name is the first to go when the heap is full.
struct Keyed(ScanEntry);

impl Keyed {
	fn bytes(&self) -> &[u8] {
		self.0.name.as_encoded_bytes()
	}
}

impl PartialEq for Keyed {
	fn eq(&self, other: &Self) -> bool {
		self.bytes() == other.bytes()
	}
}

impl Eq for Keyed {}

impl PartialOrd for Keyed {
	fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
		Some(self.cmp(other))
	}
}

impl Ord for Keyed {
	fn cmp(&self, other: &Self) -> Ordering {
		self.bytes().cmp(other.bytes())
	}
}

/// Lists `dir`: regular files and links only, at most `limit` of them (the smallest names),
/// sorted. Production code passes [`SCAN_MAX_ENTRIES`].
///
/// # Errors
/// The error of opening the directory. A single entry that cannot be read is left out.
pub fn scan_candidates(dir: &Path, limit: usize) -> io::Result<Listing> {
	list(dir, limit, SCAN_NAME_CEILING)
}

fn list(dir: &Path, limit: usize, ceiling: usize) -> io::Result<Listing> {
	let mut heap: BinaryHeap<Keyed> = BinaryHeap::new();
	let mut truncated = false;
	let mut seen = 0_usize;
	for entry in fs::read_dir(dir)? {
		seen += 1;
		if seen > ceiling {
			truncated = true;
			break;
		}
		let Ok(entry) = entry else { continue };
		// `DirEntry::metadata` does not follow links.
		let Ok(meta) = entry.metadata() else { continue };
		let kind = kind_of(
			meta.file_type().is_symlink(),
			is_reparse_point(&meta),
			meta.is_file(),
		);
		let name = entry.file_name();
		let Some(class) = classify(kind, &name) else {
			continue;
		};
		heap.push(Keyed(ScanEntry { name, class }));
		if heap.len() > limit {
			heap.pop();
			truncated = true;
		}
	}
	let entries = heap.into_sorted_vec().into_iter().map(|k| k.0).collect();
	Ok(Listing { entries, truncated })
}

/// The absolute form of a `paths.library_dirs` entry, or `None` when it must not be read.
///
/// On Windows only a drive path is accepted (`C:\...` or `\\?\C:\...`): UNC, verbatim UNC,
/// device and other verbatim forms would reach the network or a device. An NT-namespace path
/// such as `\??\UNC\server\share` is read by `std::path` as a root followed by `??`, which
/// `absolute` would turn into a path on the current drive, so that form is refused on the raw
/// text first. A root-relative `\x` is accepted and resolves to the current drive. Wildcard
/// characters are refused after resolving. The refusal happens before anything is opened.
#[must_use]
pub fn resolve_library_dir(raw: &str) -> Option<PathBuf> {
	if cfg!(windows) {
		let mut parts = Path::new(raw).components();
		if parts.next() == Some(Component::RootDir)
			&& matches!(
				parts.next(),
				Some(Component::Normal(n)) if n == "??" || n == "?"
			) {
			return None;
		}
	}
	let abs = std::path::absolute(raw).ok()?;
	if cfg!(windows) {
		let drive = matches!(
			abs.components().next(),
			Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
		);
		let wildcard = abs.components().any(|c| {
			matches!(c, Component::Normal(n) if n.as_encoded_bytes().iter().any(|b| matches!(b, b'?' | b'*')))
		});
		if !drive || wildcard {
			return None;
		}
	}
	Some(abs)
}

#[cfg(test)]
mod candidates {
	use std::fs::File;

	use super::*;

	fn names(listing: &Listing) -> Vec<String> {
		listing
			.entries
			.iter()
			.map(|e| e.name.to_string_lossy().into_owned())
			.collect()
	}

	fn touch(dir: &Path, name: &str) {
		File::create(dir.join(name)).expect("file");
	}

	#[test]
	fn images_are_candidates_and_other_names_are_extension_skips() {
		let tmp = tempfile::tempdir().expect("tempdir");
		for n in ["a.iso", "B.ISO", "c.Chd", "notes.txt", "noext"] {
			touch(tmp.path(), n);
		}
		fs::create_dir(tmp.path().join("sub.iso")).expect("subdirectory");
		let listing = scan_candidates(tmp.path(), 100).expect("list");
		assert!(!listing.truncated);
		let got: Vec<(String, Class)> = listing
			.entries
			.iter()
			.map(|e| (e.name.to_string_lossy().into_owned(), e.class))
			.collect();
		assert_eq!(
			got,
			[
				("B.ISO".to_owned(), Class::Candidate),
				("a.iso".to_owned(), Class::Candidate),
				("c.Chd".to_owned(), Class::Candidate),
				("noext".to_owned(), Class::Skip(SkipKind::Extension)),
				("notes.txt".to_owned(), Class::Skip(SkipKind::Extension)),
			]
		);
	}

	#[test]
	fn the_limit_keeps_the_smallest_names_sorted() {
		let tmp = tempfile::tempdir().expect("tempdir");
		for n in ["e.iso", "b.iso", "d.iso", "a.iso", "c.iso"] {
			touch(tmp.path(), n);
		}
		let listing = scan_candidates(tmp.path(), 3).expect("list");
		assert_eq!(names(&listing), ["a.iso", "b.iso", "c.iso"]);
		assert!(listing.truncated);
		let exact = scan_candidates(tmp.path(), 5).expect("list");
		assert_eq!(exact.entries.len(), 5);
		assert!(!exact.truncated);
	}

	#[test]
	fn the_name_ceiling_stops_the_listing() {
		let tmp = tempfile::tempdir().expect("tempdir");
		for n in ["a.iso", "b.iso", "c.iso", "d.iso"] {
			touch(tmp.path(), n);
		}
		let listing = list(tmp.path(), 100, 2).expect("list");
		assert!(listing.truncated);
		assert_eq!(listing.entries.len(), 2);
		assert!(!list(tmp.path(), 100, 4).expect("list").truncated);
	}

	#[test]
	fn the_constants_are_pinned() {
		assert_eq!(SCAN_MAX_DIRECTORIES, 32);
		assert_eq!(SCAN_MAX_ENTRIES, 10_000);
		assert_eq!(SCAN_MAX_IDENTIFIED, 200);
		assert_eq!(SCAN_MAX_REPORTED_SKIPS, 1_000);
		assert_eq!(SCAN_NAME_CEILING, 1_000_000);
	}

	#[test]
	fn odd_names_are_returned_as_plain_names() {
		let tmp = tempfile::tempdir().expect("tempdir");
		let mut odd = vec!["a..iso", "-dash.iso", "sp ace.iso", "\u{fc}n\u{ef}.chd"];
		if cfg!(unix) {
			odd.extend(["back\\slash.iso", "new\nline.iso", "..iso"]);
		}
		for n in &odd {
			touch(tmp.path(), n);
		}
		let listing = scan_candidates(tmp.path(), 100).expect("list");
		let mut got = names(&listing);
		got.sort();
		let mut want: Vec<String> = odd.iter().map(|s| (*s).to_owned()).collect();
		want.sort();
		assert_eq!(got, want);
		for e in &listing.entries {
			assert_eq!(e.class, Class::Candidate);
			assert_eq!(tmp.path().join(&e.name).parent(), Some(tmp.path()));
		}
	}

	#[test]
	fn classification_with_an_injected_file_type() {
		let iso = OsStr::new("x.iso");
		assert_eq!(classify(EntryKind::File, iso), Some(Class::Candidate));
		assert_eq!(
			classify(EntryKind::Link, iso),
			Some(Class::Skip(SkipKind::Link))
		);
		assert_eq!(
			classify(EntryKind::Link, OsStr::new("x.txt")),
			Some(Class::Skip(SkipKind::Extension))
		);
		assert_eq!(classify(EntryKind::Other, iso), None);
		assert_eq!(kind_of(true, false, false), EntryKind::Link);
		assert_eq!(kind_of(false, true, true), EntryKind::Link);
		assert_eq!(kind_of(false, false, true), EntryKind::File);
		assert_eq!(kind_of(false, false, false), EntryKind::Other);
	}

	#[test]
	fn a_symbolic_link_is_a_link_skip() {
		let tmp = tempfile::tempdir().expect("tempdir");
		let target = tmp.path().join("real.bin");
		touch(tmp.path(), "real.bin");
		let link = tmp.path().join("linked.iso");
		let made = crate::test_links::try_file_symlink(&target, &link);
		if !crate::test_links::link_made_or_skip(made) {
			return;
		}
		let listing = scan_candidates(tmp.path(), 100).expect("list");
		let linked = listing
			.entries
			.iter()
			.find(|e| e.name == "linked.iso")
			.expect("listed");
		assert_eq!(linked.class, Class::Skip(SkipKind::Link));
		let meta = fs::symlink_metadata(&link).expect("meta");
		assert!(is_link(&meta));
	}

	#[cfg(windows)]
	#[test]
	fn a_junction_is_a_link_skip() {
		let tmp = tempfile::tempdir().expect("tempdir");
		let target = tmp.path().join("real");
		fs::create_dir(&target).expect("target");
		let junction = tmp.path().join("junction.iso");
		let made = crate::test_links::try_dir_link(&target, &junction);
		if !crate::test_links::link_made_or_skip(made) {
			return;
		}
		let listing = scan_candidates(tmp.path(), 100).expect("list");
		let found = listing
			.entries
			.iter()
			.find(|e| e.name == "junction.iso")
			.expect("listed");
		assert_eq!(found.class, Class::Skip(SkipKind::Link));
		assert!(is_link(&fs::symlink_metadata(&junction).expect("meta")));
	}

	#[test]
	fn a_missing_directory_is_an_error() {
		let tmp = tempfile::tempdir().expect("tempdir");
		assert!(scan_candidates(&tmp.path().join("nope"), 10).is_err());
	}
}

#[cfg(test)]
mod library_dir {
	use super::*;

	#[test]
	fn a_plain_absolute_path_is_kept() {
		let tmp = tempfile::tempdir().expect("tempdir");
		let raw = tmp.path().to_str().expect("utf-8");
		assert_eq!(resolve_library_dir(raw), Some(tmp.path().to_path_buf()));
		assert_eq!(resolve_library_dir(""), None);
	}

	#[cfg(windows)]
	#[test]
	fn network_device_and_nt_namespace_forms_are_refused() {
		for raw in [
			r"\??\UNC\server\share\x",
			r"\??\C:\x",
			r"\\??\C:\x",
			r"\?\C:\x",
			r"\\server\share\x",
			r"\\?\UNC\server\share\x",
			r"\\.\C:\x",
			r"\\.\pipe\x",
			r"\\?\Volume{01234567-89ab-cdef-0123-456789abcdef}\x",
			r"C:\dir\*",
			r"C:\di?r",
		] {
			assert_eq!(resolve_library_dir(raw), None, "{raw}");
		}
	}

	#[cfg(windows)]
	#[test]
	fn drive_paths_are_accepted_and_a_root_relative_path_uses_the_current_drive() {
		for raw in [r"C:\x", r"\\?\C:\x", "c:/x/y"] {
			assert!(resolve_library_dir(raw).is_some(), "{raw}");
		}
		let rooted = resolve_library_dir(r"\x").expect("accepted");
		assert!(rooted.is_absolute() && rooted.ends_with("x"));
	}

	#[cfg(windows)]
	#[test]
	fn the_settings_validation_does_not_take_nt_namespace_paths_as_absolute() {
		// `Path::is_absolute`, which `paths.library_dirs` validation uses, needs a prefix.
		assert!(!Path::new(r"\??\C:\x").is_absolute());
		assert!(!Path::new(r"\??\UNC\server\share\x").is_absolute());
	}
}
