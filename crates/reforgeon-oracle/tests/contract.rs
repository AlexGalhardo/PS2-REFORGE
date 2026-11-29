//! Contract test: the items of the epic's section 7, used end to end through
//! the crate root only (fake server, snapshot, harness, report).

#![cfg(feature = "test-support")]
#![expect(
	clippy::expect_used,
	reason = "test helpers outside #[test] functions fail the test by panicking"
)]

use std::path::PathBuf;

use reforgeon_oracle::{
	Checkpoint, CheckpointFile, Endpoint, FakePineServer, Harness, MemoryRange, OracleError,
	PineClient, PineSource, Platform, SnapshotFileSource, StateSource, Stepper, Timeouts,
	default_endpoint, diff_ranges, write_snapshot,
};

const BASE: u32 = 0x0010_0000;

fn image() -> Vec<u8> {
	(0..8192_u32).map(|i| i.to_le_bytes()[0] ^ 0x5A).collect()
}

/// A reference side: live PINE source, nothing to step.
struct Reference(PineSource);

impl StateSource for Reference {
	fn read(&mut self, checkpoint: &str, range: &MemoryRange) -> Result<Vec<u8>, OracleError> {
		self.0.read(checkpoint, range)
	}
}

impl Stepper for Reference {
	fn advance_to(&mut self, _checkpoint: &str) -> Result<(), OracleError> {
		Ok(())
	}
}

/// A candidate side: advancing rewrites the snapshot file, as a runner would.
struct Candidate {
	source: SnapshotFileSource,
	path: PathBuf,
	corrupt_at: Option<(String, usize)>,
}

impl StateSource for Candidate {
	fn read(&mut self, checkpoint: &str, range: &MemoryRange) -> Result<Vec<u8>, OracleError> {
		self.source.read(checkpoint, range)
	}
}

impl Stepper for Candidate {
	fn advance_to(&mut self, checkpoint: &str) -> Result<(), OracleError> {
		let mut bytes = image();
		if let Some((name, offset)) = &self.corrupt_at
			&& name == checkpoint
			&& let Some(b) = bytes.get_mut(*offset)
		{
			*b ^= 0xFF;
		}
		let range = MemoryRange {
			address: BASE,
			length: u32::try_from(bytes.len()).map_err(|_| OracleError::Stepper("size".into()))?,
		};
		write_snapshot(&self.path, checkpoint, &[(range, bytes)])
			.map_err(|e| OracleError::Stepper(e.to_string()))
	}
}

fn checkpoints() -> CheckpointFile {
	CheckpointFile::from_toml(
		r#"
[[checkpoint]]
name = "boot"
ranges = [{ address = 0x100000, length = 4096 }]

[[checkpoint]]
name = "menu"
ranges = [{ address = 0x100000, length = 8192 }]

[[checkpoint]]
name = "ingame"
ranges = [{ address = 0x100000, length = 8192 }]
"#,
	)
	.expect("valid checkpoint file")
}

fn setup(
	corrupt_at: Option<(String, usize)>,
) -> (
	FakePineServer,
	tempfile::TempDir,
	Harness<Reference, Candidate>,
) {
	let server = FakePineServer::builder()
		.memory(BASE, &image())
		.version("fake")
		.title("Synthetic")
		.game_id("TEST-00001")
		.start()
		.expect("fake server");
	let client = PineClient::connect(&server.endpoint(), &Timeouts::default()).expect("connect");
	let dir = tempfile::tempdir().expect("tempdir");
	let path = dir.path().join("candidate.rfsnap");
	let range = MemoryRange {
		address: BASE,
		length: 8192,
	};
	write_snapshot(&path, "boot", &[(range, image())]).expect("seed snapshot");
	let candidate = Candidate {
		source: SnapshotFileSource::open(&path).expect("open snapshot"),
		path,
		corrupt_at,
	};
	let harness = Harness::new(Reference(PineSource::new(client)), candidate, checkpoints());
	(server, dir, harness)
}

#[test]
fn identical_states_compare_every_checkpoint() {
	let (_server, _dir, mut harness) = setup(None);
	let report = harness.run().expect("run");
	assert_eq!(report.checkpoints_compared, 3);
	assert_eq!(report.first_divergence, None);
	assert_eq!(
		report.to_json(),
		r#"{"checkpoints_compared":3,"first_divergence":null}"#
	);
}

#[test]
fn a_planted_difference_is_found_at_its_checkpoint_and_address() {
	let (_server, _dir, mut harness) = setup(Some(("menu".to_owned(), 0x123)));
	let report = harness.run().expect("run");
	assert_eq!(report.checkpoints_compared, 2);
	let d = report.first_divergence.as_ref().expect("divergence");
	assert_eq!(d.checkpoint, "menu");
	assert_eq!(d.first_address, BASE + 0x123);
	assert_eq!(d.mismatch_bytes, 1);
	assert_eq!(d.range_length, 8192);
	assert_eq!(d.runs, vec![(BASE + 0x123, 1)]);
	let json = report.to_json();
	assert!(json.contains(r#""checkpoint":"menu""#));
	assert!(json.contains(&format!(r#""first_address":{}"#, BASE + 0x123)));
}

#[test]
fn client_reads_metadata_and_values_from_the_fake_server() {
	let server = FakePineServer::builder()
		.memory(BASE, &image())
		.version("fake")
		.title("Synthetic")
		.game_id("TEST-00001")
		.start()
		.expect("fake server");
	let mut client =
		PineClient::connect(&server.endpoint(), &Timeouts::default()).expect("connect");
	assert_eq!(client.version().expect("version"), "fake");
	assert_eq!(client.title().expect("title"), "Synthetic");
	assert_eq!(client.game_id().expect("id"), "TEST-00001");
	assert_eq!(client.read8(BASE).expect("read8"), image()[0]);
	assert_eq!(
		client.read_block(BASE, 100).expect("block"),
		image()[..100].to_vec()
	);
}

#[test]
fn endpoint_resolution_and_diff_are_public_and_pure() {
	let env = |k: &str| (k == "XDG_RUNTIME_DIR").then(|| "/run/user/1000".to_owned());
	assert_eq!(
		default_endpoint(&env, Platform::Linux),
		Endpoint::Unix {
			path: PathBuf::from("/run/user/1000").join("pcsx2.sock")
		}
	);
	assert_eq!(
		default_endpoint(&env, Platform::Windows),
		Endpoint::Tcp { port: 28011 }
	);
	let result = diff_ranges(&[1, 2, 3], &[1, 9, 3], 0x10, &[], 4);
	assert_eq!(result.first_address, Some(0x11));
	assert_eq!(result.runs, vec![(0x11, 1)]);
}

#[test]
fn checkpoint_files_with_unknown_content_are_rejected() {
	let err = CheckpointFile::from_toml("[[checkpoint]]\nname = \"a\"\nranges = []\n")
		.expect_err("empty ranges");
	assert_eq!(err.kind(), "setup");
	let c = Checkpoint {
		name: "x".into(),
		ranges: vec![MemoryRange {
			address: 0,
			length: 4,
		}],
	};
	assert!(c.validate().is_ok());
}
