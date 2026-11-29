# EPIC-007: Library store and jobs

## Summary

- Two deliveries in one epic. Delivery 1 (Wave A, parallel with 002, 003, 004, 005) builds the application foundation inside `reforgeon-core` that needs no new API from the other crates: error registry, storage, atomic writes, schema versions, locks, library store, state machines, events, scheduler, settings, `Core::open` and `doctor`. Delivery 2 (Wave B1, after 002, 003 and 004 are integrated) wires identify, analyze, engine, build and run into `Core`.
- Crate touched: `reforgeon-core` only. Fifteen tasks (`TASK-100` to `TASK-114`): twelve in delivery 1, three in delivery 2.
- Core owns the single mapping from `RF-` codes to exit codes, the storage layout, the atomic write protocol and the state machines; the CLI and the future GUI call only `Core`.
- All tests use temporary data directories and synthetic data; no engine, no disc image and no network in delivery 1.
- Divergences between SDD-040, SDD-000, SDD-050, the PRD traceability table and the code are resolved in section 6.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-007` |
| Name | Library store and jobs |
| Phase | 1 First Native Execution |
| Milestone | M1a |
| Priority | P0 (critical path: every command depends on it) |
| Size | L (delivery 1: L; delivery 2: M) |
| Owner role | Senior, Rust systems (storage, concurrency) |
| Status | `TODO` |
| Depends on | `EPIC-001` (done); delivery 2 also `EPIC-002`, `EPIC-003`, `EPIC-004` |
| Crates touched | `crates/reforgeon-core/` only |
| Branches | Delivery 1 `epic/007-library-store-and-jobs`; delivery 2 `epic/007-core-orchestration` |
| Target release | `v0.1.0` |
| Wave | A (delivery 1), B1 (delivery 2) |
| Task identifier block | `TASK-100` to `TASK-119` (`TASK-100` to `TASK-114` used) |

## 2. Objective

Delivery 1: `Core::open(CoreOptions)` opens or creates a data directory, recovers from interrupted writes, and offers a library store, a settings store, a job scheduler with events and cancellation, state machines, and `doctor`, all crash-safe and cross-process safe, with every file written atomically and versioned. Delivery 2: `Core` can identify and add an image, analyze it, prepare and verify the engine, build and run a game, writing the stored records of SDD-000 section 11 and emitting the events of section 7.

## 3. Value

Provides the shared brain of the CLI and the GUI. After delivery 1 the CLI can already serve `config` and `doctor`; after delivery 2 it can serve the whole M1a flow except `report` (EPIC-006).

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-LIB-001` to `FR-LIB-005` | Library entries, derived states, per-game directories, removal that never touches the image | none | SDD-000, SDD-040 |
| `FR-IMPORT-001`, `FR-IMPORT-006` | Admission and duplicate detection by hash and `GameId` (CLI and GUI wiring elsewhere) | none | SDD-010, SDD-040 |
| `FR-RECOMP-007`, `FR-RECOMP-008`, `FR-RECOMP-010`, `FR-RECOMP-011` | Build job, build records, per-game and engine locks (delivery 2) | ADR-0002, ADR-0003, ADR-0005 | SDD-030, SDD-040 |
| `FR-RUN-002`, `FR-RUN-005` | Run job on a chosen build, one run per game (delivery 2) | ADR-0002, ADR-0008 | SDD-040 |
| `FR-SET-001`, `FR-SET-002` (store part) | Global and per-game settings with precedence and validation; see I-11 in the roadmap | none | SDD-040, SDD-000 |
| `FR-CLI-007` | All logic lives in core; the CLI stays thin | ADR-0009 | SDD-040, SDD-050 |
| `NFR-LIB-001` | Fast listing from the index | none | SDD-040 |
| `NFR-SEC-*` (storage part), `NFR-PRIV-*` | Atomic writes, path confinement, allow-listed outputs | ADR-0006 | SDD-040 |
| `NFR-DIST-003` | Everything inside the data directory | ADR-0005 | SDD-040, SDD-030 |

Left to other epics: report generation (EPIC-006), saves (EPIC-010), patches (EPIC-011), mods (EPIC-012), the GUI (EPIC-008), the remainder of settings (EPIC-009).

## 5. Scope and out of scope

### 5.1 In scope

- Delivery 1: error registry and exit-code table, data directory layout and confinement, identifiers and UTC time, atomic writer, schema versioning and migration framework, advisory locks, library records and store, index recovery, state machines, events and bus, scheduler, settings store and resolver, `Core::open`, `doctor` with a directory bundle, stale file cleanup.
- Delivery 2: `identify`, `library_add`, `analyze`, engine service, private disc copy creation, build job, run job, error adapters from the three lower crates, orphan recovery.

### 5.2 Out of scope

- Reports (EPIC-006), saves, patches, mods, patch lookup, the hash cache beyond what `library_add` needs, GUI, MCP, retention policy for old builds, diagnostic archive format (a directory is written).
- Any real engine execution or network access: delivery 2 uses the fake engine of EPIC-004.

### 5.3 File scope

- May edit: everything under `crates/reforgeon-core/`.
- Root `Cargo.toml` is never edited. `Cargo.lock` changes only through `cargo` when adding `serde`, `serde_json`, `toml`, `ulid` (dependencies) and `tempfile`, `proptest` (dev-dependencies) to `crates/reforgeon-core/Cargo.toml`, and, in delivery 2 only, when enabling the Cargo feature `test-support` of the three lower crates as a dev-dependency feature; list every change in the hand-off.
- Not allowed: any other crate.

## 6. Design

Follow SDD-040 for the structure and SDD-000 for names, shapes and codes. Where sources disagree, these decisions bind this epic.

| Id | Divergence | Decision |
| --- | --- | --- |
| D-1 | Error codes: SDD-040 section 11 gives `RF-LIB-002` (image changed), `-003` (same serial different image), `-004` (job active), `-005` (hash mismatch), `-006` (lock), `-007` (interrupted), `-008`, `-010`, `-011`, and `RF-CFG-003`/`-004` other meanings; SDD-000 registers different meanings | SDD-000 wins. Mapping: game not found `RF-LIB-001`; same `GameId` and hash already in the library `RF-LIB-002`; stored JSON newer than supported or corrupt `RF-LIB-003`; no build to run `RF-LIB-004`; job not found `RF-LIB-005`; invalid state transition, active conflicting job, or lock not acquired in time `RF-LIB-006`; image hash differs from the recorded one `RF-LIB-007`; TOML parse failure `RF-CFG-003`; usage errors `RF-CFG-004`. Same serial with a different image hash is `RF-LIB-006` with a detail naming the conflict (no registry code exists; the roadmap lists it under blocker B-8). An interrupted job (delivery 2) is `RF-LIB-006` with detail `interrupted` for the same reason |
| D-2 | Where the exit-code mapping lives: SDD-000 section 13.6 says one place in `reforgeon-core`; SDD-050 section 7 puts the function in the CLI | Core. `exit_code_for(code: &str) -> Option<i32>` and `CoreError::exit_code()` built from one table `ERROR_TABLE` that contains every code of SDD-000 section 8.1 with its exit code (section 6.3 of SDD-000: `RF-ELF-*` 10, `RF-DISC-002` 11, `RF-DISC-003` and `-006` 12, `RF-ENGINE-001` and `-008` 20, and so on). The CLI keeps only a typed `ExitStatus` (EPIC-005) |
| D-3 | `library.json` shape: SDD-000 section 11.7 (flat fields `image_path`, `image_sha256`, `image_format`, `state`, `base_state`, `last_error`, `latest_build_id`, `compat_level`, `last_played_at`) versus SDD-040 section 5.1 (nested `image`, `stored_state`, `compat`, `latest_report`) | SDD-000 field names win. `state` stores only persisted states (`imported`, `analysis-pending`, `build-failed`, `built`, `playable`, `experimental`, `unsupported`); `analyzing`, `building`, `running` and the `update-available` overlay are computed on read and never written (SDD-040 section 5.4), and `base_state` appears only in computed output. Per-game files stay authoritative; the index is rebuildable |
| D-4 | `identity.json` shape: SDD-000 section 11.3 versus SDD-010 section 5.6 (lowercase region, `reforge_version`, extra `serial_raw`, `volume_id`) | SDD-000 wins for names and values (`region` `NTSC-U`, `tool_version`); `serial_raw` and `volume_id` are added as optional fields. The record type is defined here (`IdentityRecord`) so that delivery 1 needs no `reforgeon-disc` item beyond `GameId` |
| D-5 | Backup file names: SDD-000 section 10.2 says `<name>.bak.v<N>` before a migration; SDD-040 section 4.3 says `<name>.v<N>.bak` | SDD-000 wins: `<name>.bak.v<N>` for migration backups; `<name>.bak` for the previous generation kept by the atomic writer |
| D-6 | `config.toml`: SDD-000 says not versioned and unknown keys rejected; SDD-040 says it starts with `schema_version` and unknown keys are preserved on load | SDD-000 wins: no `schema_version` in `config.toml` or `settings.toml`; an unknown key on load or on set gives `RF-CFG-001` |
| D-7 | Setting ranges: SDD-040 `engine.jobs` 1 to 256 and `run.scale` 1 to 3; SDD-000 `engine.jobs` 0 or more with 0 meaning automatic and `run.scale` 1 or more | SDD-000 wins, with a sanity ceiling of 256 for `engine.jobs` and 8 for `run.scale` that produces `RF-CFG-002` beyond it (recorded in the hand-off for SDD-000) |
| D-8 | The facade: SDD-000 section 13.4 (one method per operation returning `JobHandle<T>`) versus SDD-040 section 3.1 (`submit(JobRequest)` plus inline helpers) | SDD-040 for the method set, SDD-000 for the type names `Core`, `Core::open`, `subscribe`, `JobHandle`, `GameRef`. `JobHandle` has `id()`, `cancel()` and `wait(self) -> Result<JobResult, CoreError>` where `JobResult` wraps the `serde_json::Value` that is also the `result` field of `job.finished` |
| D-9 | Which crate owns FR-SET-001 and FR-SET-002 (the traceability table maps them to EPIC-009) | The settings store, validation and precedence resolver are implemented here because `config get`, `config set` and `config list` ships in M1a; EPIC-009 keeps per-game effects, GUI and the later keys. The orchestrator updates `docs/prds/traceability.md` |
| D-10 | `Core` crate re-exports | Keep the existing re-exports (`analysis`, `engine`, `GameId`, `GameIdError`, `SystemCnf`, `SystemCnfError`, `CompatLevel`, `GameState`, `JobState`); add re-exports of lower-crate types only in delivery 2 and only the ones the CLI needs |
| D-11 | Locks | `File::lock` and `try_lock` from the standard library (stable for this toolchain) with a polling timeout; lock order `settings` or `library`, then `game`, then `engine` |
| D-12 | Dependencies | No `thiserror`, no date-time crate, no `sha2` in delivery 1 |

Layout planned inside the crate: `error.rs`, `table.rs` (error table), `layout.rs`, `ids.rs`, `time.rs`, `atomic.rs`, `schema.rs`, `locks.rs`, `records.rs`, `library.rs`, `recovery.rs`, `state.rs` (existing, extended), `events.rs`, `bus.rs`, `scheduler.rs`, `settings.rs`, `core.rs`, `doctor.rs`; delivery 2 adds `identify.rs`, `analyze.rs`, `engine_service.rs`, `build.rs`, `run.rs`, `adapters.rs`.

Dependencies (exact versions, recorded in `Cargo.lock`, verified as latest stable on the day of the work): `serde` (observed `1.0.229`, derive), `serde_json` (`1.0.154`), `toml` (`1.2.3`), `ulid` (`3.0.0`); dev-only `tempfile` (`3.27.0`), `proptest` (`1.12.0`).

## 7. Public contracts

Delivery 1 exports, from `reforgeon_core`, the items below (EPIC-005 Wave B, EPIC-006 and the GUI rely on exactly these names). Delivery 2 adds the items marked (B).

```rust
// planned; crate reforgeon-core
pub struct ErrorCode(&'static str);                       // as_str()
pub struct ErrorInfo { pub code: &'static str, pub meaning: &'static str, pub exit_code: i32 }
pub const ERROR_TABLE: &[ErrorInfo];                       // all of SDD-000 section 8.1
pub fn exit_code_for(code: &str) -> Option<i32>;
pub trait HasErrorCode { fn code(&self) -> Option<&'static str>; fn exit_code(&self) -> i32; } // None code = cancelled, exit 40
pub enum CoreError { /* storage, config, library, scheduler variants; carries a code */ }
impl HasErrorCode for CoreError {}

pub struct DataDirLayout { /* root */ }                    // new(root), root(), config_path(), library_path(), game_dir(&GameId),
                                                           // identity_path(&GameId), analysis_path(&GameId), settings_path(&GameId),
                                                           // reports_dir(&GameId), saves_dir/patches_dir/mods_dir(&GameId),
                                                           // builds_dir(&GameId), engine_dir(&str), cache_dir(), locks_dir(), logs_dir(), diagnostics_dir()
pub struct JobId(/* job-<ULID> */);                        // new(), parse(&str), as_str()
pub fn utc_now() -> String;                                // RFC 3339, UTC, Z suffix, seconds precision
pub fn utc_from_unix(secs: i64) -> String;

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), CoreError>;       // RF-IO-005 on failure
pub struct SchemaPolicy { pub current: u32 /* migrations table */ }
pub struct IdentityRecord { /* SDD-000 section 11.3 fields + optional serial_raw, volume_id */ }
pub struct LibraryEntry { /* SDD-000 section 11.7 fields */ }
pub struct LibraryStore { /* opened on a DataDirLayout */ }
impl LibraryStore {
    pub fn open(layout: &DataDirLayout) -> Result<LibraryStore, CoreError>;
    pub fn add(&self, identity: &IdentityRecord, image_path: &str) -> Result<AddOutcome, CoreError>;  // Added | Relocated; RF-LIB-002/006
    pub fn list(&self) -> Result<Vec<LibraryEntry>, CoreError>;                 // sorted by game_id
    pub fn get(&self, id: &GameId) -> Result<LibraryEntry, CoreError>;          // RF-LIB-001
    pub fn remove(&self, id: &GameId, scope: RemoveScope) -> Result<RemoveReport, CoreError>;
    pub fn set_state(&self, id: &GameId, event: GameEvent) -> Result<GameState, CoreError>;   // RF-LIB-006 on invalid transition
}
pub enum RemoveScope { Entry, Everything }
pub enum GameEvent { /* rows of SDD-000 section 3.2 */ }
pub fn next_state(from: GameState, event: GameEvent) -> Result<GameState, CoreError>;
pub fn derive_state(stored: GameState, active: &[JobKind], engine_drift: bool) -> (GameState, Option<GameState>); // (state, base_state)
pub enum JobKind { Identify, Analyze, EnginePrepare, Build, Run, Report }       // as_str(): "identify", "analyze", "engine-prepare", "build", "run", "report"

pub struct Event { /* envelope of SDD-000 section 7.1 */ }                      // to_json_line() -> String; the ten event bodies of section 7.2
pub struct Subscription;                                                         // recv(), recv_timeout(Duration), try_recv()
pub struct Scheduler;                                                            // submit(kind, game, work) -> Result<JobHandle, CoreError>; cancel(&JobId)
pub struct JobHandle { /* id(), cancel(), wait() */ }
pub struct JobResult(pub serde_json::Value);
pub struct JobCtx<'a> { /* cancel flag, emit(progress|log|body) */ }

pub struct SettingsStore;                                                        // get(key, game), set(key, value, game), list(game)
pub struct ResolvedValue { pub key: String, pub value: serde_json::Value, pub source: Source, pub not_applied: bool }
pub enum Source { Default, Global, Game, Env, Flag }                             // as_str(): "default", "global", "game", "env", "flag"
pub struct CoreOptions { pub data_dir: PathBuf, pub offline: bool }
pub struct Core;                                                                  // open(CoreOptions), data_dir(), subscribe(), library(), settings(), doctor()
pub struct DoctorReport { pub checks: Vec<DoctorCheck>, pub failures: u32, pub warnings: u32, pub bundle_path: Option<String> }
pub struct DoctorCheck { pub id: String, pub status: CheckStatus, pub message: Option<String> }   // Ok | Warn | Fail
// (B) Core::identify, library_add, analyze, engine_status/prepare/verify, build, run, submit(JobRequest), cancel, job
// unchanged: CompatLevel, GameState, JobState, re-exports
```

Serialised shapes are exactly those of SDD-000 sections 7, 11.3 and 11.7 (decisions D-3 and D-4). `Event::to_json_line` never contains a newline and escapes control characters.

## 8. Tasks

Every task is one commit with the trailer `Refs: EPIC-007 TASK-NNN`. Tasks 100 to 111 are delivery 1; 112 to 114 are delivery 2 and start only after the roadmap says Wave A is integrated.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-100` | Add `ErrorCode`, `ErrorInfo`, `ERROR_TABLE` (every code and exit code of SDD-000 sections 8.1 and 6.3), `exit_code_for`, `HasErrorCode`, `CoreError`; add `serde`, `serde_json` as needed | `Cargo.toml`, `src/error.rs`, `src/table.rs` | `cargo test -p reforgeon-core error` | Tests pass: a drift test reads `docs/sdds/000-shared-definitions.md` from the workspace root and asserts the table contains exactly the codes of section 8.1; `RF-DISC-002` maps to 11, `RF-DISC-003` to 12, `RF-ENGINE-001` to 20, `RF-NET-001` to 50, `RF-ELF-001` to 10; no duplicate code; `CoreError` with no code reports exit 40 |
| `TASK-101` | Add `DataDirLayout` with confinement (`RF-IO-004`), game-scoped paths built only from a validated `GameId`, directory creation with user-only permissions on Unix, `JobId` (`ulid`), and the own UTC formatter; add `ulid` | `Cargo.toml`, `src/layout.rs`, `src/ids.rs`, `src/time.rs` | `cargo test -p reforgeon-core -- layout ids time` | Tests pass: every path helper stays inside the root; a symlink or `..` escape is refused (`RF-IO-004`, symlink case on Unix runs, on Windows asserts the `..` case); `JobId` round-trips and sorts by creation; `utc_from_unix` is correct for 1970-01-01, 2000-02-29, 2038-01-19 and 2026-11-28 |
| `TASK-102` | Add the atomic writer (temporary file with exclusive creation, write, flush, `sync_all`, keep previous generation as `<name>.bak`, rename, directory sync on Unix, `RF-IO-005`), through a `FileOps` trait with a fault-injecting implementation for tests, and stale temporary file cleanup | `src/atomic.rs` | `cargo test -p reforgeon-core atomic` | Tests pass: faults before creation, after write, before rename and after rename leave either the old or the new content, never a partial file; leftover temporary files older than one minute are removed; the previous generation exists after a second write |
| `TASK-103` | Add versioned file IO: read with `schema_version`, a migration chain of pure functions, newer-than-supported refusal without modification (`RF-LIB-003`), migration backup `<name>.bak.v<N>` before the rewrite, preservation of unknown fields within a version (flattened map), frozen fixture strings per version | `src/schema.rs` | `cargo test -p reforgeon-core schema` | Tests pass: v1 reads; a fabricated v0 migrates to v1 and writes the backup; v99 is refused and the file bytes are unchanged; unknown fields survive a rewrite |
| `TASK-104` | Add advisory locks (`library`, `engine`, `game-<GameId>`, `settings`) in `cache/locks/` with a polling timeout (`RF-LIB-006`), a lock-order checker active in debug builds, and a test helper binary target for two-process contention | `src/locks.rs`, `tests/locks.rs`, `tests/support/lock_holder.rs`, `Cargo.toml` (bin entry) | `cargo test -p reforgeon-core --test locks` | Tests pass: two processes contend for each lock; a killed holder releases it; taking `engine` before `game` panics in debug (test uses `catch_unwind` on the checker only) or returns the ordering error |
| `TASK-105` | Add `IdentityRecord`, `LibraryEntry` and `LibraryStore` (`open`, `add`, `list`, `get`, `remove`): admission writes `identity.json` and the index entry and creates the game sub-folders; duplicate and relocation rules (D-1); removal scopes with explicit path lists, refusal while a job is active, never touching the image | `src/records.rs`, `src/library.rs` | `cargo test -p reforgeon-core library` | Tests pass: add then list then show; same identity twice gives `RF-LIB-002`; same `GameId` with another hash gives `RF-LIB-006`; remove `Entry` keeps saves, `Everything` removes them; removal of a game with an active job is refused; the serialised entry has exactly the SDD-000 section 11.7 keys |
| `TASK-106` | Add index recovery: on a corrupt `library.json` try `.bak`, else move the bad file to `library.json.corrupt-<UTC>` and rebuild from `games/*/identity.json`; mark entries whose image path cannot be recovered | `src/recovery.rs`, `src/library.rs` | `cargo test -p reforgeon-core recovery` | Tests pass: corrupt index with good backup restores; corrupt index and backup rebuilds an index equal to the expected one; user files are untouched; a newer `schema_version` is refused rather than rebuilt |
| `TASK-107` | Extend the state types with `GameEvent`, `next_state` (the table of SDD-000 section 3.2 as data), job state transitions, and `derive_state`; keep `GameState`, `JobState` and their 6 tests | `src/state.rs` | `cargo test -p reforgeon-core state` | Tests pass: every row of section 3.2 is a test; every pair not in the table is rejected with `RF-LIB-006`; transient states are never persisted; `update-available` overlay keeps `base_state`; the 6 existing tests still pass |
| `TASK-108` | Add the event types (envelope and ten bodies of SDD-000 section 7), JSON Lines serialisation, and the bus: bounded channels per subscriber, coalescing of `job.progress` to ten per second per job, lifecycle events never dropped (bounded block then lagging mark) | `src/events.rs`, `src/bus.rs` | `cargo test -p reforgeon-core -- events bus` | Tests pass: each event serialises to exactly the field names and types of section 7; envelope fields always present; a slow subscriber does not lose `job.started`, `job.finished` or `job.failed`; progress is coalesced |
| `TASK-109` | Add the scheduler: heavy class (one at a time across the data directory), light class (two at a time), interactive (one per game), per-game exclusion, FIFO queues, cancellation of queued and running jobs through a flag and a cross-process marker file, exactly one terminal event per job, `logs/<JobId>.jsonl` event log, `JobHandle` | `src/scheduler.rs` | `cargo test -p reforgeon-core scheduler` | Tests pass with closure jobs: heavy exclusivity, light concurrency of two, per-game exclusion, queued cancel is immediate, running cancel sets the flag and ends `cancelled`, event order starts with `job.started` and ends with one terminal event, a panicking job becomes `failed` without poisoning the scheduler |
| `TASK-110` | Add the settings store: the key registry of SDD-000 section 9.1 with types and validation (D-6, D-7, platform check for `run.backend`), resolver with precedence flag, environment, per-game, global, default, `config.toml` and `settings.toml` IO through `toml`, offline override, `not_applied` marking for `run.backend` and `run.fullscreen`, `get`, `set`, `list`; add `toml` | `Cargo.toml`, `src/settings.rs` | `cargo test -p reforgeon-core settings` | Tests pass: precedence matrix for every key; both-switch rule for `network.allow_patch_lookup`; unknown key `RF-CFG-001`; invalid value `RF-CFG-002`; unparsable file `RF-CFG-003`; `REFORGEON_OFFLINE` forces network keys false; set writes atomically under the settings lock |
| `TASK-111` | Add `Core::open` (layout creation, stale temporary file cleanup, schema checks, index reconciliation), `Core::{data_dir, subscribe, library, settings}`, and `doctor` (checks: data directory writable, schema versions current, index consistent with games, stale temporary files and locks, platform info) with a directory bundle `diagnostics/<UTC>/summary.json` built from an allow-list; add `proptest` | `src/core.rs`, `src/doctor.rs`, `tests/core_open.rs` | `cargo test -p reforgeon-core --test core_open` | Tests pass: open on an empty directory creates the layout; open on a read-only directory gives `RF-IO-006`; doctor reports a planted newer-schema file as a failure and a missing image as a warning; the bundle contains no image path and no host path (string scan); property test: random strings as keys and values never panic the settings parser |
| `TASK-112` | (B) Add `Core::identify`, `Core::library_add` and `Core::analyze` over `reforgeon-disc` and `reforgeon-analysis`: `identify` job, hash cache keyed on path, size and modification time, admission through `LibraryStore`, boot executable and module bytes read under caps, `analysis.json` written with the SDD-000 envelope fields plus the blocks of `Analysis::to_json_value` (EPIC-003 decision D-5), C1 and C2 evidence, adapters from `DiscError` and `ElfError` to `CoreError` codes; enable the `test-support` features of the lower crates as dev-dependency features | `Cargo.toml`, `src/identify.rs`, `src/analyze.rs`, `src/adapters.rs`, `tests/identify_analyze.rs` | `cargo test -p reforgeon-core --test identify_analyze` | Tests pass on synthetic images: identity matches the builder inputs; non-PS2 image maps to exit 12; raw dump to 11; truncated to 10; `analyze` of a path not in the library gives `RF-LIB-001`; `analysis.json` exists, has `schema_version` 1 and the envelope fields; the image's content, size and modification time are unchanged |
| `TASK-113` | (B) Add the engine service and build job: `engine_status`, `engine_prepare`, `engine_verify` as jobs with events mapped from `EngineEvent`, private disc copy creation with `DiscImage::export_iso` into `cache/disc/<sha256>.iso`, sealed read-only and adopted through `PrivateDisc::adopt`, `BuildId` creation, `build` job with state transitions and `build-manifest.json` read back into a core type, adapters from `EngineError` | `src/engine_service.rs`, `src/build.rs`, `src/adapters.rs`, `tests/build_job.rs` | `cargo test -p reforgeon-core --test build_job` | Tests pass with the fake engine: success path emits `job.started`, six `build.stage` pairs, `job.finished` and leaves state `built`; stage-3 failure gives `RF-ENGINE-004`, state `build-failed`; engine not prepared gives exit 20; the original image is unchanged and never appears in the engine's arguments |
| `TASK-114` | (B) Add the run job and orphan recovery: `run` on the latest successful build or a chosen `BuildId` (`RF-LIB-004` without a build), per-game lock, memory card under `saves/`, `run.started` and `run.exited` events, `runs.jsonl` append, pid records and start-up termination of survivors that match their start time, remaining error adapters | `src/run.rs`, `src/recovery.rs`, `tests/run_job.rs` | `cargo test -p reforgeon-core --test run_job` | Tests pass with the fake runner: normal exit, failing exit (`RF-ENGINE-006`), cancel; a recorded orphan from a simulated crash is terminated on the next `Core::open` and its job marked failed with the interrupted detail |

## 9. Test strategy

- Unit tests per module; integration tests in `tests/` using only public API and temporary data directories.
- Fault injection for the atomic writer; two-process tests through a helper binary for locks; closure jobs for the scheduler; frozen fixtures for schema versions; a drift test against SDD-000 for the error table; privacy scans for `doctor`.
- Delivery 2 uses the synthetic disc and ELF builders (`test-support`) and the fake engine of EPIC-004.
- Not covered: the real engine, Windows job objects, very large libraries (a 1,000-entry listing time check is included in TASK-105 as an assertion under 500 ms in a debug build; the 50 ms target of SDD-040 is measured later), macOS.

## 10. Security

- Trust boundary: every user-controlled string reaching a path (game ids, setting values, image paths stored as data). `GameId` validated before use as a directory name; confinement check on every join; symbolic links never followed for writes or deletes.
- Deletion only through explicit lists of known paths under `games/<GameId>/`, `builds/<GameId>/` and `cache/`; never a recursive delete of a computed path outside them.
- Settings that enable network features default to off or need two switches; offline mode wins over everything.
- Outputs (events, doctor bundle) built from allow-lists; no host paths, no game content.
- Recovery never trusts a pid file blindly: terminate only when the recorded start time matches (delivery 2).
- Proving tests: TASK-101, 102, 105, 106, 111, 114.

## 11. Performance

- Listing 1,000 library entries under 500 ms in a debug build (TASK-105); the SDD target (50 ms) is measured on release builds by a later task.
- Atomic writes are limited to small files. Event coalescing keeps progress at ten per second per job (TASK-108).

## 12. Cross-platform

- Path handling through `std::path`; Unix-only items (mode `0700`, directory sync, symlink test, process group) behind `cfg(unix)` with Windows equivalents or documented residual risk (directory flush on Windows is not available through safe APIs). Acceptance evidence from Windows 11 x86-64; other platforms from CI once the workflow runs; nothing is claimed as supported.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Workspace passes | `cargo test --workspace` | Exit code 0; the 6 foundation tests of this crate still pass; no ignored test |
| AC-4 | Error table matches SDD-000 | `cargo test -p reforgeon-core error` | Passes (drift test) |
| AC-5 | Crash safety | `cargo test -p reforgeon-core -- atomic recovery` | Passes (fault injection and recovery) |
| AC-6 | Cross-process locks | `cargo test -p reforgeon-core --test locks` | Passes |
| AC-7 | State machine complete | `cargo test -p reforgeon-core state` | Every row of SDD-000 section 3.2 has a test; invalid transitions rejected |
| AC-8 | Scheduler and events | `cargo test -p reforgeon-core -- scheduler events bus` | Pass |
| AC-9 | Settings | `cargo test -p reforgeon-core settings` | Precedence matrix passes |
| AC-10 | `Core::open` and `doctor` | `cargo test -p reforgeon-core --test core_open` | Passes |
| AC-11 | Only allowed dependencies | `cargo tree -p reforgeon-core --depth 1` | Workspace crates plus `serde`, `serde_json`, `toml`, `ulid`; dev: `tempfile`, `proptest`; exact pinned versions in `Cargo.toml` |
| AC-12 | Only this crate changed | `git diff --stat <branch point>..HEAD` | Paths limited to `crates/reforgeon-core/` and `Cargo.lock` |
| AC-13 | No `unsafe` | search for `unsafe` in the crate | No match |
| AC-14 | Delivery 2 only: identify, analyze, build, run | `cargo test -p reforgeon-core --test identify_analyze --test build_job --test run_job` | Pass; the user's image unchanged in every test |

## 14. Required evidence

Outputs of AC-1 to AC-14 (summarised; AC-14 only for delivery 2), test counts before (6) and after, the dependency list with exact versions and the `Cargo.lock` note, the fault points covered by the atomic writer tests, the list of decisions D-1 to D-12 as implemented, and (delivery 2) the mapping table from lower-crate errors to codes. Metadata only.

## 15. Definition of done

- Delivery 1: tasks 100 to 111 committed one by one, AC-1 to AC-13 pass, hand-off written. Delivery 2: tasks 112 to 114 committed, AC-14 passes.
- No file outside `crates/reforgeon-core/` and `Cargo.lock` changed.
- Section 7 contract exists with exactly those names for the delivery.
- No process left running (helper binaries, fake engine).
- The hand-off proposes: SDD-040 error-code and file-name reconciliation (D-1, D-3 to D-7), the traceability update (D-9), a CHANGELOG entry.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Epic too large for one senior | Medium | Medium | Delivery split; delivery 1 is useful alone; if time runs out the orchestrator moves tasks 109 to 111 to a second senior after integration of 100 to 108 |
| Windows file replace and flush semantics differ from Unix | Medium | Medium | Documented residual window; fault injection covers logic, not the OS |
| Lock behaviour of `File::lock` differs across platforms | Medium | Medium | Two-process tests on the acceptance platform; polling timeout |
| Registry gaps (`same serial, other hash`, `interrupted`) | High | Low | Detail strings now; registry entries proposed in the hand-off (roadmap B-8) |

## 17. Stop conditions

Stop and report (reason, attempts, options, recommendation) when:

- A dependency outside the allow-list or a change outside `crates/reforgeon-core/` would be needed.
- A lower-crate API assumed by delivery 2 does not match the integrated code (stop and report; do not edit the other crate).
- Atomic replace cannot be made to behave on the acceptance platform after three reasoned attempts.
- A test would have to be disabled or weakened, or real game data would be needed.
- Delivery 2 is requested before EPIC-002, 003 and 004 are integrated.

## 18. Rollback

Discard the branch before integration. After integration, the orchestrator reverts task commits in reverse order. Delivery 1 writes no file that an earlier released version created, so reverting it before Wave B is safe; once Wave B (CLI wiring) is integrated, revert Wave B first. Data directories created by test builds are temporary.

## 19. Parallelisation

Delivery 1 runs with EPIC-002, 003, 004 and 005; the file scope is disjoint and delivery 1 uses only `GameId` from the lower crates. Delivery 2 (Wave B1) runs alone in `reforgeon-core` with EPIC-014 (new crate). EPIC-006 adds a `report` module to `reforgeon-core` and therefore waits for delivery 2; EPIC-005 Wave B waits for delivery 2 as well.

## 20. Hand-off for review

The reviewer receives this epic, the acceptance criteria, section 7 and the diff of the delivery branch against its branch point. The hand-off lists: commits and verification results per task, the acceptance criteria outcomes for the delivery, dependency changes with exact versions and the `Cargo.lock` note, deviations (D-1 to D-12 as implemented), open questions, and what was not verified (real engine, other operating systems, large libraries, release-build performance).
