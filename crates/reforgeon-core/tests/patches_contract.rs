//! The public contract of the patch store (EPIC-011 section 7): this file names only the items
//! of that section, so a rename or a removal breaks it. It also checks that the crate holds no
//! network crate and no `unsafe`.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::path::{Path, PathBuf};

use reforgeon_core::{
	BootExecutable, Candidate, Core, CoreError, CoreOptions, EnabledFile, EnabledSet, ErrorCode,
	Extra, GameId, HasErrorCode, IdentityRecord, ImageInfo, LookupDisclosure, LookupLimits,
	LookupOutcome, LookupRequest, MAX_CANDIDATES, MAX_INDEX_BYTES, MAX_LINE_BYTES,
	MAX_LOOKUP_BYTES, MAX_PATCH_BYTES, MAX_PATCH_LINES, MAX_PATCHES_PER_GAME, MAX_STORED_BYTES,
	NewPatch, PatchListing, PatchProvider, PatchRejection, PatchStatus, PatchView, PatchesApi,
	ProviderError, RejectReason, RejectedCandidate, validate_patch_bytes, validate_patch_name,
	validate_patch_text,
};

struct Provider;

impl PatchProvider for Provider {
	fn id(&self) -> &'static str {
		"contract-test"
	}
	fn recipient(&self) -> &'static str {
		"provider.example.invalid"
	}
	fn candidates(
		&self,
		request: &LookupRequest,
		limits: &LookupLimits,
	) -> Result<Vec<Candidate>, ProviderError> {
		assert_eq!(request.serial, "SLUS-21672");
		assert_eq!(request.executable_crc.len(), 8);
		assert_eq!(limits.max_candidates, MAX_CANDIDATES);
		assert_eq!(limits.max_bytes, MAX_LOOKUP_BYTES);
		Ok(vec![Candidate {
			name: "synthetic-c.pnach".to_owned(),
			bytes: b"synthetic\n".to_vec(),
			description: String::new(),
			author: String::new(),
		}])
	}
}

fn open() -> (tempfile::TempDir, Core, GameId) {
	let dir = tempfile::tempdir().expect("tempdir");
	let core = Core::open(CoreOptions {
		data_dir: dir.path().join("data"),
		offline: false,
	})
	.expect("open");
	let identity = IdentityRecord {
		schema_version: 1,
		game_id: "SLUS-21672".to_owned(),
		region: "NTSC-U".to_owned(),
		disc_version: None,
		media: "dvd".to_owned(),
		boot_executable: BootExecutable {
			name: "SLUS_216.72".to_owned(),
			size_bytes: 1024,
		},
		video_mode: None,
		image: ImageInfo {
			format: "iso".to_owned(),
			size_bytes: 4096,
			sha256: "a".repeat(64),
		},
		identified_at: "2026-11-28T12:00:00Z".to_owned(),
		tool_version: "0.1.0".to_owned(),
		serial_raw: None,
		volume_id: None,
		extra: Extra::new(),
	};
	core.library().add(&identity, "/x/a.iso").expect("add game");
	(dir, core, GameId::new("SLUS-21672").expect("id"))
}

#[test]
fn the_section_7_surface_works_end_to_end() {
	let (dir, core, id) = open();
	let api: PatchesApi<'_> = core.patches();
	let file: PathBuf = dir.path().join("synthetic-a.pnach");
	fs::write(&file, b"synthetic-line-1\n").expect("write");

	let added: PatchView = api
		.add(
			&id,
			&file,
			NewPatch {
				description: "synthetic".to_owned(),
				author: "someone".to_owned(),
			},
		)
		.expect("add");
	assert_eq!(added.status, PatchStatus::Ok);
	assert!(!added.enabled);
	assert_eq!(added.origin, "user");
	assert_eq!(added.size_bytes, 17);
	assert_eq!(added.sha256.len(), 64);
	assert_eq!(added.description, "synthetic");
	assert_eq!(added.author, "someone");
	assert_eq!(added.declared_crc, None);
	assert_eq!(added.disc_version, None);
	assert_eq!(added.added_at.len(), 20);

	let shown: PatchView = api.show(&id, "synthetic-a.pnach").expect("show");
	assert_eq!(shown, added);
	assert!(
		api.set_enabled(&id, "synthetic-a.pnach", true)
			.expect("on")
			.enabled
	);

	let listing: PatchListing = api.list(&id).expect("list");
	assert_eq!(listing.game_id, "SLUS-21672");
	assert_eq!(listing.patches.len(), 1);
	assert_eq!(listing.unregistered.len(), 0);
	assert!(listing.ignored >= 1);
	let set: EnabledSet = api.enabled_set(&id).expect("set");
	assert_eq!(set.sha256, listing.patch_set_sha256);
	let first: &EnabledFile = set.files.first().expect("one file");
	assert!(first.path.is_absolute());
	assert_eq!(first.sha256, added.sha256);

	let dest = dir.path().join("copy.pnach");
	let bytes: u64 = api.export(&id, "synthetic-a.pnach", &dest).expect("export");
	assert_eq!(bytes, 17);
	api.remove(&id, "synthetic-a.pnach").expect("remove");
	assert_eq!(
		api.show(&id, "synthetic-a.pnach")
			.err()
			.and_then(|e| e.code()),
		Some(ErrorCode::PATCH_NOT_FOUND.as_str())
	);
}

#[test]
fn the_lookup_surface_keeps_its_gate_and_its_shapes() {
	let (_dir, core, id) = open();
	let api = core.patches();
	let gate: Result<(), CoreError> = api.lookup_gate(&id);
	assert_eq!(
		gate.err().and_then(|e| e.code()),
		Some(ErrorCode::NET_DISABLED.as_str())
	);
	core.settings()
		.set("network.allow_patch_lookup", "true", None)
		.expect("global");
	core.settings()
		.set("network.allow_patch_lookup", "true", Some(&id))
		.expect("game");
	let outcome: LookupOutcome = api.lookup(&id, &Provider, "ABCDEF12").expect("lookup");
	assert_eq!(outcome.stored, ["synthetic-c.pnach"]);
	let rejected: Vec<RejectedCandidate> = outcome.rejected;
	assert_eq!(rejected.len(), 0);
	assert!(!api.show(&id, "synthetic-c.pnach").expect("stored").enabled);
	let disclosure = LookupDisclosure::of(&Provider);
	assert_eq!(disclosure.fields, ["serial", "executable_crc"]);
	assert_eq!(disclosure.recipient, "provider.example.invalid");
	for error in [
		ProviderError::Unreachable,
		ProviderError::BadResponse,
		ProviderError::LimitExceeded,
		ProviderError::Tls,
	] {
		assert_ne!(Some(error), None);
	}
}

#[test]
fn the_pure_functions_and_constants_are_the_documented_ones() {
	let bad: PatchRejection = validate_patch_bytes(b"a\nsecret\0c\n").expect_err("nul");
	assert_eq!(bad.line, Some(2));
	assert_eq!(bad.reason, RejectReason::NulByte);
	assert!(!bad.to_string().contains("secret"));
	assert!(validate_patch_bytes(b"ok\n").is_ok());
	assert!(validate_patch_name("a.pnach").is_ok());
	assert!(validate_patch_name("../a.pnach").is_err());
	assert!(validate_patch_text("plain", 200).is_ok());
	assert!(validate_patch_text("a\nb", 200).is_err());
	assert_eq!(MAX_PATCH_BYTES, 1_048_576);
	assert_eq!(MAX_PATCH_LINES, 20_000);
	assert_eq!(MAX_LINE_BYTES, 2_048);
	assert_eq!(MAX_PATCHES_PER_GAME, 256);
	assert_eq!(MAX_STORED_BYTES, 16_777_216);
	assert_eq!(MAX_CANDIDATES, 64);
	assert_eq!(MAX_LOOKUP_BYTES, 8_388_608);
	assert_eq!(MAX_INDEX_BYTES, 1_048_576);
	for (status, text) in [
		(PatchStatus::Ok, "ok"),
		(PatchStatus::Incompatible, "incompatible"),
		(PatchStatus::Changed, "changed"),
		(PatchStatus::Missing, "missing"),
	] {
		assert_eq!(status.as_str(), text);
		assert_eq!(
			serde_json::to_value(status).expect("json"),
			serde_json::Value::from(text)
		);
	}
	for (code, text) in [
		(ErrorCode::PATCH_REJECTED, "RF-PATCH-001"),
		(ErrorCode::PATCH_NOT_FOUND, "RF-PATCH-002"),
		(ErrorCode::PATCH_CONFLICT, "RF-PATCH-003"),
		(ErrorCode::PATCH_NO_PROVIDER, "RF-PATCH-004"),
		(ErrorCode::PATCH_EXPORT_EXISTS, "RF-PATCH-005"),
		(ErrorCode::PATCH_NOT_ENABLEABLE, "RF-PATCH-006"),
	] {
		assert_eq!(code.as_str(), text);
		assert_eq!(reforgeon_core::exit_code_for(text), Some(1));
	}
}

/// Crates that would open a socket or speak TLS or HTTP.
const NETWORK_CRATES: &[&str] = &[
	"reqwest",
	"hyper",
	"ureq",
	"curl",
	"isahc",
	"surf",
	"attohttpc",
	"openssl",
	"native-tls",
	"rustls",
	"tokio",
	"async-std",
	"socket2",
	"mio",
	"h2",
	"tungstenite",
];

fn manifest_dir() -> PathBuf {
	PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn the_manifest_holds_no_network_crate() {
	let manifest = fs::read_to_string(manifest_dir().join("Cargo.toml")).expect("manifest");
	let dependencies: Vec<&str> = manifest
		.lines()
		.map(str::trim)
		.filter_map(|l| l.split(['=', ' ']).next())
		.collect();
	for name in NETWORK_CRATES {
		assert!(!dependencies.contains(name), "{name} is a network crate");
	}
	let lock = fs::read_to_string(manifest_dir().join("../../Cargo.lock")).expect("lock file");
	let core_block = lock
		.split("[[package]]")
		.find(|b| b.contains("name = \"reforgeon-core\""))
		.expect("the core package");
	for name in NETWORK_CRATES {
		assert!(
			!core_block.contains(&format!("\"{name}\"")),
			"{name} is a dependency of reforgeon-core"
		);
	}
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
	for entry in fs::read_dir(dir).expect("read dir").flatten() {
		let path = entry.path();
		if path.is_dir() {
			rust_files(&path, out);
		} else if path.extension().is_some_and(|e| e == "rs") {
			out.push(path);
		}
	}
}

#[test]
fn the_patch_modules_hold_no_unsafe_and_no_socket() {
	let mut files = Vec::new();
	rust_files(&manifest_dir().join("src/patches"), &mut files);
	files.push(manifest_dir().join("src/user_path.rs"));
	files.push(manifest_dir().join("src/core_patches.rs"));
	let needle = ["uns", "afe "].concat();
	assert!(files.len() >= 12);
	for file in files {
		let text = fs::read_to_string(&file).expect("source");
		for line in text.lines().map(str::trim).filter(|l| !l.starts_with("//")) {
			assert!(!line.contains(&needle), "{file:?}: {line}");
			assert!(!line.contains("TcpStream"), "{file:?}: {line}");
			assert!(!line.contains("UdpSocket"), "{file:?}: {line}");
			assert!(!line.contains("std::net"), "{file:?}: {line}");
		}
	}
}
