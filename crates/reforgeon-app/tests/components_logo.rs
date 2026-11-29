//! The logo component (EPIC-030 TASK-603): name, role, size and the files it embeds. Which of the
//! two files each theme shows is in the second half of this file. What the eye sees (the ink on the
//! background, the sharpness at 192 px) needs a person.

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod common;

use std::path::Path;

use common::{find, init};
use i_slint_backend_testing::AccessibleRole;
use reforgeon_app::ui::{Gallery, Metrics};
use slint::ComponentHandle;

const ASSETS: [(&str, &str); 2] = [
	(
		"ui/assets/logo-light.png",
		"../../docs/assets/brand/logo-light.png",
	),
	(
		"ui/assets/logo-dark.png",
		"../../docs/assets/brand/logo-dark.png",
	),
];

fn read(rel: &str) -> Vec<u8> {
	std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).expect("read")
}

fn gallery() -> Gallery {
	init();
	let g = Gallery::new().expect("gallery");
	g.show().expect("show");
	g
}

#[test]
fn components_logo_copies_equal_the_brand_files_byte_for_byte() {
	for (copy, brand) in ASSETS {
		let bytes = read(copy);
		assert!(bytes.len() > 8, "{copy} is empty");
		assert!(
			bytes == read(brand),
			"{copy} differs from {brand}: copy the file again"
		);
	}
}

#[test]
fn components_logo_is_one_image_named_reforgeon_in_two_sizes() {
	let g = gallery();
	let mut logos: Vec<_> = find(&g, "REFORGEON")
		.into_iter()
		.filter(|e| e.accessible_role() == Some(AccessibleRole::Image))
		.collect();
	assert_eq!(
		logos.len(),
		2,
		"the normal and the large logo of the gallery"
	);
	logos.sort_by(|a, b| a.size().width.total_cmp(&b.size().width));
	let metrics = g.global::<Metrics>();
	for (logo, want) in logos.iter().zip([
		metrics.get_size_logo_width(),
		metrics.get_size_logo_width_lg(),
	]) {
		assert!((logo.size().width - want).abs() < 0.01, "width {want}");
		let ratio = 236.0 / 960.0;
		assert!(
			(logo.size().height - want * ratio).abs() < 0.5,
			"the height keeps the ratio of the file"
		);
	}
}

#[test]
fn components_logo_is_never_recoloured_or_stretched() {
	let source = std::fs::read_to_string(
		Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/components/logo.slint"),
	)
	.expect("read");
	assert!(!source.contains("colorize"), "the logo is never recoloured");
	assert!(source.contains("image-fit: contain;"));
	let brand =
		std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/brand.slint"))
			.expect("read");
	assert!(brand.contains("assets/logo-light.png"));
	assert!(brand.contains("assets/logo-dark.png"));
}

fn pixels_of(file: &str) -> (slint::Image, Vec<u8>) {
	let image = slint::Image::load_from_path(&Path::new(env!("CARGO_MANIFEST_DIR")).join(file))
		.expect("the brand file decodes");
	let bytes = image.to_rgba8().expect("pixels").as_bytes().to_vec();
	(image, bytes)
}

fn shown(g: &Gallery) -> Vec<u8> {
	let image = g.get_logo_shown();
	assert_eq!((image.size().width, image.size().height), (960, 236));
	image
		.to_rgba8()
		.expect("the embedded logo decodes")
		.as_bytes()
		.to_vec()
}

#[test]
fn components_logo_shows_the_file_of_the_theme_and_the_dark_one_in_high_contrast() {
	use reforgeon_app::ui::{Palette, ThemeMode};
	let g = gallery();
	let (_, light) = pixels_of(ASSETS[0].1);
	let (_, dark) = pixels_of(ASSETS[1].1);
	assert_ne!(light, dark, "the two brand files differ");
	for (mode, want) in [
		(ThemeMode::Light, &light),
		(ThemeMode::Dark, &dark),
		(ThemeMode::HighContrast, &dark),
	] {
		g.global::<Palette>().set_mode(mode);
		assert!(&shown(&g) == want, "{mode:?}");
	}
}

#[test]
fn components_logo_keeps_name_and_size_in_every_theme_and_under_reduced_motion() {
	use reforgeon_app::ui::{Motion, Palette, ThemeMode};
	let g = gallery();
	let width = g.global::<Metrics>().get_size_logo_width();
	for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::HighContrast] {
		g.global::<Palette>().set_mode(mode);
		g.global::<Motion>()
			.set_reduced(mode == ThemeMode::HighContrast);
		let logos: Vec<_> = find(&g, "REFORGEON")
			.into_iter()
			.filter(|e| e.accessible_role() == Some(AccessibleRole::Image))
			.collect();
		assert_eq!(logos.len(), 2, "{mode:?}");
		assert!(logos.iter().any(|l| (l.size().width - width).abs() < 0.01));
	}
}

#[test]
fn components_logo_fits_the_smallest_window() {
	let g = gallery();
	let m = g.global::<Metrics>();
	let w = m.get_size_sidebar_width() + m.get_size_tile_width() * 2.0;
	let h = m.get_size_tile_height() + m.get_size_toolbar_height() * 2.0;
	g.window().set_size(slint::LogicalSize::new(w, h));
	for logo in find(&g, "REFORGEON") {
		assert!(logo.absolute_position().x + logo.size().width <= w + 0.5);
	}
}
