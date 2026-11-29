# EPIC-009: Settings

## Summary

- Library and command-line parts only. No GUI work: the settings screens (`FR-SET-005`, `FR-SET-007`) wait for the GUI design gate (roadmap blocker B-2) and for EPIC-008 and EPIC-018.
- The settings store, the key registry, validation, precedence, per-game files, `config get|set|list` with `--game`, and the passing of `run.scale` and `engine.jobs` to the engine requests already exist (EPIC-007 and EPIC-005). This epic delivers only what is left: a public key registry for callers, a registry drift test, `config unset` (reset), a launch-time backend check, a missing-game check, clearer parse errors, the `high-contrast` theme value, and the library directory scan.
- Settings whose meaning depends on the real engine (`run.backend` and `run.fullscreen` reaching the engine, input device and profile, audio) are BLOCKED because SDD-030 does not define their mapping. Import and export of settings and any change to versioning or unknown-key behaviour wait for the owner (open question D-033).
- Fourteen tasks (`TASK-190` to `TASK-203`), one commit each, all data synthetic; `TASK-204` to `TASK-209` are reserved and not startable.
- New commands and rows are listed in section 6.3 and shall be added to `docs/sdds/000-shared-definitions.md` before `TASK-190`.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-009` |
| Name | Settings |
| Phase | 2 Universal Launcher MVP |
| Milestone | M2 |
| Priority | P1 |
| Size | M |
| Owner role | Senior, Rust systems |
| Status | `TODO` (waits for the section 6.3 additions in the shared definitions) |
| Depends on | `EPIC-007` (settings store, `Core`, jobs), `EPIC-005` (CLI and `config` handlers), `EPIC-004` (engine requests); all integrated on `release/v0.2.0` |
| Crates touched | `crates/reforgeon-core/` and `crates/reforgeon-cli/` only |
| Branch | `epic/009-settings` from `release/v0.2.0` |
| Target release | `v0.2.0` (the roadmap row says `v0.3.0`; the orchestrator updates it) |
| Wave | To be set by the orchestrator for the `v0.2.0` train |
| Task identifier block | `TASK-190` to `TASK-209` (`TASK-190` to `TASK-203` used, `TASK-204` to `TASK-209` reserved) |

## 2. Objective

After this epic a caller can ask the core for the list of settings keys with their types, ranges, defaults, scope and "applied by the engine" flag; the registry is proven equal to the shared definitions by a test; a stored value can be removed (`config unset`, global or per game) so the key resolves from the next level, with the source reported; asking for a setting of a game that is not in the library is an error; a bad settings file names the file; a backend that is not available on this platform makes `run` fail with `RF-CFG-002` before the engine starts; `ui.theme` accepts `high-contrast`; and `reforgeon library scan` adds the disc images found in the directories of `paths.library_dirs` without writing into them.

## 3. Value

Closes the library and command-line half of the M2 settings requirements, so that the GUI settings screens of EPIC-008 and EPIC-018 only render what the core already provides (key list, effective value, source, reset), and gives the launcher its library-folder import without GUI logic. It stops where the engine's real behaviour would have to be guessed.

## 4. Requirements covered

### 4.1 Already covered by earlier epics (no task here)

| Requirement | State today | Covered by (commit area, by subject) |
| --- | --- | --- |
| `FR-SET-001` | `config get`, `config set`, `config list` over `config.toml`; unknown key exits 2 and changes nothing | `feat(core): add the settings store and resolver`; `feat(cli): implement the config command handlers`; the CLI wiring in `feat(cli): wire report and remove the interim not-wired backend`; test `config_set_then_get_round_trips` |
| `FR-SET-002` | Every key validated by type and range with `RF-CFG-002`; the file is written only after validation; bad file is `RF-CFG-003` | `feat(core): add the settings store and resolver` (tests `invalid_values_are_rejected`, `unparsable_files_are_cfg_003`, `wrongly_typed_file_values_are_cfg_002`) |
| `FR-SET-003` | Resolver with default, global, per game, environment and flag; the source (`default`, `global`, `game`, `env`, `flag`) is reported by `get` and `list`; table-driven test for every key | `feat(core): add the settings store and resolver` (test `precedence_matrix_for_every_key`); `fix(settings): treat an empty REFORGEON_OFFLINE as unset` |
| `FR-SET-004` | Per-game overrides in `games/<GameId>/settings.toml`, limited to the keys marked per game; a global-only key is refused on `set --game` (`RF-CFG-004`) and on load (`RF-CFG-001`) | same commit and tests `per_game_files_are_separate_and_need_the_game`, `unknown_keys_are_rejected_everywhere` |
| `FR-SET-006` (set time) | `config set run.backend metal` is refused on Windows, `dx12` and `vulkan` accepted | test `run_backend_is_checked_against_the_platform` |
| `FR-RUN-004` (scale and jobs) | `Core::run_options` and `Core::default_build_options` read the resolved per-game values; the engine adapter sets `PS2_SCALE` and `PS2_JOBS` from typed fields (SDD-030) | `feat(core)` run and build wiring; `reforgeon-engine` process environment |
| `FR-SET-001` (`--game` sources) | `config list --game <GameId>` and `config get --game` show the winning source including `game` | `feat(cli): implement the config command handlers`, golden files `config-list.*` |
| Marking of unapplied keys | `not_applied` is true for `run.backend` and `run.fullscreen` and shown as "not yet applied" | same commits; SDD-030 open question O-10 |
| Offline override | `--offline` and `REFORGEON_OFFLINE` force every `network.*` key false and win over everything | `feat(core): add the settings store and resolver`; `fix(core): honour network.allow_toolchain_download when the engine prepares` |

Environment and flag sources exist today only for offline mode, because SDD-000 section 6.2 limits additional flags and section 9.2 lists three variables. A per-key flag or variable is not added (open question O-1).

### 4.2 Closed or partly closed by this epic

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-SET-002` (remainder) | Registry accessor and drift test make the validation table checkable; parse errors name the file; negative numbers reach validation instead of a usage error | none | SDD-000, SDD-040 |
| `FR-SET-005` (library part) | `SettingsStore::unset` and `config unset` implement "reset to default" and the return of the source to `global` or `default`; the screens are EPIC-008 | none | SDD-040, SDD-000 |
| `FR-SET-006` (launch time) | A backend that is not available on the platform, found in a file edited by hand or copied from another machine, makes `run` fail with `RF-CFG-002` before the engine starts | none | SDD-040, SDD-000 |
| `FR-RUN-004` (failure part) | Same check; scale and jobs reach the requests (end-to-end test with the fake engine). Passing `run.backend` and `run.fullscreen` is BLOCKED (section 6.2) | ADR-0002, ADR-0008 | SDD-030, SDD-040 |
| `FR-SET-007` (value part) | `ui.theme` gains `high-contrast`; applying language and theme in the GUI is EPIC-018 | none | SDD-000 |
| `FR-IMPORT-007` | `Core::scan_library` (job kind `scan`) and `reforgeon library scan` | none | SDD-040, SDD-050 |

### 4.3 Left to other epics or blocked

| Requirement | Owner or reason |
| --- | --- |
| `FR-SET-005` (screens), `FR-SET-007` (applying language and theme) | EPIC-008 and EPIC-018, after the GUI design gate (B-2) |
| `FR-INPUT-004` | EPIC-013; BLOCKED here: the engine contract defines no input option (section 6.2) |
| `FR-GH-009` | EPIC-020, Phase 7; BLOCKED: no audio-latency option is defined by the engine contract |
| `FR-SET-001` and `FR-SET-002` rows in `docs/prds/traceability.md` | Already named by roadmap inconsistency I-11; the orchestrator updates the table |

## 5. Scope and out of scope

### 5.1 In scope

- Public key registry and a drift test against SDD-000 section 9.1 (`TASK-190`, `TASK-191`).
- `ui.theme` value `high-contrast` (`TASK-192`).
- Missing-game check for `get` and `list` with a game (`TASK-193`).
- `SettingsStore::unset` and `config unset` (`TASK-194`, `TASK-195`).
- Settings-file error quality and negative values on the command line (`TASK-196`, `TASK-197`; part of tech-debt entry TD-025).
- Launch-time backend check and end-to-end effect tests (`TASK-198`, `TASK-199`).
- Library directory scan in core and CLI (`TASK-200` to `TASK-202`) and an end-to-end CLI test of the settings flow (`TASK-203`).

### 5.2 Out of scope

- The settings screens and the application of language and theme in the GUI (EPIC-008, EPIC-018).
- Passing `run.backend` and `run.fullscreen` to the engine, input device and mapping profile keys, audio keys, any key whose meaning needs the real engine (BLOCKED, section 6.2).
- Import and export of settings, a schema or version field in `config.toml` and `settings.toml`, and any change to unknown-key behaviour on load (open question D-033; reserved `TASK-204` and `TASK-205`).
- Per-key environment variables or command-line flags other than the existing global flags (open question O-1).
- `library add <directory>` and the Proposed `--recursive` flag (TD-025, next CLI epic).
- Scanning performed silently by any command: a scan runs only on an explicit `library scan` (SDD-040 section 5.2) or from the GUI.
- Controller mapping logic (EPIC-013).

### 5.3 File scope

- `crates/reforgeon-core/src/settings.rs`, `src/run.rs`, `src/lib.rs` (declare and re-export only), new `src/scan.rs` and `src/core_scan.rs`, `src/state.rs` (the `JobKind` variant `Scan => "scan"` in the `string_enum!` and its drift test `job_kinds_have_stable_names`), `src/scheduler.rs` (the exhaustive `class_of` match and one test), `src/events.rs` only if a kind list there needs the variant, `tests/settings_*.rs`, `tests/scan_*.rs`, and `tests/support/` helpers.
- `crates/reforgeon-cli/src/args.rs`, `src/commands.rs`, `src/backend.rs`, `src/core_backend.rs`, `src/handlers/`, `src/app/`, `src/render/` (the human table for scan results in `human.rs`; JSON through `json.rs`), `tests/`, and `tests/golden/` files for the new commands.
- Read-only checks of kind handling, no change expected: `crates/reforgeon-core/src/recovery.rs` (only `analyze` and `run` are special-cased; an interrupted `scan` job must take the generic path) and `crates/reforgeon-core/src/doctor.rs` (no kind handling today). If either needs a change, that is a stop condition.
- Shared files: the root `Cargo.toml` is never edited. No dependency is added: `std`, `serde_json` and `toml` are already used. `Cargo.lock` must not change; if it does, stop.
- Everything else is read-only, including `docs/`, `crates/reforgeon-engine/`, `crates/reforgeon-disc/` and `crates/reforgeon-analysis/`. A change outside the scope is a stop condition.

## 6. Design

### 6.1 Divergences and decisions

| Id | Divergence or gap | Decision |
| --- | --- | --- |
| D-1 | SDD-040 section 7.1 gives `engine.jobs` 1 to 256 (global and per game) and `run.scale` 1 to 3; SDD-000 section 9.1 gives `engine.jobs` 0 or more, global, and `run.scale` 1 or more | SDD-000 wins, as decided in EPIC-007 (D-7): the code uses 0 to 256 and 1 to 8. Row E adds an upper bound to a contract that today says only "0 or more" and "1 or more"; that is a contract change, not a transcription. For `run.scale`, 8 is a core limit, not a promise about the engine: SDD-040 section 7.1 says 1 to 3 and an engine accepting 4 to 8 is not confirmed (open question O-5); the value is passed as `PS2_SCALE` and an engine refusal is an engine failure. `engine.jobs` stays global; `default_build_options` reading it with a game is harmless and unchanged |
| D-2 | The PRD (`FR-SET-007`) lists four themes including `high-contrast`; SDD-000 lists three | The PRD requirement wins for the value set: `high-contrast` is added (row E of section 6.3). Rendering it is EPIC-018 |
| D-3 | `get` and `list` with `--game` for a game that is not in the library silently show global values (the game file is "not found" and treated as empty) | Both return `RF-LIB-001` (exit 1), like `set --game` does |
| D-4 | A hand-edited or copied `config.toml` may hold a backend valid by name but not available here; the load path validates without a platform | Loading stays platform-neutral (a file copied between machines stays readable and `list` works). The check happens where the value is used: `Core::run_options` and so `Core::run` fail with `RF-CFG-002` before the engine is started |
| D-5 | Reset: SDD-000 has no way to remove a stored value | New command `config unset`; unsetting a key that is not stored succeeds and changes nothing (idempotent); a global-only key with `--game` is `RF-CFG-004`; an unknown key `RF-CFG-001` |
| D-6 | `RF-CFG-003` for a bad file names no file (TD-025) | The detail names the file relative to the data directory (`config.toml` or `games/<GameId>/settings.toml`) and, when a `.bak` sibling exists and parses, says so. There is no automatic fallback to the backup: a silent fallback would hide the edit that broke the file. `doctor` already reports settings files (`settings-files`) |
| D-7 | Directory scan: SDD-040 section 5.2 says files are sniffed by content and the extension is only a prefilter; there is no scan command in SDD-000 | The scan considers regular files whose extension is `iso` or `chd` (any case); the content decides through the same identify path as `library add` (`RF-DISC-002`, `RF-DISC-003` and `RF-DISC-006` all mean "not a usable PS2 disc image" and give reason `not-an-image`; they are SDD-000 exit classes 11 and 12, and `RF-DISC-006` is "`SYSTEM.CNF` found but no valid serial"). Files with another extension are reported as skipped, not read. Sniffing files of other extensions is deferred (open question O-3). Non-recursive; the caps of D-10 apply |
| D-8 | `config` JSON documents: SDD-000 section 6.2 shows `{ key, value, source }`; the code also returns `not_applied` and `set` returns the source | The code is the contract; SDD-000 is updated (row C of section 6.3). `unset` uses the same shape |
| D-9 | D-033 (versioning and unknown keys of the settings files) is an open owner question | Not decided here. Behaviour stays as SDD-000 section 10.2 says (not versioned, unknown keys rejected with `RF-CFG-001` on load and set). Nothing in `TASK-190` to `TASK-203` depends on the answer. Anything that does is reserved (section 8.2) |
| D-10 | Scan caps and ordering | Constants in `scan.rs`: `SCAN_MAX_DIRECTORIES` = 32 entries of `paths.library_dirs` processed, in stored order (the rest are not read and set `truncated`); `SCAN_MAX_ENTRIES` = 10,000 directory entries kept per directory; `SCAN_MAX_IDENTIFIED` = 200 candidates identified (hashed) per scan across all directories (the rest are counted in `counts.not_examined` and set `truncated`); `SCAN_MAX_REPORTED_SKIPS` = 1,000 entries in `skipped` (further skips are only counted in `counts.skipped`). `read_dir` order is unspecified, so the listing streams every name and keeps the 10,000 smallest by byte order in a bounded heap (memory bounded, result deterministic), and stops reading at a hard ceiling of 1,000,000 names, which sets `truncated`. Candidates are processed in sorted order; the order is that of the `OsStr` encoded bytes of each name. An entry is a name kept by the listing of a processed directory; the listing drops everything that is neither a regular file nor a link (subdirectories, devices, sockets) before the bounded heap, so such names are not entries, use no part of the 10,000 cap and are in no counter; each entry is classified exactly once. Counters, each defined once: `counts.directories` = `paths.library_dirs` entries processed (at most 32; entries beyond the cap are not counted, only `truncated` is set); `counts.examined` = entries classified, by the prefilter (`extension`, `link`) or after identify; `counts.added` = images added; `counts.skipped` = every classified entry that was not added, prefilter skips included and including those beyond the 1,000 entries reported in `skipped`; `counts.not_examined` = image candidates (entries that passed the prefilter) beyond the 200-identify cap, never classified. Invariants: `examined = added + skipped`, and entries kept = `examined + not_examined`. Names beyond the 10,000-per-directory cap or the 1,000,000-name ceiling are never classified and appear in no counter; they only set `truncated`. TASK-201 tests the counter arithmetic and the 32-directory, 200-identify and 1,000-skip caps with the limits passed as parameters |
| D-11 | The same image in two scanned directories: `LibraryStore::add` returns `Relocated` for the same `GameId` and hash at a new path and rewrites `image_path`, so repeated scans would flip-flop | The scan never relocates. After identify and before any add, it looks the `GameId` up (`LibraryStore::get`): same hash at any path gives skipped `already-in-library` (`RF-LIB-002`) and `image_path` stays unchanged; a different hash gives skipped `rejected` with the code `LIB_CONFLICT` emits today (`RF-LIB-006`, "same serial, different image"; SDD-000 describes `RF-LIB-006` as an invalid transition, a pre-existing mismatch reported in the hand-off). Only an absent `GameId` (`RF-LIB-001` from `get`) reaches `add`; any other error from `get` (for example `RF-LIB-003` for an index written by a newer version) makes that file a skipped `unreadable` entry with its code. Residual race: a `library add` of the same image from another path between lookup and add could still relocate; accepted, since relocation is the documented behaviour of `library add`. `library.rs` is not changed (out of scope) |
| D-12 | Links and reparse points: Windows junctions and other reparse points are not `is_symlink` | Known limitation: cloud placeholder and deduplicated files on Windows (for example in a synced folder) also carry the reparse-point attribute and are skipped as `link`; the skip is visible in the result and is part of O-6. A link is an entry whose `symlink_metadata` is a symbolic link or, on Windows, carries `FILE_ATTRIBUTE_REPARSE_POINT` (0x400, read through `std::os::windows::fs::MetadataExt`, no `unsafe`). This applies to files (reason `link`) and to each `paths.library_dirs` entry itself: a linked directory is not scanned and is listed in `link_directories` (whether users want a linked folder scanned is open question O-6). `DiscImage::open` follows links, so the scan re-checks `symlink_metadata` immediately before opening each file; a swap in the remaining window only makes a read-only identify of another file, which is accepted. Confinement is name-level: names come from the listing and are joined to the directory as one component, never parsed as paths |
| D-13 | Scheduler class of `scan`; `class_of` is an exhaustive match, so the new variant forces a decision | `Light`. A scan identifies images one after another inside one job, hashing whole images, like `identify`. `Heavy` is limited to one job per process (`HEAVY_LIMIT`, scheduler.rs), so a Heavy scan would queue builds and engine preparation behind a job that only reads images and appends library entries, while a Light job overlaps a Heavy one (test `light_jobs_overlap_a_heavy_job`). A scan runs alongside builds safely because `add` locks per file and an existing game never reaches `add` (D-11). It does hold one of the `LIGHT_LIMIT` = 2 slots for its whole length (up to 200 whole-image hashes), so a second scan or an `identify`, `analyze` or `report` job can wait behind it; accepted and documented in the SDD-040 scheduling table; `Interactive` is for a running game. The job has no game (`game: None`); `add` takes the library and game locks per file. Test `scan_is_a_light_job` in `scheduler.rs` asserts `class_of(JobKind::Scan)` |

### 6.2 BLOCKED parts

| Part | Reason | Unblocked when |
| --- | --- | --- |
| Applying `run.backend` and `run.fullscreen` to the engine request | SDD-030 O-10: no command-line or environment equivalent is confirmed; the adapter does not pass them and the keys stay `not_applied` | SDD-030 defines the mapping (EPIC-016 or the engine owner) |
| Input device and mapping profile keys (`FR-INPUT-004`) | No engine option exists in SDD-030; the keys are not in SDD-000 section 9.1; "planned extensions" says a key is added there first | SDD-000 lists the keys and SDD-030 the options; EPIC-013 owns the work |
| Audio keys and the audio-latency offset (`FR-GH-009`) | Same: no key, no engine option | SDD-000 and SDD-030 updated; EPIC-020 |
| Other graphics keys (widescreen, filters) | `RunOptions` carries a `widescreen` field but no key and no confirmed option exist | Same as the first row |
| Import and export of settings; settings file version or forward-compatibility rule | D-033, owner decision; import would meet the unknown-key rule on a newer file | Owner answers D-033 |

### 6.3 Additions to the shared definitions required before TASK-190

The orchestrator adds these exact rows to `docs/sdds/000-shared-definitions.md`. They avoid every code of section 8.1: no new error code is registered (`RF-CFG-001`, `-002`, `-003`, `-004`, `RF-LIB-001`, `RF-DISC-*` are reused). No new flag is added (section 6.2 allows `--game`, which `unset` already uses). The `engine.jobs` and `run.scale` ceilings in row E are a contract change: SDD-000 says "0 or more" and "1 or more" today and gains upper bounds; the `run.scale` ceiling of 8 is a core limit, not an engine promise (D-1).

Row A, section 6.2 (commands), after `reforgeon config set`:

| Command | Purpose | Job kind | Result in `--json` mode |
| --- | --- | --- | --- |
| `reforgeon config unset <key>` | Remove a stored value so the key resolves from the next lower level; per-game with `--game <GameId>`, otherwise from `config.toml`. Succeeds when nothing was stored | none | `{ key, value, source, not_applied }` (the value that applies after the reset) |

Row B, section 6.2, after `reforgeon library remove`:

| Command | Purpose | Job kind | Result in `--json` mode |
| --- | --- | --- | --- |
| `reforgeon library scan` | Scan the directories listed in `paths.library_dirs` (not recursive) and add the disc images found; never writes into those directories | `scan` | `{ added: [{ game_id, file }], skipped: [{ file, reason, code }], missing_directories: [string], link_directories: [string], truncated: boolean, counts: { directories, examined, added, skipped, not_examined } }` |

Row C, section 6.2, replace the results of the three existing `config` rows:

| Command | Result in `--json` mode |
| --- | --- |
| `reforgeon config get <key>` | `{ key, value, source, not_applied }` |
| `reforgeon config set <key> <value>` | `{ key, value, source, not_applied }` |
| `reforgeon config list` | Array of `{ key, value, source, not_applied }` |

Row D, section 4 (job kinds), after `report`:

| Kind | Produced by | Writes | Events |
| --- | --- | --- | --- |
| `scan` | `library scan` | `games/<GameId>/identity.json` and the library index for each image added | `job.*`, `job.progress` |

Row E, section 9.1 (keys), replace these three rows:

| Key | Type | Default | Scope | Meaning |
| --- | --- | --- | --- | --- |
| `engine.jobs` | integer, 0 to 256 | `0` | global | Parallel jobs given to the engine build. `0` means automatic (number of cores). A larger value is `RF-CFG-002` |
| `run.scale` | integer, 1 to 8 | `1` | global and per game | Internal resolution multiplier; `1` is native resolution. A larger value is `RF-CFG-002` |
| `ui.theme` | enum `system`, `light`, `dark`, `high-contrast` | `"system"` | global | Interface theme |

Row F, section 9.1, append to the meaning of `run.backend` and `run.fullscreen`: "The engine contract defines no option for this key yet; `config list` marks it `not applied` and the value is not passed to the engine."

Row G, section 9.1, after the table: "`reforgeon config unset` removes a stored value; the `scan` of `paths.library_dirs` runs only on an explicit `reforgeon library scan` or from the GUI, never as a side effect of another command."

Row H, section 2 (the `JobId` line, about line 56): the list of kinds becomes "`identify`, `analyze`, `engine-prepare`, `build`, `run`, `report`, `scan`".

Companion updates for the orchestrator (not SDD-000): SDD-040 line 22 (scheduler kinds) and its scheduling table (`scan` is a Light job, D-13) gain `scan`; SDD-050 section 6.8 gains the `unset` syntax and the `library scan` section, and its kind list gains `scan`; SDD-040 section 7.1 ranges are reconciled (`run.scale` as in D-1); `docs/prds/traceability.md` rows for `FR-SET-001` and `FR-SET-002` are updated (I-11).

### 6.4 Modules

- `settings.rs` gains `KeyInfo`, `registry()`, `SettingsStore::unset` and `SettingsStore::require_backend_available`; the private `KEYS` table stays the single source and `registry()` is built from it. Nothing is duplicated.
- `run.rs`: `Core::run_options` calls the availability check on the resolved `run.backend`.
- `scan.rs`: pure, bounded directory listing (`scan_candidates`) with no knowledge of identify. `core_scan.rs`: `Core::scan_library`, which resolves `paths.library_dirs`, lists candidates and adds each through the same internal path as `library add`, inside one job of kind `scan` that checks cancellation between files.
- CLI: `config unset` and `library scan` are added to the command table, the `Backend` trait, `CoreBackend` and the handlers; handlers contain no logic beyond rendering (`FR-CLI-007`).

## 7. Public contracts

Exported from `reforgeon_core` (planned; the existing `SettingsStore`, `ResolvedValue`, `Source`, `Platform` are unchanged):

```rust
// planned; crate reforgeon-core, module settings
pub struct KeyInfo {
    pub name: &'static str,            // "run.scale"
    pub value_type: &'static str,      // "bool", "int", "choice", "text", "commit", "language", "path-list"
    pub minimum: Option<i64>,          // int keys
    pub maximum: Option<i64>,
    pub choices: &'static [&'static str], // choice keys, empty otherwise
    pub default: serde_json::Value,    // engine.commit: Null (the shipped pin is not a code default)
    pub per_game: bool,
    pub applied: bool,                 // false while the engine has no option (not_applied)
}
pub fn registry() -> Vec<KeyInfo>;     // registry order, the order of config list

impl SettingsStore {
    pub fn unset(&self, key: &str, game: Option<&GameId>) -> Result<ResolvedValue, CoreError>;
    pub fn require_backend_available(&self, resolved: &ResolvedValue) -> Result<(), CoreError>; // RF-CFG-002
}

// planned; module core_scan
impl Core {
    pub fn scan_library(&self) -> Result<JobHandle, CoreError>; // job kind scan; result: the document below
}
```

Serialised shapes. The result of the `scan` job and of `library scan --json`:

```json
{
  "added": [{ "game_id": "SLUS-21672", "file": "game.iso" }],
  "skipped": [{ "file": "notes.txt", "reason": "extension", "code": null }],
  "missing_directories": ["D:\\not-there"],
  "link_directories": [],
  "truncated": false,
  "counts": { "directories": 1, "examined": 2, "added": 1, "skipped": 1, "not_examined": 0 }
}
```

`reason` is one of `extension`, `link`, `not-an-image` (codes `RF-DISC-002`, `RF-DISC-003`, `RF-DISC-006`; the same set as D-7), `unreadable` (other `RF-DISC-*` and `RF-IO-*`), `already-in-library` (`RF-LIB-002`, including the same image found at another path, D-11), `rejected` (any other error, including `RF-LIB-006` for the same serial with another image). `code` is the error code or `null`. `file` is a file name, never a path. `missing_directories` repeats the strings of `paths.library_dirs` that are not directories; `link_directories` those that are links or reparse points (D-12). `counts` follows the definitions of D-10 (`examined = added + skipped`); only image candidates beyond the identify cap are counted, in `not_examined`; names beyond the listing caps and directories beyond the 32 processed are in no counter; `truncated` is true when any cap was hit. In the example, `game.iso` is added and `notes.txt` is a prefilter skip, so `examined` is 2. Keys are `snake_case`. `config unset` returns the `ResolvedValue` shape of `config set`.

## 8. Tasks

### 8.1 Tasks to execute

Every task is one commit with the trailer `Refs: EPIC-009 TASK-NNN`, test first (the commit contains the failing-then-passing test with the code). Commands run from the repository root. Tasks `TASK-190` to `TASK-203` start only after the section 6.3 rows are in SDD-000. Execution order is `TASK-190`, `TASK-192`, `TASK-191`, then the rest by number: SDD-000 row E already lists `high-contrast` when work starts, so the drift test of `TASK-191` would be red until `TASK-192` is in. The table follows the execution order.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-190` | Add `KeyInfo` and `registry()` built from the private key table, with unit tests of types, ranges, choices, defaults, scope and `applied` for every key. These are characterisation tests of existing behaviour and cannot fail first; the failing-first part is the missing `registry()` and `KeyInfo` (the test file does not compile before the commit). `ui.theme` choices are asserted in `TASK-192` | `crates/reforgeon-core/src/settings.rs`, `src/lib.rs` | `cargo test -p reforgeon-core settings::registry` | Tests pass: 11 keys in `config list` order; `run.backend` and `run.fullscreen` have `applied` false and every other key true; `engine.jobs` range 0 to 256; `run.scale` range 1 to 8; `engine.commit` default `Null`; `network.allow_patch_lookup` default false and per game |
| `TASK-192` | Accept `high-contrast` for `ui.theme` and keep rejecting other values. Runs before `TASK-191` (see the order note above) | `crates/reforgeon-core/src/settings.rs` | `cargo test -p reforgeon-core settings::theme` | Tests pass (the `high-contrast` case fails first): `system`, `light`, `dark`, `high-contrast` accepted and stored; `sepia` gives `RF-CFG-002` with the file hash unchanged; the `registry()` choices of `ui.theme` list the four values |
| `TASK-191` | Add a drift test that parses the key table of SDD-000 section 9.1 and compares it with `registry()` (names, order, scope, defaults, enum values, ranges). The test reads `docs/sdds/000-shared-definitions.md` through `Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")`. Rule for `engine.commit`: the document gives a prose default ("the commit pinned by the release") and the code default is `Null`; a prose default that is not a literal means "no code default" and requires `Null`; every other key must match literally | `crates/reforgeon-core/tests/settings_registry.rs` | `cargo test -p reforgeon-core --test settings_registry` | Test passes on an SDD-000 that contains rows E and F (and so after `TASK-192`); a changed default, range or choice in an in-memory copy of the table makes it fail (negative case in the test); a missing document gives a clear message, not an unwrap panic |
| `TASK-193` | Make `get` and `list` with a game return `RF-LIB-001` when the game directory does not exist. This changes released behaviour (an unknown game used to show global values). Tests that may change: the unit tests in `settings.rs` that call `get` or `list` with a `GameId` whose directory may not exist (precedence matrix, patch-lookup rules, bad game file; about lines 808 to 1070) must create the game directory in their setup helper; `crates/reforgeon-core/tests/core_open.rs` line 331 (`list(Some(..))` with a result that is ignored); CLI goldens `config-get.*` and `config-list.*` are expected not to change (they use a known game; if one changes, stop). `Core::run_options` calls `get` with a game: when the game was removed between `Core::run` resolving it and the options being read, the job now fails with `RF-LIB-001` instead of running with global values, and a test in `settings_game.rs` pins that | `crates/reforgeon-core/src/settings.rs`, `crates/reforgeon-core/tests/settings_game.rs` | `cargo test -p reforgeon-core --test settings_game` and `cargo test -p reforgeon-core settings::` | Tests pass: `get` and `list` for an unknown game give `RF-LIB-001`; for a known game without a settings file they give global values; `get` without a game is unchanged; `run_options` for a removed game gives `RF-LIB-001`; the changed existing tests are named in the commit message |
| `TASK-194` | Add `SettingsStore::unset`: remove one key from `config.toml` or from the game's `settings.toml` atomically under the settings lock, idempotent, with the errors of D-5 | `crates/reforgeon-core/src/settings.rs`, `crates/reforgeon-core/tests/settings_unset.rs` | `cargo test -p reforgeon-core --test settings_unset` | Tests pass: set then unset a per-game value returns source `global`; unset of a global value returns source `default`; unset of a key that is not stored succeeds and leaves the file bytes identical; other keys in the file are kept; global-only key with a game is `RF-CFG-004`; unknown key `RF-CFG-001`; unknown game `RF-LIB-001`; two threads unsetting different keys keep both effects |
| `TASK-195` | Add `config unset <key> [--game <GameId>]` to the command table, parser, `Backend`, `CoreBackend`, handler, help and golden files, both output modes | `crates/reforgeon-cli/src/commands.rs`, `src/args.rs`, `src/backend.rs`, `src/core_backend.rs`, `src/handlers/config.rs`, `src/app/`, `tests/golden/` | `cargo test -p reforgeon-cli config_unset` and `cargo test -p reforgeon-cli --test golden` | Tests pass: human line `run.scale = 1  (global)` style output, JSON `{ key, value, source, not_applied }`; `--game` accepted only by the `config` commands; missing key is a usage error; goldens match for both modes; the command table test still matches SDD-000 section 6.2 |
| `TASK-196` | Make `RF-CFG-003` name the file (relative to the data directory) and mention a parsable `.bak` sibling, without any automatic fallback. The private `read_values(path, for_game)` gets a way to name the file (a relative-path argument or a data-directory-relative label) and every caller is updated; the signature change stays private to `settings.rs` | `crates/reforgeon-core/src/settings.rs`, `crates/reforgeon-core/tests/settings_errors.rs` | `cargo test -p reforgeon-core --test settings_errors` | Tests pass: a garbage `config.toml` gives `RF-CFG-003` whose detail contains `config.toml` and no absolute path; a bad game file names `games/<GameId>/settings.toml`; with a valid `.bak` the detail says a backup exists and the next `get` still fails (no silent fallback); string scan finds no temporary-directory path |
| `TASK-197` | Let `config set <key> <value>` take a value that starts with `-` followed by a digit, so a negative number reaches validation. Cases: `--game -1` (a game id that looks like a number is a usage error from the game validation, not a flag error) and a value after `--` (`config set -- engine.jobs -1`) | `crates/reforgeon-cli/src/args.rs`, `crates/reforgeon-cli/tests/cli.rs` | `cargo test -p reforgeon-cli negative_value` | Tests pass: `config set engine.jobs -1` exits 2 with `RF-CFG-002` and the file is unchanged; `config set engine.jobs --verbose` is still a usage error for the flag rules; `config set --game -1 run.scale 2` is a usage error and writes nothing; `config set -- engine.jobs -1` behaves like the first case; other commands treat `-1` as before |
| `TASK-198` | Add `SettingsStore::require_backend_available` and call it from `Core::run_options`, so `run` fails before the engine starts when the resolved backend is not available on the platform | `crates/reforgeon-core/src/settings.rs`, `src/run.rs`, `crates/reforgeon-core/tests/run_job.rs` | `cargo test -p reforgeon-core --test run_job backend` | Tests pass (the unavailable-backend case fails first): a `config.toml` written by hand with a backend not available on the host (`metal` unless the host is macOS, otherwise `dx12`) makes `Core::run` fail with `RF-CFG-002`, the fake engine is never called and no `runs.jsonl` line is written; `auto` and an available backend run; `list` still works with that file |
| `TASK-199` | Pin end to end that resolved per-game and global values reach the requests: per-game `run.scale` beats global, `engine.jobs` reaches the build request, `run.backend` and `run.fullscreen` are carried but reported `not_applied`. These are characterisation tests of behaviour that already works and cannot fail first. To keep the test-first rule, each is checked once by a temporary mutation (for example reading the global value instead of the game value) which must turn it red; the hand-off records that check | `crates/reforgeon-core/tests/settings_effects.rs`, `tests/support/` | `cargo test -p reforgeon-core --test settings_effects` | Tests pass with the fake engine: scale 3 for one game and 1 for another reach their run requests; jobs 4 reaches the build request; after `unset` the request returns to the global value; `Core::run_options` returns what `config get` prints; the mutation check is reported |
| `TASK-200` | Add `scan_candidates(dir, limit)` in `scan.rs`: bounded, non-recursive, sorted listing of one directory with the extension prefilter and link detection of D-12. The entry cap is a parameter; production code passes `SCAN_MAX_ENTRIES`. The constants of D-10 live here | `crates/reforgeon-core/src/scan.rs`, `src/lib.rs` | `cargo test -p reforgeon-core scan::candidates` | Tests pass on a temporary directory: three `.iso`/`.chd` names (mixed case) are candidates, two other names are `extension` skips; a symbolic link and, on Windows, a junction are `link` (skipped with the reason printed where the OS denies the privilege); a subdirectory is ignored; with `limit` 3 and 5 entries the 3 smallest names are kept, the result is sorted and `truncated` is true; one test pins the constants (32, 10,000, 200, 1,000); odd names (`a..iso`, a leading dash, spaces, non-ASCII, and on Unix a name with a backslash and one with a newline) stay inside the directory and are returned as plain names; a unit test of the classification function with an injected file type covers the link rule on every host. No test creates 10,001 files |
| `TASK-201` | Add the job kind `scan` (`Scan => "scan"` in `state.rs`, class `Light` in `scheduler.rs`, D-13) and `Core::scan_library` as a job of that kind over `paths.library_dirs`: missing and linked directories reported, each candidate re-checked with `symlink_metadata` before opening, identified, looked up (D-11) and added only when absent, per-file failures classified as in section 7 without failing the job, caps of D-10, progress events, cancellation between files | `crates/reforgeon-core/src/core_scan.rs`, `src/state.rs`, `src/scheduler.rs`, `src/events.rs` (only if needed), `crates/reforgeon-core/tests/scan_job.rs` | `cargo test -p reforgeon-core --test scan_job`, `cargo test -p reforgeon-core state::` and `cargo test -p reforgeon-core scheduler::` | Tests pass with synthetic images built in test code: a folder with three images and two unrelated files yields three added games and two `extension` skips; a second scan reports the three as `already-in-library`; the same image in two directories is added once, the second is `already-in-library` and `image_path` is unchanged after a third scan with the directory order reversed; the same serial with a different image is `rejected` with `RF-LIB-006` and the library entry is unchanged; a `.iso` that is text is `not-an-image`; a `.iso` with `SYSTEM.CNF` but no valid serial is `not-an-image` (`RF-DISC-006`); a missing directory is in `missing_directories`; a library directory that is a link is in `link_directories` and is not read; empty `paths.library_dirs` gives an empty result; with the identified cap lowered through an internal parameter, the rest are counted in `not_examined` and `truncated` is true; with the directory cap lowered, the directories beyond it are not read, `counts.directories` equals the cap and `truncated` is true; with the reported-skip cap lowered, the `skipped` list is cut at the cap while `counts.skipped` still counts every skip; with the per-directory entry cap lowered, the names cut are in no counter and `truncated` is true; a folder that also holds a subdirectory gives the same counts as without it; on every result `examined = added + skipped` holds; cancel leaves a `cancelled` job and no half-written game; exactly one terminal event; the scanned directory is byte-identical afterwards; no copy or link of an image appears under the data directory. `state.rs` test `job_kinds_have_stable_names` lists `scan` last; `scan_is_a_light_job` asserts the class |
| `TASK-202` | Add `reforgeon library scan` (parser, command table, `Backend`, `CoreBackend`, handler, human table in `src/render/human.rs`, JSON, goldens, exit codes). File names printed in the human table go through `human::sanitize`; JSON carries the raw string, which JSON escapes | `crates/reforgeon-cli/src/commands.rs`, `src/args.rs`, `src/backend.rs`, `src/core_backend.rs`, `src/handlers/`, `src/app/`, `src/render/`, `tests/wired_library.rs`, `tests/golden/` | `cargo test -p reforgeon-cli --test wired_library scan` and `cargo test -p reforgeon-cli --test golden` | Tests pass: the three-images-two-files case prints three `Added` rows and two `Skipped` rows and exits 0; `--json` equals the section 7 document and events are JSON Lines; with no directories configured the output says so and exits 0; with `--offline` the command still works (no network); `--game` is rejected on this command; on Unix a scanned file whose name holds a control character (for example an escape byte) prints without the raw control character in human mode and escaped in JSON (test gated with `cfg(unix)`, the skip noted for Windows); the privacy scan finds no host path other than the configured directory strings |
| `TASK-203` | Add an end-to-end test of the settings flow through the real dispatcher: set global, set per game, list with `--game` and its sources, unset, list again, bad file and unknown game errors, exit codes | `crates/reforgeon-cli/tests/wired_settings.rs` | `cargo test -p reforgeon-cli --test wired_settings` | Tests pass: source goes `default`, `global`, `game`, back to `global` after `unset --game`, back to `default` after `unset`; `list --game` of an unknown game exits 1 with `RF-LIB-001`; an invalid value exits 2 and the file hash is unchanged; `--json` output of every step has the shape of section 7 |

### 8.2 Reserved identifiers (not startable)

These identifiers are kept so that numbering stays stable. No senior starts them; each is written as a task, with a command, when its condition is met.

| Task | Subject | Condition |
| --- | --- | --- |
| `TASK-204` | Rule for unknown keys and forward compatibility of `config.toml` and `settings.toml` (version field, preserve or reject on load) | WAITING for the owner (D-033). Changes SDD-000 section 10.2 first |
| `TASK-205` | Export and import of settings (`config export`, `config import`), with the schema of the files | WAITING for the owner (D-033) and for new commands in SDD-000 section 6.2 |
| `TASK-206` | Apply `run.backend` and `run.fullscreen` to the engine run request and drop `not_applied` for them | BLOCKED by SDD-030 O-10 |
| `TASK-207` | Input device and mapping profile keys per game (`FR-INPUT-004`) | BLOCKED: keys and engine options undefined; EPIC-013 |
| `TASK-208` | Audio-latency offset key per game (`FR-GH-009`) | BLOCKED: key and engine option undefined; EPIC-020 |
| `TASK-209` | Spare | Not used |

## 9. Test strategy

- Unit tests for the registry and validation; table-driven drift test against the shared definitions (the precedent is the error-table drift test of EPIC-007); property-style rejection of random keys and values already exists (`core_open`) and is not repeated.
- Integration tests with `tempfile` data directories and the fake engine; scan tests build images in test code (minimal synthetic ISO and CHD-like byte patterns through the existing test helpers; a text file named `.iso` for the negative case).
- CLI tests through the dispatcher and the real binary, with golden files for the two new commands in human and JSON mode.
- Malformed input: invalid TOML, wrong value types, oversize file (1 MiB cap exists), unknown keys, a directory in place of a settings file.
- Not covered: GUI behaviour, any real engine option, real disc images, macOS behaviour of the scan and of `run.backend` (no macOS runner is claimed).

## 10. Security

- Trust boundary: settings files and values typed by the user; directory names in `paths.library_dirs`; file names inside those directories.
- Existing defences stay: 1 MiB cap on settings files, atomic writes under the settings lock, confinement of per-game paths through `GameId`. `unset` uses the same lock and writer and never creates a game directory.
- The scan never writes, renames, deletes or locks anything inside a scanned directory; it opens files read-only through the identify path; a link or reparse point is never followed (re-checked just before opening; D-12); a hard link or copy of an image is never created (disc-protection invariant). Test in `TASK-201` compares the directory before and after.
- Caps (D-10): 32 library directories, 10,000 entries per directory, 200 images identified per scan, 1,000 reported skips; non-recursive; results list file names only, never contents, hashes or disc file names. File names are untrusted: the human output sanitises them with `human::sanitize` and JSON escapes them. Events and results never carry an absolute path other than the strings the user stored in `paths.library_dirs`.
- Error details name only a relative settings file (`TASK-196`); a scan failure for a file puts the error code, not the message, in the result.
- No network access in any task; `library scan` works with `--offline`. Network keys keep their two-switch and offline rules and are not touched.
- Never logged or stored: image content, image hashes in scan results, user names.

## 11. Performance

- No time budget at this stage: settings files are at most 1 MiB, and the scan keeps at most 10,000 entries per directory and identifies at most 200 images per scan (each identify reads a whole image). Timing is not asserted in tests; the caps are tested with small limits passed as parameters, and one test pins the constants (`TASK-200`).

## 12. Cross-platform

- Settings files and results use `\n` and `/` in relative paths on every platform; `paths.library_dirs` entries keep the platform's absolute form and are only compared as strings.
- `run.backend` availability: `dx12` Windows only, `vulkan` Windows and Linux, `metal` macOS only (existing table). Tests pick an unavailable backend from the host at run time, so they hold on all three platforms.
- The scan treats Windows reparse points like symbolic links (D-12); the junction test runs only on Windows and the control-character name test only on Unix.
- File name matching on `iso` and `chd` is case-insensitive on every platform; ordering is by file name bytes so results are identical everywhere.
- Symbolic-link tests are skipped, with the reason printed, where the OS denies the privilege (Windows without developer mode); this is not a failure and the skip is recorded in the hand-off.
- Acceptance evidence comes from Windows 11 x86-64; Linux and macOS ARM64 from CI once the workflow runs. No platform is claimed as supported without a real run.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0, no output |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0, no failed or ignored test added by this epic |
| AC-4 | Registry equals the shared definitions | `cargo test -p reforgeon-core --test settings_registry` | Passes |
| AC-5 | Reset returns the source | `cargo test -p reforgeon-core --test settings_unset` and `cargo test -p reforgeon-cli --test wired_settings` | Pass; source returns to `global` then `default` |
| AC-6 | Unavailable backend fails before the engine | `cargo test -p reforgeon-core --test run_job backend` | Passes; `RF-CFG-002`, engine not called |
| AC-7 | Effects reach the requests | `cargo test -p reforgeon-core --test settings_effects` | Passes |
| AC-8 | Library scan | `cargo test -p reforgeon-core --test scan_job` and `cargo test -p reforgeon-cli --test wired_library scan` | Pass; three added, two skipped, source directory unchanged |
| AC-9 | Settings errors are clear and safe | `cargo test -p reforgeon-core --test settings_errors` | Passes; no absolute path in details |
| AC-10 | CLI goldens | `cargo test -p reforgeon-cli --test golden` | Pass in human and JSON mode |
| AC-11 | The CLI contains no logic and depends only on the core | `cargo tree -p reforgeon-cli --depth 1` | Lists no workspace crate other than `reforgeon-core` |
| AC-12 | No dependency added | `git diff $(git merge-base release/v0.2.0 HEAD)..HEAD -- Cargo.lock Cargo.toml crates/reforgeon-core/Cargo.toml crates/reforgeon-cli/Cargo.toml` | Empty |
| AC-13 | File scope respected | `git diff --stat $(git merge-base release/v0.2.0 HEAD)..HEAD` | Paths limited to section 5.3 |
| AC-14 | No `unsafe` | `git diff $(git merge-base release/v0.2.0 HEAD)..HEAD -- crates \| rg -n "\bunsafe\b"` | No output |
| AC-15 | Real run, no engine | `reforgeon --data-dir <temporary directory> config set run.scale 2 --game <GameId>` then `config list --game <GameId>` then `config unset run.scale --game <GameId>` on a data directory with one synthetic game created by the test helper of `tests/support/` (a synthetic image added through `library add`, or a `GameId` directory made by the helper), run by a test or script of the hand-off | Source shows `game` then `global`; exit code 0 each time |

## 14. Required evidence

Outputs of AC-1 to AC-15 (summarised), test counts for `reforgeon-core` and `reforgeon-cli` before and after, the list of golden files added, the output of AC-15, the host used for the symbolic-link tests and any skipped test with its reason, and the deviations from section 6.1 as implemented. Metadata only; no image content.

## 15. Definition of done

- Every task committed separately, in order, each green on its own.
- Every acceptance criterion run again at the final commit and passing.
- No file outside the file scope changed (`git diff --stat` against the branch point shows only allowed paths).
- Public contracts of section 7 exist with exactly the listed names and shapes.
- The section 6.3 rows are in SDD-000 (confirmed by the orchestrator before dispatch) and the code matches them.
- Hand-off written; no background process left running.
- Documentation and CHANGELOG entry proposed in the hand-off (the orchestrator edits shared documents), including SDD-050 sections 6.8 and the `library scan` section.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The library-add path cannot be reused from inside a scan job without a second job per file | Medium | Medium | Stop condition; options: one nested identify step per file, or a core-internal function shared by both |
| The owner's D-033 answer changes how files are read (version field, preserved unknown keys) after this epic | Medium | Medium | No task here touches versioning; `TASK-196` and `TASK-193` only change error detail and the missing-game check; reserved tasks `TASK-204` and `TASK-205` carry the rest |
| Adding a job kind touches shared state and scheduler code owned by EPIC-007 (`state.rs` `string_enum!`, the exhaustive `class_of`) | Medium | Medium | Limited to one variant, its string, one class arm and their tests; `job_kinds_have_stable_names` is updated in the same commit; `recovery.rs` and `doctor.rs` are only read; stop if more is needed |
| Content sniffing for files without an `iso` or `chd` extension is expected by users | Low | Low | D-7 and open question O-3; reported as `extension` skips so nothing is hidden |
| A symlink test cannot run on the Windows host | High | Low | Skip with a printed reason; the link rule is also tested by a unit test on the listing function with an injected file type |
| `high-contrast` accepted before any GUI renders it | Low | Low | Value stored and ignored by other consumers; EPIC-018 renders it |

## 17. Stop conditions

The senior stops and reports (reason, what was tried, options, recommendation) instead of improvising when:

- A premise of this epic is false (a cited function, key or test does not match the repository), or the section 6.3 rows are not in SDD-000.
- A change outside the file scope, or a dependency outside the allow-list, would be needed.
- A task still fails after three reasoned attempts at its cause.
- A test would have to be disabled, skipped (beyond the documented link skip) or weakened to pass.
- Real game data, a network access or the third-party engine would be needed.
- A task would need to decide the D-033 question, pass `run.backend` or `run.fullscreen` to the engine, or invent an input or audio key.

## 18. Rollback

Discard the branch before integration. After integration, revert the task commits in reverse order. Reverting `TASK-201` and `TASK-202` removes `library scan`; reverting `TASK-194` and `TASK-195` removes `config unset`. Unsafe to revert: games added by a scan stay in the library (they are ordinary library entries and are removed with `library remove`); a `config.toml` that now holds `ui.theme = "high-contrast"` is rejected on load by the code before `TASK-192` (unknown value, `RF-CFG-002`), so reverting `TASK-192` after a user stored that value makes the file invalid until the value is edited out by hand.

## 19. Parallelisation

Runs in the `v0.2.0` train. File scopes are disjoint from EPIC-010 to EPIC-012 (saves, cheats, mods, new modules) except for the shared `settings.rs`: if one of them registers a new key at the same time, the orchestrator integrates the SDD-000 row and the later epic rebases. `TASK-201` touches the job-kind enum and scheduler, which EPIC-010 may also touch for save jobs; integrate one first. EPIC-008 and EPIC-018 wait for the registry (`TASK-190`), `unset` (`TASK-194`) and the scan (`TASK-201`) before their settings and import screens. EPIC-013 waits for the section 6.2 mapping before registering input keys. The orchestrator integrates the SDD-000 additions first.

## 20. Hand-off for review

The reviewer receives this epic, the acceptance criteria, section 7 and the diff of `epic/009-settings` against its branch point. The hand-off lists:

- The commits, one per task, with the verification result of each.
- Each acceptance criterion as pass or fail with the command output summary.
- The dependency changes (none expected) and the `Cargo.lock` note.
- Deviations from the epic with the reason, and the open questions below.
- What was not verified: the GUI, the engine's handling of `run.backend` and `run.fullscreen`, real disc images, Linux and macOS runs.

Open questions for the owner:

| Id | Question | Needed by |
| --- | --- | --- |
| D-033 | Forward compatibility of `config.toml` and `settings.toml`: add a version field, or preserve unknown keys on load? Today the files are unversioned and unknown keys are rejected | `TASK-204`, `TASK-205` |
| O-1 | Should any setting other than offline mode have a command-line flag or environment variable (for example `REFORGEON_RUN_SCALE`)? Today none, because SDD-000 limits flags | Closing `FR-SET-003` beyond the library level |
| O-2 | Should a bad `config.toml` fall back to its `.bak` automatically? The plan says no (D-6) | `TASK-196` (reversible) |
| O-3 | Should the scan sniff the content of files that do not end in `iso` or `chd`? | Later scan task |
| O-4 | Should `library scan` also accept `--recursive` (depth 4, SDD-050 Proposed)? Not in this epic | Next CLI epic (TD-025) |
| O-5 | Does the engine accept `PS2_SCALE` above 3? SDD-040 section 7.1 says 1 to 3, the core allows 1 to 8 (D-1) | Closing D-1 (SDD-030 owner) |
| O-6 | Should a `paths.library_dirs` entry that is a link or junction be scanned? The plan refuses it (D-12) | `TASK-201` (reversible) |

Review severities: BLOCKER, CRITICAL, HIGH, MEDIUM, LOW, NIT, PRE-EXISTING. Approval applies to one commit.
