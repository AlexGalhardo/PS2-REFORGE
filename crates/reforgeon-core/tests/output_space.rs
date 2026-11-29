//! The free-space seam of EPIC-025 `TASK-473`: a shortfall refuses before anything is written,
//! an exact fit passes, unknown space passes, and the real probe answers for a real folder.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::cell::RefCell;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use reforgeon_core::output::{
	DOWNLOAD_CACHE_ESTIMATE_BYTES, ENGINE_FOLDER_ESTIMATE_BYTES, FsSpaceProbe, SpaceEstimate,
	check_space,
};
use reforgeon_core::{CoreError, HasErrorCode, SpaceProbe};

#[path = "support/tree.rs"]
mod tree;

/// Says a fixed number of free bytes and remembers the paths it was asked about.
struct Fixed {
	free: Option<u64>,
	asked: RefCell<Vec<PathBuf>>,
}

impl Fixed {
	fn new(free: Option<u64>) -> Self {
		Self {
			free,
			asked: RefCell::new(Vec::new()),
		}
	}
}

impl SpaceProbe for Fixed {
	fn available(&self, path: &Path) -> Option<u64> {
		self.asked.borrow_mut().push(path.to_path_buf());
		self.free
	}
}

fn small(copy: Option<u64>) -> SpaceEstimate {
	SpaceEstimate {
		first_run: false,
		image_bytes: 3200,
		copy_bytes: copy,
	}
}

#[test]
fn the_need_is_the_sum_plus_one_thirty_second_rounded_up() {
	// 3200 + 6400 = 9600; 9600 / 32 = 300.
	assert_eq!(small(Some(6400)).needed_bytes(), 9600 + 300);
	// 3200 / 32 = 100.
	assert_eq!(small(None).needed_bytes(), 3300);
	// A sum that is not a multiple of 32 rounds the margin up: 33 / 32 = 2.
	let odd = SpaceEstimate {
		first_run: false,
		image_bytes: 33,
		copy_bytes: None,
	};
	assert_eq!(odd.needed_bytes(), 35);
}

#[test]
fn the_first_run_adds_the_download_cache_and_the_engine_folder() {
	let first = SpaceEstimate {
		first_run: true,
		image_bytes: 0,
		copy_bytes: None,
	};
	let sum = DOWNLOAD_CACHE_ESTIMATE_BYTES + ENGINE_FOLDER_ESTIMATE_BYTES;
	assert_eq!(first.needed_bytes(), sum + sum.div_ceil(32));
	assert!(first.needed_bytes() > small(None).needed_bytes());
}

#[test]
fn the_estimate_saturates_instead_of_overflowing() {
	let huge = SpaceEstimate {
		first_run: true,
		image_bytes: u64::MAX,
		copy_bytes: Some(u64::MAX),
	};
	assert_eq!(huge.needed_bytes(), u64::MAX);
}

#[test]
fn a_shortfall_refuses_with_rf_io_003_and_writes_nothing() {
	let dir = tempfile::tempdir().expect("temp dir");
	let before = tree::snapshot(dir.path());
	let estimate = small(Some(6400));
	let probe = Fixed::new(Some(estimate.needed_bytes() - 1));
	let err = check_space(&probe, dir.path(), &estimate).expect_err("not enough room");
	assert_eq!(err.code(), Some("RF-IO-003"), "{err}");
	assert_eq!(err.exit_code(), 30);
	assert_eq!(tree::snapshot(dir.path()), before);
	assert_eq!(probe.asked.borrow().as_slice(), [dir.path().to_path_buf()]);
}

#[test]
fn an_exact_fit_passes_and_reports_both_numbers() {
	let dir = tempfile::tempdir().expect("temp dir");
	let estimate = small(Some(6400));
	let need = estimate.needed_bytes();
	let report = check_space(&Fixed::new(Some(need)), dir.path(), &estimate).expect("fits");
	assert_eq!(report.needed_bytes, need);
	assert_eq!(report.free_bytes, Some(need));
	assert!(
		report.estimate_is_partial,
		"the build output is not counted"
	);
	let more = check_space(&Fixed::new(Some(need + 1)), dir.path(), &estimate).expect("fits");
	assert_eq!(more.free_bytes, Some(need + 1));
}

#[test]
fn unknown_space_passes_and_the_report_says_so() {
	let dir = tempfile::tempdir().expect("temp dir");
	let report = check_space(&Fixed::new(None), dir.path(), &small(None)).expect("passes");
	assert_eq!(report.free_bytes, None);
	assert!(report.estimate_is_partial);
}

#[test]
fn a_need_of_zero_fits_on_a_full_drive() {
	let nothing = SpaceEstimate {
		first_run: false,
		image_bytes: 0,
		copy_bytes: Some(0),
	};
	assert_eq!(nothing.needed_bytes(), 0);
	let folder = Path::new("anywhere");
	check_space(&Fixed::new(Some(0)), folder, &nothing).expect("nothing is needed");
	let one = SpaceEstimate {
		image_bytes: 1,
		..nothing
	};
	assert_eq!(one.needed_bytes(), 2, "the margin of one byte is one byte");
	assert!(check_space(&Fixed::new(Some(1)), folder, &one).is_err());
	let nearly = SpaceEstimate {
		image_bytes: u64::MAX - 1,
		..nothing
	};
	assert_eq!(nearly.needed_bytes(), u64::MAX, "the margin saturates too");
}

#[test]
fn an_error_of_the_real_probe_is_unknown_space() {
	let bad = Path::new("\0");
	assert_eq!(FsSpaceProbe.available(bad), None);
	let report = check_space(&FsSpaceProbe, bad, &small(None)).expect("unknown passes");
	assert_eq!(report.free_bytes, None);
}

#[test]
fn the_drive_is_named_the_way_the_user_knows_it() {
	let dir = tempfile::tempdir().expect("temp dir");
	let report = check_space(&Fixed::new(Some(u64::MAX)), dir.path(), &small(None)).expect("fits");
	if cfg!(windows) {
		let drive = &report.drive;
		assert_eq!(drive.len(), 2, "{drive}");
		assert!(drive.ends_with(':') && drive.starts_with(|c: char| c.is_ascii_uppercase()));
	} else {
		assert_eq!(report.drive, "");
	}
}

#[test]
fn the_error_never_repeats_the_path() {
	let dir = tempfile::tempdir().expect("temp dir");
	let secret = dir.path().join("secret-folder");
	std::fs::create_dir(&secret).expect("create");
	let err = check_space(&Fixed::new(Some(0)), &secret, &small(None)).expect_err("no room");
	assert!(!format!("{err}").contains("secret"), "{err}");
}

/// A writer whose disk is full after `room` bytes.
struct FullAfter {
	room: usize,
	written: usize,
}

impl Write for FullAfter {
	fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
		if self.written + buf.len() > self.room {
			return Err(io::Error::from(io::ErrorKind::StorageFull));
		}
		self.written += buf.len();
		Ok(buf.len())
	}

	fn flush(&mut self) -> io::Result<()> {
		Ok(())
	}
}

#[test]
fn a_full_disk_during_a_write_maps_to_rf_io_003() {
	let mut sink = FullAfter {
		room: 10,
		written: 0,
	};
	sink.write_all(b"0123456789").expect("fits");
	let io_error = sink.write_all(b"x").expect_err("full");
	let err = CoreError::from_io(&io_error, "copy the game folder");
	assert_eq!(err.code(), Some("RF-IO-003"));
	assert_eq!(err.exit_code(), 30);
}

#[test]
fn the_real_probe_returns_a_number_for_a_real_folder() {
	let dir = tempfile::tempdir().expect("temp dir");
	let free = FsSpaceProbe
		.available(dir.path())
		.expect("the volume of a temporary folder reports its free space");
	assert!(free > 0, "the volume of the test folder has room");
	let real = check_space(&FsSpaceProbe, dir.path(), &small(None)).expect("a few KB fit");
	assert!(real.free_bytes.is_some());
}
