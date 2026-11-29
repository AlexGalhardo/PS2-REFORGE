//! Fake engine used by the tests of `reforgeon-engine`; never distributed.
//!
//! The first argument selects a mode. It prints what the real port script prints
//! (stage lines, rounds, the play line) and creates the files the script would.

use std::io::Write as _;
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

fn stages(upto: u32) {
	const TITLES: [&str; 6] = [
		"disc",
		"executable",
		"machine code to C++",
		"exploring",
		"vector unit programs",
		"builds",
	];
	for (i, title) in TITLES.iter().enumerate() {
		let n = u32::try_from(i + 1).unwrap_or(0);
		if n > upto {
			break;
		}
		println!("== [{n}/6] {title}");
	}
}

fn create_artifacts(game: &str) -> std::io::Result<()> {
	let native = format!("build/native-{game}");
	std::fs::create_dir_all(&native)?;
	std::fs::write(
		format!("{native}/ps2run{}", std::env::consts::EXE_SUFFIX),
		format!(
			"fake runner for {game}
"
		),
	)?;
	std::fs::create_dir_all(format!("generated/{game}"))?;
	std::fs::write(
		format!("generated/{game}/code.cpp"),
		"// generated
",
	)?;
	std::fs::create_dir_all(format!("games/{game}"))?;
	std::fs::write(
		format!("games/{game}/game.cfg"),
		"synthetic
",
	)
}

/// Behaviour switch of the fake set-up scripts: the snapshot of the test carries a file
/// `fake-script-mode` (absent means success).
fn script_mode() -> String {
	std::fs::read_to_string("fake-script-mode")
		.unwrap_or_default()
		.trim()
		.to_owned()
}

/// Counts one start of a script: one line per start in `script-runs.txt` in the logs folder
/// (two levels above the engine folder), which a second prepare does not replace.
fn note_run(name: &str) {
	if let Ok(mut f) = std::fs::OpenOptions::new()
		.create(true)
		.append(true)
		.open("../../logs/script-runs.txt")
	{
		let _ = writeln!(f, "{name}");
	}
}

/// What the real scripts do when a seeded archive is missing or wrong: they download it. The
/// fake never downloads; it writes the file name to `would-download.txt` instead. The plan
/// `fake-seed-plan.txt` has `file|sha256|stage|library` per archive, separated by `;`. A
/// setup-stage archive is only used when its library file is absent, as in `setup.sh`.
fn note_downloads(stage: &str) {
	let plan = std::fs::read_to_string("fake-seed-plan.txt").unwrap_or_default();
	for line in plan.split(';') {
		let mut parts = line.split('|');
		let (Some(file), Some(sha), Some(st), Some(library)) =
			(parts.next(), parts.next(), parts.next(), parts.next())
		else {
			continue;
		};
		if st != stage || (st == "setup" && std::path::Path::new(library).is_file()) {
			continue;
		}
		let path = std::path::Path::new("downloads").join(file);
		let valid = path.is_file()
			&& std::fs::read(&path)
				.is_ok_and(|b| reforgeon_engine::test_support::sha256_hex(&b) == sha);
		if !valid
			&& let Ok(mut f) = std::fs::OpenOptions::new()
				.create(true)
				.append(true)
				.open("../../logs/would-download.txt")
		{
			let _ = writeln!(f, "{file}");
		}
	}
}

/// `damage-seed:<kind>:<file>` damages a seeded archive after the portable script ran.
fn damage_seed(mode: &str) {
	let Some(rest) = mode.strip_prefix("damage-seed:") else {
		return;
	};
	let Some((kind, file)) = rest.split_once(':') else {
		return;
	};
	let path = std::path::Path::new("downloads").join(file);
	match kind {
		"delete" => {
			let _ = std::fs::remove_file(&path);
		}
		"truncate" => {
			if let Ok(mut b) = std::fs::read(&path) {
				b.pop();
				let _ = std::fs::write(&path, b);
			}
		}
		"flip" => {
			if let Ok(mut b) = std::fs::read(&path) {
				if let Some(first) = b.first_mut() {
					*first ^= 1;
				}
				let _ = std::fs::write(&path, b);
			}
		}
		"dir" => {
			let _ = std::fs::remove_file(&path);
			let _ = std::fs::create_dir(&path);
		}
		_ => {}
	}
}

/// Stands in for `powershell.exe ... -File scripts\portable.ps1 -Dir <dir> ...`: records its
/// arguments and writes the markers and probe files named by `fake-portable-plan.txt`
/// (`name|marker text|probe path` per line).
fn fake_portable(args: &[String]) -> ExitCode {
	note_run("portable");
	note_downloads("portable");
	if std::fs::write("portable-args.txt", args.join("\n")).is_err() {
		return ExitCode::from(9);
	}
	let mode = script_mode();
	if mode == "fail-portable" {
		eprintln!("portable script failed");
		return ExitCode::from(1);
	}
	let Some(dir) = args
		.iter()
		.position(|a| a == "-Dir")
		.and_then(|i| args.get(i + 1))
	else {
		return ExitCode::from(8);
	};
	let plan = std::fs::read_to_string("fake-portable-plan.txt").unwrap_or_default();
	println!("@app download 10 100");
	for line in plan.split(';') {
		let mut parts = line.splitn(3, '|');
		let (Some(name), Some(stamp), Some(probe)) = (parts.next(), parts.next(), parts.next())
		else {
			continue;
		};
		if mode == format!("skip-marker:{name}") {
			continue;
		}
		let folder = std::path::Path::new(dir).join(name);
		let probe_path = probe
			.split('/')
			.fold(folder.clone(), |p, part| p.join(part));
		if let Some(parent) = probe_path.parent() {
			let _ = std::fs::create_dir_all(parent);
		}
		if std::fs::write(&probe_path, "fake program").is_err()
			|| std::fs::write(folder.join(".installed"), stamp).is_err()
		{
			return ExitCode::from(7);
		}
	}
	println!("@app download 100 100");
	damage_seed(&mode);
	ExitCode::SUCCESS
}

/// Stands in for `bash scripts/setup.sh --native-only`: records its arguments and the seeded
/// downloads it can see, then creates the translator tools and library files.
fn fake_setup(args: &[String]) -> ExitCode {
	note_run("setup");
	note_downloads("setup");
	let seeded = std::fs::read_dir("downloads").map_or(0, Iterator::count);
	if std::fs::write(
		"setup-args.txt",
		format!("{}\nseeded={seeded}", args.join("\n")),
	)
	.is_err()
	{
		return ExitCode::from(9);
	}
	let mode = script_mode();
	if mode == "fail-setup" {
		eprintln!("setup script failed");
		return ExitCode::from(1);
	}
	if let Some(file) = mode.strip_prefix("replace-seed:") {
		let _ = std::fs::write(std::path::Path::new("downloads").join(file), "replaced");
	}
	if let Some(file) = mode.strip_prefix("flip-seed:") {
		damage_seed(&format!("damage-seed:flip:{file}"));
	}
	let suffix = std::env::consts::EXE_SUFFIX;
	let mut files = vec![
		format!("build/tools/eerecomp{suffix}"),
		format!("build/tools/vurecomp{suffix}"),
	];
	if mode != "skip-libraries" {
		files.extend([
			"third_party/wgpu-native/lib/libwgpu_native.a".to_owned(),
			"third_party/sdl2/lib/libSDL2.dll.a".to_owned(),
			"third_party/dxc/dxcompiler.dll".to_owned(),
		]);
	}
	for file in files {
		let path = std::path::Path::new(&file);
		if let Some(parent) = path.parent() {
			let _ = std::fs::create_dir_all(parent);
		}
		if std::fs::write(path, "fake output").is_err() {
			return ExitCode::from(7);
		}
	}
	println!("== ready");
	ExitCode::SUCCESS
}

#[path = "overlay_script.rs"]
mod overlay_script;

/// Reads the settings snapshot named by `REFORGEON_SETTINGS_SNAPSHOT` and returns its token and
/// the number of values it holds.
fn read_snapshot() -> Option<(String, usize)> {
	let path = std::env::var_os("REFORGEON_SETTINGS_SNAPSHOT")?;
	let json: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
	let token = json.get("token")?.as_str()?.to_owned();
	let values = json.get("values")?.as_object()?.len();
	Some((token, values))
}

/// Writes the lines of an overlay script to the right streams and then the memory card.
fn play(lines: impl IntoIterator<Item = overlay_script::Emit>, card: &str) -> ExitCode {
	let (stdout, stderr) = (std::io::stdout(), std::io::stderr());
	let (mut stdout, mut stderr) = (stdout.lock(), stderr.lock());
	for line in lines {
		let target: &mut dyn std::io::Write = if line.stderr {
			&mut stderr
		} else {
			&mut stdout
		};
		if target.write_all(&line.bytes).is_err()
			|| target
				.write_all(
					b"
",
				)
				.is_err()
		{
			return ExitCode::from(7);
		}
	}
	let _ = stdout.flush();
	if !card.is_empty()
		&& std::fs::write(
			card,
			"memory card
",
		)
		.is_err()
	{
		return ExitCode::from(8);
	}
	ExitCode::SUCCESS
}

/// The overlay modes: what a runtime with the in-game menu prints, well behaved or not.
fn overlay_mode(mode: &str, card: &str, extra: Option<String>) -> ExitCode {
	let Some((token, values)) = read_snapshot() else {
		eprintln!("no readable settings snapshot");
		return ExitCode::from(6);
	};
	match mode {
		"overlay-ok" => {
			println!("snapshot values: {values}");
			play(overlay_script::ok(&token), card)
		}
		"overlay-hostile" => play(overlay_script::hostile(&token), card),
		"overlay-fill" => {
			let plain = extra.and_then(|n| n.parse().ok()).unwrap_or(2000);
			play(overlay_script::fill_then_event(&token, plain), card)
		}
		"overlay-flood" => play(overlay_script::flood_burst(&token), card),
		"overlay-flood-distinct" => play(overlay_script::flood_distinct(&token), card),
		"overlay-flood-long" => play(
			(0..overlay_script::LONG_FLOOD_LINES)
				.map(|i| overlay_script::long_flood_line(&token, i)),
			card,
		),
		_ => ExitCode::from(2),
	}
}

const AUDIO_NAMED: &str = "[audio] sound device Speakers (wasapi): 48000 Hz, 2 channels; the game's sound is 48000 Hz stereo";
const AUDIO_STRETCH: &str = "[audio] when the game runs slower than real time its sound is played slower, with the same pitch (PS2_AUDIO_STRETCH=0 switches that off)";
const AUDIO_NONE: &str = "[audio] no sound device: No such audio device";

fn err_line(text: &str) {
	let mut e = std::io::stderr();
	let _ = writeln!(e, "{text}");
	let _ = e.flush();
}

fn out_line(text: &str) {
	let mut o = std::io::stdout();
	let _ = writeln!(o, "{text}");
	let _ = o.flush();
}

/// Prints what the runner prints about the sound device, or text that only looks like it.
/// Returns false for a case it does not know, so that a misspelt case cannot look like a run.
fn audio_lines(case: &str) -> bool {
	err_line("[run] started with: ps2run.exe --disc x.iso --window");
	match case {
		"opened" => {
			err_line(AUDIO_NAMED);
			err_line(AUDIO_STRETCH);
		}
		"opened-generic" => err_line(AUDIO_STRETCH),
		"opened-no-stretch" => err_line(
			"[audio] stretching is off: the sound is played as it comes, with silence where the game was too slow",
		),
		"failed" => err_line(AUDIO_NONE),
		// What the runner prints when SDL has no error text: the format ends with a space.
		"failed-empty" => err_line("[audio] no sound device: "),
		"failed-bare" => err_line("[audio] no sound device:"),
		"crlf" => {
			let mut e = std::io::stderr();
			let _ = write!(e, "{AUDIO_NAMED}\r\n{AUDIO_STRETCH}\r\n");
			let _ = e.flush();
		}
		"none" => err_line("[gpu] NVIDIA GeForce on Direct3D 12"),
		"stdout-only" => {
			out_line(AUDIO_NAMED);
			out_line(AUDIO_STRETCH);
		}
		"stdout-forge-after-failure" => {
			err_line(AUDIO_NONE);
			out_line(AUDIO_NAMED);
		}
		"forged-after-failure" => {
			err_line(AUDIO_NONE);
			err_line(AUDIO_NAMED);
		}
		"forged-after-opened" => {
			err_line(AUDIO_NAMED);
			err_line(AUDIO_NONE);
		}
		"late" => {
			for i in 0..400 {
				err_line(&format!("[ee] frame {i}"));
			}
			err_line(AUDIO_NAMED);
		}
		"repeated" => {
			for _ in 0..1000 {
				err_line(AUDIO_NAMED);
			}
		}
		"long" => {
			err_line(&format!(
				"[audio] sound device {} (wasapi): 48000 Hz, 2 channels; the game's sound is 48000 Hz stereo",
				"x".repeat(200 * 1024)
			));
			err_line(&format!("[audio] no sound device: {}", "y".repeat(2000)));
		}
		"split" => {
			let mut e = std::io::stderr();
			let (a, b) = AUDIO_NAMED.split_at(18);
			let _ = write!(e, "{a}");
			let _ = e.flush();
			std::thread::sleep(Duration::from_millis(120));
			let _ = writeln!(e, "{b}");
			let _ = e.flush();
		}
		"invalid-utf8" | "invalid-utf8-long" => {
			let count = if case == "invalid-utf8" { 2 } else { 150 };
			let mut line = b"[audio] sound device ".to_vec();
			line.extend(std::iter::repeat_n(0xff_u8, count));
			line.extend_from_slice(
				b" (wasapi): 48000 Hz, 2 channels; the game's sound is 48000 Hz stereo\n",
			);
			let mut e = std::io::stderr();
			let _ = e.write_all(&line);
			let _ = e.flush();
		}
		"lookalikes" => {
			for line in [
				" [audio] no sound device: x",
				"x[audio] sound device Speakers (wasapi): 48000 Hz, 2 channels; the game's sound is 48000 Hz stereo",
				"[audio]no sound device: x",
				"[AUDIO] no sound device: x",
				"[audio] sound device Speakers (wasapi): 0 Hz, 2 channels; the game's sound is 48000 Hz stereo",
				"[audio] sound device Speakers (wasapi): 48000 Hz, 99999 channels; the game's sound is 48000 Hz stereo",
				"[audio] sound device Speakers (wasapi): 48000 Hz, 2 channels; the game's sound is 48000 Hz stereo and more",
				"[audio] sound device Speakers: 48000 Hz, 2 channels; the game's sound is 48000 Hz stereo",
				"[audio] sound device Spea\u{1b}kers (wasapi): 48000 Hz, 2 channels; the game's sound is 48000 Hz stereo",
				"[audio] stretching is off",
				"[audio] the sound ran dry at frame 4 (1 times so far): the game runs slower than real time",
				"[audio] the sound device took no sound for a second (unplugged?); the clock paces the game until it does",
				"audio: sound device opened",
			] {
				err_line(line);
			}
		}
		_ => return false,
	}
	true
}

/// Stands in for `bash scripts/port.sh <game> <iso> --native-only ...`. Like the real script
/// (`port.sh` line 84) it runs the set-up script again when a translator tool is not there,
/// then prints the stages and creates the artifacts.
fn fake_port(args: &[String]) -> ExitCode {
	note_run("port");
	if std::fs::write(
		"port-args.txt",
		args.join(
			"
",
		),
	)
	.is_err()
	{
		return ExitCode::from(9);
	}
	let suffix = std::env::consts::EXE_SUFFIX;
	let tools = [
		format!("build/tools/eerecomp{suffix}"),
		format!("build/tools/vurecomp{suffix}"),
	];
	if !tools.iter().all(|t| std::path::Path::new(t).is_file()) {
		let setup = ["scripts/setup.sh".to_owned(), "--native-only".to_owned()];
		if format!("{:?}", fake_setup(&setup)) != format!("{:?}", ExitCode::SUCCESS) {
			return ExitCode::from(1);
		}
	}
	let game = args.get(1).cloned().unwrap_or_default();
	stages(6);
	println!("[port] testing round 1 of at most 8");
	println!("round 1: no new code, 0 new entry points, 0 new window images");
	println!("boots SCUS_974.81");
	println!("[port] ps2run exited with code 0");
	println!("play: native/ps2run --disc disc.iso");
	if !game.is_empty() && create_artifacts(&game).is_err() {
		return ExitCode::from(7);
	}
	ExitCode::SUCCESS
}

#[expect(clippy::too_many_lines, reason = "one match arm per fake mode")]
fn main() -> ExitCode {
	let all: Vec<String> = std::env::args().skip(1).collect();
	match all.first().map(String::as_str) {
		Some("scripts/port.sh") => return fake_port(&all),
		Some("-NoProfile") => return fake_portable(&all),
		Some("scripts/setup.sh") => return fake_setup(&all),
		_ => {}
	}
	let mut args = std::env::args().skip(1);
	let mode = args.next().unwrap_or_default();
	match mode.as_str() {
		"success" | "no-artifacts" | "no-stage-6" | "fail-stage-3" => {
			let game = args.next().unwrap_or_default();
			let iso = args.next().unwrap_or_default();
			if !iso.is_empty() && !std::path::Path::new(&iso).is_file() {
				eprintln!("disc source {iso} does not exist");
				return ExitCode::from(6);
			}
			if mode == "fail-stage-3" {
				stages(3);
				eprintln!("error: translator crashed");
				return ExitCode::from(1);
			}
			if mode == "no-stage-6" {
				stages(5);
				return ExitCode::SUCCESS;
			}
			stages(6);
			println!("[port] testing round 1 of at most 8");
			println!("round 1: no new code, 0 new entry points, 0 new window images");
			println!("boots SCUS_974.81");
			println!("[port] ps2run exited with code 0");
			println!("play: native/ps2run --disc disc.iso");
			if !game.is_empty() && mode == "success" && create_artifacts(&game).is_err() {
				return ExitCode::from(7);
			}
			ExitCode::SUCCESS
		}
		"dump-env" => {
			for (k, v) in std::env::vars_os() {
				let k = k.to_string_lossy();
				if k.starts_with('=') {
					continue;
				}
				println!("ENV {k}={}", v.to_string_lossy());
			}
			ExitCode::SUCCESS
		}
		"huge-lines" => {
			let big = "x".repeat(200 * 1024);
			println!("{big}");
			eprintln!("{big}");
			println!("after the big line");
			ExitCode::SUCCESS
		}
		"hang" => {
			println!("hanging");
			let _ = std::io::stdout().flush();
			// Bounded so that a failed test cannot leave a process behind.
			std::thread::sleep(Duration::from_secs(120));
			ExitCode::SUCCESS
		}
		"flood" => {
			let line = "f".repeat(1000);
			let end = Instant::now() + Duration::from_secs(60);
			while Instant::now() < end {
				if writeln!(std::io::stdout(), "{line}").is_err() {
					break;
				}
			}
			ExitCode::SUCCESS
		}
		"spawn-child" => {
			let marker = args.next().unwrap_or_default();
			let me = std::env::current_exe().map_err(|_| ()).and_then(|exe| {
				Command::new(exe)
					.args(["heartbeat", &marker])
					.spawn()
					.map_err(|_| ())
			});
			if me.is_err() {
				return ExitCode::from(3);
			}
			println!("child started");
			let _ = std::io::stdout().flush();
			std::thread::sleep(Duration::from_secs(120));
			ExitCode::SUCCESS
		}
		"leave-child" => {
			// Exits at once while a descendant keeps the output pipes open.
			let marker = args.next().unwrap_or_default();
			let started = std::env::current_exe().map_err(|_| ()).and_then(|exe| {
				Command::new(exe)
					.args(["heartbeat", &marker])
					.spawn()
					.map_err(|_| ())
			});
			if started.is_err() {
				return ExitCode::from(3);
			}
			println!("leader exits");
			ExitCode::SUCCESS
		}
		"heartbeat" => {
			let marker = args.next().unwrap_or_default();
			let end = Instant::now() + Duration::from_secs(60);
			let mut n = 0_u64;
			while Instant::now() < end && !std::path::Path::new(&format!("{marker}.stop")).exists()
			{
				n += 1;
				// Replace the marker atomically: a plain write truncates first, and a reader
				// polling at that instant sees an empty file.
				let tmp = format!("{marker}.tmp");
				// A transient lock (antivirus, indexer) can fail one attempt; only a
				// failure that outlasts a few retries is reported.
				let written = (0..10).any(|attempt| {
					if attempt > 0 {
						std::thread::sleep(Duration::from_millis(20));
					}
					std::fs::write(&tmp, n.to_string()).is_ok()
						&& std::fs::rename(&tmp, &marker).is_ok()
				});
				if !written {
					return ExitCode::from(4);
				}
				std::thread::sleep(Duration::from_millis(50));
			}
			let _ = std::fs::write(format!("{marker}.done"), "");
			ExitCode::SUCCESS
		}
		"write-disc" => {
			let game = args.next().unwrap_or_default();
			let disc = format!("games/{game}/disc.iso");
			match std::fs::OpenOptions::new().append(true).open(&disc) {
				Ok(mut f) => {
					let _ = f.write_all(b"tampered");
					println!("wrote through {disc}");
					ExitCode::SUCCESS
				}
				Err(e) => {
					eprintln!("cannot write {disc}: {e}");
					ExitCode::from(5)
				}
			}
		}
		"run-ok" | "run-fail" => {
			let card = args.next().unwrap_or_default();
			let fullscreen = args.any(|a| a == "--fullscreen");
			println!(
				"game running{}",
				if fullscreen { " fullscreen" } else { "" }
			);
			if !card.is_empty()
				&& std::fs::write(
					&card,
					"memory card
",
				)
				.is_err()
			{
				return ExitCode::from(8);
			}
			if mode == "run-fail" {
				eprintln!("runner crashed");
				return ExitCode::from(3);
			}
			ExitCode::SUCCESS
		}
		"overlay-ok"
		| "overlay-hostile"
		| "overlay-fill"
		| "overlay-flood"
		| "overlay-flood-distinct"
		| "overlay-flood-long" => {
			let card = args.next().unwrap_or_default();
			overlay_mode(&mode, &card, args.next())
		}
		"audio-lines" => {
			let case = args.next().unwrap_or_default();
			if audio_lines(&case) {
				ExitCode::SUCCESS
			} else {
				ExitCode::FAILURE
			}
		}
		"exit-code" => {
			let code: u8 = args.next().and_then(|a| a.parse().ok()).unwrap_or(1);
			println!("exiting");
			let _ = std::io::stdout().flush();
			ExitCode::from(code)
		}
		_ => {
			eprintln!("unknown mode {mode:?}");
			ExitCode::from(2)
		}
	}
}
