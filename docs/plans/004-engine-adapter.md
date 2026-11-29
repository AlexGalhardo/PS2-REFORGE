# EPIC-004: Engine adapter and toolchain

## Summary

- Wave A, parallel with 002, 003, 005 and 007. Crate touched: `reforgeon-engine` only.
- Delivers the `Engine` contract of SDD-030 and `NativeRecompEngine`: child-process supervision (scrubbed environment, no shell, output caps, cancellation, tree termination), engine output parsing into events, build and run orchestration, the private-disc invariant, `build-manifest.json`, and `status`, `verify` and `prepare` against local artifacts.
- No task executes the third-party engine or downloads anything. Everything is developed and tested against a fake engine: a small binary target built from this crate's test sources that prints the same stage lines.
- Fifteen tasks (`TASK-050` to `TASK-064`), one commit each, tests with or before the code.
- Divergences between SDD-030, SDD-000, SDD-040 and the skeleton in the code are resolved in section 6 (trait shape, error codes, manifest keys, who stages the disc copy).

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-004` |
| Name | Engine adapter and toolchain |
| Phase | 1 First Native Execution |
| Milestone | M1a |
| Priority | P0 (critical path: `engine`, `build`, `run`) |
| Size | L |
| Owner role | Senior, Rust systems (process supervision, supply-chain verification) |
| Status | `TODO` |
| Depends on | `EPIC-001` (done) |
| Crates touched | `crates/reforgeon-engine/` only |
| Branch | `epic/004-engine-adapter` |
| Target release | `v0.1.0` |
| Wave | A |
| Task identifier block | `TASK-050` to `TASK-069` (`TASK-050` to `TASK-064` used) |

## 2. Objective

After this epic, a caller holding a `NativeRecompEngine` can ask for status, verify and prepare against locally supplied artifacts, build a game directory through the engine's port script (replaced by the fake engine in tests) with stage events, a capped log and a `build-manifest.json`, and run a built game, with the guarantees that the user's original image never reaches a child process, children run with a scrubbed environment, and cancellation ends the whole process tree.

## 3. Value

Closes the hardest integration risk of M1a with real tests before any maintainer time is spent on the real engine, and fixes the contract (types, events, errors) that core and the CLI wire in Wave B.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-VISION-003`, `FR-VISION-010` | Engine behind a project-owned contract; toolchain verified by pin | ADR-0002, ADR-0003, ADR-0005 | SDD-030 |
| `FR-RECOMP-003`, `FR-RECOMP-004` | Pinned snapshot and toolchain, SHA-256 verification (local artifacts in this epic) | ADR-0005 | SDD-030 |
| `FR-RECOMP-005` to `FR-RECOMP-008` | Build through the script, stage events, log, manifest, failure classification | ADR-0002, ADR-0003, ADR-0005 | SDD-030, SDD-000 |
| `FR-RECOMP-012`, `FR-RECOMP-013` | Private disc copy invariant; no engine GUI, no self-update | ADR-0002 | SDD-030 |
| `FR-RECOMP-014`, `FR-RECOMP-015` | Offline refusal (`RF-NET-001`), engine pin immutable from configuration | ADR-0002, ADR-0003, ADR-0005 | SDD-030 |
| `FR-RUN-001`, `FR-RUN-008`, `FR-RUN-009` | Run the built game, report exit status, no telemetry | ADR-0002, ADR-0004, ADR-0008 | SDD-030 |
| `FR-IMPORT-003` (engine side) | Original image never opened by a child process | ADR-0002 | SDD-030 |
| `FR-DIST-001` to `FR-DIST-004` | Nothing system-wide, no administrator rights, verified archives | ADR-0005 | SDD-030 |
| `NFR-SEC-005`, `NFR-SEC-006` | Confined children, scrubbed environment, verified supply chain | ADR-0002, ADR-0005, ADR-0008 | SDD-030 |
| `NFR-PRIV-001` | No telemetry, update check or patch lookup | ADR-0004 | SDD-030 |

Left to other epics: real downloads (blocker B-1 and B-5 of the roadmap), staging of the private copy (core, Wave B), CLI commands (EPIC-005), manifest consumption (EPIC-006, EPIC-007).

## 5. Scope and out of scope

### 5.1 In scope

- Contract types, `Engine` trait, events, errors with SDD-000 codes.
- Pin parsing, the toolchain manifest hash, `engine_for` registry with an injectable pin set.
- Output parsing, process supervision, cancellation, timeouts, limits.
- `PrivateDisc`, the launchers (real command builder and fake), build, run, manifest, status, verify, prepare from local artifacts.
- The fake engine binary and the generic conformance suite.

### 5.2 Out of scope

- Running the real engine, `bash`, `curl` or `tar` against real archives, network access of any kind. The `curl` and `tar` command lines are built and unit-tested but never executed.
- Copying the user's image into the private copy (needs `reforgeon-disc::export_iso`; core does it in Wave B and hands the result to `PrivateDisc::adopt`).
- Windows job objects (need `unsafe`; roadmap blocker B-6), memory limits, resource quotas beyond wall clock and log size.
- Patch files, widescreen, backend selection options (not confirmed in the engine; SDD-030 O-10).
- Mapping `EngineEvent` to the shared event envelope (core, Wave B).

### 5.3 File scope

- May edit: everything under `crates/reforgeon-engine/` (sources, tests, `Cargo.toml`, the test binary).
- Root `Cargo.toml` is never edited. `Cargo.lock` changes only through `cargo` when adding `toml`, `serde` and `sha2` (dependencies) and `tempfile` and `proptest` (dev-dependencies) to `crates/reforgeon-engine/Cargo.toml`; list them in the hand-off.
- The existing dependency on `reforgeon-disc` stays, for `GameId` only. This epic does not use any new `reforgeon-disc` item (EPIC-002 runs in parallel).

## 6. Design

Follow SDD-030. Where sources disagree, these decisions bind this epic.

| Id | Divergence | Decision |
| --- | --- | --- |
| D-1 | Three trait shapes: the skeleton in the code (`kind`, `is_prepared`, `prepare(&mut self)`, `build(request, on_stage)`), SDD-000 section 13.3 (`EventSink`, `CancelToken`), SDD-030 section 4 (`reference`, `capabilities`, `status`, `prepare`, `verify`, `build`, `run` with `RunCtx`) | SDD-030 wins, because it is the owning document. The skeleton trait, `BuildRequest`, `RunRequest` and `EngineError` are replaced (only `reforgeon-core` re-exports the crate and uses none of them). `StageLine` and its tests stay. Names shared with SDD-000 are kept: `EngineRef`, `EngineKind`, `BuildRequest`, `RunRequest`, `RunOptions`, `Backend` |
| D-2 | Error codes: SDD-030 section 12 numbers (`RF-ENGINE-004` tool probe, `-010` to `-012`, `-020`, `-021`, `-030`, `-040`) differ from the SDD-000 registry (`-001` to `-009`) | SDD-000 wins. Mapping below. Cancellation has no code (`EngineError::Cancelled`, `code()` returns `None`) |
| D-3 | Manifest keys: SDD-000 section 11.5 (`engine`, stage status `ok`/`failed`/`skipped`, `error_code`, `artifacts`, `fallback_kind`) versus SDD-030 section 9.4 (`engine_ref`, `finished`, `artefacts`, `runtime_fallback`) | SDD-000 key names win. SDD-030 extras are added as optional keys that older readers ignore: `exploration.rounds` (list), `exploration.halt_reason`, `failed_stage`, `warnings`, `options.frames`, `options.rounds`, `options.explore`, `artifacts.in_place`. `fallback_kind` is `none` unless the engine reports otherwise (never `emulator` in this epic); `runtime_fallback` is not written (the fraction is unmeasured, SDD-030 O-9) |
| D-4 | SDD-030 section 6.3 makes the adapter create the private copy with `DiscImage::export_iso`, which needs an `engine -> disc` call; layering says the three lower crates do not depend on each other | The adapter does not copy. `PrivateDisc::adopt` validates an already created, read-only copy under the cache directory; core (which depends on both crates) creates it in Wave B. The existing `engine -> disc` edge is kept for `GameId` and is an accepted exception to rule 3 of the architecture overview (roadmap I-3) |
| D-5 | `Sha256Hex` will be a `reforgeon-disc` type (EPIC-002, parallel) | The engine crate uses plain `String` fields validated by one private function (64 lowercase hex). Core converts at the boundary |
| D-6 | No test-support in other crates is available | Fixtures are built here: a synthetic engine root directory tree and a fake engine binary (below) |
| D-7 | `BuildId` is an SDD-000 entity used by this crate and by core | Defined here: `BuildId::from_parts(utc: &str, commit: &str)` where `utc` is `yyyymmddThhmmssZ` supplied by the caller (no clock in this crate) and `commit` is the 40-hex commit, `parse(&str)`, `as_str()`, `Display`. Core re-exports it |
| D-8 | The engine pin value (fork location and archive hashes) does not exist yet (roadmap blocker B-1) | `PinSet::builtin()` returns an empty set; `engine_for` on a commit without a pin fails with `RF-ENGINE-008`. Tests inject a `PinSet`. No placeholder hash is ever shipped as if it were real |
| D-9 | `thiserror` | Not used; hand-written `Display`, as in the existing crates |

Error code mapping (SDD-000 code, when it is raised):

| Code | Raised when |
| --- | --- |
| `RF-ENGINE-001` | Engine or toolchain not prepared, preparation record missing or stale, a required tool missing or failing its probe |
| `RF-ENGINE-002` | A snapshot or toolchain archive or extracted file fails its SHA-256 check |
| `RF-ENGINE-003` | Unpacking failed (extractor error, unsafe member path in an archive listing) |
| `RF-ENGINE-004` | The build script exited non-zero (the detail names the open stage) |
| `RF-ENGINE-005` | Build output could not be parsed as expected, stage 6 missing, or the expected runner artifact is missing after a zero exit |
| `RF-ENGINE-006` | The runner could not be started or exited non-zero |
| `RF-ENGINE-007` | A child exceeded wall-clock time or the log byte budget and was terminated |
| `RF-ENGINE-008` | Unknown engine kind, or a commit without a pin, or the prepared commit differs from the requested one |
| `RF-ENGINE-009` | The private disc copy is missing, changed, not read-only or outside the cache directory |
| `RF-NET-001` | `prepare` needs the network and `RunCtx.offline` is true |
| `RF-NET-002` | An `ArtifactSource` reports a transfer failure |
| `RF-IO-001`, `RF-IO-003` | Generic I/O error; no space left (when the OS error says so). A locked engine directory is `RF-IO-001` with a detail, because the registry has no lock code |

Dependencies (exact versions, recorded in `Cargo.lock`, verified as latest stable on the day of the work): `toml` (observed stable `1.2.3`), `serde` (`1.0.229`, derive), `sha2` (`0.11.2`); dev-only `tempfile` (`3.27.0`), `proptest` (`1.12.0`). `default-features = false` where possible.

Fake engine: a `[[bin]]` target `reforgeon-fake-engine` (source `tests/support/fake_engine.rs`, `publish = false`, never distributed) built by `cargo test`. Its first argument selects a mode: `success`, `fail-stage-3`, `no-artifacts`, `hang`, `flood`, `huge-lines`, `write-disc`, `dump-env`, `spawn-child`, `run-ok`, `run-fail`. It prints the six `== [n/6]` lines, `round N:` lines, `boots ...`, `[port] ps2run exited with code C` and a final play line, and creates the artifacts the real script would. Tests reach it through `env!("CARGO_BIN_EXE_reforgeon-fake-engine")`.

## 7. Public contracts

Wave B (EPIC-007 engine service and build and run jobs, EPIC-005 commands) relies on exactly these items, exported from `reforgeon_engine`:

```rust
// planned; crate reforgeon-engine
pub const ENGINE_CONTRACT_VERSION: u32 = 1;
pub enum EngineKind { NativeRecomp }                       // as_str(): "native-recomp"
pub struct EngineRef { pub kind: EngineKind, pub commit: String, pub toolchain_manifest_sha256: String }
pub struct BuildId(/* validated */);                       // from_parts, parse, as_str, Display
pub struct PrivateDisc { /* path, size_bytes, sha256 */ }  // adopt(cache_disc_dir, path, sha256), path(), sha256(), size_bytes()
pub struct EngineDirs { pub engine_root: PathBuf, pub builds_root: PathBuf, pub cache_root: PathBuf, pub logs_root: PathBuf }
pub struct ProcessLimits { pub wall_clock: Duration, pub log_bytes: u64 }   // Default: 60 min, 64 MiB
pub struct BuildOptions { pub jobs: u32, pub native_only: bool, pub frames: Option<u32>, pub rounds: Option<u32>, pub explore: bool }
pub struct BuildRequest { pub game_id: GameId, pub build_id: BuildId, pub disc: PrivateDisc, pub options: BuildOptions, pub limits: ProcessLimits }
pub struct RunOptions { pub backend: Backend, pub scale: u32, pub fullscreen: bool }
pub enum Backend { Dx12, Vulkan, Metal, Auto }
pub struct RunRequest { pub game_id: GameId, pub build_id: BuildId, pub disc: PrivateDisc, pub memory_card: PathBuf, pub options: RunOptions }
pub struct BuildOutcome { pub manifest_path: PathBuf, pub warnings: Vec<String> }
pub struct RunOutcome { pub exit_code: Option<i32>, pub duration_ms: u64 }
pub struct PrepareRequest { pub offline: bool /* plus the artifact sources injected by the caller */ }
pub enum EngineState { NotPrepared, Partial, Prepared, Drifted }
pub struct EngineStatus { pub state: EngineState, pub engine_ref: EngineRef, pub tools_ok: bool }
pub struct VerifyReport { pub ok: bool, pub mismatches: Vec<String> }

pub struct RunCtx<'a> { pub sink: &'a dyn EngineEventSink, pub cancel: &'a AtomicBool, pub offline: bool }
pub trait EngineEventSink: Send + Sync { fn emit(&self, event: EngineEvent); }
pub enum EngineEvent {
    DownloadProgress { item: String, bytes_done: u64, bytes_total: u64 },
    VerifyResult { item: String, ok: bool, expected: Option<String>, found: Option<String> },
    BuildStage { n: u8, name: StageName, status: StageStatus, duration_ms: Option<u64> },
    Progress { stage: Option<StageName>, fraction: Option<f32>, message: String },
    Log { stream: LogStream, line: String },
    RunStarted { pid: u32 },
    RunExited { exit_code: Option<i32>, duration_ms: u64 },
}
pub enum StageName { Disc, Executable, Translate, Explore, VectorUnits, Build }   // as_str(): "disc", ..., "vector-units", "build"
pub enum StageStatus { Started, Finished, Failed }

pub trait Engine: Send + Sync {
    fn reference(&self) -> EngineRef;
    fn status(&self, dirs: &EngineDirs) -> Result<EngineStatus, EngineError>;
    fn prepare(&self, req: &PrepareRequest, dirs: &EngineDirs, ctx: &mut RunCtx<'_>) -> Result<EngineStatus, EngineError>;
    fn verify(&self, dirs: &EngineDirs, ctx: &mut RunCtx<'_>) -> Result<VerifyReport, EngineError>;
    fn build(&self, req: &BuildRequest, dirs: &EngineDirs, ctx: &mut RunCtx<'_>) -> Result<BuildOutcome, EngineError>;
    fn run(&self, req: &RunRequest, dirs: &EngineDirs, ctx: &mut RunCtx<'_>) -> Result<RunOutcome, EngineError>;
}
pub struct NativeRecompEngine { /* pin, launcher, sources */ }
pub fn engine_for(kind: &str, commit: &str, pins: &PinSet) -> Result<Box<dyn Engine>, EngineError>;
pub struct PinSet;  // PinSet::builtin() (empty), PinSet::from_toml(&str)
pub enum EngineError { /* variants per the mapping table */ }
impl EngineError { pub fn code(&self) -> Option<&'static str>; }   // None only for Cancelled
// unchanged: StageLine, StageLine::parse
```

`build-manifest.json` written by `build` follows SDD-000 section 11.5 with the additions of D-3; Wave B (core) reads it with the types it defines itself.

Test-support: the `reforgeon-fake-engine` binary and a `FakeEngineRoot` builder (feature `test-support`), usable by core and CLI tests as a dev-dependency in Wave B.

## 8. Tasks

Every task is one commit with the trailer `Refs: EPIC-004 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-050` | Replace the skeleton: add `EngineKind`, `EngineRef`, `ENGINE_CONTRACT_VERSION`, `EngineError` with the code mapping of section 6 and `code()`, `EngineEvent`, `StageName`, `StageStatus`, `LogStream`, `EngineEventSink`, and the `Engine` trait of section 7 (types only, no implementation yet); keep `StageLine` and its tests | `src/lib.rs`, `src/error.rs`, `src/events.rs`, `src/contract.rs` | `cargo test -p reforgeon-engine -- error events` and `cargo build -p reforgeon-engine` | New tests pass (every error variant maps to a registered code string, `Cancelled` to `None`, `StageName::as_str` matches SDD-000); the 3 existing tests still pass; the crate builds |
| `TASK-051` | Add the request and outcome types: `BuildId` (D-7), `EngineDirs`, `ProcessLimits`, `BuildOptions`, `BuildRequest`, `RunOptions`, `Backend`, `RunRequest`, outcomes, `EngineStatus`, `VerifyReport`, `PrepareRequest`, with constructors that validate (hex strings, `GameId`) | `src/types.rs`, `src/lib.rs` | `cargo test -p reforgeon-engine types` | Tests pass: `BuildId` round-trips `bld-20261128T140307Z-a1b2c3d4`, rejects bad timestamps, short or non-hex commit parts; defaults of `ProcessLimits` are 60 minutes and 64 MiB |
| `TASK-052` | Add pin parsing and the registry: `EnginePin` (TOML via `toml` and `serde`), canonical toolchain manifest bytes and hash (keys sorted, no insignificant whitespace), `PinSet::builtin()` (empty) and `from_toml`, `engine_for`; add `toml`, `serde`, `sha2` | `Cargo.toml`, `src/pin.rs` | `cargo test -p reforgeon-engine pin` | Tests pass: the toolchain hash equals a hash computed independently in the test over a literal canonical string; changing any archive hash changes the result; unknown kind and unpinned commit give `RF-ENGINE-008`; a configured commit that is not in the pin set is refused |
| `TASK-053` | Add the output parser: a line assembler tolerant of fragments split across reads, CRLF and lone CR, a 64 KiB per-line cap with a truncation marker, and a classifier for stage lines, `[port] testing round R of at most M`, `round R: ...`, `[port] ps2run exited with code C`, `boots <name>`, the `_<crc>.pnach` hint, and other lines; add `proptest` | `Cargo.toml`, `src/output.rs` | `cargo test -p reforgeon-engine output` | Table tests pass on realistic output; unknown stage numbers give a warning item, not an error; a property test shows the assembler never panics and never produces a line over the cap |
| `TASK-054` | Add `ProcessSpec` and the supervised runner: no shell, arguments as separate strings, cleared environment plus the allow-list of SDD-030 section 8.1 (`PATH` from toolchain directories only, per-job scratch `HOME` and temp, `PS2APP_NO_UPDATE_CHECK=1`), null stdin, two reader threads, log file with byte cap and truncation marker; add the `reforgeon-fake-engine` bin with modes `success` and `dump-env`; add `tempfile` | `Cargo.toml`, `src/process.rs`, `tests/support/fake_engine.rs`, `tests/process.rs` | `cargo test -p reforgeon-engine --test process` | Tests pass: the fake prints its environment and the test asserts only allow-listed variables exist (no inherited `PS2_*`, no proxy variables); output over the cap is truncated with the marker; the exit status is reported |
| `TASK-055` | Add cancellation, timeout and tree termination: poll the cancel flag every 100 ms, terminate the whole process tree through the system `taskkill` (Windows) or `kill` on the process group (Unix) with a 5-second grace period, wall-clock timeout, log-budget termination, and a pid record `cache/locks/<name>.pid.json` removed on clean exit; extend the fake with `hang`, `flood` and `spawn-child` | `src/process.rs`, `tests/support/fake_engine.rs`, `tests/cancel.rs` | `cargo test -p reforgeon-engine --test cancel` | Tests pass: cancelling a hung fake that spawned a child leaves no heartbeat advancing in the child's marker file after the grace period; timeout gives `RF-ENGINE-007`; flood stops at the log budget; cancel returns `Cancelled` |
| `TASK-056` | Add `PrivateDisc::adopt` and the disc-protection invariants: the path must lie under the cache directory, exist, have the recorded size and be read-only; `seal_read_only(path)`; `link_into_engine_root` (hard link, falling back to copying the private file) that removes an existing `games/<GameId>/disc.iso` name first; an assertion helper that no argument of any built command line equals or resolves to the original image path; add the fake mode `write-disc` | `src/disc.rs`, `tests/support/fake_engine.rs`, `tests/disc_protection.rs` | `cargo test -p reforgeon-engine --test disc_protection` | Tests pass: a path outside the cache is refused (`RF-ENGINE-009`); a writable or resized copy is refused; the fake that writes through `disc.iso` fails and the original file's content hash, size and modification time are unchanged |
| `TASK-057` | Add the launcher abstraction: `Launcher` trait producing a `ProcessSpec` for build and run, `PortScriptLauncher` (bash with `scripts/port.sh <GameId> <private-iso> --native-only` and only the options asked for; runner command line of SDD-030 section 10), `FakeLauncher` for tests; validate the game name as a `GameId` | `src/launcher.rs`, `tests/launcher.rs` | `cargo test -p reforgeon-engine --test launcher` | Tests pass: the exact argument vectors for a default build, with `--frames`, `--rounds`, `--no-explore`, and for run; every path argument lies under the data directory; no argument contains the original image path; the real launcher is never spawned |
| `TASK-058` | Implement `NativeRecompEngine::build`: preconditions (prepared, disc valid), clean the three per-game folders, run the launcher, assemble lines, emit `BuildStage` (with durations), `Progress` and `Log` events, write `build.log`, classify failures (`RF-ENGINE-004` with the open stage, `RF-ENGINE-005` for a missing stage 6 or unparsable output, `RF-ENGINE-007`), honour cancellation; add the `FakeEngineRoot` builder and fake modes `fail-stage-3` and `no-artifacts` | `src/native.rs`, `src/test_support.rs`, `tests/build.rs` | `cargo test -p reforgeon-engine --test build` | Tests pass: success emits stage 1 to 6 in order with started then finished each; `fail-stage-3` gives `RF-ENGINE-004` naming stage 3; zero exit without stage 6 gives `RF-ENGINE-005`; huge lines are capped; events are never emitted after the terminal outcome |
| `TASK-059` | Implement the post-build step: verify the runner artifact, relocate the per-game folders into `builds/<GameId>/<BuildId>/` (rename, copy-and-verify when renaming is impossible, record `artifacts.in_place` when relocation is not possible), compute the runner size and hash, write `build-manifest.json` atomically with SDD-000 keys and the D-3 additions | `src/manifest.rs`, `src/native.rs`, `tests/manifest.rs` | `cargo test -p reforgeon-engine --test manifest` | Tests pass: golden manifest for the fake build (volatile fields normalised) matches the checked-in synthetic golden; `schema_version` is 1; paths are relative with `/`; a failed build writes `outcome: failed` and the error code |
| `TASK-060` | Implement `NativeRecompEngine::run`: build directory checks, memory card path confinement, command per SDD-030 section 10, `RunStarted` and `RunExited` events, run log with cap, exit mapping (`RF-ENGINE-006` for a start failure or a non-zero exit), cancellation; add fake modes `run-ok` and `run-fail` | `src/native.rs`, `tests/run.rs` | `cargo test -p reforgeon-engine --test run` | Tests pass: success gives `exit_code: Some(0)`; failure gives `RF-ENGINE-006`; a memory card path outside the allowed root is refused; cancel terminates the fake runner |
| `TASK-061` | Implement `status` and `verify`: read and write `.reforge-prepared.json` (schema version, tree list with SHA-256, toolchain markers), states `NotPrepared`, `Partial`, `Prepared`, `Drifted`, re-hash the tree on `verify` emitting one `VerifyResult` per item, detect missing and modified files | `src/prepared.rs`, `src/native.rs`, `tests/verify.rs` | `cargo test -p reforgeon-engine --test verify` | Tests pass: untouched tree gives `Prepared` and `ok`; one modified file gives `Drifted` with that item in `mismatches`; missing record gives `NotPrepared` (`RF-ENGINE-001` when a build is attempted) |
| `TASK-062` | Implement `prepare` from local artifacts: engine lock file, `ArtifactSource` trait (a file source for tests, a `CurlSource` whose command line is built but never run), snapshot hash check, `Extractor` trait (a directory-copy fake for tests, a `SystemTarExtractor` whose argument builder and listing validator reject `..`, absolute paths and drive letters, never run in tests), extraction into `engine/<commit>.partial/` then rename, idempotent re-prepare, offline refusal | `src/prepare.rs`, `tests/prepare.rs` | `cargo test -p reforgeon-engine --test prepare` | Tests pass: matching hash prepares and writes the record; a mismatch deletes the partial download and gives `RF-ENGINE-002`; a hostile archive listing gives `RF-ENGINE-003` before extraction; `offline: true` with missing artifacts gives `RF-NET-001`; a second prepare does not touch the source |
| `TASK-063` | Add the generic conformance suite `engine_contract_tests<E: Engine>(factory)` (events order, exactly one outcome, cancellation, no original image path, scrubbed environment) and run it against `NativeRecompEngine` with the fake root | `src/conformance.rs` (feature `test-support`), `tests/conformance.rs` | `cargo test -p reforgeon-engine --features test-support --test conformance` | Suite passes for the fake-backed engine; a deliberately broken engine double in the test fails the suite (proves the suite detects violations) |
| `TASK-064` | Freeze the contract: document every public item, add `tests/contract.rs` using only the items of section 7 end to end on the fake root (status, prepare, build, run), run the documentation build | `src/lib.rs`, `tests/contract.rs` | `cargo doc -p reforgeon-engine --no-deps` and `cargo test -p reforgeon-engine --features test-support --test contract` | Docs build without warnings; contract test passes |

## 9. Test strategy

- Unit tests per module; integration tests in `tests/` using the fake engine binary and `tempfile` directories.
- Fixtures: the fake engine binary with its modes, `FakeEngineRoot` (a synthetic directory tree with a `scripts/port.sh` placeholder and tool markers), synthetic archives represented by in-test directory trees and the fake `Extractor`. No retail data, no real engine, no network.
- The real launcher, `CurlSource` and `SystemTarExtractor` are covered by command-line construction tests only; their execution is a local-only smoke check done by the maintainers and recorded as aggregates.
- Not covered: real engine behaviour (SDD-030 open questions O-1, O-6, O-8, O-9), Windows job-object behaviour, throughput.

## 10. Security

- Trust boundary: engine output, archive listings, pins from configuration, the disc image path. The commit comes from the pin set, never from free configuration (`RF-ENGINE-008`).
- Children: no shell, separate arguments, cleared environment with an allow-list, per-job scratch `HOME` and temp, null stdin, line cap 64 KiB, log cap, wall clock, tree termination. Tests: TASK-054, 055.
- The original image path is never passed to a child, and `PrivateDisc` is the only way to put a disc path in a request. Test: TASK-056 (including the write-through attempt).
- Archive handling: verify before extract, extract into a `.partial` directory, reject unsafe member paths, never execute an archive.
- No telemetry, no update check: `PS2APP_NO_UPDATE_CHECK=1` always set; the user's `PS2_*` and proxy variables never forwarded.
- Logs are sensitive: they stay under the build and logs directories; the crate writes no host path into events.

## 11. Performance

- Budget: adapter overhead negligible against the engine's own build time (five-minute target, SDD-030 section 15). Measured here only as: parsing a 10 MiB synthetic output stream in under 5 seconds in a debug build (TASK-053 test), and event throttling of `Progress` to at most ten per second per stage (asserted in TASK-058).
- Memory: bounded line buffers and capped log; no whole-output buffering.

## 12. Cross-platform

- Windows and Unix differences are isolated in `process.rs` (tree termination, creation flags, process group) and `launcher.rs` (bash location). Tests must pass on Windows 11 x86-64 (acceptance evidence); Linux and macOS results come from CI once the workflow runs; nothing is claimed as supported.
- Termination by system utilities (`taskkill`, `kill`) is a documented safe default; kill-on-close and memory limits are not provided until the isolated-`unsafe` ADR exists (roadmap blocker B-6) and the documentation says so.
- Paths with spaces and non-ASCII characters appear in at least one test per path-building function.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Workspace passes | `cargo test --workspace` | Exit code 0; the 3 foundation tests of this crate still pass; no ignored test |
| AC-4 | Crate tests with fixtures pass | `cargo test -p reforgeon-engine --features test-support` | Exit code 0 |
| AC-5 | Conformance suite | `cargo test -p reforgeon-engine --features test-support --test conformance` | Passes, including the negative control |
| AC-6 | Disc protection | `cargo test -p reforgeon-engine --test disc_protection` | Passes |
| AC-7 | Cancellation kills the tree | `cargo test -p reforgeon-engine --test cancel` | Passes |
| AC-8 | Only allowed dependencies | `cargo tree -p reforgeon-engine --depth 1` | Normal: `reforgeon-disc`, `toml`, `serde`, `sha2`; dev: `tempfile`, `proptest`; exact pinned versions in `Cargo.toml` |
| AC-9 | Only this crate changed | `git diff --stat <branch point>..HEAD` | Paths limited to `crates/reforgeon-engine/` and `Cargo.lock` |
| AC-10 | Nothing executed or downloaded | review of the tests for `Command::new` | The only spawned programs are `reforgeon-fake-engine` and the system `taskkill` or `kill`; no `bash`, `curl`, `tar` execution; no socket code |
| AC-11 | Contract present and docs build | `cargo test -p reforgeon-engine --features test-support --test contract` and `cargo doc -p reforgeon-engine --no-deps` | Pass; no warnings |
| AC-12 | No `unsafe` | search for `unsafe` in the crate | No match |

## 14. Required evidence

Outputs of AC-1 to AC-12 (summarised), test counts before (3) and after, dependency list with exact versions and the `Cargo.lock` note, the list of fake modes, the list of environment variables the scrub test allows, the list of tests that exercise cancellation with the platform they ran on, and the deviations of section 6 as implemented. Metadata only.

## 15. Definition of done

- All fifteen tasks committed, one commit each, each green on its own.
- All acceptance criteria pass on the final commit.
- No file outside `crates/reforgeon-engine/` and `Cargo.lock` changed.
- Section 7 contract exists with exactly those names.
- No process left running (check for stray `reforgeon-fake-engine` processes).
- The hand-off proposes the SDD-030 error-code and manifest-key reconciliation (D-2, D-3), the architecture-overview exception (D-4), and a CHANGELOG entry.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Tree termination through system utilities is unreliable on some platforms | Medium | High | Heartbeat-based tests on the platform used; document the limitation; ADR for the isolated job-object module is a roadmap blocker |
| The real script's output differs from the fake's (stage titles, extra lines) | Medium | Medium | Parser tolerates unknown lines; stage identity comes from the number; the local-only smoke check in Wave B or later validates |
| Hard link creation fails on a given volume | Medium | Low | Fallback copy of the private file, tested with a forced failure |
| Manifest keys disputed (D-3) | Low | Low | Single module `manifest.rs` |
| A bin target in a library crate is unwelcome | Low | Low | Marked `publish = false`, not distributed; the packaging epic excludes it |

## 17. Stop conditions

Stop and report (reason, attempts, options, recommendation) when:

- A task would require executing the real engine, `bash`, `curl`, `tar` against real data, or any network access.
- A dependency outside the allow-list would be needed, or a change outside `crates/reforgeon-engine/`.
- Tree termination cannot be made reliable with the system utilities after three reasoned attempts (report; do not add `unsafe`).
- A test would have to be disabled, skipped or weakened.
- A premise of this epic is false (for example the existing `StageLine` API differs from section 1 of EPIC-001).

## 18. Rollback

Discard the branch before integration. After integration, the orchestrator reverts the task commits in reverse order; nothing else consumes the new contract until Wave B, so a revert before Wave B is safe; afterwards revert Wave B first. No stored file written by released code exists yet.

## 19. Parallelisation

Runs with EPIC-002, 003, 005 and 007. The file scope is disjoint. This epic uses only `GameId` from `reforgeon-disc`, whose public name and constructors EPIC-002 keeps. `reforgeon-core` re-exports `reforgeon_engine as engine`; EPIC-007 must not use any new engine name before Wave B. Wave B waits for this epic: engine service, private disc staging, build and run jobs.

## 20. Hand-off for review

The reviewer receives this epic, the acceptance criteria, section 7 and the diff of `epic/004-engine-adapter` against its branch point. The hand-off lists: commits and verification results per task, AC-1 to AC-12 outcomes, dependency changes with exact versions and the `Cargo.lock` note, deviations (D-1 to D-9 as implemented), the platform on which cancellation tests ran, open questions, and what was not verified (real engine, real archives, network, other operating systems).
