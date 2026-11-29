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
use reforgeon_app::ui::{Gallery, Motion, Palette, ThemeMode};
use slint::ComponentHandle;

/// One name per component and state; each must exist exactly as written in the gallery.
const NAMES: [&str; 24] = [
	"Gallery primary",
	"Gallery large",
	"Gallery disabled",
	"Gallery toggle on",
	"Gallery search",
	"Gallery nav selected",
	"Gallery tab selected",
	"Gallery toast info. Message",
	"Gallery toast danger. Message",
	"Gallery console",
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
	"Gallery path error",
	"Gallery open dialog",
];

fn missing(gallery: &Gallery) -> Vec<&'static str> {
	NAMES
		.into_iter()
		.filter(|name| ElementHandle::find_by_accessible_label(gallery, name).count() == 0)
		.collect()
}

fn run() -> Result<(), String> {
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
			let absent = missing(&gallery);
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
