//! The two oracle examples (epic 015 `TASK-282` and `TASK-283`), run in this
//! process through their `run` functions so that their real output, exit codes
//! and error texts are what the tests look at.
//!
//! Every test talks to the in-process fake PINE server on a loopback port that
//! the operating system picked, or to no server at all. Nothing here connects
//! to a real emulator, and no test connects to a default slot.

#![cfg(feature = "test-support")]
#![expect(
	clippy::expect_used,
	reason = "test helpers outside #[test] functions fail the test by panicking"
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use reforgeon_oracle::fake::Fault;
use reforgeon_oracle::wire::{Request, decode_requests};
use reforgeon_oracle::{
	Endpoint, FakePineServer, MemoryRange, Platform, SnapshotBuilder, SnapshotFileSource,
	StateSource,
};

#[path = "../examples/pine_snapshot.rs"]
#[expect(
	dead_code,
	reason = "the example's main is not used when it is a module"
)]
mod pine_snapshot;
#[path = "../examples/snapshot_diff.rs"]
#[expect(
	dead_code,
	reason = "the example's main is not used when it is a module"
)]
mod snapshot_diff;

/// Part of the name of every temporary folder: it must never come back in any
/// output of an example.
const LEAK_MARK: &str = "example-leak-check-";
const MARKER: &[u8] = b"SECRETGAMEDATA";
const BASE: u32 = 0x0010_0000;

fn workdir() -> tempfile::TempDir {
	tempfile::Builder::new()
		.prefix(LEAK_MARK)
		.tempdir()
		.expect("temporary folder")
}

fn strings(list: &[&str]) -> Vec<String> {
	list.iter().map(|s| (*s).to_owned()).collect()
}

/// What an example run did.
struct Outcome {
	code: u8,
	out: String,
	err: String,
	elapsed: Duration,
}

fn outcome(code: u8, out: &[u8], err: &[u8], started: Instant) -> Outcome {
	Outcome {
		code,
		out: String::from_utf8_lossy(out).into_owned(),
		err: String::from_utf8_lossy(err).into_owned(),
		elapsed: started.elapsed(),
	}
}

/// Memory full of a recognisable pattern, so that a leak is easy to see.
fn patterned(len: usize) -> Vec<u8> {
	(0..len)
		.map(|i| MARKER.get(i % MARKER.len()).copied().unwrap_or(0))
		.collect()
}

/// A scan of everything an example prints: printable ASCII only, no run of 8
/// hexadecimal digits, no part of the memory pattern, no temporary folder name.
fn assert_metadata_only(outcome_text: &str) {
	assert!(
		outcome_text
			.chars()
			.all(|c| c == '\n' || (' '..='~').contains(&c)),
		"unprintable output: {outcome_text}"
	);
	let mut run = 0;
	for c in outcome_text.chars() {
		run = if c.is_ascii_hexdigit() { run + 1 } else { 0 };
		assert!(run < 8, "a run of 8 hexadecimal digits in {outcome_text}");
	}
	assert!(
		!outcome_text.contains("SECRET"),
		"memory content: {outcome_text}"
	);
	let decimal: Vec<String> = MARKER.iter().map(u8::to_string).collect();
	assert!(
		!outcome_text.contains(&decimal.join(",")),
		"byte list: {outcome_text}"
	);
	assert!(
		!outcome_text.contains(LEAK_MARK),
		"a local path: {outcome_text}"
	);
}

// ---- pine_snapshot --------------------------------------------------------

const CHECKPOINTS: &str = r#"
[[checkpoint]]
name = "boot"
ranges = [
	{ address = 0x100000, length = 4096 },
	{ address = 0x101000, length = 2048 },
]

[[checkpoint]]
name = "menu"
ranges = [{ address = 0x100000, length = 16 }]
"#;

struct Setup {
	dir: tempfile::TempDir,
	checkpoints: PathBuf,
	server: FakePineServer,
}

fn setup_with(fault: Fault) -> Setup {
	let dir = workdir();
	let checkpoints = dir.path().join("checkpoints.toml");
	std::fs::write(&checkpoints, CHECKPOINTS).expect("write checkpoints");
	let server = FakePineServer::builder()
		.memory(BASE, &patterned(8192))
		.fault(fault)
		.start()
		.expect("fake server");
	Setup {
		dir,
		checkpoints,
		server,
	}
}

fn setup() -> Setup {
	setup_with(Fault::None)
}

fn tcp_of(server: &FakePineServer) -> String {
	format!("127.0.0.1:{}", server.port())
}

fn path_text(path: &Path) -> String {
	path.to_string_lossy().into_owned()
}

fn snap(args: &[String]) -> Outcome {
	let started = Instant::now();
	let (mut out, mut err) = (Vec::new(), Vec::new());
	let code = pine_snapshot::run(args, &mut out, &mut err);
	outcome(code, &out, &err, started)
}

/// Runs `pine_snapshot <checkpoints> <name> <out> --tcp <server> <extra...>`.
fn snap_against(s: &Setup, name: &str, out: &Path, extra: &[&str]) -> Outcome {
	let mut args = vec![
		path_text(&s.checkpoints),
		name.to_owned(),
		path_text(out),
		"--tcp".to_owned(),
		tcp_of(&s.server),
		"--timeout-ms".to_owned(),
		"5000".to_owned(),
	];
	args.extend(extra.iter().map(|e| (*e).to_owned()));
	snap(&args)
}

#[test]
fn pine_snapshot_writes_a_file_that_the_snapshot_reader_reads_back() {
	let s = setup();
	let out = s.dir.path().join("ref.snap");
	let result = snap_against(&s, "boot", &out, &[]);
	assert_eq!(result.code, 0, "stderr: {}", result.err);
	assert_eq!(
		result.out,
		"wrote the snapshot of checkpoint boot (ranges 2, bytes 6144)\n"
	);
	assert_eq!(result.err, "");
	let mut source = SnapshotFileSource::open(&out).expect("a valid RFSNAP2 file");
	let memory = patterned(8192);
	for (address, length) in [(0x0010_0000_u32, 4096_u32), (0x0010_1000, 2048)] {
		let range = MemoryRange { address, length };
		let bytes = source.read("boot", &range).expect("the stored range");
		let start = usize::try_from(address - BASE).expect("small");
		let end = start + usize::try_from(length).expect("small");
		assert_eq!(bytes, memory[start..end], "range at {address:#x}");
	}
	let other = source.read(
		"menu",
		&MemoryRange {
			address: BASE,
			length: 16,
		},
	);
	assert!(
		other.is_err(),
		"the file belongs to the checkpoint boot only"
	);
}

#[test]
fn pine_snapshot_asks_the_emulator_for_reads_and_nothing_else() {
	let s = setup();
	let out = s.dir.path().join("ref.snap");
	assert_eq!(snap_against(&s, "boot", &out, &[]).code, 0);
	let log = s.server.raw_requests();
	assert!(!log.is_empty(), "nothing was asked");
	let mut covered: u64 = 0;
	for message in &log {
		let requests = decode_requests(message).expect("only known opcodes");
		for request in requests {
			covered += match request {
				Request::Read8(_) => 1,
				Request::Read16(_) => 2,
				Request::Read32(_) => 4,
				Request::Read64(_) => 8,
				other => panic!("a request that is not a memory read: {other:?}"),
			};
		}
		// The opcode bytes of the raw message are the four read opcodes.
		assert!(
			message.iter().skip(4).step_by(5).all(|b| *b <= 3),
			"an opcode other than a read is on the wire"
		);
	}
	assert_eq!(
		covered, 6144,
		"it read exactly the ranges of the checkpoint"
	);
}

#[test]
fn pine_snapshot_source_makes_only_read_calls() {
	let source = include_str!("../examples/pine_snapshot.rs");
	let mut called: Vec<String> = Vec::new();
	for marker in ["client.", "PineClient::"] {
		for part in source.split(marker).skip(1) {
			let name: String = part
				.chars()
				.take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
				.collect();
			called.push(name);
		}
	}
	assert!(!called.is_empty(), "the example never calls the client");
	for name in &called {
		assert!(
			["connect", "read_block"].contains(&name.as_str()),
			"the example calls `{name}`, which is not a read"
		);
	}
	for forbidden in ["TcpStream", "UnixStream", "UdpSocket", "connect_timeout"] {
		let lines: Vec<&str> = source
			.lines()
			.filter(|l| !l.trim_start().starts_with("//"))
			.filter(|l| l.contains(forbidden))
			.collect();
		assert!(
			lines.is_empty(),
			"`{forbidden}` is in the example: {lines:?}"
		);
	}
}

#[test]
fn pine_snapshot_refuses_every_address_that_is_not_loopback() {
	let dir = workdir();
	let file = path_text(&dir.path().join("c.toml"));
	let out = path_text(&dir.path().join("o.snap"));
	let not_loopback = [
		"0.0.0.0:28011",
		"192.0.2.1:28011",
		"8.8.8.8:80",
		"10.1.2.3:1",
		"169.254.1.1:5",
		"255.255.255.255:1",
		"[2001:db8::1]:28011",
		"[::]:28011",
	];
	for address in not_loopback {
		let started = Instant::now();
		let args = strings(&[
			&file,
			"boot",
			&out,
			"--tcp",
			address,
			"--timeout-ms",
			"60000",
		]);
		let result = snap(&args);
		assert_eq!(result.code, 2, "{address}: {}", result.err);
		assert!(
			result.err.contains("not a loopback address"),
			"{address}: {}",
			result.err
		);
		assert_eq!(result.out, "");
		assert!(
			started.elapsed() < Duration::from_secs(2),
			"{address}: it tried to connect"
		);
	}
	// Loopback or not an address at all: refused too, each for its own reason.
	for address in ["[::1]:28011", "127.0.0.2:28011", "127.1.2.3:5"] {
		let result = snap(&strings(&[&file, "boot", &out, "--tcp", address]));
		assert_eq!(result.code, 2, "{address}");
		assert!(
			result.err.contains("127.0.0.1"),
			"{address}: {}",
			result.err
		);
	}
	for address in [
		"localhost:28011",
		"example.org:80",
		"127.0.0.1",
		"127.0.0.1:",
		"127.0.0.1:99999",
		"127.0.0.1:-1",
		":28011",
		"",
		"http://127.0.0.1:28011",
	] {
		let result = snap(&strings(&[&file, "boot", &out, "--tcp", address]));
		assert_eq!(result.code, 2, "{address:?}");
		assert!(
			result.err.contains("address"),
			"{address:?}: {}",
			result.err
		);
	}
	assert!(!dir.path().join("o.snap").exists());
}

#[test]
fn pine_snapshot_accepts_the_loopback_address_of_the_fake_server() {
	let s = setup();
	let args = strings(&["c.toml", "boot", "o.snap", "--tcp", &tcp_of(&s.server)]);
	let options = pine_snapshot::parse_args(&args).expect("a loopback endpoint");
	assert_eq!(
		options.endpoint,
		Some(Endpoint::Tcp {
			port: s.server.port()
		})
	);
	assert_eq!(options.timeout, Duration::from_secs(5));
}

#[test]
fn pine_snapshot_resolves_the_default_endpoint_without_connecting() {
	let options = pine_snapshot::parse_args(&strings(&["c.toml", "boot", "o.snap"]))
		.expect("no endpoint given");
	assert_eq!(options.endpoint, None);
	let none = |_: &str| None;
	assert_eq!(
		pine_snapshot::resolve_endpoint(&options, &none, Platform::Windows),
		Endpoint::Tcp { port: 28011 }
	);
	let runtime = |name: &str| (name == "XDG_RUNTIME_DIR").then(|| "/run/user/1".to_owned());
	assert_eq!(
		pine_snapshot::resolve_endpoint(&options, &runtime, Platform::Linux),
		Endpoint::Unix {
			path: PathBuf::from("/run/user/1").join("pcsx2.sock")
		}
	);
	let explicit = pine_snapshot::parse_args(&strings(&[
		"c.toml",
		"boot",
		"o.snap",
		"--tcp",
		"127.0.0.1:4242",
	]))
	.expect("explicit");
	assert_eq!(
		pine_snapshot::resolve_endpoint(&explicit, &none, Platform::Linux),
		Endpoint::Tcp { port: 4242 }
	);
}

#[test]
fn pine_snapshot_reports_a_closed_port_inside_the_configured_timeout() {
	let s = setup();
	// Port 0 is never listened on, on any system: a connection is refused at once.
	let out = s.dir.path().join("ref.snap");
	let args = strings(&[
		&path_text(&s.checkpoints),
		"boot",
		&path_text(&out),
		"--tcp",
		"127.0.0.1:0",
		"--timeout-ms",
		"500",
	]);
	let result = snap(&args);
	assert_eq!(result.code, 1, "{}", result.err);
	assert_eq!(result.out, "");
	assert!(result.err.starts_with("pine_snapshot: "), "{}", result.err);
	assert!(
		result.elapsed < Duration::from_secs(3),
		"it took {:?}",
		result.elapsed
	);
	assert!(!out.exists(), "a failed run left a file");
	assert_metadata_only(&result.err);
}

#[test]
fn pine_snapshot_gives_up_on_a_silent_server_after_the_configured_timeout() {
	let s = setup_with(Fault::Silent);
	let out = s.dir.path().join("ref.snap");
	let args = strings(&[
		&path_text(&s.checkpoints),
		"boot",
		&path_text(&out),
		"--tcp",
		&tcp_of(&s.server),
		"--timeout-ms",
		"300",
	]);
	let result = snap(&args);
	assert_eq!(result.code, 1, "{}", result.err);
	// The default read timeout is 5 s: finishing sooner shows the option is used.
	assert!(
		result.elapsed < Duration::from_secs(3),
		"{:?}",
		result.elapsed
	);
	assert!(
		result.elapsed >= Duration::from_millis(200),
		"{:?}",
		result.elapsed
	);
	assert!(!out.exists());
}

#[test]
fn pine_snapshot_never_replaces_an_existing_output_file() {
	let s = setup();
	let out = s.dir.path().join("ref.snap");
	std::fs::write(&out, b"keep me").expect("seed");
	let result = snap_against(&s, "boot", &out, &[]);
	assert_eq!(result.code, 1, "{}", result.err);
	assert!(result.err.contains("already exists"), "{}", result.err);
	assert_eq!(std::fs::read(&out).expect("still there"), b"keep me");
	assert!(
		s.server.raw_requests().is_empty(),
		"it connected before it checked the output"
	);
	assert_metadata_only(&result.err);
}

#[test]
fn pine_snapshot_leaves_no_file_when_the_emulator_answers_wrongly() {
	for fault in [
		Fault::FailResult,
		Fault::UnknownResult,
		Fault::WrongShape,
		Fault::ExtraBytes,
		Fault::OversizedSize,
		Fault::CloseMidReply,
	] {
		let s = setup_with(fault);
		let out = s.dir.path().join("ref.snap");
		let result = snap_against(&s, "boot", &out, &[]);
		assert_eq!(result.code, 1, "{fault:?}: {}", result.err);
		assert!(!out.exists(), "{fault:?}: a file was left behind");
		assert_metadata_only(&result.err);
	}
}

#[test]
fn pine_snapshot_checks_its_arguments_before_doing_anything() {
	let dir = workdir();
	let file = path_text(&dir.path().join("c.toml"));
	let out = path_text(&dir.path().join("o.snap"));
	let cases: Vec<(&str, Vec<String>)> = vec![
		("no arguments", strings(&[])),
		("one argument", strings(&[&file])),
		("two arguments", strings(&[&file, "boot"])),
		("four positionals", strings(&[&file, "boot", &out, &out])),
		("unknown flag", strings(&[&file, "boot", &out, "--write"])),
		(
			"flag without value",
			strings(&[&file, "boot", &out, "--tcp"]),
		),
		(
			"both endpoints",
			strings(&[&file, "boot", &out, "--tcp", "127.0.0.1:1", "--socket", "x"]),
		),
		(
			"tcp twice",
			strings(&[
				&file,
				"boot",
				&out,
				"--tcp",
				"127.0.0.1:1",
				"--tcp",
				"127.0.0.1:2",
			]),
		),
		(
			"timeout zero",
			strings(&[&file, "boot", &out, "--timeout-ms", "0"]),
		),
		(
			"timeout too long",
			strings(&[&file, "boot", &out, "--timeout-ms", "600001"]),
		),
		(
			"timeout text",
			strings(&[&file, "boot", &out, "--timeout-ms", "soon"]),
		),
		(
			"timeout negative",
			strings(&[&file, "boot", &out, "--timeout-ms", "-5"]),
		),
	];
	for (name, args) in cases {
		let result = snap(&args);
		assert_eq!(result.code, 2, "{name}: {}", result.err);
		assert_eq!(result.out, "", "{name}");
		assert!(result.err.contains("usage:"), "{name}: {}", result.err);
		assert_metadata_only(&result.err);
	}
	let help = snap(&strings(&["--help"]));
	assert_eq!(help.code, 0);
	assert!(help.out.contains("usage:"));
}

#[test]
fn pine_snapshot_reports_bad_input_files_without_paths_or_names() {
	let s = setup();
	let dir = s.dir.path();
	let out = dir.join("ref.snap");
	let missing_checkpoints = dir.join("missing.toml");
	let broken = dir.join("broken.toml");
	std::fs::write(&broken, "this is [not toml").expect("write");
	let huge = dir.join("huge.toml");
	std::fs::write(&huge, vec![b'#'; 1024 * 1024 + 1]).expect("write");
	let tcp = tcp_of(&s.server);
	let make = |file: &Path, name: &str, output: &Path| {
		snap(&strings(&[
			&path_text(file),
			name,
			&path_text(output),
			"--tcp",
			&tcp,
			"--timeout-ms",
			"2000",
		]))
	};
	let cases = [
		(
			"missing checkpoint file",
			make(&missing_checkpoints, "boot", &out),
		),
		("broken checkpoint file", make(&broken, "boot", &out)),
		("checkpoint file over the cap", make(&huge, "boot", &out)),
		(
			"unknown checkpoint",
			make(&s.checkpoints, "NoSuchCheckpointXYZ", &out),
		),
		(
			"invalid checkpoint name",
			make(&s.checkpoints, "bad name\u{1}", &out),
		),
		(
			"output folder missing",
			make(
				&s.checkpoints,
				"boot",
				&dir.join("nowhere").join("ref.snap"),
			),
		),
		("output is a folder", make(&s.checkpoints, "boot", dir)),
	];
	for (name, result) in cases {
		assert_eq!(result.code, 1, "{name}: {}", result.err);
		assert_eq!(result.out, "", "{name}");
		assert!(
			result.err.starts_with("pine_snapshot: "),
			"{name}: {}",
			result.err
		);
		assert!(
			!result.err.contains("NoSuchCheckpointXYZ"),
			"{name}: {}",
			result.err
		);
		assert_metadata_only(&result.err);
	}
	assert!(!out.exists());
}

#[test]
fn pine_snapshot_prints_no_memory_contents_and_no_path_on_success() {
	let s = setup();
	let out = s.dir.path().join("ref.snap");
	let result = snap_against(&s, "menu", &out, &[]);
	assert_eq!(result.code, 0, "{}", result.err);
	assert_metadata_only(&result.out);
	assert_metadata_only(&result.err);
	assert_eq!(
		result.out,
		"wrote the snapshot of checkpoint menu (ranges 1, bytes 16)\n"
	);
	// The file holds the data; the output of the program does not.
	let stored = std::fs::read(&out).expect("the file");
	assert!(stored.windows(MARKER.len()).any(|w| w == MARKER));
}

// ---- snapshot_diff --------------------------------------------------------

/// Start of the second range of the `boot` checkpoint.
const SECOND: u32 = 0x0010_1000;

/// A snapshot of `checkpoint` with the two `boot` ranges (4096 and 2048 bytes
/// of the memory pattern), after `edit`.
fn write_snap(
	dir: &Path,
	file: &str,
	checkpoint: &str,
	edit: impl Fn(&mut Vec<u8>, &mut Vec<u8>),
) -> PathBuf {
	let (mut first, mut second) = (patterned(4096), patterned(2048));
	edit(&mut first, &mut second);
	let path = dir.join(file);
	SnapshotBuilder::new(checkpoint)
		.range(BASE, &first)
		.range(SECOND, &second)
		.write(&path)
		.expect("write the snapshot");
	path
}

fn diff(args: &[String]) -> Outcome {
	let started = Instant::now();
	let (mut out, mut err) = (Vec::new(), Vec::new());
	let code = snapshot_diff::run(args, &mut out, &mut err);
	outcome(code, &out, &err, started)
}

fn diff_of(dir: &Path, name: &str, a: &Path, b: &Path) -> Outcome {
	diff(&strings(&[
		&path_text(&dir.join("checkpoints.toml")),
		name,
		&path_text(a),
		&path_text(b),
	]))
}

fn diff_dir() -> tempfile::TempDir {
	let dir = workdir();
	std::fs::write(dir.path().join("checkpoints.toml"), CHECKPOINTS).expect("write checkpoints");
	dir
}

fn parsed(text: &str) -> serde_json::Value {
	serde_json::from_str(text).expect("a JSON report")
}

/// The shape rules of the harness's own privacy test: only these keys, names
/// are short printable text and no array looks like bytes.
fn scan_report(value: &serde_json::Value, depth: usize) {
	const ALLOWED: [&str; 9] = [
		"checkpoints_compared",
		"first_divergence",
		"checkpoint",
		"first_address",
		"mismatch_bytes",
		"range_length",
		"runs",
		"runs_omitted",
		"address",
	];
	assert!(depth < 8, "the report nests too deeply");
	match value {
		serde_json::Value::String(s) => {
			assert!(s.chars().count() <= 64, "a string longer than a name");
			assert!(s.chars().all(|c| (' '..='~').contains(&c)), "unprintable");
		}
		serde_json::Value::Array(items) => {
			assert!(items.len() <= 64, "array too long");
			let small = !items.is_empty()
				&& items
					.iter()
					.all(|i| i.as_u64().is_some_and(|n| u8::try_from(n).is_ok()));
			assert!(!small, "the array looks like a byte array");
			for item in items {
				scan_report(item, depth + 1);
			}
		}
		serde_json::Value::Object(map) => {
			for (key, inner) in map {
				assert!(
					ALLOWED.contains(&key.as_str()) || key == "length",
					"unexpected key {key}"
				);
				scan_report(inner, depth + 1);
			}
		}
		_ => {}
	}
}

#[test]
fn snapshot_diff_exits_0_for_equal_snapshots_and_prints_a_clean_report() {
	let dir = diff_dir();
	let a = write_snap(dir.path(), "a.snap", "boot", |_, _| {});
	let b = write_snap(dir.path(), "b.snap", "boot", |_, _| {});
	let result = diff_of(dir.path(), "boot", &a, &b);
	assert_eq!(result.code, 0, "{}", result.err);
	assert_eq!(
		result.out,
		"{\"checkpoints_compared\":1,\"first_divergence\":null}\n"
	);
	assert_eq!(result.err, "");
	assert_eq!(diff_of(dir.path(), "boot", &a, &a).code, 0);
}

#[test]
fn snapshot_diff_reports_a_planted_difference_at_its_address_with_run_counts() {
	let dir = diff_dir();
	let a = write_snap(dir.path(), "a.snap", "boot", |_, _| {});
	let b = write_snap(dir.path(), "b.snap", "boot", |first, _| {
		for byte in &mut first[100..104] {
			*byte ^= 0xFF;
		}
		first[200] ^= 0x55;
	});
	let result = diff_of(dir.path(), "boot", &a, &b);
	assert_eq!(result.code, 1, "{}", result.err);
	assert_eq!(result.err, "");
	let report = parsed(&result.out);
	let d = &report["first_divergence"];
	assert_eq!(report["checkpoints_compared"], 1);
	assert_eq!(d["checkpoint"], "boot");
	assert_eq!(d["first_address"], BASE + 100);
	assert_eq!(d["mismatch_bytes"], 5);
	assert_eq!(d["range_length"], 4096);
	assert_eq!(d["runs_omitted"], 0);
	assert_eq!(
		d["runs"],
		serde_json::json!([
			{ "address": BASE + 100, "length": 4 },
			{ "address": BASE + 200, "length": 1 },
		])
	);
	scan_report(&report, 0);
	assert_metadata_only(&result.out);
}

#[test]
fn snapshot_diff_stops_at_the_first_range_that_differs() {
	let dir = diff_dir();
	let a = write_snap(dir.path(), "a.snap", "boot", |_, _| {});
	let both = write_snap(dir.path(), "b.snap", "boot", |first, second| {
		second[8] ^= 0x01;
		first[4000] ^= 0x01;
	});
	let report = parsed(&diff_of(dir.path(), "boot", &a, &both).out);
	assert_eq!(report["first_divergence"]["first_address"], BASE + 4000);
	assert_eq!(report["first_divergence"]["mismatch_bytes"], 1);
	let later = write_snap(dir.path(), "c.snap", "boot", |_, second| second[8] ^= 0x01);
	let report = parsed(&diff_of(dir.path(), "boot", &a, &later).out);
	assert_eq!(report["first_divergence"]["first_address"], SECOND + 8);
	assert_eq!(report["first_divergence"]["range_length"], 2048);
}

#[test]
fn snapshot_diff_output_is_bounded_whatever_the_number_of_differences() {
	let dir = diff_dir();
	let a = write_snap(dir.path(), "a.snap", "boot", |_, _| {});
	let b = write_snap(dir.path(), "b.snap", "boot", |first, _| {
		for byte in first.iter_mut().step_by(2) {
			*byte ^= 0xFF;
		}
	});
	let result = diff_of(dir.path(), "boot", &a, &b);
	assert_eq!(result.code, 1);
	assert!(
		result.out.len() < 4096,
		"{} bytes of output",
		result.out.len()
	);
	let report = parsed(&result.out);
	assert_eq!(report["first_divergence"]["mismatch_bytes"], 2048);
	let omitted = report["first_divergence"]["runs_omitted"].as_u64();
	assert!(omitted.is_some_and(|n| n > 0), "{omitted:?}");
	scan_report(&report, 0);
}

#[test]
fn snapshot_diff_output_holds_no_byte_values_and_no_path() {
	let dir = diff_dir();
	let a = write_snap(dir.path(), "a.snap", "boot", |_, _| {});
	let b = write_snap(dir.path(), "b.snap", "boot", |first, _| {
		first[16..24].copy_from_slice(b"PLANTED!");
	});
	let result = diff_of(dir.path(), "boot", &a, &b);
	assert_eq!(result.code, 1);
	assert_metadata_only(&result.out);
	assert_metadata_only(&result.err);
	assert!(!result.out.contains("PLANTED"));
	let planted: Vec<String> = b"PLANTED!".iter().map(u8::to_string).collect();
	assert!(!result.out.contains(&planted.join(",")));
	let hex = "504c414e54454421";
	assert!(!result.out.to_lowercase().contains(hex));
}

#[test]
fn snapshot_diff_refuses_a_checkpoint_name_that_the_snapshots_do_not_carry() {
	let dir = diff_dir();
	let boot_a = write_snap(dir.path(), "a.snap", "boot", |_, _| {});
	let boot_b = write_snap(dir.path(), "b.snap", "boot", |_, _| {});
	let menu = dir.path().join("menu.snap");
	SnapshotBuilder::new("menu")
		.range(BASE, &patterned(16))
		.write(&menu)
		.expect("write");
	let cases = [
		(
			"asked for another checkpoint",
			diff_of(dir.path(), "menu", &boot_a, &boot_b),
		),
		(
			"one snapshot is another checkpoint",
			diff_of(dir.path(), "boot", &boot_a, &menu),
		),
		(
			"both are another checkpoint",
			diff_of(dir.path(), "boot", &menu, &menu),
		),
		(
			"not in the checkpoint file",
			diff_of(dir.path(), "NoSuchCheckpointXYZ", &boot_a, &boot_b),
		),
		(
			"invalid name",
			diff_of(dir.path(), "bad name\u{1}", &boot_a, &boot_b),
		),
	];
	for (name, result) in cases {
		assert_eq!(result.code, 2, "{name}: {}", result.out);
		assert_eq!(result.out, "", "{name}");
		assert!(
			result.err.starts_with("snapshot_diff: "),
			"{name}: {}",
			result.err
		);
		assert!(
			!result.err.contains("NoSuchCheckpointXYZ"),
			"{name}: {}",
			result.err
		);
		assert_metadata_only(&result.err);
	}
}

#[test]
fn snapshot_diff_reports_unreadable_input_as_an_error_not_as_a_difference() {
	let dir = diff_dir();
	let good = write_snap(dir.path(), "a.snap", "boot", |_, _| {});
	let missing = dir.path().join("missing.snap");
	let garbage = dir.path().join("garbage.snap");
	std::fs::write(&garbage, patterned(500)).expect("write");
	let retired = dir.path().join("retired.snap");
	std::fs::write(&retired, b"RFSNAP1\0\x01\0\0\0").expect("write");
	let cut = dir.path().join("cut.snap");
	let bytes = std::fs::read(&good).expect("read");
	std::fs::write(&cut, &bytes[..bytes.len() / 2]).expect("write");
	let empty = dir.path().join("empty.snap");
	std::fs::write(&empty, b"").expect("write");
	let short_range = dir.path().join("short.snap");
	SnapshotBuilder::new("boot")
		.range(BASE, &patterned(100))
		.write(&short_range)
		.expect("write");
	let no_checkpoint_file = diff(&strings(&[
		&path_text(&dir.path().join("nothing.toml")),
		"boot",
		&path_text(&good),
		&path_text(&good),
	]));
	let mut cases = vec![("no checkpoint file", no_checkpoint_file)];
	for (name, bad) in [
		("missing", &missing),
		("garbage", &garbage),
		("retired format", &retired),
		("cut short", &cut),
		("empty", &empty),
		("range not stored", &short_range),
	] {
		cases.push((name, diff_of(dir.path(), "boot", &good, bad)));
		cases.push((name, diff_of(dir.path(), "boot", bad, &good)));
	}
	for (name, result) in cases {
		assert_eq!(result.code, 2, "{name}: {}", result.out);
		assert_eq!(result.out, "", "{name}");
		assert!(
			result.err.starts_with("snapshot_diff: "),
			"{name}: {}",
			result.err
		);
		assert_metadata_only(&result.err);
	}
}

#[test]
fn snapshot_diff_checks_its_arguments() {
	let dir = diff_dir();
	let f = path_text(&dir.path().join("checkpoints.toml"));
	let cases: Vec<(&str, Vec<String>)> = vec![
		("none", strings(&[])),
		("three", strings(&[&f, "boot", "a"])),
		("five", strings(&[&f, "boot", "a", "b", "c"])),
		("flag", strings(&[&f, "boot", "a", "b", "--force"])),
	];
	for (name, args) in cases {
		let result = diff(&args);
		assert_eq!(result.code, 2, "{name}");
		assert_eq!(result.out, "", "{name}");
		assert!(result.err.contains("usage:"), "{name}: {}", result.err);
		assert_metadata_only(&result.err);
	}
	let help = diff(&strings(&["--help"]));
	assert_eq!(help.code, 0);
	assert!(help.out.contains("usage:"));
}

#[test]
fn snapshot_diff_source_reads_files_only_and_writes_nothing() {
	let source = include_str!("../examples/snapshot_diff.rs");
	let code: Vec<&str> = source
		.lines()
		.filter(|l| !l.trim_start().starts_with("//"))
		.collect();
	for forbidden in [
		"PineClient",
		"PineSource",
		"TcpStream",
		"UnixStream",
		"std::net",
		"fs::write",
		"File::create",
		"OpenOptions",
		"remove_file",
		"create_dir",
	] {
		let lines: Vec<&&str> = code.iter().filter(|l| l.contains(forbidden)).collect();
		assert!(
			lines.is_empty(),
			"`{forbidden}` is in the example: {lines:?}"
		);
	}
}

#[test]
fn snapshot_diff_never_touches_the_snapshot_files() {
	let dir = diff_dir();
	let a = write_snap(dir.path(), "a.snap", "boot", |_, _| {});
	let b = write_snap(dir.path(), "b.snap", "boot", |first, _| first[1] ^= 1);
	let before = (
		std::fs::read(&a).expect("read"),
		std::fs::read(&b).expect("read"),
	);
	let _ = diff_of(dir.path(), "boot", &a, &b);
	assert_eq!(std::fs::read(&a).expect("read"), before.0);
	assert_eq!(std::fs::read(&b).expect("read"), before.1);
}
