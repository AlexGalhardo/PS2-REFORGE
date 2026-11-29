//! The settings shell generated from the registry (EPIC-008 TASK-224, D-13).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use common::app::App;
use common::one;
use i_slint_backend_testing::AccessibleRole;
use reforgeon_app::ui::{Palette, Route, SettingRow, ThemeMode};
use slint::{ComponentHandle, Model};

fn open(app: &App) {
	app.ui().invoke_navigate(Route::Settings);
	app.settle();
}

fn rows(app: &App) -> Vec<SettingRow> {
	app.ui().get_settings().iter().collect()
}

fn row(app: &App, key: &str) -> SettingRow {
	rows(app)
		.into_iter()
		.find(|r| r.key == key)
		.expect("a row for the key")
}

#[test]
fn every_registry_key_renders_with_its_source() {
	let app = App::new(true, false);
	open(&app);
	let mut registry = reforgeon_core::registry();
	let all = registry.len();
	// SDD-000 section 9.1: hidden from the settings screen.
	registry.retain(|k| k.name != "paths.output_dir");
	assert_eq!(registry.len(), all - 1);
	let shown = rows(&app);
	assert!(shown.iter().all(|r| r.key != "paths.output_dir"));
	assert_eq!(shown.len(), registry.len());
	for info in &registry {
		let r = row(&app, info.name);
		assert!(
			["default", "global", "game", "env", "flag"].contains(&r.source.as_str()),
			"{}: {}",
			info.name,
			r.source
		);
		assert_eq!(r.note == "not yet applied", !info.applied, "{}", info.name);
		assert!(!r.can_reset || r.from_store, "{}", info.name);
	}
	assert!(shown.iter().any(|r| r.note == "not yet applied"));
	assert!(!app.ui().get_app_version().is_empty());
}

#[test]
fn set_invalid_and_reset_behave_like_config_set_and_unset() {
	let app = App::new(true, false);
	open(&app);
	let core = app.backend.core();

	app.ui()
		.invoke_setting_text("engine.jobs".into(), "3".into());
	assert_eq!(row(&app, "engine.jobs").value, "3");
	assert_eq!(row(&app, "engine.jobs").source, "global");
	assert!(row(&app, "engine.jobs").can_reset);
	assert_eq!(
		core.settings().get("engine.jobs", None).expect("get").value,
		3
	);
	assert_eq!(app.ui().get_settings_error(), "");

	app.ui()
		.invoke_setting_text("engine.jobs".into(), "not a number".into());
	assert!(
		app.ui().get_settings_error().starts_with("RF-CFG-002"),
		"{}",
		app.ui().get_settings_error()
	);
	assert_eq!(
		row(&app, "engine.jobs").value,
		"3",
		"the previous value is kept"
	);

	app.ui().invoke_setting_step("engine.jobs".into(), 1);
	assert_eq!(row(&app, "engine.jobs").value, "4");
	app.ui().invoke_setting_step("engine.jobs".into(), -100);
	assert_eq!(row(&app, "engine.jobs").value, "0", "kept inside the range");

	let key = "network.allow_toolchain_download";
	let was = row(&app, key).bool_value;
	app.ui().invoke_setting_bool(key.into(), !was);
	assert_eq!(row(&app, key).bool_value, !was);
	assert_eq!(row(&app, key).source, "global");
	app.ui().invoke_setting_reset(key.into());
	assert_eq!(row(&app, key).bool_value, was);
	assert_eq!(row(&app, key).source, "default");
	assert!(!row(&app, key).can_reset);
	assert_eq!(app.ui().get_settings_error(), "");

	app.ui()
		.invoke_setting_text("run.nothing".into(), "x".into());
	assert!(app.ui().get_settings_error().starts_with("RF-CFG-001"));

	let reset = one(&app.window, "Reset engine.jobs", AccessibleRole::Button);
	assert_eq!(reset.accessible_enabled(), Some(true));
	reset.invoke_accessible_default_action();
	app.settle();
	assert_eq!(row(&app, "engine.jobs").source, "default");
}

#[test]
fn switching_the_theme_changes_the_palette_for_all_three_modes() {
	let app = App::new(true, false);
	open(&app);
	let palette = app.window.global::<Palette>();
	let mut seen = Vec::new();
	for (name, mode) in [
		("light", ThemeMode::Light),
		("dark", ThemeMode::Dark),
		("high-contrast", ThemeMode::HighContrast),
	] {
		app.ui().invoke_setting_text("ui.theme".into(), name.into());
		app.settle();
		assert_eq!(app.ui().get_theme_name(), name);
		assert_eq!(palette.get_mode(), mode, "{name}");
		seen.push(palette.get_bg_base());
	}
	assert_ne!(seen[0], seen[1]);
	assert_ne!(seen[1], seen[2]);
	app.ui().invoke_setting_reset("ui.theme".into());
	app.settle();
	assert_eq!(app.ui().get_theme_name(), "system");
}

#[test]
fn the_per_game_scope_offers_only_per_game_keys() {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	app.ui().invoke_open_game("SLUS-00001".into());
	app.settle();
	one(&app.window, "Game settings", AccessibleRole::Button).invoke_accessible_default_action();
	app.settle();
	assert_eq!(app.ui().get_route(), Route::Settings);
	assert!(app.ui().get_settings_per_game());
	assert!(app.ui().get_settings_scope().contains("SLUS-00001"));
	let per_game: Vec<&str> = reforgeon_core::registry()
		.iter()
		.filter(|k| k.per_game)
		.map(|k| k.name)
		.collect();
	let shown: Vec<String> = rows(&app).iter().map(|r| r.key.to_string()).collect();
	assert_eq!(shown.len(), per_game.len());
	assert!(
		!shown.iter().any(|k| k == "paths.library_dirs"),
		"a global-only key is not offered"
	);

	app.ui().invoke_setting_text("run.scale".into(), "2".into());
	assert_eq!(row(&app, "run.scale").source, "game");
	assert_eq!(
		app.backend
			.core()
			.settings()
			.get("run.scale", None)
			.expect("global")
			.source
			.as_str(),
		"default",
		"the global value is untouched"
	);
	one(
		&app.window,
		"Back to global settings",
		AccessibleRole::Button,
	)
	.invoke_accessible_default_action();
	app.settle();
	assert!(!app.ui().get_settings_per_game());
	assert_eq!(rows(&app).len(), reforgeon_core::registry().len() - 1);
}
