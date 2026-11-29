//! Spike for EPIC-013 TASK-252: does a synthetic key sent with `Window::dispatch_event` work in a
//! real window of the winit backend, not only in the headless testing backend? Opens a real
//! window with made-up games, sends actions and prints what changed, then quits.
//!
//! Run: `cargo run -p reforgeon-app --example input_spike -- --data-dir <scratch>`

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use reforgeon_app::backend::{Backend, CoreBackend};
use reforgeon_app::controller::Controller;
use reforgeon_app::input::action::Action;
use reforgeon_app::input::dispatch::dispatch_action;
use reforgeon_app::ui::{AppWindow, Route, Ui};
use reforgeon_core::engine::EngineStatus;
use reforgeon_core::{
	BuildManifest, Core, CoreError, CoreOptions, GameId, IdentityRecord, JobHandle, KeyInfo,
	LibraryEntry, OpenReport, RemoveReport, RemoveScope, ResolvedValue, Subscription,
};
use serde_json::json;
use slint::{ComponentHandle, Timer, TimerMode};

/// The real core for everything but the library, which is made up.
struct Demo {
	real: CoreBackend,
	entries: Vec<LibraryEntry>,
}

impl Backend for Demo {
	fn subscribe(&self) -> Subscription {
		self.real.subscribe()
	}
	fn open_report(&self) -> OpenReport {
		self.real.open_report()
	}
	fn library_list(&self) -> Result<Vec<LibraryEntry>, CoreError> {
		Ok(self.entries.clone())
	}
	fn library_get(&self, id: &GameId) -> Result<LibraryEntry, CoreError> {
		self.entries
			.iter()
			.find(|e| e.game_id == id.as_str())
			.cloned()
			.ok_or_else(|| {
				CoreError::library(
					reforgeon_core::ErrorCode::LIB_NOT_FOUND,
					"unknown demo game",
				)
			})
	}
	fn library_remove(&self, id: &GameId, s: RemoveScope) -> Result<RemoveReport, CoreError> {
		self.real.library_remove(id, s)
	}
	fn identify(&self, p: &Path) -> Result<JobHandle, CoreError> {
		self.real.identify(p)
	}
	fn library_add(&self, p: &Path) -> Result<JobHandle, CoreError> {
		self.real.library_add(p)
	}
	fn analyze(&self, id: &GameId) -> Result<JobHandle, CoreError> {
		self.real.analyze(id)
	}
	fn build(&self, id: &GameId) -> Result<JobHandle, CoreError> {
		self.real.build(id)
	}
	fn run(&self, id: &GameId) -> Result<JobHandle, CoreError> {
		self.real.run(id)
	}
	fn scan_library(&self) -> Result<JobHandle, CoreError> {
		self.real.scan_library()
	}
	fn engine_status(&self) -> Result<EngineStatus, CoreError> {
		self.real.engine_status()
	}
	fn is_offline(&self) -> bool {
		true
	}
	fn settings_registry(&self) -> Vec<KeyInfo> {
		self.real.settings_registry()
	}
	fn settings_list(&self, g: Option<&GameId>) -> Result<Vec<ResolvedValue>, CoreError> {
		self.real.settings_list(g)
	}
	fn settings_set(
		&self,
		k: &str,
		v: &str,
		g: Option<&GameId>,
	) -> Result<ResolvedValue, CoreError> {
		self.real.settings_set(k, v, g)
	}
	fn settings_unset(&self, k: &str, g: Option<&GameId>) -> Result<ResolvedValue, CoreError> {
		self.real.settings_unset(k, g)
	}
	fn last_build(&self, _: &LibraryEntry) -> Option<BuildManifest> {
		None
	}
	fn identity(&self, _: &GameId) -> Option<IdentityRecord> {
		None
	}
	fn image_present(&self, _: &LibraryEntry) -> bool {
		true
	}
}

fn entry(n: u32) -> Result<LibraryEntry, serde_json::Error> {
	serde_json::from_value(json!({
		"game_id": format!("SLUS-{n:05}"),
		"title": format!("Sample Game {n}"),
		"image_path": "",
		"image_sha256": "0".repeat(64),
		"image_format": "iso",
		"added_at": "2026-11-01T10:00:00Z",
		"state": "imported",
		"base_state": null,
		"last_error": null,
		"latest_build_id": null,
		"compat_level": "C1",
		"last_played_at": null,
	}))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
	let mut args = std::env::args().skip(1);
	let mut data: Option<PathBuf> = None;
	while let Some(a) = args.next() {
		if a == "--data-dir" {
			data = args.next().map(PathBuf::from);
		}
	}
	let data = data.ok_or("--data-dir is required")?;
	let core = Core::open(CoreOptions {
		data_dir: data,
		offline: true,
	})?;
	let entries = (1..=8).map(entry).collect::<Result<Vec<_>, _>>()?;
	let backend = Arc::new(Demo {
		real: CoreBackend::new(core),
		entries,
	});
	let window = AppWindow::new()?;
	let controller = Controller::new(&window, backend, true);
	controller.start_timer();
	window.show()?;

	let step = Rc::new(Cell::new(0_u32));
	let before = Rc::new(Cell::new(-1_i32));
	let timer = Timer::default();
	let (weak, step2, before2) = (window.as_weak(), Rc::clone(&step), Rc::clone(&before));
	timer.start(TimerMode::Repeated, Duration::from_millis(700), move || {
		let Some(window) = weak.upgrade() else {
			return;
		};
		let ui = window.global::<Ui>();
		let n = step2.get();
		step2.set(n + 1);
		match n {
			1 => {
				before2.set(ui.get_cursor());
				println!("sending Right to the real winit window");
				dispatch_action(window.window(), Action::Right);
			}
			2 => {
				println!("cursor: {} -> {}", before2.get(), ui.get_cursor());
				dispatch_action(window.window(), Action::Accept);
			}
			3 => {
				println!("route after Accept: {:?}", ui.get_route() == Route::Detail);
				dispatch_action(window.window(), Action::Back);
			}
			4 => {
				println!(
					"route after Back is the library: {:?}",
					ui.get_route() == Route::Library
				);
				dispatch_action(window.window(), Action::SectionNext);
			}
			5 => {
				println!(
					"route after Ctrl+Tab is Jobs: {:?}",
					ui.get_route() == Route::Jobs
				);
				let _ = slint::quit_event_loop();
			}
			_ => {}
		}
	});
	slint::run_event_loop()?;
	controller.shutdown();
	Ok(())
}
