//! Takes screenshots of the real launcher window with made-up data, for the website and the
//! reviewer. It is an example, not an application option: `reforgeon-app` itself accepts only the
//! three launch options of SDD-000.
//!
//! The library is synthetic: fake titles, fake serials, no cover art, no image path of the
//! user. Settings and the data directory are real and live in a scratch directory.
//!
//! Run: `cargo run -p reforgeon-app --example shots -- --data-dir <scratch> --out <folder>`

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use reforgeon_app::backend::{Backend, CoreBackend};
use reforgeon_app::controller::Controller;
use reforgeon_app::ui::{AppWindow, Palette, Route, Ui};
use reforgeon_core::engine::EngineStatus;
use reforgeon_core::{
	BuildManifest, Core, CoreError, CoreOptions, Event, EventBody, EventBus, GameId,
	IdentityRecord, JobHandle, JobKind, KeyInfo, LibraryEntry, LogLevel, LogSource, OpenReport,
	RemoveReport, RemoveScope, ResolvedValue, StageStatus, Subscription,
};
use serde_json::json;
use slint::{ComponentHandle, Timer, TimerMode};

/// The real core for settings and the data directory; a made-up library on top.
struct Demo {
	real: CoreBackend,
	bus: EventBus,
	entries: Vec<LibraryEntry>,
}

impl Backend for Demo {
	fn subscribe(&self) -> Subscription {
		self.bus.subscribe()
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
		self.real.is_offline()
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

fn entry(
	serial: &str,
	title: &str,
	state: &str,
	level: u8,
	played: Option<&str>,
) -> Result<LibraryEntry, serde_json::Error> {
	serde_json::from_value(json!({
		"game_id": serial,
		"title": title,
		"image_path": "",
		"image_sha256": "0".repeat(64),
		"image_format": "iso",
		"added_at": "2026-11-01T10:00:00Z",
		"state": state,
		"base_state": null,
		"last_error": null,
		"latest_build_id": (level >= 3).then_some("b1"),
		"compat_level": format!("C{level}"),
		"last_played_at": played,
	}))
}

fn crc32(data: &[u8]) -> u32 {
	let mut crc = 0xFFFF_FFFF_u32;
	for b in data {
		crc ^= u32::from(*b);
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

fn adler32(data: &[u8]) -> u32 {
	let (mut a, mut b) = (1_u32, 0_u32);
	for byte in data {
		a = (a + u32::from(*byte)) % 65_521;
		b = (b + a) % 65_521;
	}
	(b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) {
	out.extend_from_slice(&u32::try_from(body.len()).unwrap_or(0).to_be_bytes());
	let mut tagged = kind.to_vec();
	tagged.extend_from_slice(body);
	out.extend_from_slice(&tagged);
	out.extend_from_slice(&crc32(&tagged).to_be_bytes());
}

/// A PNG without compression (stored deflate blocks): no image crate is needed.
fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
	let mut raw = Vec::with_capacity(rgba.len() + height as usize);
	for row in rgba.chunks(width as usize * 4) {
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

fn stage(bus: &EventBus, job: &str, n: u8, status: StageStatus, ms: Option<u64>) {
	let names = [
		"disc",
		"executable",
		"translate",
		"explore",
		"vector-units",
		"build",
	];
	bus.publish(&Event::new(
		Some(job.to_owned()),
		Some("SLUS-00002".to_owned()),
		EventBody::BuildStage {
			stage: n,
			name: names[usize::from(n) - 1].to_owned(),
			status,
			duration_ms: ms,
			engine_line: String::new(),
		},
	));
}

fn simulate_build(bus: &EventBus) {
	let job = "01DEMO0000000000000000000A";
	let game = Some("SLUS-00002".to_owned());
	bus.publish(&Event::new(
		Some(job.to_owned()),
		game.clone(),
		EventBody::JobStarted {
			kind: JobKind::Build,
			args: json!({}),
		},
	));
	for (n, ms) in [(1, 410), (2, 1230), (3, 18_400)] {
		stage(bus, job, n, StageStatus::Started, None);
		stage(bus, job, n, StageStatus::Ok, Some(ms));
	}
	stage(bus, job, 4, StageStatus::Started, None);
	for (level, text) in [
		(LogLevel::Info, "exploring entry points, round 2"),
		(LogLevel::Info, "found 128 new entry points"),
		(
			LogLevel::Warn,
			"one block was skipped: unsupported opcode class",
		),
		(LogLevel::Info, "exploring entry points, round 3"),
	] {
		bus.publish(&Event::new(
			Some(job.to_owned()),
			game.clone(),
			EventBody::JobLog {
				level,
				message: text.to_owned(),
				source: LogSource::Engine,
			},
		));
	}
}

fn save(window: &AppWindow, out: &Path, name: &str) -> Result<(), String> {
	let shot = window.window().take_snapshot().map_err(|e| e.to_string())?;
	let bytes = png(shot.width(), shot.height(), shot.as_bytes());
	std::fs::write(out.join(name), bytes).map_err(|e| e.to_string())?;
	println!("saved {name} ({}x{})", shot.width(), shot.height());
	Ok(())
}

#[allow(clippy::too_many_lines, reason = "one linear script of screenshots")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
	let mut data = None;
	let mut out = None;
	let mut theme = "dark".to_owned();
	let mut it = std::env::args().skip(1);
	while let Some(a) = it.next() {
		match a.as_str() {
			"--data-dir" => data = it.next().map(PathBuf::from),
			"--out" => out = it.next().map(PathBuf::from),
			"--theme" => {
				theme = it
					.next()
					.ok_or("--theme needs light, dark or high-contrast")?;
			}
			other => return Err(format!("unknown argument {other}").into()),
		}
	}
	let data = data.ok_or("--data-dir is required")?;
	let out = out.ok_or("--out is required")?;
	std::fs::create_dir_all(&out)?;
	let core = Core::open(CoreOptions {
		data_dir: data,
		offline: true,
	})?;
	let entries = vec![
		entry(
			"SLUS-00001",
			"Sample Game One",
			"playable",
			6,
			Some("2026-11-20T18:00:00Z"),
		)?,
		entry("SLUS-00002", "Sample Game Two", "built", 3, None)?,
		entry(
			"SLUS-00003",
			"Sample Game Three",
			"experimental",
			4,
			Some("2026-11-12T09:30:00Z"),
		)?,
		entry("SLUS-00004", "Sample Game Four", "imported", 1, None)?,
		entry("SLUS-00005", "Sample Game Five", "build-failed", 2, None)?,
		entry(
			"SLUS-00006",
			"Sample Game Six",
			"playable",
			7,
			Some("2026-11-25T21:10:00Z"),
		)?,
		entry(
			"SLES-00007",
			"Sample Game Seven",
			"playable",
			8,
			Some("2026-11-18T20:00:00Z"),
		)?,
		entry("SLES-00008", "Sample Game Eight", "built", 3, None)?,
		entry("SLPS-00009", "Sample Game Nine", "imported", 0, None)?,
		entry(
			"SLUS-00010",
			"Sample Game Ten",
			"experimental",
			5,
			Some("2026-11-02T12:00:00Z"),
		)?,
		entry("SLES-00011", "Sample Game Eleven", "imported", 2, None)?,
		entry(
			"SLUS-00012",
			"Sample Game Twelve",
			"playable",
			9,
			Some("2026-11-26T22:30:00Z"),
		)?,
	];
	let bus = EventBus::new();
	let backend = Arc::new(Demo {
		real: CoreBackend::new(core),
		bus: bus.clone(),
		entries,
	});
	let window = AppWindow::new()?;
	window
		.window()
		.set_size(slint::PhysicalSize::new(1280, 800));
	window.global::<Ui>().set_theme_name(theme.as_str().into());
	window.global::<Palette>().set_mode(match theme.as_str() {
		"light" => reforgeon_app::ui::ThemeMode::Light,
		"high-contrast" => reforgeon_app::ui::ThemeMode::HighContrast,
		_ => reforgeon_app::ui::ThemeMode::Dark,
	});
	backend.settings_set("ui.theme", &theme, None)?;
	let controller = Controller::new(&window, backend, false);
	controller.start_timer();
	window.show()?;

	let step = Rc::new(Cell::new(0_u32));
	let failure: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
	let timer = Timer::default();
	let (weak, step2, failure2) = (window.as_weak(), Rc::clone(&step), Rc::clone(&failure));
	timer.start(TimerMode::Repeated, Duration::from_millis(900), move || {
		let Some(window) = weak.upgrade() else {
			return;
		};
		let ui = window.global::<Ui>();
		let n = step2.get();
		step2.set(n + 1);
		let result = match n {
			0 | 5 => Ok(()),
			1 => save(&window, &out, "1-library.png"),
			2 => {
				ui.invoke_open_game("SLUS-00001".into());
				Ok(())
			}
			3 => save(&window, &out, "2-detail.png"),
			4 => {
				simulate_build(&bus);
				ui.invoke_navigate(Route::Jobs);
				Ok(())
			}
			6 => save(&window, &out, "3-jobs.png"),
			7 => {
				ui.invoke_navigate(Route::Settings);
				Ok(())
			}
			8 => save(&window, &out, "4-settings.png"),
			_ => {
				let _ = slint::quit_event_loop();
				Ok(())
			}
		};
		if let Err(e) = result {
			*failure2.borrow_mut() = Some(e);
			let _ = slint::quit_event_loop();
		}
	});
	slint::run_event_loop()?;
	controller.shutdown();
	match failure.borrow_mut().take() {
		Some(e) => Err(e.into()),
		None => Ok(()),
	}
}
