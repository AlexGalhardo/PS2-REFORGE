//! Takes pictures of the component gallery (`ui/gallery.slint`): each theme, with reduced motion on
//! and off, with the version 2 dialog closed and open. Twelve files.
//!
//! The gallery is built alone: no core, no engine and no data folder, and the data of the
//! gallery is made up. It does open a real window, because a picture needs a renderer, and the
//! project enables no renderer that draws without one. Do not run it on a machine without a
//! display. `gallery --check` is the headless gate; this example is only for the eye.
//!
//! Run: `cargo run -p reforgeon-app --example gallery_shots -- --out <folder>`
//!
//! `<folder>` must not exist or must be an empty folder. The example refuses a file, a folder
//! with anything in it, and a path it cannot create, before it opens any window, and it never
//! replaces a file: every picture is created with `create_new`.

use std::cell::RefCell;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use reforgeon_app::ui::{Gallery, Motion, Palette, ThemeMode};
use slint::{ComponentHandle, Timer, TimerMode};

/// What is wrong with the command line.
#[derive(Debug, PartialEq, Eq)]
pub enum UsageError {
	MissingOut,
	MissingValue,
	Unknown(String),
	Twice,
}

/// The output folder named by `--out <folder>`, and nothing else.
///
/// # Errors
/// No `--out`, an `--out` with no folder, a second `--out`, or any other argument.
#[must_use = "the folder is the result"]
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<PathBuf, UsageError> {
	let mut out = None;
	let mut args = args.into_iter();
	while let Some(arg) = args.next() {
		if arg != "--out" {
			return Err(UsageError::Unknown(arg));
		}
		let value = args.next().ok_or(UsageError::MissingValue)?;
		if value.is_empty() || value.starts_with("--") {
			return Err(UsageError::MissingValue);
		}
		if out.replace(PathBuf::from(value)).is_some() {
			return Err(UsageError::Twice);
		}
	}
	out.ok_or(UsageError::MissingOut)
}

/// Makes the folder if it is new and checks that it is empty. Nothing is deleted or replaced.
///
/// # Errors
/// The path is a file, cannot be created or read, or the folder has anything in it.
pub fn prepare_output(out: &Path) -> Result<(), String> {
	if out.exists() && !out.is_dir() {
		return Err(format!("{} exists and is not a folder", out.display()));
	}
	std::fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
	let mut entries =
		std::fs::read_dir(out).map_err(|e| format!("cannot read {}: {e}", out.display()))?;
	if entries.next().is_some() {
		return Err(format!("{} is not empty", out.display()));
	}
	Ok(())
}

/// Writes a new file; an existing file is an error, never replaced.
///
/// # Errors
/// The file exists or cannot be created or written.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
	let mut file = OpenOptions::new()
		.write(true)
		.create_new(true)
		.open(path)
		.map_err(|e| format!("cannot create {}: {e}", path.display()))?;
	file.write_all(bytes)
		.map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// One picture: the theme, reduced motion, and the dialog.
#[derive(Debug, Clone, Copy)]
pub struct Shot {
	pub mode: ThemeMode,
	pub reduced: bool,
	pub dialog: bool,
}

impl Shot {
	#[must_use]
	pub fn name(self) -> String {
		let theme = match self.mode {
			ThemeMode::Light => "light",
			ThemeMode::Dark => "dark",
			ThemeMode::HighContrast => "high-contrast",
		};
		format!(
			"{theme}-{}-{}.png",
			if self.reduced { "reduced" } else { "motion" },
			if self.dialog { "dialog" } else { "plain" }
		)
	}
}

/// Every picture, in the order they are taken.
#[must_use]
pub fn shots() -> Vec<Shot> {
	let mut all = Vec::new();
	for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::HighContrast] {
		for reduced in [false, true] {
			for dialog in [false, true] {
				all.push(Shot {
					mode,
					reduced,
					dialog,
				});
			}
		}
	}
	all
}

fn adler32(data: &[u8]) -> u32 {
	let (mut a, mut b) = (1_u32, 0_u32);
	for byte in data {
		a = (a + u32::from(*byte)) % 65_521;
		b = (b + a) % 65_521;
	}
	(b << 16) | a
}

fn crc32(data: &[u8]) -> u32 {
	let mut crc = u32::MAX;
	for byte in data {
		crc ^= u32::from(*byte);
		for _ in 0..8 {
			crc = if crc & 1 == 1 {
				(crc >> 1) ^ 0xEDB8_8320
			} else {
				crc >> 1
			};
		}
	}
	!crc
}

fn chunk(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) {
	out.extend_from_slice(&u32::try_from(body.len()).unwrap_or(0).to_be_bytes());
	let mut tagged = kind.to_vec();
	tagged.extend_from_slice(body);
	out.extend_from_slice(&tagged);
	out.extend_from_slice(&crc32(&tagged).to_be_bytes());
}

/// A PNG without compression (stored deflate blocks): no image crate is needed.
#[must_use]
pub fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
	let mut raw = Vec::with_capacity(rgba.len() + height as usize);
	for row in rgba.chunks((width as usize * 4).max(1)) {
		raw.push(0);
		raw.extend_from_slice(row);
	}
	let mut z = vec![0x78, 0x01];
	let mut blocks = raw.chunks(65_535).peekable();
	while let Some(block) = blocks.next() {
		z.push(u8::from(blocks.peek().is_none()));
		let len = u16::try_from(block.len()).unwrap_or(0);
		z.extend_from_slice(&len.to_le_bytes());
		z.extend_from_slice(&(!len).to_le_bytes());
		z.extend_from_slice(block);
	}
	z.extend_from_slice(&adler32(&raw).to_be_bytes());
	let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
	let mut head = Vec::new();
	head.extend_from_slice(&width.to_be_bytes());
	head.extend_from_slice(&height.to_be_bytes());
	head.extend_from_slice(&[8, 6, 0, 0, 0]);
	chunk(&mut out, *b"IHDR", &head);
	chunk(&mut out, *b"IDAT", &z);
	chunk(&mut out, *b"IEND", &[]);
	out
}

fn usage(why: &UsageError) -> ExitCode {
	eprintln!("{why:?}");
	eprintln!("usage: gallery_shots --out <new or empty folder>  (opens a real window)");
	ExitCode::from(2)
}

fn run(out: PathBuf) -> Result<(), String> {
	let gallery = Gallery::new().map_err(|e| e.to_string())?;
	gallery.set_dialog_v2(true);
	gallery.show().map_err(|e| e.to_string())?;
	let all = shots();
	// One step sets a picture up and the next one takes it, so the window has drawn in between.
	let step = Rc::new(RefCell::new(0_usize));
	let failure: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
	let timer = Timer::default();
	let (weak, step2, failure2) = (gallery.as_weak(), Rc::clone(&step), Rc::clone(&failure));
	timer.start(TimerMode::Repeated, Duration::from_millis(600), move || {
		let Some(gallery) = weak.upgrade() else {
			return;
		};
		let n = *step2.borrow();
		*step2.borrow_mut() = n + 1;
		let Some(shot) = all.get(n / 2).copied() else {
			let _ = slint::quit_event_loop();
			return;
		};
		if n % 2 == 0 {
			gallery.global::<Palette>().set_mode(shot.mode);
			gallery.global::<Motion>().set_reduced(shot.reduced);
			gallery.set_dialog_open(shot.dialog);
			return;
		}
		let result = gallery
			.window()
			.take_snapshot()
			.map_err(|e| e.to_string())
			.and_then(|pixels| {
				write_new(
					&out.join(shot.name()),
					&png(pixels.width(), pixels.height(), pixels.as_bytes()),
				)
			});
		match result {
			Ok(()) => println!("saved {}", shot.name()),
			Err(e) => {
				*failure2.borrow_mut() = Some(e);
				let _ = slint::quit_event_loop();
			}
		}
	});
	slint::run_event_loop().map_err(|e| e.to_string())?;
	failure.borrow_mut().take().map_or(Ok(()), Err)
}

fn main() -> ExitCode {
	let out = match parse_args(std::env::args().skip(1)) {
		Ok(out) => out,
		Err(why) => return usage(&why),
	};
	if let Err(why) = prepare_output(&out) {
		eprintln!("{why}");
		return ExitCode::FAILURE;
	}
	match run(out) {
		Ok(()) => ExitCode::SUCCESS,
		Err(why) => {
			eprintln!("{why}");
			ExitCode::FAILURE
		}
	}
}
