//! Checks the component gallery (`ui/gallery.slint`) without a window: every component in every
//! state is built under each theme and with reduced motion, on the testing backend, and found by
//! its accessible name. It opens no window and needs no display, renderer or event loop.
//!
//! It makes no screenshot: the project has no renderer that draws without a window (no software
//! renderer is enabled), and `shots.rs` needs a real window. Pixels are checked by looking at the
//! real application.
//!
//! Run: `cargo run -p reforgeon-app --example gallery -- --check`

use std::process::ExitCode;

use i_slint_backend_testing::ElementHandle;
use reforgeon_app::ui::{Gallery, Motion, Palette, StageRow, ThemeMode};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

/// One name per component and state; each must exist exactly as written in the gallery.
pub const NAMES: [&str; 34] = [
	"Gallery primary",
	"Gallery large",
	"Gallery disabled",
	"Gallery toggle on",
	"Gallery search",
	"Gallery nav selected",
	"Gallery tab selected",
	"Gallery toast info. Message",
	"Gallery toast danger. Message",
	"PlayStation 2",
	"PlayStation Portable",
	"Gallery notice info. Message",
	"Gallery notice success. Message",
	"Gallery notice warning. Message",
	"Gallery notice danger. Message",
	"Gallery disclosure",
	"Gallery target a",
	"Gallery target gone",
	"Gallery drop idle",
	"Gallery drop over",
	"Gallery drop wrong",
	"Gallery drop disabled",
	"Gallery path",
	"Gallery path filled",
	"Gallery path error",
	"Gallery open dialog",
	"Sample Game SLUS-00000, Built",
	"Sample Game, PlayStation 2, Ready",
	"Missing Game, PlayStation Portable, Gallery long status that cannot fit beside the badge",
	"Build stages",
	"Build steps",
	"step 1 of 2, read, done, 2 s",
	"1 read: done",
	"REFORGEON",
];

/// A name is missing when nothing carries it, or when any element that carries it has no size: a
/// component that is named but draws nothing is as wrong as one that is absent, and a name that
/// several items share (a tile, a row) must be drawn by each of them.
#[must_use]
pub fn missing(gallery: &Gallery, names: &[&'static str]) -> Vec<&'static str> {
	names
		.iter()
		.copied()
		.filter(|name| {
			let carriers: Vec<_> = ElementHandle::find_by_accessible_label(gallery, name).collect();
			carriers.is_empty()
				|| carriers.iter().any(|e| {
					let size = e.size();
					!(size.width > 0.0 && size.height > 0.0)
				})
		})
		.collect()
}

fn stages() -> ModelRc<StageRow> {
	let row = |number: i32, name: &str, status: &str, tone: i32, duration: &str| StageRow {
		number,
		name: SharedString::from(name),
		status: SharedString::from(status),
		glyph: SharedString::from("*"),
		tone,
		duration: SharedString::from(duration),
	};
	ModelRc::new(VecModel::from(vec![
		row(1, "read", "done", 2, "2 s"),
		row(2, "build", "running", 1, "5 s"),
	]))
}

/// Builds the gallery under every theme, with and without reduced motion, and looks for every name.
///
/// # Errors
/// The theme and motion setting, and the names that are missing or draw nothing.
pub fn run() -> Result<(), String> {
	i_slint_backend_testing::init_no_event_loop();
	for (mode, name) in [
		(ThemeMode::Light, "light"),
		(ThemeMode::Dark, "dark"),
		(ThemeMode::HighContrast, "high-contrast"),
	] {
		for reduced in [false, true] {
			let gallery = Gallery::new().map_err(|e| e.to_string())?;
			gallery.global::<Palette>().set_mode(mode);
			gallery.global::<Motion>().set_reduced(reduced);
			gallery.set_stages(stages());
			gallery.show().map_err(|e| e.to_string())?;
			let mut absent = missing(&gallery, &NAMES);
			if gallery.get_logo_shown().size().width == 0 {
				absent.push("the logo image (not embedded or not decoded)");
			}
			gallery.set_dialog_v2(true);
			gallery.set_dialog_open(true);
			absent.extend(missing(&gallery, &["Gallery dialog"]));
			if !absent.is_empty() {
				return Err(format!(
					"{name}, reduced motion {reduced}: not found: {absent:?}"
				));
			}
			println!(
				"{name}, reduced motion {reduced}: {} names found",
				NAMES.len()
			);
		}
	}
	Ok(())
}

fn main() -> ExitCode {
	if !std::env::args().any(|a| a == "--check") {
		eprintln!("usage: gallery --check (headless; it opens no window and writes no screenshot)");
		return ExitCode::from(2);
	}
	match run() {
		Ok(()) => ExitCode::SUCCESS,
		Err(why) => {
			eprintln!("{why}");
			ExitCode::FAILURE
		}
	}
}
