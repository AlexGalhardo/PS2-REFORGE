//! Command lines built by the launchers; none of them is ever spawned here.
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use reforgeon_disc::GameId;
use reforgeon_engine::{
	Backend, BuildId, BuildOptions, BuildRequest, EngineDirs, Launcher, PortScriptLauncher,
	PrivateDisc, ProcessLimits, RunLayout, RunOptions, RunRequest, runner_relative_path,
	seal_read_only,
};

struct World {
	_dir: tempfile::TempDir,
	data: PathBuf,
	dirs: EngineDirs,
	disc: PrivateDisc,
	original: PathBuf,
}

fn world() -> World {
	let dir = tempfile::tempdir().unwrap();
	// Spaces and a non-ASCII character in the data path on purpose.
	let data = dir.path().join("data dir \u{e9}");
	let cache_disc = data.join("cache").join("disc");
	fs::create_dir_all(&cache_disc).unwrap();
	let sha = "cd".repeat(32);
	let copy = cache_disc.join(format!("{sha}.iso"));
	fs::write(&copy, b"synthetic").unwrap();
	seal_read_only(&copy).unwrap();
	let original = dir.path().join("elsewhere").join("my game.iso");
	fs::create_dir_all(original.parent().unwrap()).unwrap();
	fs::write(&original, b"synthetic").unwrap();
	let engine_root = data.join("engine").join("a1b2c3d4e5f6");
	fs::create_dir_all(&engine_root).unwrap();
	let dirs = EngineDirs {
		engine_root,
		builds_root: data.join("builds").join("SCUS-97481"),
		cache_root: data.join("cache"),
		logs_root: data.join("logs"),
	};
	let disc = PrivateDisc::adopt(&cache_disc, &copy, &sha).unwrap();
	World {
		data,
		dirs,
		disc,
		original,
		_dir: dir,
	}
}

fn build_request(w: &World, options: BuildOptions) -> BuildRequest {
	BuildRequest {
		game_id: GameId::new("SCUS-97481").unwrap(),
		build_id: BuildId::parse("bld-20261128T140307Z-a1b2c3d4").unwrap(),
		disc: w.disc.clone(),
		options,
		limits: ProcessLimits::default(),
	}
}

fn strings(args: &[OsString]) -> Vec<String> {
	args.iter()
		.map(|a| a.to_string_lossy().into_owned())
		.collect()
}

/// Absolute `bash` location in the trusted places of the engine (never a bare name). The
/// launcher only records it; these tests never run it.
fn trusted_bash() -> PathBuf {
	if cfg!(windows) {
		PathBuf::from(r"C:\Program Files\Git\bin\bash.exe")
	} else {
		PathBuf::from("/usr/bin/bash")
	}
}

fn launcher() -> PortScriptLauncher {
	PortScriptLauncher::new(trusted_bash())
}

fn under(root: &Path, args: &[OsString]) {
	let root = fs::canonicalize(root).unwrap();
	for a in args {
		let p = Path::new(a);
		if p.is_absolute() {
			assert!(
				fs::canonicalize(p).unwrap().starts_with(&root),
				"{}",
				p.display()
			);
		}
	}
}

#[test]
fn default_build_arguments() {
	let w = world();
	let spec = launcher()
		.build_spec(
			&build_request(&w, BuildOptions::default()),
			&w.dirs,
			&w.data.join("cache").join("scratch"),
		)
		.unwrap();
	assert_eq!(spec.program, trusted_bash());
	assert_eq!(
		strings(&spec.args),
		[
			"scripts/port.sh".to_owned(),
			"SCUS-97481".to_owned(),
			w.disc.path().to_string_lossy().into_owned(),
			"--native-only".to_owned(),
		]
	);
	assert_eq!(spec.cwd, w.dirs.engine_root);
	assert_eq!((spec.jobs, spec.scale), (None, None));
	assert_eq!(spec.gpu_backend, None);
	under(&w.data, &spec.args);
	let outside = spec
		.path_dirs
		.iter()
		.filter(|d| !d.starts_with(&w.dirs.engine_root))
		.count();
	// Only the operating system's own directory, and only on Windows.
	assert_eq!(outside, usize::from(cfg!(windows)));
}

#[test]
fn build_options_add_only_what_was_asked() {
	let w = world();
	let options = BuildOptions {
		jobs: 4,
		frames: Some(1200),
		rounds: Some(3),
		explore: false,
		..BuildOptions::default()
	};
	let spec = launcher()
		.build_spec(&build_request(&w, options), &w.dirs, &w.data)
		.unwrap();
	let args = strings(&spec.args);
	assert_eq!(
		&args[3..],
		[
			"--native-only",
			"--frames",
			"1200",
			"--rounds",
			"3",
			"--no-explore"
		]
	);
	assert_eq!(spec.jobs, Some(4));
}

#[test]
fn no_argument_is_the_original_image() {
	let w = world();
	let spec = launcher()
		.build_spec(
			&build_request(&w, BuildOptions::default()),
			&w.dirs,
			&w.data,
		)
		.unwrap();
	reforgeon_engine::ensure_args_exclude_original(&spec.args, &w.original).unwrap();
	let run = launcher()
		.run_spec(
			&run_request(&w),
			&w.dirs,
			&RunLayout::in_build_dir(&build_dir(&w)),
			&w.data,
		)
		.unwrap();
	reforgeon_engine::ensure_args_exclude_original(&run.args, &w.original).unwrap();
}

fn build_dir(w: &World) -> PathBuf {
	w.dirs.builds_root.join("bld-20261128T140307Z-a1b2c3d4")
}

fn run_request(w: &World) -> RunRequest {
	RunRequest {
		game_id: GameId::new("SCUS-97481").unwrap(),
		build_id: BuildId::parse("bld-20261128T140307Z-a1b2c3d4").unwrap(),
		disc: w.disc.clone(),
		memory_card: w
			.data
			.join("games")
			.join("SCUS-97481")
			.join("saves")
			.join("card.ps2"),
		options: RunOptions {
			backend: Backend::Vulkan,
			scale: 3,
			fullscreen: true,
		},
		settings_snapshot: None,
	}
}

fn run_spec_for(
	w: &World,
	options: RunOptions,
) -> Result<reforgeon_engine::ProcessSpec, reforgeon_engine::EngineError> {
	let bd = build_dir(w);
	let mut req = run_request(w);
	req.options = options;
	launcher().run_spec(
		&req,
		&w.dirs,
		&RunLayout::in_build_dir(&bd),
		&w.data.join("cache").join("scratch"),
	)
}

fn expected_run_args(w: &World, window_flag: &str) -> Vec<String> {
	let bd = build_dir(w);
	vec![
		"--disc".to_owned(),
		w.disc.path().to_string_lossy().into_owned(),
		window_flag.to_owned(),
		"--game-dir".to_owned(),
		bd.join("game").to_string_lossy().into_owned(),
		"--memcard".to_owned(),
		run_request(w).memory_card.to_string_lossy().into_owned(),
	]
}

#[test]
fn run_arguments_follow_the_documented_command() {
	let w = world();
	let bd = build_dir(&w);
	let options = RunOptions {
		backend: Backend::Vulkan,
		scale: 3,
		fullscreen: false,
	};
	let spec = run_spec_for(&w, options).unwrap();
	assert_eq!(spec.program, bd.join(runner_relative_path()));
	assert_eq!(spec.cwd, bd.join("game"));
	assert_eq!(strings(&spec.args), expected_run_args(&w, "--window"));
	// The back end is not passed yet (it needs an environment variable of the runner).
	assert!(!strings(&spec.args).iter().any(|a| a.contains("vulkan")));
	assert_eq!(spec.scale, Some(3));
}

#[test]
fn run_options_fullscreen_replaces_the_window_flag() {
	let w = world();
	let options = RunOptions {
		backend: Backend::Auto,
		scale: 1,
		fullscreen: true,
	};
	let spec = run_spec_for(&w, options).unwrap();
	assert_eq!(strings(&spec.args), expected_run_args(&w, "--fullscreen"));
	assert!(!strings(&spec.args).contains(&"--window".to_owned()));
}

#[test]
fn run_options_windowed_keeps_todays_arguments_for_every_supported_backend() {
	let w = world();
	for backend in [Backend::Auto, Backend::Dx12, Backend::Vulkan] {
		let options = RunOptions {
			backend,
			scale: 2,
			fullscreen: false,
		};
		let spec = run_spec_for(&w, options).unwrap();
		assert_eq!(strings(&spec.args), expected_run_args(&w, "--window"));
	}
}

#[test]
fn run_options_every_combination_gives_one_window_flag_and_the_scale() {
	let w = world();
	for backend in [Backend::Auto, Backend::Dx12, Backend::Vulkan] {
		for fullscreen in [false, true] {
			for scale in [1, 2, 4] {
				let spec = run_spec_for(
					&w,
					RunOptions {
						backend,
						scale,
						fullscreen,
					},
				)
				.unwrap();
				let flag = if fullscreen {
					"--fullscreen"
				} else {
					"--window"
				};
				assert_eq!(strings(&spec.args), expected_run_args(&w, flag));
				assert_eq!(spec.scale, Some(scale));
			}
		}
	}
}

#[test]
fn run_options_the_default_options_keep_the_window_arguments() {
	let w = world();
	let spec = run_spec_for(&w, RunOptions::default()).unwrap();
	assert_eq!(strings(&spec.args), expected_run_args(&w, "--window"));
}

#[test]
fn run_options_a_backend_the_runner_does_not_support_is_refused() {
	let w = world();
	let options = RunOptions {
		backend: Backend::Metal,
		scale: 1,
		fullscreen: false,
	};
	let e = run_spec_for(&w, options).unwrap_err();
	assert_eq!(e.code(), Some("RF-ENGINE-006"));
	let text = e.to_string();
	assert!(text.contains("back end"), "{text}");
	assert!(!text.contains(w.data.to_string_lossy().as_ref()), "{text}");
}

#[test]
fn a_disc_outside_the_data_directory_is_refused() {
	let w = world();
	let other = tempfile::tempdir().unwrap();
	let cache = other.path().join("cache").join("disc");
	fs::create_dir_all(&cache).unwrap();
	let copy = cache.join("x.iso");
	fs::write(&copy, b"x").unwrap();
	seal_read_only(&copy).unwrap();
	let disc = PrivateDisc::adopt(&cache, &copy, &"ef".repeat(32)).unwrap();
	let mut req = build_request(&w, BuildOptions::default());
	req.disc = disc;
	let e = launcher().build_spec(&req, &w.dirs, &w.data).unwrap_err();
	assert_eq!(e.code(), Some("RF-ENGINE-009"));
}

#[test]
fn the_fake_launcher_passes_the_same_disc_and_never_the_original() {
	let w = world();
	let fake = reforgeon_engine::FakeLauncher {
		program: "fake".into(),
		build_mode: "success".into(),
		run_mode: "run-ok".into(),
	};
	let spec = fake
		.build_spec(
			&build_request(&w, BuildOptions::default()),
			&w.dirs,
			&w.data,
		)
		.unwrap();
	assert_eq!(strings(&spec.args)[0], "success");
	reforgeon_engine::ensure_args_exclude_original(&spec.args, &w.original).unwrap();
}

#[test]
fn run_options_each_backend_gives_exactly_its_value() {
	let w = world();
	for (backend, expected) in [
		(Backend::Auto, None),
		(Backend::Dx12, Some("dx12")),
		(Backend::Vulkan, Some("vulkan")),
	] {
		let options = RunOptions {
			backend,
			scale: 1,
			fullscreen: false,
		};
		let spec = run_spec_for(&w, options).unwrap();
		assert_eq!(spec.gpu_backend, expected, "{backend:?}");
		// The arguments never name the back end; it travels in the environment only.
		assert_eq!(strings(&spec.args), expected_run_args(&w, "--window"));
	}
}

#[test]
fn run_options_starts_that_are_not_a_game_run_get_no_backend() {
	let w = world();
	let build = launcher()
		.build_spec(
			&build_request(&w, BuildOptions::default()),
			&w.dirs,
			&w.data.join("cache").join("scratch"),
		)
		.unwrap();
	assert_eq!(build.gpu_backend, None);
	let scripts = reforgeon_engine::SetupScripts::new("powershell.exe".into(), None);
	let scratch = w.data.join("cache").join("scratch");
	assert_eq!(
		scripts
			.portable_spec(&w.dirs.engine_root, &scratch)
			.gpu_backend,
		None
	);
	assert_eq!(
		scripts
			.setup_spec(&w.dirs.engine_root, &scratch)
			.gpu_backend,
		None
	);
}

#[test]
fn input_profile_the_run_command_has_no_input_option() {
	// The pinned runner takes no controller mapping on its command line or through any option that
	// the launcher passes (`docs/engine/runner-options.md`), so the arguments are exactly the known
	// ones for every combination, and the only other typed values are the scale and the snapshot.
	let w = world();
	for fullscreen in [false, true] {
		let options = RunOptions {
			backend: Backend::Auto,
			scale: 1,
			fullscreen,
		};
		let spec = run_spec_for(&w, options).unwrap();
		let flag = if fullscreen {
			"--fullscreen"
		} else {
			"--window"
		};
		assert_eq!(strings(&spec.args), expected_run_args(&w, flag));
		assert_eq!(spec.jobs, None);
	}
}
