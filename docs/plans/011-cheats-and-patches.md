# EPIC-011: Cheats and patches

## Summary

- Library and command-line parts only (no GUI). Crates touched: `reforgeon-core` (new `patches` module) and `reforgeon-cli` (new `patch` command group). The engine crate is not touched.
- Delivers storage, validation, listing, enabling, disabling, removal and export of the user's own patch files per game, the enabled set the adapter will later receive, and the lookup rules (both switches, offline override, disclosure, provider interface) without any network code.
- Validation is generic text validation only (size, line count, line length, encoding, control characters). The patch file syntax and address ranges are not interpreted: that needs a format specification the repository does not hold and a licence decision (`BLOCKED`, section 5.2).
- Applying patches to a build or a running game needs the real engine mechanism (`BLOCKED`); so do the executable-CRC match and the online provider.
- Sixteen tasks (`TASK-170` to `TASK-185`), one commit each, all test data synthetic and built in test code. Six new error codes (area `PATCH`): the SDD-000 section 8.1 rows and the area are added in the same commit as `TASK-170`; the command and schema rows (6.2, 10.2, 11.x) may land earlier (section 6.1).

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-011` |
| Name | Cheats and patches |
| Phase | 2 Universal Launcher MVP |
| Milestone | M4 (library and command-line part) |
| Priority | P2 |
| Size | L (up to 1 week) |
| Owner role | Senior, Rust systems (storage, hostile-input validation) |
| Status | `TODO` |
| Depends on | `EPIC-007`, `EPIC-004`, `EPIC-005` (all integrated); the settings keys it relies on already exist in `reforgeon-core` |
| Crates touched | `crates/reforgeon-core/` and `crates/reforgeon-cli/` only; exact paths in section 5.3 |
| Branch | `epic/011-cheats-and-patches` from `release/v0.4.0` |
| Target release | `v0.4.0` |
| Wave | The `v0.4.0` train |
| Task identifier block | `TASK-170` to `TASK-189` (sixteen used: `TASK-170` to `TASK-185`) |

## 2. Objective

After this epic, `Core::patches()` stores a user-supplied patch file for a game by copy under `games/<GameId>/patches/` after validating it as bounded plain text, records it in a versioned `index.json` with its size, SHA-256, origin and enabled flag, lists the game's patches with a status (`ok`, `incompatible`, `changed`, `missing`) and the files found in the directory that are not registered, enables, disables, removes and exports patches, and returns the ordered enabled set with its `patch_set_sha256` for the adapter to consume later. A patch lookup is gated by `--offline`, `REFORGEON_OFFLINE` and both `network.allow_patch_lookup` switches, a `PatchProvider` interface and the storage of candidate files (disabled, with their origin) exist and are tested with a fake provider, and the `reforgeon patch` command group exposes all of it with the shared exit codes. No byte of a patch is interpreted as code, nothing is sent over a network, and nothing about patches enters a report or a diagnostic bundle.

## 3. Value

Gives users and the future GUI a safe, tested place for their own cheat files and a stable contract (the enabled set) that the engine wiring can consume as soon as the engine mechanism is confirmed. It closes the library side of milestone M4 and removes the storage and validation risk from the later wiring, without claiming that any patch changes a game.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-CHEAT-001` | Part: a valid fixture is stored, listed and part of the enabled set. Passing it to the engine is `BLOCKED` (B-2) | none | `SDD-040`, `SDD-030` |
| `FR-CHEAT-002` | Part: whole-file rejection naming the file and the first offending line for the generic text rules. Syntax and address-range checks are `BLOCKED` (B-1) | none | `SDD-040` |
| `FR-CHEAT-003` | The record binds `game_id` and `disc_version`; a mismatch is listed `incompatible` and absent from the enabled set. Declared-for-another-game metadata from exported bundles is not defined (open question Q-3) | none | `SDD-040` |
| `FR-CHEAT-004` | CLI part: enable and disable per game, kept across restarts in `index.json` (divergence from "per-game settings", section 6.5). GUI part: `EPIC-008` | none | `SDD-040`, `SDD-050` |
| `FR-CHEAT-005` | Part: the module writes only inside `games/<GameId>/patches/` and never touches the image or `builds/`; tested. The run-time hash check needs the engine wiring (B-2) | `ADR-0002` | `SDD-040`, `SDD-030` |
| `FR-CHEAT-006` | Part: global opt-in plus an explicit per-game opt-in, offline override, disclosure text and request shape are enforced and tested with a fake provider (section 6.4; open question Q-5). The network query itself is `BLOCKED` (B-5) | none | `SDD-040` |
| `FR-CHEAT-007` | Candidates returned by a provider are validated and stored disabled with origin `lookup:<provider-id>`; tested with a fake provider | none | `SDD-040` |
| `FR-CHEAT-008` | `patch lookup` with `--offline` or `REFORGEON_OFFLINE` returns exit code 50 and `RF-NET-001` without any connection (none exists) | none | `SDD-040`, `SDD-050` |
| `FR-CHEAT-009` | Part: no patch file is committed; fixtures are built in test code with a `synthetic-` name prefix; AC-12 checks the tree. The release-content check is `EPIC-017` | `ADR-0001` | none |
| `FR-CHEAT-010` | Part: the listing carries description, author, origin, enabled state and status for the GUI. The screen is `EPIC-008` | none | `SDD-040` |
| `FR-MOD-003` | Part: the validator is a public function of the module that `EPIC-012` reuses for a mod's memory patches | `ADR-0008` | `SDD-040` |
| `FR-CLI-012` (patch part) | The `patch` command group follows the flag, output and exit-code conventions | `ADR-0009` | `SDD-050` |

The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-011` are the complete list.

## 5. Scope and out of scope

### 5.1 In scope

- Generic text validation of a patch file with hostile-input caps (`TASK-171`, `TASK-172`, `TASK-173`).
- The `index.json` store, versioned, with caps (`TASK-174`).
- Adding, listing with status, enabling, disabling, removing and exporting patches (`TASK-175` to `TASK-178`).
- The ordered enabled set and its `patch_set_sha256` as the contract for the adapter (`TASK-177`).
- Lookup gating, the disclosure, the `PatchProvider` interface and the storage of candidates (`TASK-179`).
- `Core::patches()` wiring, interplay with `library remove` and privacy (`TASK-180`).
- The `reforgeon patch` command group, rendering, goldens and exit-code tests (`TASK-181` to `TASK-183`).
- A hostile-input corpus test and the contract freeze (`TASK-184`, `TASK-185`).

### 5.2 Out of scope

These items are `BLOCKED`, not silently approximated.

| Id | Item | Why it is blocked | What unblocks it |
| --- | --- | --- | --- |
| B-1 | Interpreting the patch file syntax (entry grammar, address ranges, widths, section names); parsing any third-party cheat format | The repository holds no specification of the format. The only named producer of the format is a copyleft emulator whose source the project does not read (`ADR-0001`), and `docs/research/emulators.md` records that community patch files carry no licence and are not added to the repository. A format description may be used only if it is public and its licence is compatible | A maintainer decision naming a permissively licensed or project-written format specification; then a `TASK` in a later epic adds line-level syntax checks on top of `TASK-172` |
| B-2 | Passing the enabled set to the engine at build or run time (`FR-CHEAT-001` engine half, `FR-CHEAT-003` and `-004` effect on engine options, `FR-CHEAT-005` run check) | `reforgeon-engine` has no patch field in its build or run options, and `SDD-030` names two different mechanisms (`--pnach FILE` and `--pnach-section` at build, `--patches <file>` at run) whose behaviour is unconfirmed; this epic does not edit the engine crate | The first real build and run of the pinned engine confirming which mechanism applies, and either B-1 resolved (address-range validation of every patch before it is used, `FR-CHEAT-002`) or an explicit maintainer decision to pass generically validated files; then an engine-adapter epic that adds the options and consumes `EnabledSet` |
| B-3 | Recording `patch_set_sha256` in `build-manifest.json` and the "rebuild needed" flag | Depends on B-2 and needs a field added to the section 11.5 schema of SDD-000 and to the build job | B-2 resolved |
| B-4 | Matching a patch to the executable checksum | The checksum is learned only from the engine's first build output (`SDD-030` section 9.3); core records no such value today | A real build output and a record field for it |
| B-5 | The online patch provider and any network client | No HTTP client is in the dependency allow-list, `SDD-030` O-5 (system `curl` versus a crate) is undecided, and no patch server is named in any document | Maintainer decision on the source and the client, plus the dependency review |
| B-6 | The patch screens of the GUI | `EPIC-008` is blocked by the GUI design gate | `EPIC-008` |
| B-7 | Reordering enabled patches, patch sections, mods | Order is insertion order in this epic; mods belong to `EPIC-012` | Not scheduled |
| B-8 | A `doctor` check of `patches/index.json` against its schema | Follow-up, outside the file scope (`doctor` is not edited here) | A later task once the schema is frozen |

### 5.3 File scope

The senior may edit exactly:

- `crates/reforgeon-core/src/patches/` (new directory: `mod.rs`, `limits.rs`, `name.rs`, `validate.rs`, `source.rs`, `index.rs`, `store.rs`, `status.rs`, `set.rs`, `export.rs`, `lookup.rs`)
- `crates/reforgeon-core/src/core_patches.rs` (new; `Core::patches`)
- `crates/reforgeon-core/src/error.rs`, `crates/reforgeon-core/src/table.rs`, `crates/reforgeon-core/src/lib.rs` (new codes, registry rows, constants for the existing `RF-NET-002` and `RF-NET-003` if missing, module declaration and re-exports only)
- `docs/sdds/000-shared-definitions.md`, only for `TASK-170`: the six section 8.1 rows, the `PATCH` area in the area list of section 8 (about line 290). The orchestrator grants this scope exception for that one commit; the rest of SDD-000 stays read-only.
- `crates/reforgeon-core/Cargo.toml` (one allow-listed dependency, `sha2`, `TASK-172`)
- `crates/reforgeon-core/tests/patches_*.rs` and `crates/reforgeon-core/tests/support/` (new helpers only)
- `crates/reforgeon-cli/src/backend.rs`, `core_backend.rs`, `commands.rs`, `app/mod.rs`, `app/tests.rs`, `handlers/mod.rs`, `handlers/patch.rs` (new)
- `crates/reforgeon-cli/tests/` (new tests, new golden files, and the existing tests that count commands, flags and codes)

Shared files: the root `Cargo.toml` is never edited. `Cargo.lock` is changed only by `cargo` when `sha2` is added to the core manifest (the package is already in the lock through `reforgeon-disc`), and the hand-off lists the change. Everything else, including `docs/`, is read-only; SDD-050 and the other SDD-000 rows (6.2, 10.2, 11.x) are edited by the orchestrator (section 6.1). A change outside this scope is a stop condition.

## 6. Design

### 6.1 Additions to the shared definitions

Ordering matters. The core test `error_table_matches_sdd_registry` asserts the number of rows of SDD-000 section 8.1 (currently `sdd.len() == 42`) and compares `ERROR_TABLE` with those rows in order, so a row added to 8.1 before the code exists turns the release red. Therefore:

- The six section 8.1 rows and the `PATCH` area (the area list of section 8, near line 290) are added in the same commit as `TASK-170`, together with the code constants, the `ERROR_TABLE` rows and the new expected count. `TASK-170`'s file scope includes exactly those SDD-000 lines (section 5.3).
- Only the section 6.2 (commands), 10.2 and 11.x rows may land earlier, added by the orchestrator, because no test compares them with code at this stage. The `matrix.rs` test of the CLI reads 8.1 and checks `>= 42` rows, and `commands.rs` holds fixed lists that `TASK-182` edits; neither breaks when the 6.2 rows land first.
- The expected row count is the count at the branch point plus 6. `EPIC-009` and `EPIC-010` run before this epic and also add rows, so 42 is not the number the senior will find; the senior reads the current count and adds 6 to it.
- Placement in 8.1: a `PATCH` block directly after `RF-NET-003` (the last `NET` row), in the code order below, mirrored in `ERROR_TABLE`.

The new rows clash with nothing in section 8.1, 6.2 or 9.1; the codes use a new area because the numbers of area `LIB` after `RF-LIB-007` are claimed by other drafts (`RF-LIB-010` in SDD-040 section 11 is not in the registry, and SDD-000 wins).

New area (the area list of section 8): `PATCH`.

Rows for section 8.1:

| Code | Meaning | Exit |
| --- | --- | --- |
| `RF-PATCH-001` | A patch file was rejected by validation (size, line count, line length, encoding, control character, empty file); the detail names the file and the first offending line | 1 |
| `RF-PATCH-002` | Patch not found in the game's patch store | 1 |
| `RF-PATCH-003` | A patch with that name already exists in the index or as a file in the patch directory (registered or not), or its name collides with either when case is ignored, or a per-game limit is reached | 1 |
| `RF-PATCH-004` | No patch provider is available in this build | 1 |
| `RF-PATCH-005` | The export destination already exists or cannot be created without overwriting | 1 |
| `RF-PATCH-006` | The patch cannot be enabled because it is incompatible with the game, changed on disk, or missing | 1 |

Rows for section 6.2 (job kind `none`, no events):

| Command | Purpose | Job kind | Result in `--json` mode |
| --- | --- | --- | --- |
| `reforgeon patch list <GameId>` | List the game's patches with status and the unregistered files in its patch directory | none | `{ game_id, patches, unregistered, ignored, patch_set_sha256 }` |
| `reforgeon patch show <GameId> <name>` | Show one patch | none | The patch object |
| `reforgeon patch add <GameId> <file> [--description <text>] [--author <text>]` | Validate a user-supplied file and store a copy, disabled | none | The patch object |
| `reforgeon patch enable <GameId> <name>` | Enable a patch for the game | none | The patch object |
| `reforgeon patch disable <GameId> <name>` | Disable a patch for the game | none | The patch object |
| `reforgeon patch remove <GameId> <name> --yes` | Delete a stored patch and its record | none | `{ game_id, removed }` |
| `reforgeon patch export <GameId> <name> <destination>` | Copy the stored patch to a new file; never overwrites | none | `{ game_id, name, bytes }` |
| `reforgeon patch lookup <GameId> --yes` | Ask the configured patch provider for candidates; needs the global opt-in, the explicit per-game opt-in and a network | none | `{ game_id, stored, rejected }` |

The sentence after the table of section 6.2 changes to: additional flags are limited to `--build`, `--game`, `--yes`, `--description` and `--author`. The `--yes` help text is per command: for `patch remove` "confirm deleting the stored patch"; for `patch lookup` "confirm sending the game serial and executable CRC to the provider named in the disclosure". The `Typical error codes` column of exit code 1 in section 6.3 gains `RF-PATCH-*`.

Rows for section 11.2 (layout) and 10.2 (schemas):

| Item | Value |
| --- | --- |
| Layout line | `games/<GameId>/patches/index.json   patch records of the game (schema_version)` |
| Schema row | `patches/index.json`, current `schema_version` 1 |

Section 11 gains this subsection, `11.8 patches/index.json`:

| Field | Type | Meaning |
| --- | --- | --- |
| `schema_version` | integer | 1 |
| `updated_at` | string | RFC 3339 UTC |
| `patches` | array | Ordered records (insertion order; this is the apply order) |
| `patches[].name` | string | Canonical file name, the single rule of section 6.4 (stored form: `^[A-Za-z0-9][A-Za-z0-9._-]{0,89}\.pnach$`, 96 bytes at most, no `..`, no device name); the same function validates names on add, on lookup storage and on index load |
| `patches[].sha256` | string | Lowercase hex SHA-256 of the stored bytes |
| `patches[].size_bytes` | integer | Size of the stored file |
| `patches[].description` | string | 0 to 200 characters of plain text under the text-field rule of section 6.4 |
| `patches[].author` | string | 0 to 100 characters of plain text under the text-field rule of section 6.4 |
| `patches[].origin` | string | `user`, or `lookup:<provider-id>` with `<provider-id>` matching `^[a-z0-9][a-z0-9-]{0,31}$` |
| `patches[].enabled` | boolean | Default false |
| `patches[].added_at` | string | RFC 3339 UTC |
| `patches[].game_id` | string | `GameId` the patch was added for |
| `patches[].disc_version` | string or null | `disc_version` of the game's `identity.json` at add time |
| `patches[].declared_crc` | string or null | Eight hexadecimal digits taken from a `_<crc>` suffix of the file name, informational only |

Section 9.1 needs no change: no setting is added; `network.allow_patch_lookup` already exists with scope global and per game. Its text ("an opt-in is also required per game") is the contract the lookup gate implements (section 6.4).

The caps below are proposed values for SDD-040 section 8.2 (which names a 1 MiB cap and an unspecified line cap): 1 MiB file, 20 000 lines, 2 048 bytes per line, 256 patches per game, 16 MiB total stored per game, 64 candidates and 8 MiB per lookup.

### 6.2 Modules

`reforgeon-core::patches` holds pure functions (name rules, content validation, set hashing, listing) separated from file operations (`store`, `export`, `source`) so the rules are tested without a file system. `PatchesApi<'a>` borrows the `Core` services (layout, library, settings) and is created by `Core::patches()` in `core_patches.rs`, as `core_report.rs` does for reports.

### 6.3 Data flow

1. `add`: read the user's file with a bounded reader (`source`), validate the bytes (`validate`), the description and the author, the name (extension normalised to lower case) and the limits, take the game lock without waiting, re-check that the game still exists (it may have been removed between the first check and the lock), check the name against the index and against the directory entries (case-insensitively, registered or not, including `.bak` leftovers), then write the file atomically into `games/<GameId>/patches/` and `index.json` atomically. Both writes use `write_atomic(path, bytes)` (`crates/reforgeon-core/src/atomic.rs`), which has no public backup parameter and is out of scope. No `.bak` appears next to a stored patch on add because a backup is made only when the target can be read, and the collision check guarantees that no file of that name exists. Residual race, documented in `store.rs`: a file created at that name between the collision check and the rename (by a process outside the game lock) is replaced and backed up; the game lock excludes every writer of this tool, not other processes. The bytes written are always the bytes that were validated, never a re-read of the source, and there is no "register in place" shortcut: an existing file in the directory is a collision (`RF-PATCH-003`) even when it is the source itself, so `add` can never overwrite or silently adopt a file it did not write.
2. `remove`: write the new `index.json` first, delete the file second. A failure in between leaves an unregistered file, which `list` shows and the user can delete by hand (the name stays blocked for `add` until then); it never leaves a record without a file that looks valid.
3. `list`: read `index.json`, re-hash each registered file against its record, compare `game_id` and `disc_version` with the game's `identity.json`, and scan the directory for valid names that are not registered. Other files (`index.json`, its backup and temporary files, names that fail the name rule) are counted in `ignored` and never named.
4. `enabled_set`: the records that are enabled and have status `ok`, in order, each as absolute path inside the data directory plus the SHA-256 recorded and verified at that moment, and `patch_set_sha256`. The set is a snapshot: a file can change after it is returned, so the adapter (B-2) shall revalidate the per-file hash or stage a copy before use. An empty set has no hash (`None`), matching the `null` of SDD-030.
5. `lookup`: gate and provider call run without the game lock (a network call must not hold it): gate, validate `executable_crc` and `provider.id()`, build the two-field request, call the provider with the limits. Then take the game lock with zero wait (`RF-LIB-006` when busy, nothing stored), re-check that the game exists, re-read the index, re-check the per-game limits (256 patches, 16 MiB stored) against that re-read index, validate each candidate and store it disabled. A candidate that would exceed a limit is refused with `RF-PATCH-003` (a limit reached), and nothing of the batch is stored. Only this last phase writes `index.json`.

### 6.4 Rules

- Status: `incompatible` when the record's `game_id` differs from the directory's game or its `disc_version` differs from the current identity (both absent counts as equal); `changed` when size or SHA-256 differs from the record; `missing` when the file is absent. Only `ok` and `enabled` patches enter the enabled set. Enabling a patch that is not `ok` fails with `RF-PATCH-006`.
- `patch_set_sha256` is the SHA-256 of the text `reforge-patch-set-v1`, a line feed, and then for each enabled `ok` patch in order `<name>`, a NUL byte, `<sha256>` and a line feed.
- Mutating commands (`add`, `enable`, `disable`, `remove`, and the storing phase of `lookup`) take the per-game lock with a zero wait and fail with `RF-LIB-006` while a job or another patch change holds it, as `library remove` does, so the set cannot change under a running build. The lock cannot tell the holder, so the error uses the same detail text as `library remove` and the hint says "a build or another patch change is running; retry". Read-only commands take no lock; every write is atomic, so a reader sees the old or the new state.
- One canonical name rule (`validate_patch_name`, used on add, on lookup storage, on index load and on every command argument): the extension is normalised to lower case on add (`A.PNACH` is stored as `A.pnach`; the stored form must have exactly `.pnach`); total length 7 to 96 bytes including the extension (the shortest stored form is `a.pnach`); characters `[A-Za-z0-9._-]`, first character alphanumeric; the sequence `..` is refused anywhere; the part before the first dot is refused when it equals, in any case, a Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM0` to `COM9`, `LPT0` to `LPT9`); two names equal when case is ignored collide (`RF-PATCH-003`). Because load-time revalidation calls the same function, a name accepted on add can never make `index.json` corrupt on the next load. Command arguments are normalised the same way before the lookup in the index.
- Text-field rule (description, author, also for lookup candidates), applied on input and again on every index load: no Unicode `Cc` character, no line break (CR, LF, U+0085, U+2028, U+2029), none of the bidirectional controls U+202A to U+202E, U+2066 to U+2069, U+200E, U+200F and U+061C, and the length caps of section 6.1 counted in characters. `human::sanitize` escapes only `Cc`, so it is a display defence and not a replacement for this rule. An index record that breaks it makes the index corrupt.
- `lookup` gate, in this order: offline check (`--offline`, `REFORGEON_OFFLINE`), then global `network.allow_patch_lookup` true AND an explicit per-game value true (value source `Game`, value true), then provider present, then confirmation (`--yes`). The contract is FR-CHEAT-006, SDD-000 9.1 and threat model item 16: both opt-ins are explicit. Global on with the game unset is a refusal (zero provider calls). The resolver in `crates/reforgeon-core/src/settings.rs` narrows only when a per-game value exists (test `both_switches_are_needed_for_patch_lookup`: "Global on, game unset: on"), so its display result is not the gate; the gate reads the per-game scope and checks the source. The resolver is not changed (open question Q-5). Offline and a closed switch both give `RF-NET-001` (exit 50) with a message that says which. With no provider in this build the result is `RF-PATCH-004` after the gates, so the command never reaches a network.
- The request to a provider is exactly `{ serial, executable_crc }`; the disclosure names the recipient and these two fields before any query. `executable_crc` must be exactly eight hexadecimal digits and `provider.id()` must match `^[a-z0-9][a-z0-9-]{0,31}$`; both are checked before the request is built and again before an origin is written. The limits (`MAX_CANDIDATES`, `MAX_LOOKUP_BYTES`) are passed to the provider as a separate `LookupLimits` argument, not as request fields, and the contract requires the provider to stop fetching at them (`ProviderError::LimitExceeded`); the core also enforces them on what it receives.
- Path screening, one function `screen_path` shared by source and export, before any `open`, `create` or other access to the path. On Windows (code and tests under `#[cfg(windows)]`) it runs these five steps in this order. (1) On the raw path, before any resolution, refuse when its components start with `RootDir` followed by `Normal("??")` or `Normal("?")`: std parses the NT forms `\??\UNC\server\share` and `\??\C:\x` as `RootDir` plus `Normal("??")` with no `Prefix`, so a `Prefix` check alone lets them through to the network even with `--offline`. This raw check shall come first: applied after resolution it is useless, because `std::path::absolute` turns `\??\C:\a` into `C:\??\C:\a`. (2) Resolve with `std::path::absolute` (no file-system access). (3) Require the resolved path's first component `std::path::Prefix` to be `Disk` or `VerbatimDisk`; refuse `UNC`, `VerbatimUNC`, `Verbatim` (for example `GLOBALROOT` device paths) and `DeviceNS` (the `.` device namespace), and refuse a resolved path with no prefix. (4) Refuse any component that contains `?` or `*`, and refuse `:` in the last component of the absolute path (after the prefix), which would name an NTFS alternate data stream (`C:\dir\existing.txt:s`). The forward-slash forms (`//?/UNC/h/s/x`, `\/?\UNC\h\s`) are parsed by std as the same prefixes and are refused by step 3, and `NUL` resolves to a `DeviceNS` path and is refused by step 3. (5) Use the absolute path, and only it, for every later call (`symlink_metadata`, `open`, `create_new`, the parent check). For an export destination on a `VerbatimDisk` path, whose names Windows does not normalise, a trailing dot or space in the last component is also refused. A refusal gives `RF-PATCH-001` (source) or `RF-PATCH-005` (export), because reading or writing such a path is network or device access that `--offline` would not stop. On Unix a name with backslashes such as `server\share` is an ordinary file name and is not screened. Residual risks, documented in the hint and the module: a drive letter mapped to a network share and a Unix network mount look like local paths and are not detected. Source opening and export creation follow the order of section 10 (screen, `symlink_metadata`, open, handle check).

### 6.5 Divergences between sources, and which wins

| Topic | Sources | Decision |
| --- | --- | --- |
| Where the enabled list lives | `SDD-040` section 8.2 and `FR-CHEAT-004` say settings; `settings.toml` rejects unknown keys and its registry supports only scalar and path-list kinds | The enabled flag and the order live in `patches/index.json` (one versioned file, atomic, lock-protected). No settings key is added. Open question Q-1 |
| Error code for a rejected patch | `SDD-040` section 11 says `RF-LIB-010`; SDD-000 section 8.1 has no such code and wins | New area `PATCH` (section 6.1); `RF-LIB-010` stays unregistered and reserved for `EPIC-012` |
| Approval of lookup candidates | `SDD-040` says the user approves each file before it is stored; `FR-CHEAT-007` says stored, disabled until reviewed | The PRD wins: stored disabled, enabling is the review step |
| Engine mechanism | `SDD-030` section 9.2 (`--pnach` at build) versus section 10 (`--patches` at run) | Not decided here (B-2); the enabled set is mechanism-neutral |
| Crates and release | The summary roadmap row lists `engine` and `v0.5.0` | This epic: core and cli, `v0.4.0`; the orchestrator updates the roadmap row |
| Fixture marker | `FR-CHEAT-009` asks for a synthetic marker | The content format is not interpreted, so the marker is the file-name prefix `synthetic-`; fixtures exist only in test code |

## 7. Public contracts

All in `reforgeon-core`, module `patches`, re-exported from the crate root; nothing else is public.

| Item | Shape | Notes |
| --- | --- | --- |
| `Core::patches` | `fn patches(&self) -> PatchesApi<'_>` | In `core_patches.rs` |
| `PatchesApi::list` | `fn list(&self, id: &GameId) -> Result<PatchListing, CoreError>` | `RF-LIB-001` for an unknown game |
| `PatchesApi::show` | `fn show(&self, id: &GameId, name: &str) -> Result<PatchView, CoreError>` | `RF-PATCH-002` |
| `PatchesApi::add` | `fn add(&self, id: &GameId, source: &Path, meta: NewPatch) -> Result<PatchView, CoreError>` | Disabled, origin `user` |
| `PatchesApi::set_enabled` | `fn set_enabled(&self, id: &GameId, name: &str, enabled: bool) -> Result<PatchView, CoreError>` | `RF-PATCH-006` when enabling a patch that is not `ok` |
| `PatchesApi::remove` | `fn remove(&self, id: &GameId, name: &str) -> Result<(), CoreError>` | The caller confirms; the CLI requires `--yes` |
| `PatchesApi::export` | `fn export(&self, id: &GameId, name: &str, destination: &Path) -> Result<u64, CoreError>` | Returns bytes written |
| `PatchesApi::enabled_set` | `fn enabled_set(&self, id: &GameId) -> Result<EnabledSet, CoreError>` | The adapter contract of B-2 |
| `PatchesApi::lookup_gate` | `fn lookup_gate(&self, id: &GameId) -> Result<(), CoreError>` | `RF-NET-001`; passes only with global true and an explicit per-game true, offline winning |
| `PatchesApi::lookup` | `fn lookup(&self, id: &GameId, provider: &dyn PatchProvider, executable_crc: &str) -> Result<LookupOutcome, CoreError>` | Gate first; provider call unlocked; storing under the zero-wait game lock |
| `validate_patch_bytes` | `fn validate_patch_bytes(bytes: &[u8]) -> Result<(), PatchRejection>` | Pure; reused by `EPIC-012` |
| `validate_patch_name` | `fn validate_patch_name(name: &str) -> Result<(), PatchRejection>` | Pure |
| `PatchRejection` | `{ line: Option<u32>, reason: RejectReason }`, `Display` without file content | `reason` is a closed enum |
| `NewPatch` | `{ description: String, author: String }` | Both optional text, capped |
| `PatchView` | `{ name, status: PatchStatus, enabled, size_bytes, sha256, description, author, origin, declared_crc, disc_version, added_at }` | `Serialize` |
| `PatchStatus` | `Ok`, `Incompatible`, `Changed`, `Missing`; text `ok`, `incompatible`, `changed`, `missing` | |
| `PatchListing` | `{ game_id, patches: Vec<PatchView>, unregistered: Vec<String>, ignored: u32, patch_set_sha256: Option<String> }` | |
| `EnabledSet` | `{ files: Vec<EnabledFile>, sha256: Option<String> }` with `EnabledFile { path: PathBuf, sha256: String }` | Absolute paths inside the data directory; a snapshot, so the adapter revalidates the per-file hash or stages a copy |
| `validate_patch_text` | `fn validate_patch_text(text: &str, max_chars: usize) -> Result<(), PatchRejection>` | Pure; the text-field rule of section 6.4 for description and author |
| `PatchProvider` | `trait { fn id(&self) -> &str; fn recipient(&self) -> &str; fn candidates(&self, request: &LookupRequest, limits: &LookupLimits) -> Result<Vec<Candidate>, ProviderError>; }` | No implementation in this epic; the implementor stops fetching at the limits |
| `LookupLimits` | `{ max_candidates: usize, max_bytes: u64 }` | Filled from `MAX_CANDIDATES` and `MAX_LOOKUP_BYTES`; not serialised into the request |
| `LookupRequest` | `{ serial: String, executable_crc: String }`, `Serialize` | Exactly these two fields |
| `LookupDisclosure` | `{ recipient: String, fields: [&'static str; 2] }` | Shown before any query |
| `Candidate` | `{ name: String, bytes: Vec<u8>, description: String, author: String }` | |
| `ProviderError` | `Unreachable`, `BadResponse`, `LimitExceeded`, `Tls`; mapping: `Unreachable`, `BadResponse` and `LimitExceeded` give `RF-NET-002`, `Tls` gives `RF-NET-003` (SDD-000: certificate or TLS validation failure) | |
| `LookupOutcome` | `{ stored: Vec<String>, rejected: Vec<RejectedCandidate> }` | `RejectedCandidate { name, code }` |
| Limits | `MAX_PATCH_BYTES` 1 048 576, `MAX_PATCH_LINES` 20 000, `MAX_LINE_BYTES` 2 048, `MAX_PATCHES_PER_GAME` 256, `MAX_STORED_BYTES` 16 777 216, `MAX_CANDIDATES` 64, `MAX_LOOKUP_BYTES` 8 388 608, `MAX_INDEX_BYTES` 1 048 576 | `pub const` |
| Error codes | `ErrorCode::PATCH_REJECTED`, `PATCH_NOT_FOUND`, `PATCH_CONFLICT`, `PATCH_NO_PROVIDER`, `PATCH_EXPORT_EXISTS`, `PATCH_NOT_ENABLEABLE` | Registered per section 6.1 |

In `reforgeon-cli` the public surface is unchanged (the binary has no library API); the `Backend` trait gains the methods of `TASK-181`.

## 8. Tasks

Task rules: one objective, one independent commit, tests with or before the code, an exact verification command and an expected result. Commit message: Conventional Commits with the trailer `Refs: EPIC-011 TASK-NNN`. Test-first: the failing test is written and seen failing before the code in the same commit.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-170` | Register the six `RF-PATCH-*` codes in one commit: error code constants (and constants for `RF-NET-002` and `RF-NET-003` if absent), registry rows with exit 1, the six SDD-000 section 8.1 rows as a `PATCH` block after `RF-NET-003`, the `PATCH` area in the area list of section 8, and the expected count (count at the branch point plus 6) in the registry test | `crates/reforgeon-core/src/error.rs`, `crates/reforgeon-core/src/table.rs`, `docs/sdds/000-shared-definitions.md` (those lines only) | `cargo test -p reforgeon-core error_table` | The registry test reads the extra SDD-000 rows and matches the table in order; no duplicate; every new code has exit 1; the workspace is green at this commit |
| `TASK-171` | Add the limits (`limits.rs`) and the canonical name rule (`name.rs`, section 6.4): extension normalised to lower case, 7 to 96 bytes, `..` refused, device names including `COM0` and `LPT0`, case-fold collision helper, informational CRC suffix extraction; the same function serves add, lookup storage and index load | `crates/reforgeon-core/src/patches/mod.rs`, `limits.rs`, `name.rs`, `crates/reforgeon-core/src/lib.rs` | `cargo test -p reforgeon-core patches::name` | Pass; corpus covers empty, `a.pnach` (7 bytes) accepted, `.pnach` (6 bytes) refused, 96 bytes accepted and 97 refused, `..` (including `a..pnach`), separators, drive letters, alternate-stream colon, `CON.pnach`, `com1.PNACH`, `COM0.pnach`, `lpt0.pnach`, trailing dot or space, non-ASCII, `A.PNACH` normalised to `A.pnach`, a stored-form name with an upper-case extension refused on load, CRC suffix with 7 and 9 digits ignored |
| `TASK-172` | Add `validate_patch_bytes` (pure): size cap, UTF-8 (one leading byte-order mark allowed), no NUL, no control characters except tab, line feed and carriage return in a CRLF pair, none of the bidirectional controls U+202A to U+202E, U+2066 to U+2069, U+200E, U+200F and U+061C, line count and line length caps, empty or blank file refused; the error carries the 1-based line. Add `validate_patch_text` (description and author, section 6.4). Add `sha2` (`=0.11.2`, `default-features = false`, as `reforgeon-disc`) to the core manifest and a `sha256_hex` helper | `crates/reforgeon-core/src/patches/validate.rs`, `crates/reforgeon-core/Cargo.toml` | `cargo test -p reforgeon-core patches::validate` | Pass; a 7th-line NUL gives `line = Some(7)`; boundaries at exactly 1 048 576 bytes, 20 000 lines and 2 048 bytes accepted and one more refused; each bidi code point is refused in content and in a description; a description with a line break or a `Cc` character is refused; a property test over arbitrary bytes never panics and never accepts a NUL |
| `TASK-173` | Add the bounded source reader, in this order: (1) path screening (the five-step `screen_path` of section 6.4, raw NT check first, `#[cfg(windows)]`) before any open, the absolute path it returns being the one used by steps 2 to 5; (2) a mandatory `std::fs::symlink_metadata` on the path, refusing a symbolic link and, on Windows, any entry whose `MetadataExt::file_attributes()` has `FILE_ATTRIBUTE_REPARSE_POINT` (0x400; symbolic links, junctions and mount points), before the path is opened, because opening follows links and `File::metadata()` on the handle can never show one; (3) open; (4) `File::metadata()` on the handle: require `is_file()` and a size within the cap; (5) read with a hard `take(MAX_PATCH_BYTES + 1)` so a file that grows is still capped. Residual risks, documented in the module: the race between the pre-check and the open (the entry can be swapped for a link in between), and on Unix opening a FIFO can block before the handle exists, which the pre-check narrows but cannot close; closing either needs non-blocking or no-follow open flags that the no-`unsafe` rule and the dependency list do not allow | `crates/reforgeon-core/src/patches/source.rs` | `cargo test -p reforgeon-core patches::source` | Pass; directory, missing file, oversize file, (Windows, `#[cfg(windows)]`) every path of the screening corpus (`\??\C:\x`, `\\??\C:\x`, `\??\UNC\h\s\x`, `\\?\UNC\h\s\x`, `//?/UNC/h/s/x`, `\/?\UNC\h\s`, `\\?\GLOBALROOT\Device\Mup\h\s\x`, `\\.\C:\x`, `\\.\pipe\x`, `\\h\s\x`, `NUL` (a DeviceNS path after `absolute`), a path with `?` or `*` in a component, and `C:\dir\existing.txt:s`) with `RF-PATCH-001`, while `C:\games\x.iso`, `\\?\C:\games\x.iso` and `//?/C:/x` pass the screen, and (Unix) a symbolic link are refused with `RF-PATCH-001` or `RF-IO-*` before any open and nothing is read past the cap; where the host can create one, a Windows link or junction is refused by the reparse-point check |
| `TASK-174` | Add the `index.json` model and storage: schema version 1 through `read_versioned` and `write_versioned`, size checked before parsing (`MAX_INDEX_BYTES`), at most 256 records, every record revalidated on load with the canonical name function, the text-field rule for description and author, the origin pattern, `sha256` as 64 lowercase hex and `declared_crc` as 8 hex, unknown newer version refused | `crates/reforgeon-core/src/patches/index.rs` | `cargo test -p reforgeon-core patches::index` | Pass; round trip is byte-stable; newer version gives `RF-LIB-003` and the file is untouched; oversize, 257 records, duplicate or case-colliding names, bad origin, a name with `..`, an upper-case extension and a description with U+202E or a line break are refused as corrupt |
| `TASK-175` | Add the store `add`: game must exist, validation of bytes, name, description and author, per-game limits, zero-wait game lock, game existence re-checked after the lock, collision check against the index and the directory entries (case-insensitive, registered or not, `.bak` included) refused with `RF-PATCH-003`, validated bytes written with `write_atomic` (no backup is made because the name is free), then the index written; no register-in-place path | `crates/reforgeon-core/src/patches/store.rs` | `cargo test -p reforgeon-core patches::store` | Pass; added record is disabled with origin `user`, the SHA-256 matches the bytes, and a failure injected after the file write leaves an unregistered file and an unchanged index; the lock-held case gives `RF-LIB-006`; an unregistered file of the same name (any case), and the source file itself placed in the directory, are refused with `RF-PATCH-003` and left byte-identical; no `.bak` appears; a game removed after the first check is refused after the lock |
| `TASK-176` | Add `list`, `show` and the status computation: re-hash, identity comparison, directory scan with the `ignored` count, no name of an invalid file ever returned | `crates/reforgeon-core/src/patches/status.rs` | `cargo test -p reforgeon-core patches::status` | Pass; a tampered file is `changed`, a deleted one `missing`, a record for another `disc_version` or `game_id` `incompatible`; a valid-name file not in the index is `unregistered`; `index.json`, its backup and a name with a control character are only counted in `ignored` |
| `TASK-177` | Add `set_enabled`, `remove` and the enabled set with `patch_set_sha256` | `crates/reforgeon-core/src/patches/set.rs`, `store.rs` | `cargo test -p reforgeon-core patches::set` | Pass; enabling survives a reopen of the core; enabling a non-`ok` patch gives `RF-PATCH-006`; an incompatible enabled patch is absent from `files`; each `files` entry carries the verified SHA-256 of its file; order is insertion order; empty set has `sha256 = None`; the hash changes when a patch is enabled, disabled or its content changes and is identical across two runs; remove writes the index first (injected failure leaves an unregistered file) |
| `TASK-178` | Add `export`: apply the same `screen_path` (section 6.4, raw NT check first) to the destination and use the absolute path afterwards, run `symlink_metadata` on the destination's parent directory (refuse a link or reparse point there, same rule as the source) and require that it exists as a directory, re-verify the hash, create the destination with create-new semantics (`OpenOptions::create_new`, never overwrite, never follow a link at the destination), remove a partial file on failure; the race between the parent check and the create is a documented residual | `crates/reforgeon-core/src/patches/export.rs` | `cargo test -p reforgeon-core patches::export` | Pass; bytes identical to the stored file; every path of the screening corpus of TASK-173 as destination (including `C:\dir\existing.txt:s`) gives `RF-PATCH-005` and creates nothing, a `\\?\C:\x\name.pnach.` or a name ending in a space (trailing dot or space) destination is refused, and `C:\games\x.iso`, `\\?\C:\games\x.iso` and `//?/C:/x` pass the screen; an existing destination (file or link) gives `RF-PATCH-005` and is unchanged; a changed stored file refuses the export |
| `TASK-179` | Add lookup: `lookup_gate` (offline first, then global true AND an explicit per-game true read from the per-game scope with its source; the resolver is not changed, Q-5), `PatchProvider` with `LookupLimits`, `LookupRequest`, `LookupDisclosure`, `executable_crc` (8 hex) and `provider.id()` validation before the request and before an origin is written, the provider call without the game lock, then under the zero-wait lock a game-exists re-check, candidate validation and storage as disabled with origin `lookup:<id>`, candidate caps | `crates/reforgeon-core/src/patches/lookup.rs` | `cargo test -p reforgeon-core patches::lookup` | Pass; matrix over offline, global off, global on / game unset, global on / game off, global off / game on, both on: only both on with no offline reaches the provider, and a counting fake provider proves zero calls in every other cell, in particular "global on / game unset -> zero provider calls"; offline wins even with both on; the serialised request has exactly two keys; a bad CRC (7 or 9 digits, non-hex) and a bad provider id are refused before any call; an invalid candidate (name, bytes, description with U+202E) is rejected alone while valid ones are stored; 65 candidates or more than 8 MiB are refused whole; with the game lock held after the provider call the result is `RF-LIB-006` and nothing is stored; a fake provider that ignores the limits is still capped by the core |
| `TASK-180` | Wire `Core::patches()` and the re-exports; test the interplay: `library remove` keeps patches, `remove --everything` deletes them, a game removed from the library cannot be patched, reports and the diagnostic bundle contain no patch name, hash or count | `crates/reforgeon-core/src/core_patches.rs`, `crates/reforgeon-core/src/lib.rs`, `crates/reforgeon-core/tests/patches_core.rs` | `cargo test -p reforgeon-core --test patches_core` | Pass; a scan of the report JSON and Markdown and of the bundle `summary.json` for the fixture patch names, hashes and description finds nothing |
| `TASK-181` | Extend the CLI `Backend` trait and `CoreBackend` with the patch operations returning JSON values, mapping core errors to codes, hints and exit codes (hints for `RF-PATCH-*` and for `RF-NET-001` on lookup) | `crates/reforgeon-cli/src/backend.rs`, `crates/reforgeon-cli/src/core_backend.rs` | `cargo test -p reforgeon-cli backend` | Pass; the fake backend and the core backend both compile against the trait; every `RF-PATCH-*` maps to exit 1 and `RF-NET-001` to exit 50 |
| `TASK-182` | Add the `patch` command group to the command table (flags `--description`, `--author` on `patch add`; `--yes` on `patch remove` and `patch lookup`), the handlers in `handlers/patch.rs` and the dispatch, with human text passed through `human::sanitize` and stable JSON shapes | `crates/reforgeon-cli/src/commands.rs`, `crates/reforgeon-cli/src/handlers/mod.rs`, `crates/reforgeon-cli/src/handlers/patch.rs`, `crates/reforgeon-cli/src/app/mod.rs`, `crates/reforgeon-cli/src/app/tests.rs` | `cargo test -p reforgeon-cli commands` and `cargo test -p reforgeon-cli handlers::patch` | Pass; the command-list test expects the eight new entries and the flag test the new flags; `patch remove` without `--yes` is `RF-CFG-004` exit 2; `patch lookup --help` shows the lookup-specific confirmation text of section 6.1; no unregistered flag in help or reference. Only `commands.rs` holds fixed command and flag lists; `matrix.rs` reads SDD-000 8.1 with a `>= 42` row check |
| `TASK-183` | Add golden and matrix tests: human and JSON goldens for `patch list`, `add`, `enable`, `export`, exit-code rows for each `RF-PATCH-*`, the offline lookup row (exit 50), privacy scan of outputs and stderr for host paths | `crates/reforgeon-cli/tests/` (new `patch.rs`, new golden files) | `cargo test -p reforgeon-cli --test patch` and `cargo test -p reforgeon-cli --test matrix` | Pass; `REFORGEON_OFFLINE=1 reforgeon patch lookup <GameId> --yes` exits 50 with `RF-NET-001` and the offline wording; with both switches on and no provider it exits 1 with `RF-PATCH-004`; output of a hostile description is sanitised |
| `TASK-184` | Add the hostile-input corpus test over the whole API: traversal and separator names, device names, case collisions, a link as the source and as a destination, a tampered `index.json`, an `index.json` that names `../x` or has an upper-case extension, a description containing U+202E (on add, in a candidate and in a tampered index), an unregistered file of the same name in the directory, the Windows screening corpus of TASK-173 as source and as export destination, a 1 MiB plus one source, concurrent adds from two threads, and an interrupted add | `crates/reforgeon-core/tests/patches_hostile.rs` | `cargo test -p reforgeon-core --test patches_hostile` | Pass; no file appears outside `games/<GameId>/patches/`; no existing file is overwritten; every failure carries a registered code; the two-thread case ends with a consistent index and one winner per name (the loser gets `RF-LIB-006` or `RF-PATCH-003`) |
| `TASK-185` | Freeze the contract: document every public item, add a test that uses only the items of section 7, and check that no `unsafe` or network crate is present | `crates/reforgeon-core/src/patches/mod.rs`, `crates/reforgeon-core/tests/patches_contract.rs` | `cargo test -p reforgeon-core --test patches_contract` and `cargo doc -p reforgeon-core --no-deps` | Pass; no documentation warning; the contract test compiles with the section 7 names only |

## 9. Test strategy

- Unit tests per module as in the task table, written first.
- Property tests (`proptest`, already a dev-dependency): the validator never panics and never accepts a NUL or an over-cap input; names that pass the name rule never contain a separator, `..`, a colon or a device name; `patch_set_sha256` is independent of timestamps and changes with any change of the ordered enabled content.
- Golden tests in the CLI crate for human and JSON output, normalised by the existing helpers.
- Integration tests build a data directory in a temporary directory with the existing test support, add a synthetic game, and write fixture patch files from test code: lines of plain text such as `synthetic-line-1`, a name prefix `synthetic-`. No retail data, no real patch content, nothing committed.
- Fault injection for the order of operations uses the test file-operations double of `atomic.rs`.
- The provider is a fake in test code that counts calls and records the request it received; no socket is opened anywhere.
- Not covered, by design: the patch syntax (B-1), the engine consumption (B-2), a real provider (B-5), the GUI (B-6). Unix-only tests (symbolic links, directory permissions) are compiled only on Unix; on Windows the equivalent link cases are not exercised and the hand-off says so.

## 10. Security

| Boundary or input | Defence | Value or rule | Proving test |
| --- | --- | --- | --- |
| Patch file content | Generic text validation, whole-file rejection | 1 048 576 bytes, 20 000 lines, 2 048 bytes per line, UTF-8, no NUL, no control characters except tab and line ending, no bidirectional controls; nothing is ever executed or interpreted | `TASK-172`, `TASK-184` |
| Source path | `screen_path` (raw NT check, `absolute`, `Disk` or `VerbatimDisk` prefix, no `?` or `*`), then mandatory `symlink_metadata` (links and, on Windows, reparse points refused) before `open`, then `is_file()` and size on the handle, read through `take(cap + 1)` | A file that grows during the read is still capped; residual: the pre-check/open race and, on Unix, a FIFO that blocks the open (documented) | `TASK-173` |
| Names | One canonical rule (pattern, `..`, device names including `COM0`/`LPT0`, case-fold collisions, lower-case extension), reused on load | 7 to 96 bytes; all names pass the check before any path is built, and the path is then confined with `DataDirLayout::confine`; an existing file in the directory is never overwritten | `TASK-171`, `TASK-175`, `TASK-184` |
| Description and author | Text-field rule on input and on index load | No `Cc`, no line break, no bidi control (U+202A to U+202E, U+2066 to U+2069, U+200E, U+200F, U+061C); display still sanitised | `TASK-172`, `TASK-174`, `TASK-184` |
| Network and device paths | Raw NT `\??\` forms refused before resolution, then every `Prefix` except `Disk` and `VerbatimDisk` and any `?` or `*` component and any `:` in the last component refused as source and export destination (Windows); links and reparse points refused before open | Such access is network access that `--offline` would not stop; residual: mapped network drives and Unix network mounts are not detected | `TASK-173`, `TASK-178` |
| Path confinement | Every file operation is under `games/<GameId>/patches/` | `RF-IO-004` when a path or a link leaves the tree; links are never followed for writes or deletes | `TASK-184` |
| `index.json` | Treated as untrusted on load | 1 MiB, 256 records, every field re-validated, names re-checked, schema version rules of SDD-000 section 10 | `TASK-174` |
| Disk and memory | Per-game limits | 256 patches, 16 MiB stored in total; a lookup takes at most 64 candidates and 8 MiB | `TASK-175`, `TASK-179` |
| Export | Create-new destination | Never overwrites, never follows a link at the destination, partial file removed | `TASK-178` |
| Network | None in this epic | No network crate, no socket; the lookup gate runs before any provider call and needs global true plus an explicit per-game true; offline wins over both | `TASK-179`, `TASK-183`, `TASK-185` |
| Request privacy | The provider receives only `serial` and `executable_crc`; the recipient is disclosed first and `--yes` is required each time | The request type has two fields | `TASK-179` |
| Terminal safety | User text (names, descriptions, authors) is sanitised before display | Uses the existing `human::sanitize` | `TASK-182`, `TASK-183` |
| Reports and bundles | Patches are excluded by the allow-list: no name, hash, description, author, count or content | The report builder and the bundle are not changed | `TASK-180` |
| Logs and events | Patch operations emit no events; error details name a file by its validated name and a line number, never file content | No game content or host path in a message | `TASK-183` |
| Concurrency | Zero-wait game lock for mutations and for the storing phase of lookup (never held across the provider call); atomic writes | A mutation during a job or another patch change fails with `RF-LIB-006` | `TASK-175`, `TASK-184` |

## 11. Performance

No wall-clock budget at this stage, because every operation is bounded by the caps of section 10 (at most 1 MiB per file, 256 files, 16 MiB per game) and the validator is a single pass. Memory: a source file is read once into a buffer of at most 1 MiB plus one byte; listing hashes one file at a time and never holds more than one. A test feeds the validator cap-sized inputs to show it terminates; it asserts no time. The measurement command, if a budget is later wanted, is `cargo test -p reforgeon-core --release patches::validate`.

## 12. Cross-platform

- Windows 11 x86-64 is the platform of the acceptance evidence. Linux x86-64 and macOS ARM64 are not claimed until the same commands run there.
- Paths use `Path` and the layout helpers; stored names never contain separators, so the same `index.json` is valid on every platform. Device-name and case-collision rules apply on every platform so that a data directory can move between them.
- A carriage return is accepted only as part of a CRLF pair; stored bytes are kept exactly as supplied (no line-ending conversion), and the hash is of those bytes.
- Directory permissions follow the existing private-directory helper (user-only on Unix).
- Symbolic-link tests run on Unix only; on Windows the link refusal is covered by the reparse-point check but not by a creating test, because creating links needs a privilege the test host may lack. The hand-off states this.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0, no output |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0, no failed or ignored test added by this epic |
| AC-4 | Registry matches the shared definitions | `cargo test -p reforgeon-core error_table` and `cargo test -p reforgeon-cli --test matrix` | Pass with the six `RF-PATCH-*` rows |
| AC-5 | Validation (`FR-CHEAT-002`, generic part) | `cargo test -p reforgeon-core patches::validate` | Pass; a fixture with a bad line at line 7 is rejected as a whole with the file name and line 7 in the detail, and nothing is stored |
| AC-6 | Store, status and enabled set (`FR-CHEAT-001` library half, `-003`, `-004` library half) | `cargo test -p reforgeon-core -- patches::store patches::status patches::set` (cargo takes one test name before `--`; libtest accepts several filters after it) | Pass; a valid fixture is listed, an incompatible one is listed `incompatible` and absent from the enabled set, a disabled one is absent, and the choice survives a reopen |
| AC-7 | Lookup rules (`FR-CHEAT-006`, `-007`, `-008`) | `cargo test -p reforgeon-core patches::lookup` and `cargo test -p reforgeon-cli --test patch` | Pass; defaults, one switch, global on with the game unset, and offline give zero provider calls; global on plus an explicit per-game on gives one request with exactly serial and CRC; candidates are stored disabled with their origin; offline from the CLI exits 50 |
| AC-8 | Hostile input | `cargo test -p reforgeon-core --test patches_hostile` | Pass; nothing is written outside `games/<GameId>/patches/` |
| AC-9 | Privacy | `cargo test -p reforgeon-core --test patches_core` | Pass; reports and bundles contain no patch data |
| AC-10 | Contract and documentation | `cargo test -p reforgeon-core --test patches_contract` and `cargo doc -p reforgeon-core --no-deps` | Pass; no warnings |
| AC-11 | Dependency and scope | `git diff <branch point>..HEAD --stat` and `git diff <branch point>..HEAD -- crates/reforgeon-core/Cargo.toml` | Paths limited to section 5.3; the manifest diff adds only `sha2 = { version = "=0.11.2", default-features = false }`; no other manifest changed |
| AC-12 | No patch file and no `unsafe` | `git ls-files "*.pnach"`, then `git diff $(git merge-base release/v0.4.0 HEAD)..HEAD -- crates \| rg -n '^\+[^/]*\bunsafe\b'` | No output from either (the second exits 1 for no match) |
| AC-13 | No network code | `cargo tree -p reforgeon-core -e normal` | No HTTP, socket or TLS crate appears |

## 14. Required evidence

- The output of AC-1 to AC-13, summarised, and the test counts of the workspace before and after.
- The dependency change: `sha2` `=0.11.2` in the core manifest, reason: SHA-256 of stored patches, allow-listed; the `Cargo.lock` diff.
- For the hostile corpus, the list of case classes covered (names only, metadata only).
- A list of the `BLOCKED` items of section 5.2 as they stand at the final commit.
- Evidence is metadata only: no patch content, no game content, no host paths.

## 15. Definition of done

- Every task committed separately, in order, each green on its own.
- Every acceptance criterion run again at the final commit and passing.
- No file outside the file scope changed (`git diff --stat` against the branch point shows only allowed paths).
- Public contracts of section 7 exist with exactly the listed names.
- The SDD-000 8.1 rows and the `PATCH` area land in the `TASK-170` commit together with the code; the 6.2, 10.2 and 11.x rows are present on the branch before `TASK-170` (the orchestrator's step) and the code matches them.
- Hand-off written; no background process left running.
- Documentation and CHANGELOG entry proposed in the hand-off (the orchestrator edits shared documents, including SDD-040 section 8.2 caps, SDD-050 and the roadmap row).

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The engine later needs a patch form this store cannot give (for example sections, or a different file type) | Medium | Medium | Files are kept byte-exact and opaque; the enabled set is mechanism-neutral; the extension rule is isolated in `name.rs` |
| The orchestrator prefers the enabled list in `settings.toml` (Q-1) | Medium | Low | Only `index.rs` and `set.rs` change; the public contract is unchanged |
| Parallel epics (`EPIC-009`, `EPIC-010`) edit the same registry, command table and test counts | High | Low | Mechanical conflicts; integrate one at a time and rerun AC-4; counts in tests are updated by whoever integrates last |
| Generic validation gives a false sense of safety (a valid-looking file may still be a bad patch) | Medium | Low | The output and the documentation say "stored", never "verified working"; syntax checks are B-1 |
| A hostile `index.json` or directory entry causes a path escape | Low | High | Re-validation on load, confinement on every path, hostile corpus test |
| Name rules too strict for files users already have | Low | Low | Rules are documented in the error message and hint; the user can rename |
| The first-query disclosure text is judged insufficient by the privacy review | Low | Medium | The disclosure is a type with fixed fields and the CLI requires `--yes`; wording is reviewed before a provider exists |

## 17. Stop conditions

The senior stops and reports (reason, what was tried, options, recommendation) instead of improvising when:

- A premise of this epic is false (a cited file, function or contract does not match the repository), including the SDD-000 6.2, 10.2 and 11.x additions of section 6.1 being absent, or the 8.1 rows being present before `TASK-170` (the registry test would already fail).
- A change outside the file scope, or a dependency outside the allow-list, would be needed (an HTTP client, an archive reader).
- A task still fails after three reasoned attempts at its cause.
- A test would have to be disabled, skipped or weakened to pass.
- Real game data, a network access, the third-party engine, or the text of a third-party patch format would be needed.
- Any change to `reforgeon-engine`, the build manifest or the settings registry looks necessary.

## 18. Rollback

The branch is discarded before integration, or the integrated commits are reverted by the orchestrator in reverse order. A revert is safe for code. Data already written by a user stays on disk: `games/<GameId>/patches/index.json` (schema 1) and the stored files. After a revert, the older program ignores them, and a later program reads the same schema, so nothing needs migration. The SDD-000 rows stay (a code or command is never reused; a retired one is marked, not deleted).

## 19. Parallelisation

- `EPIC-009` (settings) and `EPIC-010` (saves) are drafted at the same time and are also `reforgeon-core` plus `reforgeon-cli` epics. The file scopes overlap in a few shared registries: `error.rs`, `table.rs`, `lib.rs`, the CLI `backend.rs`, `core_backend.rs`, `commands.rs` and the tests that count commands and codes. The new modules, tests and goldens are disjoint. The orchestrator integrates them one at a time, rebasing the next, and each epic's registry tests use its own count.
- `EPIC-012` (mods) waits for this epic: it reuses `validate_patch_bytes` and the name rules for a mod's memory patches.
- `EPIC-008` (GUI) uses `Core::patches()` for `FR-CHEAT-010` after the design gate.
- The engine-adapter work of B-2 waits for the real engine confirmation and consumes `EnabledSet`.
- The orchestrator integrates first: the SDD-000 (6.2, 10.2, 11.x) and SDD-050 additions of section 6.1, then the epic branch, whose `TASK-170` carries the 8.1 rows.

## 20. Hand-off for review

The reviewer receives only: this epic, its acceptance criteria, the public contracts, the diff against the branch point and the final commit identifier. The senior's hand-off lists:

- The commits, one per task, with the verification result of each.
- Each acceptance criterion as pass or fail with the command output summary.
- The dependency changes (crate, exact version, reason) and the `Cargo.lock` note.
- Deviations from the epic with the reason, and open questions (Q-1 enabled list location, Q-2 caps, Q-3 declared-for-another-game metadata, Q-5 resolver versus contract).
- The `BLOCKED` items B-1 to B-7 and what is needed to unblock each.
- What was not verified: Linux and macOS, link creation on Windows, any real patch file, any engine, any network.

Review severities: BLOCKER, CRITICAL, HIGH, MEDIUM, LOW, NIT, PRE-EXISTING. Approval applies to one commit.

## Open questions

| Id | Question | Default taken |
| --- | --- | --- |
| Q-1 | Keep the enabled flag and order in `patches/index.json` or in per-game `settings.toml` (needs a new list kind in the settings registry and filesystem-aware validation)? | `index.json` |
| Q-2 | Confirm the caps of section 6.1 for SDD-040 section 8.2 | As proposed |
| Q-3 | Should an exported patch carry a sidecar with `game_id` and `disc_version` so that a patch declared for another game can be shown incompatible on import (`FR-CHEAT-003` literal reading)? | No sidecar; the binding is the record made at add time |
| Q-4 | Is the `.pnach` extension requirement acceptable before B-2 confirms the engine mechanism? | Required, isolated in `name.rs` |
| Q-5 | The settings resolver (`resolve()` in `crates/reforgeon-core/src/settings.rs`) narrows only when a per-game value exists ("Global on, game unset: on", test `both_switches_are_needed_for_patch_lookup`), while FR-CHEAT-006, SDD-000 9.1 and threat model item 16 require an explicit per-game opt-in. Change the resolver or the test, or keep the divergence? | The lookup gate requires global true and an explicit per-game true; the resolver and its display semantics are left alone; the orchestrator decides whether to align them |
