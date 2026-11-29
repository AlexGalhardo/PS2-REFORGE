//! Binds the Slint `Ui` global to the backend. It turns user intent into core calls and core
//! events into view data; it decides nothing about games or jobs (EPIC-008 D-7).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use reforgeon_core::engine::EngineState;
use reforgeon_core::{
	CoreError, ErrorCode, GameId, GameState, HasErrorCode, JobHandle, JobKind, JobState,
	LibraryEntry, RecoveryOutcome, RemoveScope,
};
use serde_json::Value;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::backend::Backend;
use crate::bridge::{Bridge, Msg};
use crate::browser::{Browser, Executor, Mode, Phase, Reader};
use crate::input::action::{Key, KeyStroke};
use crate::input::device::{DeviceKind, DeviceState, PadId, PromptStyle};
use crate::input::dispatch::{dispatch_action, dispatch_stroke};
use crate::input::pad::{Pad, PadEvent, PadInput, PadOutput};
use crate::input::pad_thread::PadThread;
use crate::input::repeat::{Clock, SystemClock};
use crate::ui::{
	self, ActiveDevice, AppWindow, FilterKind, Focus, ImportPhase, Motion, Route, SettingKind, Ui,
};
use crate::view::detail::ladder;
use crate::view::jobs::{Ended, JobView, STAGES, Session};
use crate::view::library::{
	Counts, Filters, GROUPS, Row, SortKey, apply, chunks, columns_for, counts, row_from,
};
use crate::view::settings::{Control, SettingView, rows as setting_rows};
use crate::view::text::{MAX_ERROR, MAX_TITLE, bytes_text, sanitize};

const PUMP_INTERVAL: Duration = Duration::from_millis(50);

fn ss(s: &str) -> SharedString {
	SharedString::from(s)
}

/// A state of the import dialog.
#[derive(Default)]
struct Import {
	phase: ImportPhase,
	pending: Option<String>,
	adding: bool,
	/// The cleaned path of the last check; Add uses only this path.
	checked: Option<String>,
}

#[derive(Default)]
struct State {
	entries: HashMap<String, LibraryEntry>,
	regions: HashMap<String, String>,
	rows: Vec<Row>,
	visible: Vec<Row>,
	filters: Filters,
	sort: SortKey,
	columns: usize,
	session: Session,
	handles: HashMap<String, JobHandle>,
	selected_job: Option<String>,
	current_game: Option<String>,
	settings_game: Option<String>,
	import: Import,
	detail_error: String,
	image_changed: bool,
	closing: bool,
}

struct Models {
	list: Rc<VecModel<ui::GameRow>>,
	tiles: Rc<VecModel<ui::TileRow>>,
	state_filters: Rc<VecModel<ui::FilterRow>>,
	group_filters: Rc<VecModel<ui::FilterRow>>,
	region_filters: Rc<VecModel<ui::FilterRow>>,
	jobs: Rc<VecModel<ui::JobRow>>,
	stages: Rc<VecModel<ui::StageRow>>,
	log: Rc<VecModel<ui::LogLine>>,
	ladder: Rc<VecModel<ui::LadderRow>>,
	identity: Rc<VecModel<ui::Fact>>,
	builds: Rc<VecModel<ui::Fact>>,
	import_facts: Rc<VecModel<ui::Fact>>,
	browser: Rc<VecModel<ui::BrowserRow>>,
	settings: Rc<VecModel<ui::SettingRow>>,
}

impl Models {
	fn new(ui: &Ui<'_>) -> Self {
		fn model<T: Clone + 'static>() -> Rc<VecModel<T>> {
			Rc::new(VecModel::default())
		}
		let m = Self {
			list: model(),
			tiles: model(),
			state_filters: model(),
			group_filters: model(),
			region_filters: model(),
			jobs: model(),
			stages: model(),
			log: model(),
			ladder: model(),
			identity: model(),
			builds: model(),
			import_facts: model(),
			browser: model(),
			settings: model(),
		};
		ui.set_list_rows(ModelRc::from(m.list.clone()));
		ui.set_tile_rows(ModelRc::from(m.tiles.clone()));
		ui.set_state_filters(ModelRc::from(m.state_filters.clone()));
		ui.set_group_filters(ModelRc::from(m.group_filters.clone()));
		ui.set_region_filters(ModelRc::from(m.region_filters.clone()));
		ui.set_jobs(ModelRc::from(m.jobs.clone()));
		ui.set_stages(ModelRc::from(m.stages.clone()));
		ui.set_log(ModelRc::from(m.log.clone()));
		ui.set_ladder(ModelRc::from(m.ladder.clone()));
		ui.set_identity_facts(ModelRc::from(m.identity.clone()));
		ui.set_build_facts(ModelRc::from(m.builds.clone()));
		ui.set_import_facts(ModelRc::from(m.import_facts.clone()));
		ui.set_browser_rows(ModelRc::from(m.browser.clone()));
		ui.set_settings(ModelRc::from(m.settings.clone()));
		m
	}
}

/// The polling thread of a pad and the conversion of what it reports.
struct PadRuntime {
	thread: PadThread,
	input: PadInput<Box<dyn Clock>>,
}

struct Inner {
	backend: Arc<dyn Backend>,
	window: slint::Weak<AppWindow>,
	bridge: RefCell<Option<Bridge>>,
	st: RefCell<State>,
	models: Models,
	closing: Cell<bool>,
	/// The device in use and the controllers present (EPIC-013).
	device: RefCell<DeviceState>,
	/// True while a key is sent on behalf of a pad: it must not count as keyboard use.
	synthetic: Cell<bool>,
	/// `ui.gamepad_navigation`; the core has no such key yet, so this is its default.
	gamepad_navigation: Cell<bool>,
	pad: RefCell<Option<PadRuntime>>,
	/// The file browser opened from the import dialog (EPIC-025 TASK-485).
	browser: RefCell<Browser>,
	/// The version of the browser rows that the window holds.
	browser_rows_seen: Cell<u64>,
	/// The text that the field shows for a chosen path, and the exact path, when they differ.
	chosen_path: RefCell<Option<(String, String)>>,
}

/// Owns the wiring between one window and one backend.
pub struct Controller {
	inner: Rc<Inner>,
	timer: slint::Timer,
	pad_timer: slint::Timer,
}

fn fact(label: &str, value: &str) -> ui::Fact {
	ui::Fact {
		label: ss(label),
		value: ss(value),
	}
}

/// The registered code for an engine that is unknown or not pinned (SDD-000).
const ENGINE_NOT_PINNED: &str = "RF-ENGINE-008";

fn error_text(e: &CoreError) -> (String, String) {
	let code = e.code().unwrap_or("cancelled").to_owned();
	let mut message = e
		.body()
		.map_or_else(|| "the job was cancelled".to_owned(), |b| b.message.clone());
	if let Some(d) = e.detail() {
		message.push_str(" (");
		message.push_str(d);
		message.push(')');
	}
	(code, sanitize(&message, MAX_ERROR))
}

fn to_ui_row(r: &Row) -> ui::GameRow {
	ui::GameRow {
		id: ss(&r.id),
		title: ss(&r.title),
		serial: ss(&r.serial),
		monogram: ss(&r.monogram),
		region: ss(&r.region),
		state: ss(&r.state),
		state_tone: r.state_tone,
		level: i32::from(r.level),
		image_ok: r.image_ok,
		last_played: ss(&r.last_played),
		tint: r.tint,
	}
}

fn to_ui_job(j: &JobView, now: Instant) -> ui::JobRow {
	let percent = j.overall_percent();
	ui::JobRow {
		id: ss(&j.id),
		kind: ss(&j.kind),
		game: ss(j.game.as_deref().unwrap_or("")),
		state: ss(&j.state_word()),
		glyph: ss(j.state_glyph()),
		tone: j.state_tone(),
		#[allow(clippy::cast_possible_truncation, reason = "a ratio in 0 to 1")]
		percent: percent.unwrap_or(0.0) as f32,
		indeterminate: !j.is_terminal() && percent.is_none(),
		message: ss(&j.message),
		elapsed: ss(&j.elapsed_text(now)),
		terminal: j.is_terminal(),
	}
}

fn state_word(s: EngineState) -> &'static str {
	match s {
		EngineState::NotPrepared => "not-prepared",
		EngineState::Partial => "partial",
		EngineState::Prepared => "prepared",
		EngineState::Drifted => "drifted",
	}
}

fn browser_phase(phase: Phase) -> ui::BrowserPhase {
	match phase {
		Phase::Loading => ui::BrowserPhase::Loading,
		Phase::Ready => ui::BrowserPhase::Ready,
		Phase::Empty => ui::BrowserPhase::Empty,
		Phase::Cut => ui::BrowserPhase::Cut,
		Phase::Missing => ui::BrowserPhase::Missing,
		Phase::Unreadable => ui::BrowserPhase::Unreadable,
		Phase::Refused => ui::BrowserPhase::Refused,
		Phase::Changed => ui::BrowserPhase::Changed,
		Phase::NoText => ui::BrowserPhase::NoText,
	}
}

fn clean_path(raw: &str) -> String {
	raw.trim().trim_matches('"').trim().to_owned()
}

impl Controller {
	/// Wires `window` to `backend`, reads the library and starts listening for job events.
	/// The caller drives [`Controller::pump`] (the application with [`Controller::start_timer`]).
	#[must_use]
	pub fn new(window: &AppWindow, backend: Arc<dyn Backend>, reduced_motion: bool) -> Self {
		let ui = window.global::<Ui>();
		window.global::<Motion>().set_reduced(reduced_motion);
		ui.set_app_version(ss(env!("CARGO_PKG_VERSION")));
		let models = Models::new(&ui);
		let bridge = Bridge::start(backend.subscribe(), {
			let backend = Arc::clone(&backend);
			move || backend.subscribe()
		});
		let inner = Rc::new(Inner {
			backend,
			window: window.as_weak(),
			bridge: RefCell::new(Some(bridge)),
			st: RefCell::new(State {
				columns: 4,
				..State::default()
			}),
			models,
			closing: Cell::new(false),
			device: RefCell::new(DeviceState::default()),
			synthetic: Cell::new(false),
			gamepad_navigation: Cell::new(true),
			pad: RefCell::new(None),
			browser: RefCell::new(Browser::real()),
			browser_rows_seen: Cell::new(u64::MAX),
			chosen_path: RefCell::new(None),
		});
		inner.wire(window);
		inner.startup();
		Self {
			inner,
			timer: slint::Timer::default(),
			pad_timer: slint::Timer::default(),
		}
	}

	/// Applies what the bridge delivered since the last call; the application calls it from a timer.
	pub fn pump(&self) {
		self.inner.pump_pad();
		self.inner.pump();
	}

	/// Replaces what the file browser reads and where its reads run (a test passes a fake).
	pub fn set_browser(
		&self,
		reader: Arc<dyn Reader>,
		executor: Box<dyn Executor>,
		places: Vec<std::path::PathBuf>,
	) {
		*self.inner.browser.borrow_mut() = Browser::new(reader, executor, places);
	}

	/// Reads the library, the jobs and the engine again (what a screen does when it becomes visible).
	pub fn refresh(&self) {
		self.inner.refresh_library();
		self.inner.refresh_jobs();
		self.inner.refresh_engine();
	}

	/// Starts the repeating timer that calls [`Controller::pump`].
	pub fn start_timer(&self) {
		let inner = Rc::clone(&self.inner);
		self.timer
			.start(slint::TimerMode::Repeated, PUMP_INTERVAL, move || {
				inner.pump();
			});
	}

	/// Sets the style of the button prompts (`ui.prompts`). The core has no such key yet, so
	/// this is the seam: the default is `generic`, and a stored value is read at start when the
	/// registry has the key.
	pub fn set_prompt_style(&self, style: PromptStyle) {
		self.inner.device.borrow_mut().set_style(style);
		self.inner.refresh_prompts();
	}

	/// Turns launcher navigation with a pad on or off (`ui.gamepad_navigation`, default on).
	pub fn set_gamepad_navigation(&self, on: bool) {
		self.inner.gamepad_navigation.set(on);
	}

	/// The device that produced the last input.
	#[must_use]
	pub fn last_device(&self) -> DeviceKind {
		self.inner.device.borrow().last()
	}

	/// A controller appeared. It does not change the device in use and never moves the focus.
	pub fn pad_connected(&self, id: PadId, reported_name: &str) {
		self.inner.device.borrow_mut().connected(id, reported_name);
		self.inner.refresh_prompts();
	}

	/// A controller was used: the prompts switch to the pad.
	pub fn pad_used(&self, id: PadId) {
		self.inner.device.borrow_mut().pad_used(id);
		self.inner.refresh_prompts();
	}

	/// A controller went away; if it was the one in use the prompts return to the keyboard.
	pub fn pad_disconnected(&self, id: PadId) {
		self.inner.device.borrow_mut().disconnected(id);
		self.inner.refresh_prompts();
	}

	/// Starts reading `pad` in a polling thread (EPIC-013 D-16). Its events become actions
	/// only while the window is active and no game runs (D-6). Replaces a pad attached before.
	pub fn attach_pad(&self, pad: Box<dyn Pad + Send>) {
		self.attach_pad_with_clock(pad, Box::new(SystemClock::new()));
	}

	/// Like [`Controller::attach_pad`] with the clock of the key repeat injected, for tests.
	pub fn attach_pad_with_clock(&self, pad: Box<dyn Pad + Send>, clock: Box<dyn Clock>) {
		*self.inner.pad.borrow_mut() = Some(PadRuntime {
			thread: PadThread::start(pad),
			input: PadInput::new(clock),
		});
		let inner = Rc::clone(&self.inner);
		self.pad_timer.start(
			slint::TimerMode::Repeated,
			Duration::from_millis(16),
			move || inner.pump_pad(),
		);
	}

	/// True while the pad polling thread runs.
	#[must_use]
	pub fn pad_running(&self) -> bool {
		self.inner
			.pad
			.borrow()
			.as_ref()
			.is_some_and(|p| p.thread.is_running())
	}

	/// How many polls of the pad have finished (see `PadThread::polls`).
	#[must_use]
	pub fn pad_polls(&self) -> usize {
		self.inner
			.pad
			.borrow()
			.as_ref()
			.map_or(0, |p| p.thread.polls())
	}

	/// A flag that turns false when the pad thread has ended.
	#[must_use]
	pub fn pad_alive_flag(&self) -> Option<std::sync::Arc<std::sync::atomic::AtomicBool>> {
		self.inner
			.pad
			.borrow()
			.as_ref()
			.map(|p| p.thread.alive_flag())
	}

	/// True while the launcher would act on a pad: navigation is on, the window is the active
	/// window and no game runs.
	#[must_use]
	pub fn pad_navigation_active(&self) -> bool {
		self.inner.pad_allowed()
	}

	/// True while the event pump thread is alive.
	#[must_use]
	pub fn bridge_running(&self) -> bool {
		self.inner
			.bridge
			.borrow()
			.as_ref()
			.is_some_and(Bridge::is_running)
	}

	/// Jobs of this session that have not ended.
	#[must_use]
	pub fn running_jobs(&self) -> usize {
		self.inner.st.borrow().session.running().len()
	}

	/// Stops the pump and drops the subscription (also done on drop).
	pub fn shutdown(&self) {
		if let Some(mut p) = self.inner.pad.borrow_mut().take() {
			p.thread.shutdown();
		}
		if let Some(mut b) = self.inner.bridge.borrow_mut().take() {
			b.shutdown();
		}
	}
}

impl Drop for Controller {
	fn drop(&mut self) {
		self.shutdown();
	}
}

impl Inner {
	fn ui(&self) -> Option<AppWindow> {
		self.window.upgrade()
	}

	fn with_ui<R>(&self, f: impl FnOnce(&Ui<'_>) -> R) -> Option<R> {
		let w = self.ui()?;
		let g = w.global::<Ui>();
		Some(f(&g))
	}

	fn notice(&self, title: &str, message: &str, danger: bool) {
		self.with_ui(|ui| {
			ui.set_notice_title(ss(title));
			ui.set_notice_message(ss(message));
			ui.set_notice_danger(danger);
		});
	}

	fn notice_error(&self, e: &CoreError) {
		let (code, message) = error_text(e);
		self.notice(&code, &message, true);
	}

	/// The launcher acts on a pad only while navigation is on, its own window is the active
	/// window and no game runs, so a controller used for the game cannot drive the launcher.
	fn pad_allowed(&self) -> bool {
		self.gamepad_navigation.get()
			&& self
				.with_window(|w| w.global::<Focus>().get_window_active())
				.unwrap_or(false)
			&& !self
				.st
				.borrow()
				.session
				.running()
				.iter()
				.any(|j| j.kind == "run")
	}

	fn apply_pad_outputs(&self, outputs: Vec<PadOutput>) {
		for output in outputs {
			match output {
				PadOutput::Action(action) => {
					self.synthetic.set(true);
					self.with_window(|w| {
						w.global::<ActiveDevice>().set_from_pad(true);
						dispatch_action(w.window(), action);
						w.global::<ActiveDevice>().set_from_pad(false);
					});
					self.synthetic.set(false);
				}
				PadOutput::Used(id) => {
					self.device.borrow_mut().pad_used(id);
					self.refresh_prompts();
				}
				PadOutput::Connected(id, name) => {
					self.device.borrow_mut().connected(id, &name);
					self.refresh_prompts();
				}
				PadOutput::Disconnected(id) => {
					self.device.borrow_mut().disconnected(id);
					self.refresh_prompts();
				}
			}
		}
	}

	/// Reads what the pad thread queued and applies it.
	fn pump_pad(&self) {
		let allowed = self.pad_allowed();
		let outputs = {
			let mut guard = self.pad.borrow_mut();
			let Some(rt) = guard.as_mut() else {
				return;
			};
			let mut outputs = Vec::new();
			for event in rt.thread.drain() {
				// The list of controllers is kept up to date whatever the window does; the
				// rest is dropped while the launcher must not react.
				let list_change = matches!(
					event,
					PadEvent::Connected { .. } | PadEvent::Disconnected { .. }
				);
				if allowed || list_change {
					outputs.extend(rt.input.handle(&event));
				} else {
					rt.input.reset();
				}
			}
			if allowed {
				outputs.extend(rt.input.tick());
			}
			outputs
		};
		self.apply_pad_outputs(outputs);
	}

	/// An arrow key that nothing consumed moves the focus like Tab does. It is sent one tick
	/// later so the key handler that asked for it has returned.
	fn traverse(self: &Rc<Self>, forward: bool) {
		let from_pad = self.synthetic.get();
		let me = Rc::downgrade(self);
		slint::Timer::single_shot(Duration::ZERO, move || {
			let Some(me) = me.upgrade() else {
				return;
			};
			let stroke = KeyStroke::plain(if forward { Key::Tab } else { Key::Backtab });
			me.synthetic.set(from_pad);
			me.with_window(|w| dispatch_stroke(w.window(), stroke));
			me.synthetic.set(false);
		});
	}

	fn refresh_prompts(&self) {
		let (kind, prompts, note) = {
			let d = self.device.borrow();
			(d.last(), d.prompts(), d.note())
		};
		self.with_window(|w| {
			let g = w.global::<ActiveDevice>();
			g.set_kind(match kind {
				DeviceKind::Keyboard => ui::DeviceKind::Keyboard,
				DeviceKind::Gamepad => ui::DeviceKind::Gamepad,
			});
			g.set_name(ss(kind.name()));
			g.set_note(ss(note));
			g.set_prompts(ModelRc::new(VecModel::from(
				prompts
					.iter()
					.map(|p| ui::Prompt {
						control: ss(&p.control),
						text: ss(&p.text),
					})
					.collect::<Vec<_>>(),
			)));
		});
	}

	fn with_window<R>(&self, f: impl FnOnce(&AppWindow) -> R) -> Option<R> {
		self.ui().map(|w| f(&w))
	}

	/// A key reached the window: the keyboard is the device in use, unless the key was sent
	/// for a pad.
	fn key_used(&self) {
		if self.synthetic.get() {
			return;
		}
		// The operating system delivers keys to the active window only: a real key heals a
		// "window inactive" guess that a text field could not confirm.
		self.with_window(|w| w.global::<Focus>().set_window_active(true));
		let changed = self.device.borrow().last() != DeviceKind::Keyboard;
		self.device.borrow_mut().key_used();
		if changed {
			self.refresh_prompts();
		}
	}

	/// Reads the settings the core may not have yet: a stored value wins, else the default.
	fn read_input_settings(&self) {
		let list = self.backend.settings_list(None).unwrap_or_default();
		let get = |key: &str| list.iter().find(|r| r.key == key).map(|r| r.value.clone());
		if let Some(style) = get("ui.prompts").and_then(|v| v.as_str().and_then(PromptStyle::parse))
		{
			self.device.borrow_mut().set_style(style);
		}
		if let Some(on) = get("ui.gamepad_navigation").and_then(|v| v.as_bool()) {
			self.gamepad_navigation.set(on);
		}
	}

	fn startup(&self) {
		self.read_input_settings();
		self.refresh_prompts();
		let report = self.backend.open_report();
		{
			let mut st = self.st.borrow_mut();
			for j in &report.interrupted_jobs {
				st.session.register_interrupted(&j.job_id.to_string());
			}
		}
		let mut banner = String::new();
		if let Some(e) = &report.index_error {
			let (code, message) = error_text(e);
			banner = format!("{code} {message}");
		} else {
			match &report.index {
				RecoveryOutcome::NotNeeded => {}
				RecoveryOutcome::RestoredFromBackup => {
					"The library index was damaged and the previous copy was restored."
						.clone_into(&mut banner);
				}
				RecoveryOutcome::Rebuilt { entries, skipped } => {
					banner = format!(
						"The library index was rebuilt from {entries} games ({skipped} skipped). Add each image again so it can be found."
					);
				}
			}
		}
		let theme = self
			.backend
			.settings_list(None)
			.ok()
			.and_then(|l| {
				l.into_iter()
					.find(|r| r.key == "ui.theme")
					.map(|r| crate::view::settings::display(&r.value))
			})
			.unwrap_or_else(|| "system".to_owned());
		self.with_ui(|ui| {
			ui.set_banner(ss(&banner));
			ui.set_theme_name(ss(&theme));
		});
		self.refresh_library();
		self.refresh_engine();
		self.refresh_jobs();
		self.refresh_status();
	}

	// ---- library -------------------------------------------------------------------------

	fn refresh_library(&self) {
		let list = match self.backend.library_list() {
			Ok(l) => l,
			Err(e) => {
				self.notice_error(&e);
				return;
			}
		};
		let mut st = self.st.borrow_mut();
		let mut rows = Vec::with_capacity(list.len());
		let mut entries = HashMap::new();
		for e in list {
			if !st.regions.contains_key(&e.game_id)
				&& let Ok(id) = GameId::new(&e.game_id)
				&& let Some(identity) = self.backend.identity(&id)
			{
				st.regions.insert(e.game_id.clone(), identity.region);
			}
			let region = st.regions.get(&e.game_id).cloned();
			rows.push(row_from(
				&e,
				region.as_deref(),
				self.backend.image_present(&e),
			));
			entries.insert(e.game_id.clone(), e);
		}
		st.rows = rows;
		st.entries = entries;
		drop(st);
		self.update_library_models();
		self.refresh_detail();
	}

	fn update_library_models(&self) {
		let mut st = self.st.borrow_mut();
		let visible = apply(&st.rows, &st.filters, st.sort);
		let c: Counts = counts(&st.rows);
		let columns = st.columns.max(1);
		let list: Vec<ui::GameRow> = visible.iter().map(to_ui_row).collect();
		let tiles: Vec<ui::TileRow> = chunks(list.len(), columns)
			.into_iter()
			.map(|r| ui::TileRow {
				first_index: i32::try_from(r.start).unwrap_or(0),
				tiles: ModelRc::new(VecModel::from(list[r].to_vec())),
			})
			.collect();
		let filter = |key: &str, text: &str, n: usize, selected: bool| ui::FilterRow {
			key: ss(key),
			text: ss(text),
			count: ss(&n.to_string()),
			selected,
		};
		let states: Vec<ui::FilterRow> = GameState::ALL
			.iter()
			.map(|s| s.as_str())
			.filter_map(|s| {
				let n = c.by_state.get(s).copied().unwrap_or(0);
				let selected = st.filters.state.as_deref() == Some(s);
				(n > 0 || selected).then(|| filter(s, s, n, selected))
			})
			.collect();
		let groups: Vec<ui::FilterRow> = GROUPS
			.iter()
			.enumerate()
			.filter_map(|(i, g)| {
				let n = c.by_group[i];
				let selected = st.filters.group == Some(i);
				(n > 0 || selected).then(|| filter(&i.to_string(), g, n, selected))
			})
			.collect();
		let regions: Vec<ui::FilterRow> = c
			.by_region
			.iter()
			.map(|(r, n)| filter(r, r, *n, st.filters.region.as_deref() == Some(r)))
			.collect();
		let describe = st.filters.describe();
		let sort_label = format!("Sort: {}", st.sort.label());
		let total = i32::try_from(c.total).unwrap_or(i32::MAX);
		let shown = i32::try_from(visible.len()).unwrap_or(i32::MAX);
		st.visible = visible;
		drop(st);
		self.models.list.set_vec(list);
		self.models.tiles.set_vec(tiles);
		self.models.state_filters.set_vec(states);
		self.models.group_filters.set_vec(groups);
		self.models.region_filters.set_vec(regions);
		self.with_ui(|ui| {
			ui.set_total_count(total);
			ui.set_visible_count(shown);
			ui.set_filters_text(ss(&format!("Filters that apply: {describe}")));
			ui.set_sort_label(ss(&sort_label));
			ui.set_columns(i32::try_from(columns).unwrap_or(1));
			if ui.get_cursor() >= shown {
				ui.set_cursor((shown - 1).max(0));
			}
		});
	}

	fn pick_filter(&self, kind: FilterKind, key: &str) {
		{
			let mut st = self.st.borrow_mut();
			match kind {
				FilterKind::State => {
					let next = (st.filters.state.as_deref() != Some(key)).then(|| key.to_owned());
					st.filters.state = next;
				}
				FilterKind::Group => {
					let want = key.parse::<usize>().ok();
					st.filters.group = if st.filters.group == want { None } else { want };
				}
				FilterKind::Region => {
					let next = (st.filters.region.as_deref() != Some(key)).then(|| key.to_owned());
					st.filters.region = next;
				}
			}
		}
		self.update_library_models();
	}

	// ---- detail --------------------------------------------------------------------------

	fn running_for(&self, game: &str) -> Vec<JobView> {
		self.st
			.borrow()
			.session
			.running()
			.into_iter()
			.filter(|j| j.game.as_deref() == Some(game))
			.cloned()
			.collect()
	}

	#[allow(
		clippy::too_many_lines,
		reason = "one pass that fills every detail property"
	)]
	fn refresh_detail(&self) {
		let Some(id) = self.st.borrow().current_game.clone() else {
			return;
		};
		let Ok(game_id) = GameId::new(&id) else {
			return;
		};
		let entry = match self.backend.library_get(&game_id) {
			Ok(entry) => entry,
			Err(e) if e.code() == Some(ErrorCode::LIB_NOT_FOUND.as_str()) => {
				// The game is gone (removed elsewhere): leave the detail view, and say why.
				self.st.borrow_mut().current_game = None;
				self.with_ui(|ui| {
					if ui.get_route() == Route::Detail {
						ui.set_route(Route::Library);
					}
				});
				self.notice(
					"The game is not in the library",
					"It was removed elsewhere, so there is nothing to open.",
					false,
				);
				return;
			}
			Err(e) => {
				// The read failed (for example the index file was replaced while it was read):
				// that says nothing about the game (BUG-014). The user keeps their place and
				// sees the failure; the next good read of the entry clears it.
				self.show_unreadable(&id, &e);
				return;
			}
		};
		let region = self.st.borrow().regions.get(&id).cloned();
		let image_ok = self.backend.image_present(&entry);
		let row = row_from(&entry, region.as_deref(), image_ok);
		let running = self.running_for(&id);
		let busy = !running.is_empty();
		let has_build = entry.latest_build_id.is_some() && entry.state != GameState::BuildFailed;
		let (image_changed, detail_error) = {
			let st = self.st.borrow();
			(st.image_changed, st.detail_error.clone())
		};
		let problem = if !image_ok {
			"The disc image cannot be found at the recorded path. It was moved, renamed or its drive is not connected. Add the image again from its new path; the same game and hash are kept."
		} else if image_changed {
			"The disc image changed since it was added. The core refuses to build or run a different image. Add the image again to check it."
		} else {
			""
		};
		let play_reason = if busy {
			"A job is running for this game."
		} else if !image_ok {
			"Play needs the disc image: add it again first."
		} else if !has_build {
			"Play needs a successful build. Build the game first."
		} else {
			""
		};
		let manifest = self.backend.last_build(&entry);
		let identity = self.backend.identity(&game_id);
		let mut builds = Vec::new();
		match &manifest {
			Some(m) => {
				builds.push(fact("Build", &sanitize(&m.build_id, 40)));
				builds.push(fact("Outcome", &sanitize(&m.outcome, 40)));
				builds.push(fact("Started", &sanitize(&m.started_at, 40)));
				builds.push(fact("Duration", &crate::view::text::elapsed(m.duration_ms)));
				let ok = m.stages.iter().filter(|s| s.status == "ok").count();
				builds.push(fact("Stages ok", &format!("{ok} of {}", m.stages.len())));
				builds.push(fact("Engine", &sanitize(&m.engine.commit, 12)));
				builds.push(fact("Fallback", &sanitize(&m.fallback_kind, 40)));
				if let Some(code) = &m.error_code {
					builds.push(fact("Error", &sanitize(code, 32)));
				}
			}
			None => builds.push(fact("Build", "none yet")),
		}
		let mut facts = Vec::new();
		if let Some(i) = &identity {
			facts.push(fact("Format", &sanitize(&i.image.format, 16)));
			facts.push(fact("Size", &bytes_text(i.image.size_bytes)));
			facts.push(fact("Media", &sanitize(&i.media, 16)));
			facts.push(fact(
				"Boot executable",
				&sanitize(&i.boot_executable.name, MAX_TITLE),
			));
			facts.push(fact("Region", &sanitize(&i.region, 16)));
			facts.push(fact(
				"Image hash",
				&i.image.sha256.chars().take(16).collect::<String>(),
			));
		}
		facts.push(fact("Added", &sanitize(&entry.added_at, 40)));
		let steps: Vec<ui::LadderRow> = ladder(row.level)
			.into_iter()
			.map(|s| ui::LadderRow {
				level: i32::from(s.level),
				reached: s.reached,
				next: s.next,
				source: ss(s.source),
				requirement: ss(s.requirement),
			})
			.collect();
		self.models.ladder.set_vec(steps);
		self.models.identity.set_vec(facts);
		self.models.builds.set_vec(builds);
		let can_stop = running.iter().any(|j| j.kind == "run");
		self.with_ui(|ui| {
			ui.set_game(to_ui_row(&row));
			ui.set_build_label(ss(if entry.latest_build_id.is_some() {
				"Build again"
			} else {
				"Build"
			}));
			ui.set_can_build(!busy && image_ok);
			ui.set_can_analyze(!busy && image_ok);
			ui.set_can_play(!busy && image_ok && has_build);
			ui.set_can_stop(can_stop);
			ui.set_play_reason(ss(play_reason));
			ui.set_image_problem(ss(problem));
			ui.set_detail_error(ss(&detail_error));
		});
	}

	/// The detail view when the read of the game's entry failed. It names the game it was asked
	/// for, never the one seen before; every action that needs the entry is off, because it
	/// would act on data that could not be read; and the failure is shown under any error of a
	/// job that is already in the line. The error shows its code and message and never its
	/// detail, which could name a path.
	fn show_unreadable(&self, id: &str, e: &CoreError) {
		let code = e.code().unwrap_or("RF");
		let message = e.body().map_or("", |b| b.message.as_str());
		let read_error = sanitize(&format!("{code} {message}"), MAX_ERROR);
		let job_error = self.st.borrow().detail_error.clone();
		let shown = if job_error.is_empty() {
			read_error
		} else {
			format!(
				"{job_error}
{read_error}"
			)
		};
		let can_stop = self.running_for(id).iter().any(|j| j.kind == "run");
		self.with_ui(|ui| {
			if ui.get_game().id != id {
				// Another game was shown: nothing of it may stay.
				let title = sanitize(id, MAX_TITLE);
				ui.set_game(ui::GameRow {
					id: ss(id),
					title: ss(&title),
					serial: ss(&title),
					monogram: ss("?"),
					region: ss(""),
					state: ss(""),
					state_tone: 0,
					level: 0,
					image_ok: true,
					last_played: ss(""),
					tint: 0.0,
				});
				ui.set_build_label(ss("Build"));
				ui.set_image_problem(ss(""));
				self.models.ladder.set_vec(Vec::new());
				self.models.identity.set_vec(Vec::new());
				self.models.builds.set_vec(Vec::new());
			}
			ui.set_can_build(false);
			ui.set_can_analyze(false);
			ui.set_can_play(false);
			ui.set_can_stop(can_stop);
			ui.set_play_reason(ss(
				"The game could not be read just now, so its actions are off.",
			));
			ui.set_detail_error(ss(&shown));
		});
	}

	fn open_game(&self, id: &str) {
		{
			let mut st = self.st.borrow_mut();
			st.current_game = Some(id.to_owned());
			st.detail_error.clear();
			st.image_changed = false;
		}
		self.refresh_detail();
		if self.st.borrow().current_game.is_none() {
			// The game is not in the library: the notice says so, and there is no view to open.
			return;
		}
		self.with_ui(|ui| {
			ui.set_detail_tab(0);
			ui.set_route(Route::Detail);
			// A screen that already exists asks again for its initial focus.
			ui.set_focus_content(ui.get_focus_content() + 1);
		});
	}

	// ---- jobs ----------------------------------------------------------------------------

	fn track(&self, handle: JobHandle, kind: JobKind, game: Option<&str>, select: bool) -> String {
		let id = handle.id().to_string();
		{
			let mut st = self.st.borrow_mut();
			st.session.register(&id, kind, game);
			st.handles.insert(id.clone(), handle);
			if select {
				st.selected_job = Some(id.clone());
			}
		}
		self.refresh_jobs();
		id
	}

	fn start_game_job(&self, kind: JobKind) {
		let Some(id) = self.st.borrow().current_game.clone() else {
			return;
		};
		let Ok(game_id) = GameId::new(&id) else {
			return;
		};
		self.st.borrow_mut().detail_error.clear();
		let started = match kind {
			JobKind::Build => self.backend.build(&game_id),
			JobKind::Analyze => self.backend.analyze(&game_id),
			_ => self.backend.run(&game_id),
		};
		match started {
			Ok(handle) => {
				self.track(handle, kind, Some(&id), true);
			}
			Err(e) => {
				let (code, message) = error_text(&e);
				self.st.borrow_mut().detail_error = format!("{code} {message}");
			}
		}
		self.refresh_detail();
	}

	fn cancel_job(&self, id: &str) {
		let mut st = self.st.borrow_mut();
		let result = st.handles.get(id).map(JobHandle::cancel);
		if let Some(j) = st.session.get_mut(id) {
			j.cancel_requested = true;
		}
		drop(st);
		if let Some(Err(e)) = result {
			self.notice_error(&e);
		}
		self.refresh_jobs();
	}

	fn stop_game(&self) {
		let Some(id) = self.st.borrow().current_game.clone() else {
			return;
		};
		let runs: Vec<String> = self
			.running_for(&id)
			.into_iter()
			.filter(|j| j.kind == "run")
			.map(|j| j.id)
			.collect();
		for r in runs {
			self.cancel_job(&r);
		}
	}

	fn refresh_jobs(&self) {
		let now = Instant::now();
		let (rows, selected, running, tray) = {
			let mut st = self.st.borrow_mut();
			if st.selected_job.is_none() {
				st.selected_job = st.session.jobs().first().map(|j| j.id.clone());
			}
			let rows: Vec<ui::JobRow> = st
				.session
				.jobs()
				.iter()
				.map(|j| to_ui_job(j, now))
				.collect();
			let selected = st.selected_job.clone();
			let running = st.session.running();
			let tray = running.first().map(|j| {
				(
					format!(
						"{} {}: {}",
						j.kind,
						j.game.as_deref().unwrap_or(""),
						if j.message.is_empty() {
							"working"
						} else {
							j.message.as_str()
						}
					),
					j.overall_percent(),
					running.len(),
				)
			});
			(rows, selected, running.len(), tray)
		};
		let selected_index = selected
			.as_ref()
			.and_then(|s| rows.iter().position(|r| r.id.as_str() == s))
			.and_then(|i| i32::try_from(i).ok())
			.unwrap_or(-1);
		self.models.jobs.set_vec(rows);
		self.with_ui(|ui| {
			ui.set_running_jobs(i32::try_from(running).unwrap_or(0));
			ui.set_selected_index(selected_index);
			ui.set_selected_job(ss(selected.as_deref().unwrap_or("")));
			if let Some((text, percent, n)) = &tray {
				let more = if *n > 1 {
					format!(" (+{} more)", n - 1)
				} else {
					String::new()
				};
				ui.set_tray_text(ss(&format!("{text}{more}")));
				ui.set_tray_busy(true);
				#[allow(clippy::cast_possible_truncation, reason = "a ratio in 0 to 1")]
				ui.set_tray_percent(percent.map_or(-1.0, |p| p as f32));
			} else {
				ui.set_tray_text(ss("No job is running"));
				ui.set_tray_busy(false);
				ui.set_tray_percent(0.0);
			}
		});
		self.refresh_selected_job();
	}

	fn refresh_selected_job(&self) {
		let now = Instant::now();
		let st = self.st.borrow();
		let job = st
			.selected_job
			.as_deref()
			.and_then(|id| st.session.get(id))
			.cloned();
		drop(st);
		let Some(j) = job else {
			self.models.stages.set_vec(Vec::new());
			self.models.log.set_vec(Vec::new());
			self.with_ui(|ui| {
				ui.set_has_job(false);
				ui.set_job_error_code(ss(""));
			});
			return;
		};
		let stages: Vec<ui::StageRow> = j
			.stages
			.iter()
			.enumerate()
			.map(|(i, (s, d))| ui::StageRow {
				number: i32::try_from(i + 1).unwrap_or(0),
				name: ss(STAGES[i]),
				status: ss(s.word()),
				glyph: ss(s.glyph()),
				tone: s.tone(),
				duration: ss(&d.map_or_else(String::new, |ms| format!("{ms} ms"))),
			})
			.collect();
		let log: Vec<ui::LogLine> = j
			.log
			.iter()
			.map(|(l, t)| ui::LogLine {
				text: ss(t),
				level: i32::from(l),
			})
			.collect();
		let log_text = j
			.log
			.iter()
			.map(|(_, t)| t.to_string())
			.collect::<Vec<_>>()
			.join(
				"
",
			);
		self.models.stages.set_vec(stages);
		self.models.log.set_vec(log);
		self.with_ui(|ui| ui.set_log_text(ss(&log_text)));
		let row = to_ui_job(&j, now);
		self.with_ui(|ui| {
			ui.set_has_job(true);
			ui.set_job(row);
			ui.set_job_is_build(j.kind == "build");
			match &j.failure {
				Some(f) => {
					ui.set_job_error_code(ss(&f.code));
					ui.set_job_error_message(ss(&f.message));
					ui.set_job_error_hint(ss(&format!(
						"{}{}",
						f.meaning,
						f.exit_code
							.map_or_else(String::new, |c| format!(" (exit code {c})"))
					)));
				}
				None => ui.set_job_error_code(ss("")),
			}
		});
	}

	fn pump(&self) {
		self.poll_browser();
		let msgs = self.bridge.borrow().as_ref().map_or_default(Bridge::drain);
		let now = Instant::now();
		let mut ended: Vec<Ended> = Vec::new();
		let mut reread = false;
		let touched = !msgs.is_empty();
		for m in msgs {
			match m {
				Msg::Lagged => reread = true,
				Msg::Event(e) => {
					if matches!(e.body, reforgeon_core::EventBody::JobStarted { .. }) {
						reread = true;
					}
					let done = self.st.borrow_mut().session.apply(&e, now);
					if let Some(d) = done {
						ended.push(d);
					}
				}
			}
		}
		for e in &ended {
			self.on_ended(e);
		}
		if reread || !ended.is_empty() {
			self.refresh_library();
		}
		if touched || self.st.borrow().session.running().iter().any(|_| true) {
			self.refresh_jobs();
		}
		if self.closing.get() && self.st.borrow().session.running().is_empty() {
			self.closing.set(false);
			if let Some(w) = self.ui() {
				// The window was kept open while jobs ended; every job has now ended.
				let _ = w.hide();
			}
		}
	}

	fn on_ended(&self, e: &Ended) {
		self.st.borrow_mut().handles.remove(&e.job_id);
		let job = self.st.borrow().session.get(&e.job_id).cloned();
		let Some(job) = job else {
			return;
		};
		let pending = self.st.borrow().import.pending.clone();
		if pending.as_deref() == Some(e.job_id.as_str()) {
			self.finish_import(&job);
			return;
		}
		if let Some(f) = &job.failure {
			let current = self.st.borrow().current_game.clone();
			if job.game.is_some() && job.game == current {
				self.st.borrow_mut().detail_error = format!("{} {}", f.code, f.message);
				if f.code == "RF-LIB-007" {
					self.st.borrow_mut().image_changed = true;
				}
			}
			self.notice(&f.code, &f.message, true);
		} else if e.state == JobState::Succeeded && job.kind == "scan" {
			self.notice("Scan finished", "The library folders were scanned.", false);
		} else if job.kind == "run"
			&& e.state == JobState::Succeeded
			&& let Some(code) = job.exit_status
		{
			self.notice("The game closed", &format!("Exit status {code}."), false);
		}
		self.refresh_detail();
	}

	// ---- import --------------------------------------------------------------------------

	fn set_import(&self, phase: ImportPhase, message: &str, code: &str, facts: Vec<ui::Fact>) {
		self.st.borrow_mut().import.phase = phase;
		self.models.import_facts.set_vec(facts);
		self.with_ui(|ui| {
			ui.set_import_phase(phase);
			ui.set_import_message(ss(message));
			ui.set_import_code(ss(code));
		});
	}

	fn open_import(&self, path: &str, for_serial: Option<String>) {
		self.st.borrow_mut().import = Import::default();
		let message =
			for_serial.map_or_else(String::new, |s| format!("Adding the image again for {s}."));
		self.set_import(ImportPhase::Idle, &message, "", Vec::new());
		self.with_ui(|ui| {
			ui.set_import_path(ss(path));
			ui.set_import_open(true);
		});
	}

	/// The path that the text of the field stands for: the exact path of the chosen file while
	/// the field shows its safe text, or else the text itself.
	fn import_target(&self, field: &str) -> String {
		let typed = clean_path(field);
		match &*self.chosen_path.borrow() {
			Some((shown, exact)) if *shown == typed => exact.clone(),
			_ => typed,
		}
	}

	fn import_check(&self, raw: &str) {
		let path = self.import_target(raw);
		if path.is_empty() || self.st.borrow().import.pending.is_some() {
			return;
		}
		match self.backend.identify(Path::new(&path)) {
			Ok(h) => {
				let id = self.track(h, JobKind::Identify, None, false);
				{
					let mut st = self.st.borrow_mut();
					st.import.pending = Some(id);
					st.import.adding = false;
					st.import.checked = Some(path.clone());
				}
				self.set_import(ImportPhase::Checking, "", "", Vec::new());
			}
			Err(e) => {
				let (code, message) = error_text(&e);
				self.set_import(ImportPhase::Error, &message, &code, Vec::new());
			}
		}
	}

	fn import_add(&self) {
		let field = self
			.with_ui(|ui| ui.get_import_path().to_string())
			.unwrap_or_default();
		let path = self.import_target(&field);
		if self.st.borrow().import.phase != ImportPhase::Ready
			|| self.st.borrow().import.pending.is_some()
		{
			return;
		}
		// The field stays editable after a check: a changed path is checked first, so the facts
		// on screen always describe the image that is added.
		if self.st.borrow().import.checked.as_deref() != Some(path.as_str()) {
			self.import_check(&field);
			return;
		}
		match self.backend.library_add(Path::new(&path)) {
			Ok(h) => {
				let id = self.track(h, JobKind::Identify, None, false);
				{
					let mut st = self.st.borrow_mut();
					st.import.pending = Some(id);
					st.import.adding = true;
				}
				self.set_import(ImportPhase::Adding, "", "", Vec::new());
			}
			Err(e) => {
				let (code, message) = error_text(&e);
				self.set_import(ImportPhase::Error, &message, &code, Vec::new());
			}
		}
	}

	fn finish_import(&self, job: &JobView) {
		let adding = {
			let mut st = self.st.borrow_mut();
			st.import.pending = None;
			st.import.adding
		};
		match job.state {
			JobState::Succeeded => {
				let result = job.result.clone().unwrap_or(Value::Null);
				if adding {
					let outcome = result["outcome"].as_str().unwrap_or("added");
					let serial = result["entry"]["game_id"].as_str().unwrap_or("");
					let words = if outcome == "relocated" {
						format!("{serial} was already in the library; its image path was updated.")
					} else {
						format!("{serial} was added to the library as imported.")
					};
					let facts = vec![
						fact("Serial", &sanitize(serial, 32)),
						fact("Outcome", outcome),
					];
					self.set_import(ImportPhase::Done, &words, "", facts);
					self.refresh_library();
				} else {
					let facts = identity_facts(&result);
					self.set_import(
						ImportPhase::Ready,
						"The image was read. Add it to the library.",
						"",
						facts,
					);
				}
			}
			JobState::Cancelled => self.set_import(ImportPhase::Idle, "Cancelled.", "", Vec::new()),
			_ => {
				let (code, message) = job.failure.as_ref().map_or_else(
					|| ("RF".to_owned(), String::new()),
					|f| (f.code.clone(), f.message.clone()),
				);
				self.set_import(ImportPhase::Error, &message, &code, Vec::new());
			}
		}
	}

	fn close_import(&self) {
		self.close_browser();
		self.chosen_path.replace(None);
		let pending = self.st.borrow().import.pending.clone();
		if let Some(id) = pending {
			self.cancel_job(&id);
			self.st.borrow_mut().import.pending = None;
		}
		self.with_ui(|ui| {
			ui.set_import_open(false);
			// The import dialog opens from "Add disc": the focus goes back to that button.
			if ui.get_route() == Route::Library {
				ui.set_focus_opener(ui.get_focus_opener() + 1);
			} else {
				ui.set_focus_content(ui.get_focus_content() + 1);
			}
		});
	}

	// ---- file browser (EPIC-025 TASK-485) -------------------------------------------------

	/// Opens the browser from the import dialog, in the folder of the typed path.
	fn open_browser(&self) {
		if self.st.borrow().import.pending.is_some() {
			return;
		}
		let typed = self
			.with_ui(|ui| ui.get_import_path().to_string())
			.unwrap_or_default();
		let typed = self.import_target(&typed);
		self.browser.borrow_mut().open(Mode::File, &typed);
		self.with_ui(|ui| ui.set_browser_open(true));
		self.show_browser();
	}

	/// Gives the window what the browser holds now.
	fn show_browser(&self) {
		let (rows, path, selected, phase) = {
			let mut b = self.browser.borrow_mut();
			b.take_changed();
			let version = b.rows_version();
			let rows = (self.browser_rows_seen.replace(version) != version).then(|| {
				b.rows()
					.iter()
					.map(|r| ui::BrowserRow {
						name: ss(&r.name),
						folder: r.folder,
					})
					.collect::<Vec<_>>()
			});
			(
				rows,
				b.path_text().to_owned(),
				i32::try_from(b.selected()).unwrap_or(0),
				browser_phase(b.phase()),
			)
		};
		if let Some(rows) = rows {
			self.models.browser.set_vec(rows);
		}
		self.with_ui(|ui| {
			ui.set_browser_path(ss(&path));
			ui.set_browser_selected(selected);
			ui.set_browser_phase(phase);
		});
	}

	fn browser_do(&self, f: impl FnOnce(&mut Browser)) {
		f(&mut self.browser.borrow_mut());
		self.show_browser();
	}

	/// Closes the layer; the import dialog takes the focus back on its button.
	fn close_browser(&self) {
		if !self.browser.borrow().is_open() {
			return;
		}
		self.browser.borrow_mut().close();
		self.show_browser();
		self.with_ui(|ui| {
			ui.set_browser_open(false);
			ui.set_focus_choose(ui.get_focus_choose() + 1);
		});
	}

	/// Applies the answers of the reads. A chosen disc image goes into the field of the dialog
	/// and is checked once, as if its path had been typed and Check pressed.
	fn poll_browser(&self) {
		let chosen = self.browser.borrow_mut().poll();
		let changed = self.browser.borrow_mut().take_changed();
		if chosen.is_none() && !changed {
			return;
		}
		self.show_browser();
		if let Some(path) = chosen {
			// The name can hold characters that change how the path reads.
			let shown = clean_path(&sanitize(&path, usize::MAX));
			*self.chosen_path.borrow_mut() = (shown != path).then(|| (shown.clone(), path));
			self.with_ui(|ui| {
				ui.set_browser_open(false);
				ui.set_import_path(ss(&shown));
				ui.set_focus_choose(ui.get_focus_choose() + 1);
			});
			self.import_check(&shown);
		}
	}

	// ---- engine and status ---------------------------------------------------------------

	fn refresh_engine(&self) {
		let allow = self
			.backend
			.settings_list(None)
			.ok()
			.and_then(|l| {
				l.into_iter()
					.find(|r| r.key == "network.allow_toolchain_download")
					.and_then(|r| r.value.as_bool())
			})
			.unwrap_or(false);
		let offline = self.backend.is_offline();
		let status = self.backend.engine_status();
		self.with_ui(|ui| {
			ui.set_offline(offline);
			ui.set_allow_download(allow);
			match &status {
				Ok(s) => {
					ui.set_engine_pinned(true);
					ui.set_engine_unreadable(false);
					ui.set_engine_state(ss(state_word(s.state)));
					ui.set_engine_tone(match s.state {
						EngineState::Prepared => 2,
						EngineState::Drifted => 3,
						_ => 0,
					});
					ui.set_engine_ref(ss(&sanitize(
						&format!("{} {}", s.engine_ref.kind.as_str(), s.engine_ref.commit),
						MAX_TITLE,
					)));
					ui.set_engine_tools_ok(s.tools_ok);
					ui.set_engine_problem_code(ss(""));
					ui.set_engine_problem(ss(""));
				}
				Err(e) => {
					let (code, message) = error_text(e);
					// Only RF-ENGINE-008 says that no engine is pinned. Any other error (a settings
					// or data folder file that cannot be read) says nothing about the pin.
					let unreadable = e.code() != Some(ENGINE_NOT_PINNED);
					ui.set_engine_pinned(false);
					ui.set_engine_unreadable(unreadable);
					ui.set_engine_state(ss(if unreadable {
						"cannot be read"
					} else {
						"not pinned"
					}));
					ui.set_engine_tone(3);
					ui.set_engine_problem_code(ss(&code));
					ui.set_engine_problem(ss(&message));
				}
			}
		});
		self.refresh_status();
	}

	fn refresh_status(&self) {
		self.with_ui(|ui| {
			let engine = if ui.get_engine_pinned() || ui.get_engine_unreadable() {
				format!("Engine: {}", ui.get_engine_state())
			} else {
				"Engine: not pinned".to_owned()
			};
			let net = if ui.get_offline() {
				"Network: offline"
			} else if ui.get_allow_download() {
				"Network: downloads allowed"
			} else {
				"Network: downloads off"
			};
			ui.set_status_engine(ss(&engine));
			ui.set_status_network(ss(net));
		});
	}

	// ---- settings ------------------------------------------------------------------------

	fn settings_game_id(&self) -> Option<GameId> {
		self.st
			.borrow()
			.settings_game
			.as_deref()
			.and_then(|g| GameId::new(g).ok())
	}

	fn refresh_settings(&self) {
		let game = self.settings_game_id();
		let registry = self.backend.settings_registry();
		let rows: Vec<SettingView> = match self.backend.settings_list(game.as_ref()) {
			Ok(resolved) => setting_rows(&registry, &resolved, game.is_some()),
			Err(e) => {
				let (code, message) = error_text(&e);
				self.with_ui(|ui| ui.set_settings_error(ss(&format!("{code} {message}"))));
				return;
			}
		};
		let scope = game.as_ref().map_or_else(
			|| "Global settings".to_owned(),
			|g| format!("Settings for {}", g.as_str()),
		);
		let model: Vec<ui::SettingRow> = rows
			.into_iter()
			.map(|r| ui::SettingRow {
				key: ss(&r.key),
				kind: match r.control {
					Control::Toggle => SettingKind::Toggle,
					Control::Choice => SettingKind::Choice,
					Control::Stepper => SettingKind::Stepper,
					Control::Text => SettingKind::Text,
				},
				from_store: r.can_reset,
				value: ss(&r.value),
				bool_value: r.bool_value,
				source: ss(&r.source),
				note: ss(if r.not_applied { "not yet applied" } else { "" }),
				choices: ModelRc::new(VecModel::from(
					r.choices.iter().map(|c| ss(c)).collect::<Vec<_>>(),
				)),
				range: ss(&r.range),
				can_reset: r.can_reset,
				game_scope: r.game_scope,
			})
			.collect();
		self.models.settings.set_vec(model);
		self.with_ui(|ui| {
			ui.set_settings_scope(ss(&scope));
			ui.set_settings_per_game(game.is_some());
		});
	}

	fn change_setting(&self, key: &str, raw: &str) {
		let game = self.settings_game_id();
		match self.backend.settings_set(key, raw, game.as_ref()) {
			Ok(v) => {
				self.with_ui(|ui| ui.set_settings_error(ss("")));
				if key == "ui.theme" {
					let name = crate::view::settings::display(&v.value);
					self.with_ui(|ui| ui.set_theme_name(ss(&name)));
				}
			}
			Err(e) => {
				let (code, message) = error_text(&e);
				self.with_ui(|ui| {
					ui.set_settings_error(ss(&format!(
						"{code} {message} ({key} keeps its previous value)"
					)));
				});
			}
		}
		self.refresh_settings();
		self.refresh_engine();
	}

	/// The theme button of the chrome: always the global `ui.theme`, whatever scope Settings shows.
	fn set_theme(&self, raw: &str) {
		match self.backend.settings_set("ui.theme", raw, None) {
			Ok(v) => {
				let name = crate::view::settings::display(&v.value);
				self.with_ui(|ui| ui.set_theme_name(ss(&name)));
			}
			Err(e) => {
				let (code, message) = error_text(&e);
				self.with_ui(|ui| {
					ui.set_settings_error(ss(&format!(
						"{code} {message} (ui.theme keeps its previous value)"
					)));
				});
			}
		}
		self.refresh_settings();
	}

	fn reset_setting(&self, key: &str) {
		let game = self.settings_game_id();
		match self.backend.settings_unset(key, game.as_ref()) {
			Ok(v) => {
				self.with_ui(|ui| ui.set_settings_error(ss("")));
				if key == "ui.theme" {
					let name = crate::view::settings::display(&v.value);
					self.with_ui(|ui| ui.set_theme_name(ss(&name)));
				}
			}
			Err(e) => {
				let (code, message) = error_text(&e);
				self.with_ui(|ui| ui.set_settings_error(ss(&format!("{code} {message}"))));
			}
		}
		self.refresh_settings();
		self.refresh_engine();
	}

	fn step_setting(&self, key: &str, delta: i32) {
		let current = self
			.models
			.settings
			.iter()
			.find(|r| r.key.as_str() == key)
			.map_or_default(|r| r.value.to_string());
		let registry = self.backend.settings_registry();
		let Some(info) = registry.iter().find(|k| k.name == key) else {
			return;
		};
		let next = crate::view::settings::stepped(info, &current, i64::from(delta));
		self.change_setting(key, &next);
	}

	// ---- navigation ----------------------------------------------------------------------

	fn navigate(&self, route: Route) {
		match route {
			Route::Library | Route::Detail => {}
			Route::Jobs => self.refresh_jobs(),
			Route::Engine => self.refresh_engine(),
			Route::Settings => {
				self.st.borrow_mut().settings_game = None;
				self.with_ui(|ui| ui.set_settings_error(ss("")));
				self.refresh_settings();
			}
		}
		self.with_ui(|ui| ui.set_route(route));
		if route == Route::Library {
			self.refresh_library();
		}
	}

	fn confirm_close(&self) {
		let ids: Vec<String> = self
			.st
			.borrow()
			.session
			.running()
			.iter()
			.map(|j| j.id.clone())
			.collect();
		for id in ids {
			self.cancel_job(&id);
		}
		self.with_ui(|ui| ui.set_close_open(false));
		self.closing.set(true);
		self.st.borrow_mut().closing = true;
		// Nothing to wait for: close now.
		self.pump();
	}

	#[allow(
		clippy::too_many_lines,
		reason = "one line per callback of the Ui global"
	)]
	fn wire(self: &Rc<Self>, window: &AppWindow) {
		let ui = window.global::<Ui>();
		macro_rules! on {
			($setter:ident, || $body:expr) => {{
				let me = Rc::clone(self);
				ui.$setter(move || {
					let me = &me;
					$body(me);
				});
			}};
			($setter:ident, |$($arg:ident),*| $body:expr) => {{
				let me = Rc::clone(self);
				ui.$setter(move |$($arg),*| {
					let me = &me;
					$body(me);
				});
			}};
		}
		{
			let me = Rc::clone(self);
			window
				.global::<ActiveDevice>()
				.on_key_used(move || me.key_used());
		}
		on!(on_traverse, |forward| |me: &Rc<Inner>| me.traverse(forward));
		on!(on_navigate, |r| |me: &Rc<Inner>| me.navigate(r));
		on!(on_dismiss_notice, || |me: &Rc<Inner>| {
			me.with_ui(|ui| ui.set_notice_title(ss("")));
		});
		on!(on_close_confirmed, || |me: &Rc<Inner>| me.confirm_close());
		on!(on_query_edited, |q| |me: &Rc<Inner>| {
			me.st.borrow_mut().filters.query = q.to_string();
			me.update_library_models();
		});
		on!(on_filter_picked, |kind, key| |me: &Rc<Inner>| me
			.pick_filter(kind, &key));
		on!(on_sort_cycled, || |me: &Rc<Inner>| {
			{
				let mut st = me.st.borrow_mut();
				let at = SortKey::ALL.iter().position(|k| *k == st.sort).unwrap_or(0);
				st.sort = SortKey::ALL[(at + 1) % SortKey::ALL.len()];
			}
			me.update_library_models();
		});
		on!(on_clear_filters, || |me: &Rc<Inner>| {
			me.st.borrow_mut().filters = Filters::default();
			me.with_ui(|ui| ui.set_query(ss("")));
			me.update_library_models();
		});
		on!(on_open_game, |id| |me: &Rc<Inner>| me.open_game(&id));
		on!(on_add_disc, || |me: &Rc<Inner>| me.open_import("", None));
		on!(on_scan_library, || |me: &Rc<Inner>| {
			match me.backend.scan_library() {
				Ok(h) => {
					me.track(h, JobKind::Scan, None, true);
					me.notice("Scanning", "Looking through the library folders.", false);
				}
				Err(e) => me.notice_error(&e),
			}
		});
		on!(on_view_toggled, || |me: &Rc<Inner>| {
			me.with_ui(|ui| ui.set_grid_view(!ui.get_grid_view()));
		});
		on!(on_layout_changed, |w, tile, gap| |me: &Rc<Inner>| {
			let columns = columns_for(w, tile, gap);
			if me.st.borrow().columns != columns {
				me.st.borrow_mut().columns = columns;
				me.update_library_models();
			}
		});
		on!(on_import_check, |p| |me: &Rc<Inner>| me.import_check(&p));
		on!(on_import_add, || |me: &Rc<Inner>| me.import_add());
		on!(on_import_cancel, || |me: &Rc<Inner>| me.close_import());
		on!(on_choose_disc, || |me: &Rc<Inner>| me.open_browser());
		on!(on_browser_go, |t| |me: &Rc<Inner>| me
			.browser_do(|b| b.go(&t)));
		on!(on_browser_select, |i| |me: &Rc<Inner>| me
			.browser_do(|b| b.select(usize::try_from(i).unwrap_or(0))));
		on!(on_browser_activate, |i| |me: &Rc<Inner>| me
			.browser_do(|b| b.enter(usize::try_from(i).unwrap_or(0))));
		on!(on_browser_move, |d| |me: &Rc<Inner>| me
			.browser_do(|b| b.move_by(isize::try_from(d).unwrap_or(0))));
		on!(on_browser_up, || |me: &Rc<Inner>| me
			.browser_do(Browser::up));
		on!(on_browser_choose, || |me: &Rc<Inner>| me
			.browser_do(Browser::choose));
		on!(on_browser_cancel, || |me: &Rc<Inner>| me.close_browser());
		on!(on_build_game, || |me: &Rc<Inner>| me
			.start_game_job(JobKind::Build));
		on!(on_analyze_game, || |me: &Rc<Inner>| me
			.start_game_job(JobKind::Analyze));
		on!(on_play_game, || |me: &Rc<Inner>| me
			.start_game_job(JobKind::Run));
		on!(on_stop_game, || |me: &Rc<Inner>| me.stop_game());
		on!(on_remove_requested, || |me: &Rc<Inner>| {
			me.with_ui(|ui| ui.set_remove_open(true));
		});
		on!(on_remove_confirmed, || |me: &Rc<Inner>| {
			let current = me.st.borrow().current_game.clone();
			me.with_ui(|ui| ui.set_remove_open(false));
			if let Some(id) = current
				&& let Ok(game) = GameId::new(&id)
			{
				match me.backend.library_remove(&game, RemoveScope::Entry) {
					Ok(_) => {
						me.st.borrow_mut().current_game = None;
						me.refresh_library();
						me.with_ui(|ui| ui.set_route(Route::Library));
						me.notice(
							"Removed",
							&format!(
								"{id} was removed from the library. Your disc image was not touched."
							),
							false,
						);
					}
					Err(e) => me.notice_error(&e),
				}
			}
		});
		on!(on_readd_image, || |me: &Rc<Inner>| {
			let current = me.st.borrow().current_game.clone();
			let path = current
				.as_ref()
				.and_then(|id| me.st.borrow().entries.get(id).map(|e| e.image_path.clone()))
				.unwrap_or_default();
			me.open_import(&path, current);
		});
		on!(on_game_settings, || |me: &Rc<Inner>| {
			let current = me.st.borrow().current_game.clone();
			me.st.borrow_mut().settings_game = current;
			me.with_ui(|ui| ui.set_settings_error(ss("")));
			me.refresh_settings();
			me.with_ui(|ui| ui.set_route(Route::Settings));
		});
		on!(on_select_job, |id| |me: &Rc<Inner>| {
			me.st.borrow_mut().selected_job = Some(id.to_string());
			me.refresh_jobs();
		});
		on!(on_cancel_job, || |me: &Rc<Inner>| {
			let sel = me.st.borrow().selected_job.clone();
			if let Some(id) = sel {
				me.cancel_job(&id);
			}
		});
		on!(on_copy_log, || |me: &Rc<Inner>| {
			me.notice("Log copied", "The log tail is on the clipboard.", false);
		});
		on!(on_allow_download_changed, |on| |me: &Rc<Inner>| {
			me.change_setting(
				"network.allow_toolchain_download",
				if on { "true" } else { "false" },
			);
		});
		on!(on_theme_toggled, |t| |me: &Rc<Inner>| me.set_theme(&t));
		on!(on_setting_bool, |k, v| |me: &Rc<Inner>| me
			.change_setting(&k, if v { "true" } else { "false" }));
		on!(on_setting_text, |k, v| |me: &Rc<Inner>| me
			.change_setting(&k, &v));
		on!(on_setting_step, |k, d| |me: &Rc<Inner>| me
			.step_setting(&k, d));
		on!(on_setting_reset, |k| |me: &Rc<Inner>| me.reset_setting(&k));
		on!(on_settings_global, || |me: &Rc<Inner>| {
			me.st.borrow_mut().settings_game = None;
			me.refresh_settings();
		});
		// A running job keeps the window open until the user decides (never stops a build silently).
		let me = Rc::clone(self);
		window.window().on_close_requested(move || {
			if me.st.borrow().session.running().is_empty() {
				slint::CloseRequestResponse::HideWindow
			} else {
				me.with_ui(|ui| ui.set_close_open(true));
				slint::CloseRequestResponse::KeepWindowShown
			}
		});
	}
}

fn identity_facts(v: &Value) -> Vec<ui::Fact> {
	let get = |p: &[&str]| -> String {
		let mut cur = v;
		for k in p {
			cur = &cur[*k];
		}
		match cur {
			Value::String(s) => sanitize(s, MAX_TITLE),
			Value::Number(n) => n.to_string(),
			_ => String::new(),
		}
	};
	let size = v["image"]["size_bytes"]
		.as_u64()
		.map_or_else(String::new, bytes_text);
	vec![
		fact("Serial", &get(&["game_id"])),
		fact("Region", &get(&["region"])),
		fact("Format", &get(&["image", "format"])),
		fact("Size", &size),
		fact("Media", &get(&["media"])),
		fact("Boot executable", &get(&["boot_executable", "name"])),
	]
}
