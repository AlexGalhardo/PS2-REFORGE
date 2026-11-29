//! The theme button of the chrome (EPIC-008, owner request): dark and light, live and persisted.

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod common;

use common::app::App;
use common::one;
use i_slint_backend_testing::AccessibleRole;
use reforgeon_app::ui::{Palette, SettingRow, ThemeMode};
use slint::{ComponentHandle, Model};

fn theme_row(app: &App) -> SettingRow {
	app.ui()
		.get_settings()
		.iter()
		.find(|r| r.key == "ui.theme")
		.expect("the ui.theme row")
}

fn mode(app: &App) -> ThemeMode {
	app.window.global::<Palette>().get_mode()
}

#[test]
fn the_button_flips_dark_and_light_and_names_the_action() {
	let app = App::new(true, false);
	app.ui()
		.invoke_setting_text("ui.theme".into(), "dark".into());
	app.settle();
	assert_eq!(mode(&app), ThemeMode::Dark);

	one(&app.window, "Switch to light theme", AccessibleRole::Button)
		.invoke_accessible_default_action();
	app.settle();
	assert_eq!(mode(&app), ThemeMode::Light);
	assert_eq!(app.ui().get_theme_name(), "light");
	assert_eq!(theme_row(&app).value, "light");
	assert_eq!(
		theme_row(&app).source,
		"global",
		"persisted through ui.theme"
	);

	one(&app.window, "Switch to dark theme", AccessibleRole::Button)
		.invoke_accessible_default_action();
	app.settle();
	assert_eq!(mode(&app), ThemeMode::Dark);
	assert_eq!(theme_row(&app).value, "dark");
}

#[test]
fn from_high_contrast_the_button_goes_to_a_normal_theme() {
	let app = App::new(true, false);
	app.ui()
		.invoke_setting_text("ui.theme".into(), "high-contrast".into());
	app.settle();
	assert_eq!(mode(&app), ThemeMode::HighContrast);
	one(&app.window, "Switch to dark theme", AccessibleRole::Button)
		.invoke_accessible_default_action();
	app.settle();
	assert_eq!(mode(&app), ThemeMode::Dark);
}
