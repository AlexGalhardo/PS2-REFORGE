//! The window carries the REFORGEON icon (EPIC-040 TASK-841).
//!
//! The testing backend has no title bar, so what the task bar shows is a manual check
//! (TASK-852). What is tested here: the copy that the build embeds is the brand asset, byte
//! for byte, and the compiled window holds a decoded 512 by 512 image.

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod common;

use std::path::Path;

use common::app::App;
use reforgeon_app::ui::StartupWindow;

const ASSET: &str = "ui/assets/icon-512.png";
const BRAND: &str = "../../docs/assets/brand/icon-512.png";

fn read(rel: &str) -> Vec<u8> {
	std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).expect("read")
}

#[test]
fn window_icon_copy_equals_the_brand_asset() {
	let copy = read(ASSET);
	assert!(copy.len() > 8, "the copy is empty");
	assert!(
		copy == read(BRAND),
		"{ASSET} differs from docs/assets/brand/icon-512.png: copy the file again"
	);
}

#[test]
fn window_icon_is_embedded_and_decodes() {
	let app = App::new(true, false);
	let icon = app.window.get_icon_image();
	assert_eq!((icon.size().width, icon.size().height), (512, 512));
	let pixels = icon.to_rgba8().expect("the icon decodes to pixels");
	assert!(
		pixels.as_slice().iter().any(|p| p.a > 0),
		"the icon is fully transparent"
	);
}

#[test]
fn window_icon_start_up_window_has_the_same_icon() {
	common::init();
	let window = StartupWindow::new().expect("window");
	let icon = window.get_icon_image();
	assert_eq!((icon.size().width, icon.size().height), (512, 512));
	let pixels = icon.to_rgba8().expect("the icon decodes to pixels");
	assert!(pixels.as_slice().iter().any(|p| p.a > 0));
}

#[test]
fn window_icon_is_the_icon_of_the_window() {
	let source =
		std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/app.slint"))
			.expect("read");
	assert!(
		source.contains("icon: root.icon-image;"),
		"the window must use icon-image as its icon"
	);
	assert!(source.contains("@image-url(\"assets/icon-512.png\")"));
	let start_up =
		std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/startup.slint"))
			.expect("read");
	assert!(
		start_up.contains("icon: root.icon-image;"),
		"the start-up window must use icon-image as its icon"
	);
	assert!(start_up.contains("@image-url(\"assets/icon-512.png\")"));
}
