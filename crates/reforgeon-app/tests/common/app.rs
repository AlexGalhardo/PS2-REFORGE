//! The real application tree on a real `Core` with the fake engine, driven headless.
#![allow(
	clippy::expect_used,
	clippy::panic,
	dead_code,
	reason = "test helpers fail loudly by design"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use reforgeon_analysis::test_support::ElfBuilder;
use reforgeon_app::backend::{Backend, CoreBackend};
use reforgeon_app::controller::Controller;
use reforgeon_app::ui::{AppWindow, Ui};
use reforgeon_core::{Core, CoreDeps, CoreOptions};
use reforgeon_disc::test_support::IsoBuilder;
use slint::ComponentHandle;

use super::fake_browser::{FakeReader, Manual};
use super::fake_engine::FakeEngine;
use super::faulty_backend::{Faults, Faulty};
use super::{TempDir, settle};

/// A disc image with a valid boot executable; `serial` is a boot file name such as
/// `SLUS_000.01` (game id `SLUS-00001`).
pub fn iso_bytes(serial: &str) -> Vec<u8> {
	IsoBuilder::new()
		.serial(serial)
		.boot_bytes(
			ElfBuilder::new()
				.exec_segment(0x0010_0000, &[0; 32])
				.build(),
		)
		.build()
}

/// The real jobs run on core worker threads, which a loaded machine or a CI runner can slow
/// down a lot; the wait returns as soon as its condition holds, so a long deadline costs
/// nothing when the job is fast and only turns a slow run into a pass instead of a flake.
pub const WAIT_DEADLINE: Duration = Duration::from_secs(60);
const WAIT_POLL: Duration = Duration::from_millis(5);

pub struct App {
	pub dir: TempDir,
	pub window: AppWindow,
	pub ctl: Controller,
	pub engine: Arc<FakeEngine>,
	pub backend: Arc<CoreBackend>,
	/// Faults the window's backend returns on purpose; none unless a test queues one.
	pub faults: Arc<Faults>,
	/// The folders the file browser sees; its reads wait in `browser_jobs` until a test runs them.
	pub browser_reader: Arc<FakeReader>,
	pub browser_jobs: Manual,
}

impl App {
	/// Opens a data directory in a scratch folder; `prepared` says whether the fake engine is
	/// prepared. `reduced` turns reduced motion on.
	pub fn new(prepared: bool, reduced: bool) -> Self {
		Self::custom(prepared, reduced, false, true)
	}

	/// No engine is pinned: the data directory chooses a commit that the built-in pin set does
	/// not hold (the default is the release pin, so an override is needed).
	pub fn unpinned() -> Self {
		Self::custom(false, false, false, false)
	}

	#[allow(
		clippy::fn_params_excessive_bools,
		reason = "four independent switches of a test fixture"
	)]
	pub fn custom(prepared: bool, reduced: bool, offline: bool, with_engine: bool) -> Self {
		super::init();
		let dir = TempDir::new("app");
		let engine = Arc::new(FakeEngine::new(prepared));
		let deps = CoreDeps::default().with_lock_timeout(Duration::from_millis(300));
		let deps = if with_engine {
			deps.with_engine(engine.clone())
		} else {
			deps
		};
		let core = Core::open_with(
			CoreOptions {
				data_dir: dir.path().join("data"),
				offline,
			},
			deps,
		)
		.expect("open");
		if !with_engine {
			core.settings()
				.set("engine.commit", &"0".repeat(40), None)
				.expect("choose a commit that no pin holds");
		}
		let backend = Arc::new(CoreBackend::new(core));
		let window = AppWindow::new().expect("window");
		let faults = Arc::new(Faults::default());
		let ctl = Controller::new(
			&window,
			Arc::new(Faulty::new(backend.clone(), faults.clone())),
			reduced,
		);
		let browser_reader = FakeReader::new();
		let browser_jobs = Manual::default();
		ctl.set_browser(
			browser_reader.clone(),
			Box::new(browser_jobs.clone()),
			Vec::new(),
		);
		window.show().expect("show");
		let app = Self {
			dir,
			window,
			ctl,
			engine,
			backend,
			faults,
			browser_reader,
			browser_jobs,
		};
		app.settle();
		app
	}

	pub fn ui(&self) -> Ui<'_> {
		self.window.global::<Ui>()
	}

	/// Applies pending events and lets Slint run its timers and change handlers.
	pub fn settle(&self) {
		self.ctl.pump();
		settle();
	}

	/// Pumps until `done` holds, giving up after [`WAIT_DEADLINE`].
	pub fn wait(&self, what: &str, done: impl Fn(&Self) -> bool) {
		let started = Instant::now();
		while started.elapsed() < WAIT_DEADLINE {
			self.settle();
			if done(self) {
				return;
			}
			std::thread::sleep(WAIT_POLL);
		}
		panic!("timed out waiting for {what} after {WAIT_DEADLINE:?}");
	}

	/// Writes a synthetic image under `user files/` and returns its path.
	pub fn image(&self, serial: &str, file: &str) -> PathBuf {
		let folder = self.dir.path().join("user files");
		fs::create_dir_all(&folder).expect("user dir");
		let path = folder.join(file);
		fs::write(&path, iso_bytes(serial)).expect("image");
		path
	}

	/// Adds a game through the real core and refreshes the window.
	pub fn add(&self, serial: &str, file: &str) -> PathBuf {
		let path = self.image(serial, file);
		self.backend
			.library_add(&path)
			.expect("submit")
			.wait()
			.expect("added");
		self.ctl.refresh();
		settle();
		path
	}

	pub fn data(&self) -> &Path {
		self.dir.path()
	}
}
