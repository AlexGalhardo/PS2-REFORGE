# EPIC-014: Oracle and differential test harness

## Summary

- Not scheduled for the first autonomous session. Wave B spare slot: it starts only if a senior slot is free while EPIC-007 delivery 2 runs; otherwise it moves to a later wave. It creates a new crate, `reforgeon-oracle`, and touches nothing else, so it can run beside any other epic.
- Delivers a read-only client for the PINE protocol of a reference emulator, a state-source abstraction, a checkpoint definition, a bounded diff engine and a harness that reports the first divergence between a reference state and a recompiled-game state at fixed checkpoints.
- The oracle runs as a separate process and is never shipped; reports contain addresses, lengths and counts only, never memory contents.
- Thirteen tasks (`TASK-120` to `TASK-132`), one commit each, tested against an in-process fake PINE server and synthetic state dumps. No emulator is started and nothing is downloaded.
- Reading the reference emulator's savestate format needs a decompression dependency outside the allow-list and is excluded (roadmap blocker B-4).

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-014` |
| Name | Oracle and differential test harness |
| Phase | 3 Compatibility Expansion (infrastructure usable earlier) |
| Milestone | none (phase 3; supports M1a evidence indirectly) |
| Priority | P2 |
| Size | M |
| Owner role | Senior, Rust systems (protocols, test infrastructure) |
| Status | `TODO` |
| Depends on | `EPIC-001` (done); no other epic |
| Crates touched | `crates/reforgeon-oracle/` (new crate, directory created by this epic) |
| Branch | `epic/014-oracle-harness` |
| Target release | `v0.2.0` (planned); `v0.1.0` only if the commit count of the release branch stays under the cap (roadmap section 1) |
| Wave | B (spare slot) |
| Task identifier block | `TASK-120` to `TASK-139` (`TASK-120` to `TASK-132` used) |

## 2. Objective

After this epic, a test can open a connection to a reference emulator through PINE (or to the in-process fake server), read memory ranges, compare them with a second state source (a snapshot file written by a recompiled-game runner, or another PINE endpoint), and obtain a bounded, privacy-preserving `Divergence` report that names the first checkpoint, address range and byte count where the two differ.

## 3. Value

Provides the oracle half of differential testing for compiler correctness, the first tool that can say where a recompiled game diverges from a trusted reference, and the foundation for automated evidence of levels C4 and above (EPIC-006).

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-COMPAT-012` | Harness comparing recompiled-game state with an oracle at fixed checkpoints and reporting the first divergence | ADR-0008 | none (the SDD is to be written as the first step if the maintainers want one; the design below is the specification) |
| `FR-VISION-008` | Oracle runs as a separate process used only by tests | ADR-0008 | none |
| `FR-VISION-012` (infrastructure part) | Differential tooling for the own-engine gate | ADR-0003, ADR-0008 | none |
| `FR-INPUT-008` (infrastructure part) | State comparison under recorded input needs this harness; recording itself is EPIC-013 | ADR-0008 | none |
| `NFR-PERF-001` to `NFR-PERF-003` (measurement support) | Not delivered here; checkpoint timing hooks are left to the performance epic | ADR-0008 | none |

## 5. Scope and out of scope

### 5.1 In scope

- PINE wire codec, transports (loopback TCP and Unix socket), read-only client.
- `FakePineServer` for tests.
- Checkpoint and memory-range definitions with caps, `StateSource` trait, `PineSource`, `SnapshotFileSource` with an own documented dump format.
- Diff engine, harness runner with a `Stepper` trait, divergence report, privacy and property tests.

### 5.2 Out of scope

- Launching or controlling the emulator process, savestate reading (blocker B-4), writing to emulator memory (the client has no write API on purpose), CPU register comparison (PINE exposes none), audio and video comparison, the producer of snapshot files inside a runner (a later runtime epic), any CLI command.

### 5.3 File scope

- May create and edit: everything under `crates/reforgeon-oracle/`. The workspace picks the crate up through `members = ["crates/*"]`.
- Root `Cargo.toml` is never edited. `Cargo.lock` changes only through `cargo` when adding `serde`, `serde_json` and `toml` (dependencies) and `proptest` and `tempfile` (dev-dependencies) to the new manifest; list them in the hand-off.
- The crate depends on no other workspace crate and no workspace crate depends on it.
- Not allowed: any other crate or shared file.

## 6. Design

| Id | Question | Decision |
| --- | --- | --- |
| D-1 | Protocol source | The PINE protocol is implemented from the emulator project's public protocol description. The first action of `TASK-121` is to write the opcode table and framing rules into the module documentation with the section of the public description they came from. If that description cannot be consulted read-only, stop (section 17); never guess a protocol |
| D-2 | Layout planned from that description | Request: 4-byte little-endian total size including the size field, 1-byte opcode, arguments; reply: 4-byte size, 1-byte result code (success or failure), data. Opcodes used: read 8, 16, 32, 64 bits, batch, version, status, title, game identifier. No write opcode is exposed (D-3). The codec treats every size field as hostile (cap) |
| D-3 | Safety | The client API is read-only by construction: no function can emit a write, load-state or save-state opcode. A test enumerates the public methods and fails if a name contains `write`, `load_state` or `save_state` |
| D-4 | Transport | Windows: loopback TCP, default slot 28011 (slot offset configurable). Unix: `std::os::unix::net::UnixStream` to the socket path resolved from an injected environment (runtime directory, temporary directory). Only loopback addresses are accepted; a non-loopback address is refused. Timeouts on every read and write |
| D-5 | State model | Memory only. A `Checkpoint` is a named list of `MemoryRange { address: u32, length: u32 }` with caps (at most 64 ranges, 16 MiB per range, 64 MiB per checkpoint). Registers are not available through PINE and are out of scope |
| D-6 | Snapshot format | `RFSNAP2` (TD-027; `RFSNAP1` is retired and refused with a message asking for regeneration): 8-byte magic, `u8` checkpoint name length (1 to 64), the name (checked with `validate_name`), `u32` little-endian range count, then per range `u32` address, `u32` length, bytes; written and read by `SnapshotFileSource` with the same caps; documented in the module. Producers outside this crate come later |
| D-7 | Privacy | `Divergence` and every serialised report hold addresses, lengths, counts and checkpoint names only; no byte values. Names are length-capped and printable. A test scans the serialised report for byte arrays |
| D-8 | Error codes | This crate is developer tooling, not user-facing; it uses its own `OracleError` with no `RF-` codes (the registry of SDD-000 has no area for it). If the maintainers want codes, the registry gets an area first |
| D-9 | Dependencies | `serde` (observed stable `1.0.229`), `serde_json` (`1.0.154`), `toml` (`1.2.3`); dev-only `proptest` (`1.12.0`), `tempfile` (`3.27.0`). Hand-written errors, no `thiserror` |

Layout planned: `error.rs`, `wire.rs`, `transport.rs`, `client.rs`, `fake.rs` (feature `test-support`), `checkpoint.rs`, `source.rs`, `snapshot.rs`, `diff.rs`, `harness.rs`, `report.rs`.

## 7. Public contracts

Later epics (the runtime and performance work, the compatibility lab) rely on exactly these items, exported from `reforgeon_oracle` (updated at integration to the implemented names: `validate`, `validate_name`, `runs_omitted`, `MAX_MASK_RANGES`):

```rust
// planned; crate reforgeon-oracle
pub enum OracleError { /* transport, protocol, limit, source, mismatch-setup variants; Display without host paths */ }
pub struct MemoryRange { pub address: u32, pub length: u32 }                    // MemoryRange::validate() (non-empty, per-range cap, inside 32 bits)
pub struct Checkpoint { pub name: String, pub ranges: Vec<MemoryRange> }
pub struct CheckpointFile { pub checkpoints: Vec<Checkpoint> }                  // CheckpointFile::from_toml(&str) with caps; validate(), also run by the harness
pub fn validate_name(name: &str) -> Result<(), OracleError>;                     // checkpoint names
pub trait StateSource { fn read(&mut self, checkpoint: &str, range: &MemoryRange) -> Result<Vec<u8>, OracleError>; }
pub struct PineSource;                                                          // PineSource::new(PineClient)
pub struct SnapshotFileSource;                                                  // SnapshotFileSource::open(&Path); write_snapshot(&Path, checkpoint: &str, &[(MemoryRange, Vec<u8>)]); read_snapshot(&Path) -> Snapshot { checkpoint, ranges }; a file naming another checkpoint is a source error
pub struct PineClient;                                                          // connect(Endpoint, Timeouts); read8/16/32/64, read_block(addr, len), version, status, title, game_id
pub enum Endpoint { Tcp { port: u16 }, Unix { path: PathBuf } }
pub fn default_endpoint(env: &dyn Fn(&str) -> Option<String>, platform: Platform) -> Endpoint;
pub trait Stepper { fn advance_to(&mut self, checkpoint: &str) -> Result<(), OracleError>; }
pub struct Harness<A, B> { /* two StateSource, two Stepper, mask, limits */ }
pub struct Divergence { pub checkpoint: String, pub first_address: u32, pub mismatch_bytes: u64, pub range_length: u32, pub runs: Vec<(u32, u32)>, pub runs_omitted: u64 }
pub const MAX_MASK_RANGES: usize = 1024;                                         // harness mask cap
pub struct HarnessReport { pub checkpoints_compared: u32, pub first_divergence: Option<Divergence> }
impl HarnessReport { pub fn to_json(&self) -> String; }                         // metadata only
pub fn diff_ranges(a: &[u8], b: &[u8], base: u32, mask: &[MemoryRange], max_runs: usize) -> DiffResult;
// DiffResult { first_address: Option<u32>, mismatch_bytes: u64, runs: Vec<(u32, u32)>, runs_truncated: bool, runs_omitted: u64 }
```

Test-support (feature `test-support`): `FakePineServer` and a builder for snapshot files; later epics may use them as dev-dependencies.

## 8. Tasks

Every task is one commit with the trailer `Refs: EPIC-014 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-120` | Create the crate: manifest with workspace package fields and lints, `lib.rs`, `OracleError` with `Display`, the feature `test-support`, and a smoke test | `crates/reforgeon-oracle/Cargo.toml`, `src/lib.rs`, `src/error.rs` | `cargo test -p reforgeon-oracle` and `cargo clippy -p reforgeon-oracle --all-targets -- -D warnings` | Smoke test passes; clippy clean; `cargo metadata --no-deps` lists six packages |
| `TASK-121` | Implement the PINE wire codec (D-1, D-2): request encoding, reply decoding, opcode table documented with its source, batch encoding, size caps | `src/wire.rs` | `cargo test -p reforgeon-oracle wire` | Tests pass on literal byte vectors for every opcode used; a reply whose size field exceeds the cap is rejected before allocation; truncated and extra-byte replies are rejected |
| `TASK-122` | Implement transports and endpoint resolution (D-4): TCP loopback with timeouts, Unix socket with timeouts, `default_endpoint` as a pure function over an injected environment and platform, refusal of non-loopback addresses | `src/transport.rs` | `cargo test -p reforgeon-oracle transport` | Tests pass: default endpoints for Windows, Linux, macOS from fake environments; a non-loopback address is refused; a connect timeout against a closed port returns an error within the configured time |
| `TASK-123` | Implement `FakePineServer` (feature `test-support`): an in-process thread on loopback TCP serving a configurable memory image, version, status, title and game id, with scripted faults (close mid-reply, oversized size field, wrong opcode result, delay) | `src/fake.rs` | `cargo test -p reforgeon-oracle --features test-support fake` | Tests pass: the server answers each opcode with the codec's expected bytes; each scripted fault is observable by a raw client in the test |
| `TASK-124` | Implement the read-only `PineClient` (D-3): `read8` to `read64`, `read_block` split into batched requests under the size cap, `version`, `status`, `title`, `game_id`; public-method name guard test | `src/client.rs` | `cargo test -p reforgeon-oracle --features test-support client` | Tests pass against the fake server: values match the memory image; a 1 MiB block read returns the exact bytes; the method-name guard test finds no write or state-load method |
| `TASK-125` | Add hostile-reply defences and tests: oversized size fields, short reads, failure result codes, wrong reply for the request, timeout on silence, a server that sends endless data | `src/client.rs`, `tests/hostile_reply.rs` | `cargo test -p reforgeon-oracle --features test-support --test hostile_reply` | Tests pass: every case returns an error without panic, within the timeout, with allocation bounded by the cap (asserted by a size counter) |
| `TASK-126` | Implement `MemoryRange`, `Checkpoint` and `CheckpointFile::from_toml` with the caps of D-5, rejection of overlapping ranges in one checkpoint, empty names, duplicate names and addresses that overflow; add `toml` and `serde` | `Cargo.toml`, `src/checkpoint.rs` | `cargo test -p reforgeon-oracle checkpoint` | Tests pass for valid files and for each rejection and cap boundary (at the cap passes, above fails) |
| `TASK-127` | Implement `StateSource`, `PineSource` and `SnapshotFileSource` with the snapshot format of D-6 (implemented as `RFSNAP1`, replaced by `RFSNAP2` in TD-027) (writer for tests, reader with caps and bounds checks) | `src/source.rs`, `src/snapshot.rs` | `cargo test -p reforgeon-oracle --features test-support source` | Tests pass: snapshot round trip; truncated or oversized snapshot is rejected; `PineSource` over the fake server returns the image bytes; a range outside the snapshot returns a source error |
| `TASK-128` | Implement `diff_ranges`: first differing address, count of differing bytes, runs of differences capped at `max_runs`, ignore masks, output bounded independent of range size | `src/diff.rs` | `cargo test -p reforgeon-oracle diff` | Tests pass: identical inputs give no difference; one-byte difference reports the exact address; masked differences are ignored; a 16 MiB all-different input returns at most `max_runs` runs |
| `TASK-129` | Implement `Harness`: iterate checkpoints, advance both sides through `Stepper`, read the ranges through both sources, diff, stop at the first divergence, produce `HarnessReport`; tests with fake steppers and sources | `src/harness.rs` | `cargo test -p reforgeon-oracle --features test-support harness` | Tests pass: equal sources compare all checkpoints; a divergence planted at checkpoint 3 stops there with the right address; a stepper failure is reported as an error, not as a divergence |
| `TASK-130` | Add `HarnessReport::to_json` and the privacy test: scan the serialised report for byte arrays, long strings and non-printable names; names capped at 64 printable characters | `src/report.rs`, `tests/privacy.rs` | `cargo test -p reforgeon-oracle --test privacy` | Tests pass; a report built from sources full of recognisable byte patterns contains none of them |
| `TASK-131` | Add property tests with `proptest`: wire round trips for generated requests and replies, the codec never panics on random bytes, `diff_ranges` is symmetric in count and position, bounded in output, and checkpoint parsing never panics on random text | `Cargo.toml`, `tests/properties.rs` | `cargo test -p reforgeon-oracle --features test-support --test properties` | Pass with at least 256 cases per property |
| `TASK-132` | Freeze the contract: document every public item, add `tests/contract.rs` using only the items of section 7 end to end (fake server, snapshot, harness, report), run the documentation build | `src/lib.rs`, `tests/contract.rs` | `cargo doc -p reforgeon-oracle --no-deps` and `cargo test -p reforgeon-oracle --features test-support --test contract` | Docs build without warnings; contract test passes |

## 9. Test strategy

- Unit tests per module, integration tests through the public API only.
- Fixtures: `FakePineServer`, snapshot builder, in-test memory images. No emulator, no retail data, no network beyond loopback sockets between threads of the test process.
- Not covered: a real emulator (the maintainers run a local-only smoke check against their own installation and record aggregates), Windows versus Unix socket behaviour beyond what the tests exercise, throughput.

## 10. Security

- Trust boundary: the peer on the PINE socket and snapshot files. Loopback only, timeouts, size caps before allocation, no write opcode, bounded outputs.
- No game content in reports (D-7); memory images exist only in memory during a test run and in snapshot files the caller creates.
- Proving tests: TASK-124 (method guard), 125, 130.

## 11. Performance

- Budget: reading a 4 MiB range from the fake server in under 5 seconds in a debug build (asserted in TASK-124); diff of 16 MiB in under 2 seconds in a debug build (TASK-128). Real throughput is not promised.

## 12. Cross-platform

- The Unix socket transport is `cfg(unix)`; Windows uses loopback TCP. Endpoint resolution is pure and tested for all three platforms without running on them. Acceptance evidence from Windows 11 x86-64; others from CI once the workflow runs; nothing is claimed as supported.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Workspace passes | `cargo test --workspace` | Exit code 0; the 28 foundation tests still pass; no ignored test |
| AC-4 | Crate tests pass | `cargo test -p reforgeon-oracle --features test-support` | Exit code 0 |
| AC-5 | Read-only client | `cargo test -p reforgeon-oracle --features test-support client` | Passes, including the method-name guard |
| AC-6 | Hostile replies and privacy | `cargo test -p reforgeon-oracle --features test-support --test hostile_reply --test privacy` | Pass |
| AC-7 | Isolated crate | `cargo tree -p reforgeon-oracle --depth 1` and `cargo tree -i reforgeon-oracle` | No `reforgeon-*` dependency; no workspace crate depends on it; normal dependencies `serde`, `serde_json`, `toml`; dev `proptest`, `tempfile`; exact pinned versions |
| AC-8 | Only this crate changed | `git diff --stat <branch point>..HEAD` | Paths limited to `crates/reforgeon-oracle/` and `Cargo.lock` |
| AC-9 | Contract and docs | `cargo test -p reforgeon-oracle --features test-support --test contract` and `cargo doc -p reforgeon-oracle --no-deps` | Pass; no warnings |
| AC-10 | No `unsafe`, no emulator launched | search for `unsafe` and `Command::new` in the crate | No match |

## 14. Required evidence

Outputs of AC-1 to AC-10 (summarised), test counts, dependency list with exact versions and the `Cargo.lock` note, the opcode table with the public source it came from, and the deviations of section 6 as implemented. Metadata only.

## 15. Definition of done

- All thirteen tasks committed one by one, each green on its own; all acceptance criteria pass.
- Only `crates/reforgeon-oracle/` and `Cargo.lock` changed; the crate is isolated.
- Section 7 contract exists with exactly those names.
- No process left running.
- The hand-off proposes: an SDD for the oracle if wanted, the dependency review for savestate reading (blocker B-4), a CHANGELOG entry.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The public protocol description differs from D-2 | Medium | Medium | Task 121 documents the source first; stop condition if it cannot be consulted |
| Memory-only comparison cannot localise a divergence well | Medium | Medium | Checkpoints are chosen by the user; registers need a later runtime-side dump format |
| A snapshot format of our own becomes a maintenance burden | Low | Low | Tiny format with a magic and caps; versioned by the magic |

## 17. Stop conditions

Stop and report (reason, attempts, options, recommendation) when:

- The protocol description cannot be consulted read-only, or it contradicts the planned layout in a way that changes the codec design.
- A dependency outside the allow-list (for example a zip or decompression crate) or a change outside `crates/reforgeon-oracle/` would be needed.
- Starting an emulator or opening a non-loopback socket would be needed to pass a test.
- A test would have to be disabled or weakened.

## 18. Rollback

The crate is isolated: discard the branch before integration, or revert the commits after integration (no other crate depends on it). Nothing stored on disk by users depends on it.

## 19. Parallelisation

Disjoint from every other epic (new directory, no workspace dependency edge in either direction); it can run at any time a senior slot is free. It does not block anything for `v0.1.0`.

## 20. Hand-off for review

The reviewer receives this epic, the acceptance criteria, section 7 and the diff of `epic/014-oracle-harness` against its branch point. The hand-off lists: commits and verification results per task, AC-1 to AC-10 outcomes, dependency changes with exact versions and the `Cargo.lock` note, the protocol source used, deviations (D-1 to D-9 as implemented), open questions, and what was not verified (a real emulator, other operating systems, throughput).
