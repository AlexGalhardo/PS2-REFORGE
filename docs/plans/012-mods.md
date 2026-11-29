# EPIC-012: Mods

## Summary

- Library, engine-contract and command-line parts of data-only mods: install a mod from a local folder, validate it as hostile input, store it per game, list it with status and conflicts, enable, disable, order and remove it, and compute the active mod set that a run passes to the engine. Crates touched: `reforgeon-core` (new `mods` module), `reforgeon-engine` (a small, defaulted contract addition and the fake launcher) and `reforgeon-cli` (new `mod` command group).
- A mod is a folder with a `mod.toml` manifest and the files it names. Two roles only: replacement files (overlay of a disc file, never a change of the disc image) and memory-patch files (validated by the same rules as the user patches of `EPIC-011`). Nothing in a mod is ever executed, and native-code and script files are refused by extension and by content (`FR-MOD-005`).
- Storage and validation reuse the design of `EPIC-011` and `EPIC-010`: a per-game directory, a versioned `index.json` read through the read-only bounded `read_versioned_readonly` and written only by mutations under the lock, stored and source files opened through the bounded `open_regular` with a handle re-check, the canonical name and text rules, the single core path screening `reforgeon_core::user_path::screen` for user-supplied paths, one `pub(crate)` device-name table in core, and the zero-wait game lock.
- Blocked, not approximated: archive install (the `zip` crate was declined, B-4), plugins and function hooks (they need an ADR on the plugin model), and the real engine applying the overlay (it needs the pinned fork of `EPIC-016`). The launcher side of the engine contract is built and tested against the fake engine.
- Eighteen tasks (`TASK-230` to `TASK-247`), one commit each; `TASK-248` and `TASK-249` are reserved for the two blocked engine and archive items. All test data is synthetic and built in test code. Seven new error codes (area `MOD`).

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-012` |
| Name | Mods |
| Phase | 2 Universal Launcher MVP (data mods); hooks and plugins are Phase 6 and out of scope here |
| Milestone | M5 (library, engine-contract and command-line part) |
| Priority | P3 |
| Size | L (up to 1 week) |
| Owner role | Senior, Rust systems and security (storage, hostile-input validation) |
| Status | `TODO` (detailed plan; not scheduled) |
| Depends on | `EPIC-007`, `EPIC-004`, `EPIC-005` (integrated); `EPIC-011` for the shared validators, the path screening `reforgeon_core::user_path::screen`, the core device-name table and the `sha2` dependency; `EPIC-010` for `open_regular` (D-24) and the `cap` parameter of `read_versioned_readonly`; runtime application also needs the engine pin of `EPIC-016` (`TASK-248`, blocked) |
| Crates touched | `crates/reforgeon-core/`, `crates/reforgeon-engine/`, `crates/reforgeon-cli/` only; exact paths in section 5.3 |
| Branch | `epic/012-mods` from the active release branch |
| Target release | `v0.6.0` (planned) |
| Wave | The `v0.6.0` train |
| Task identifier block | `TASK-230` to `TASK-249` (eighteen used: `TASK-230` to `TASK-247`; `TASK-248` and `TASK-249` reserved and blocked) |

## 2. Objective

After this epic a user can run `reforgeon mod install <GameId> <folder>` on a mod folder, see it with `reforgeon mod list`, enable and order it, and the next run of that game passes the engine a validated mod set (overlay mappings and memory-patch files, in order) while the disc image stays byte-identical. A malformed or hostile mod is refused as a whole with the file and the reason named, and nothing is written outside the game's mod directory. With every mod disabled the engine command line is identical to the one of a game that never had mods.

## 3. Value

Players and community authors get a safe, reversible way to change game data without touching the disc image, and the platform keeps its rule that user-supplied files are data, validated by size and shape. It closes the launcher half of milestone M5 and prepares `EPIC-020` (the Guitar Hero extension applies song packs through these mechanisms, `FR-GH-006`).

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-MOD-001` | Folder mods with a manifest; a mod without a manifest is `RF-MOD-001`. The "archive" half is `BLOCKED` (B-1), and a source that is a file gets `RF-MOD-007` (`TASK-231`, `TASK-232`, `TASK-235`) | `ADR-0008` | SDD-040 |
| `FR-MOD-002` | The overlay mapping is computed and passed to the engine; with the fake engine the mapping is received and the image hash is unchanged. The real engine is `BLOCKED` (B-2) (`TASK-239`, `TASK-241`, `TASK-242`) | `ADR-0002`, `ADR-0008` | SDD-030, SDD-040 |
| `FR-MOD-003` | Patch files of a mod pass `validate_patch_bytes` and `validate_patch_text` of `EPIC-011`; one invalid line rejects the whole mod with file and line (`TASK-234`, `TASK-235`). Application to the engine is `BLOCKED` with `EPIC-011` B-2 | `ADR-0008` | SDD-040 |
| `FR-MOD-004` | Absolute path, parent reference, drive letter, device name, alternate data stream, link leaving the folder, size over the cap: each refused with `RF-MOD-001` or `RF-IO-004`, nothing written outside the mod folder (`TASK-231`, `TASK-234`, `TASK-246`). The "archive expansion" half goes with B-1 | `ADR-0006` | SDD-040 |
| `FR-MOD-005` | Native-code and script file types refused by extension and by content, and the boot executable can never be replaced (`TASK-233`) | `ADR-0006` | SDD-040 |
| `FR-MOD-006` | Enable, disable and order per game, conflicts reported and resolved by order. The GUI half is `EPIC-008` (`TASK-237`, `TASK-238`, `TASK-239`, `TASK-244`) | `ADR-0008` | SDD-040, SDD-050 |
| `FR-MOD-007` | With all mods disabled no mod argument reaches the engine; a test compares the command lines (`TASK-242`) | `ADR-0008` | SDD-040, SDD-030 |
| `FR-MOD-008` | Install from a local folder through the CLI; no network is used. The archive and GUI halves are `BLOCKED` (B-1, `EPIC-008`) (`TASK-235`, `TASK-244`) | `ADR-0008` | SDD-040, SDD-050 |
| `FR-MOD-009`, `FR-COMM-014` | Not delivered here: the modding guide and the author guidelines are documents the orchestrator writes; the hand-off proposes their outline from section 6.4 (B-5) | `ADR-0001`, `ADR-0007` | none |
| `FR-MOD-010`, `FR-PLUGIN-001` to `FR-PLUGIN-005` | `BLOCKED`: function hooks and plugins need an ADR on the plugin model (B-3) | `ADR-0006`, `ADR-0008` | none |
| `FR-GH-006` (mechanism half) | The mod set contract that `EPIC-020` will use (section 7) | `ADR-0002`, `ADR-0008` | none |

## 5. Scope and out of scope

### 5.1 In scope

- Rules for ids, versions, virtual disc paths and source paths, and the limits (`TASK-231`).
- The `mod.toml` manifest model with hostile-input caps (`TASK-232`).
- Refusal of code files by extension and content (`TASK-233`).
- The source folder walker and validator (`TASK-234`).
- Staged, verified, atomic install, the `index.json` store, status and conflicts (`TASK-235` to `TASK-237`).
- Enable, disable, order and remove (`TASK-238`).
- The active mod set, its hash and the set file for the engine (`TASK-239`).
- `Core::mods()`, interplay with `library remove`, privacy of reports and bundles (`TASK-240`).
- The engine contract addition, the fake engine and the run-job integration (`TASK-241`, `TASK-242`).
- The `reforgeon mod` command group, goldens, exit-code tests, the hostile corpus and the contract freeze (`TASK-243` to `TASK-247`).

### 5.2 Out of scope

| Id | Item | Why it is blocked or out | What unblocks it |
| --- | --- | --- | --- |
| B-1 | Installing a mod from an archive | `zip` was declined by the owner and no archive crate is on the allow-list (`.agents/rules/dependencies.md`). An archive is refused with `RF-MOD-007` and a hint to unpack it to a folder. The expansion-bomb half of `FR-MOD-004` goes with it | A maintainer decision naming an archive crate (or own minimal reader) and the dependency review; then a task adds a reader that feeds the same validator |
| B-2 | The real engine applying overlays and mod patches | The fork exists (`ps2-reforge-engine`, branch `reforgeon/base`) but its pin and a mod option are `EPIC-016` work. The launcher flag name `--mod-set` is this plan's proposal, not a confirmed engine option. `SDD-040` O-6 remains open | `EPIC-016` pin and a fork task; then `TASK-248` flips the real launchers and `Engine::supports_mod_set` |
| B-3 | Function hooks and plugins (`FR-MOD-010`, `FR-PLUGIN-*`) | They need the ADR on the plugin model and the isolation design of `docs/research/security.md` section 3 | The ADR and a new epic |
| B-4 | Checking that a replacement targets a file that exists on the disc | Needs a directory listing of the image at enable time through `reforgeon-disc`; the manifest only declares the virtual path. A missing target is reported by the engine at run time (B-2) | A follow-up task once B-2 shows the engine's behaviour |
| B-5 | The modding guide and author guidelines (`FR-MOD-009`, `FR-COMM-014`) | Documents, outside the file scope | The orchestrator, from the hand-off outline |
| B-6 | GUI screens for mods | `EPIC-008` is blocked by the GUI design gate | `EPIC-008` |
| B-7 | Mod distribution services, downloads, updates | `FR-MOD-008`: no download in the MVP | Not scheduled |
| B-8 | Patch syntax and address ranges inside patch files | `EPIC-011` B-1: only generic text validation exists | `EPIC-011` follow-up |

### 5.3 File scope

The senior may edit exactly:

- `crates/reforgeon-core/src/mods/` (new directory: `mod.rs`, `limits.rs`, `rules.rs`, `manifest.rs`, `code_files.rs`, `source.rs`, `install.rs`, `index.rs`, `status.rs`, `set.rs`, `remove.rs`)
- `crates/reforgeon-core/src/core_mods.rs` (new; `Core::mods`)
- `crates/reforgeon-core/src/run.rs` (the mod-set step of the run job only, `TASK-242`)
- `crates/reforgeon-core/src/error.rs`, `crates/reforgeon-core/src/table.rs`, `crates/reforgeon-core/src/lib.rs` (new codes, registry rows, module declaration and re-exports only)
- `docs/sdds/000-shared-definitions.md`, only for `TASK-230`: the seven section 8.1 rows and the `MOD` area in the area list of section 8. The orchestrator grants this scope exception for that one commit.
- `crates/reforgeon-core/Cargo.toml` (`sha2`, only if `EPIC-011` has not already added it, same pin)
- `crates/reforgeon-core/tests/mods_*.rs` and `crates/reforgeon-core/tests/support/` (new helpers only)
- `crates/reforgeon-engine/src/contract.rs`, `types.rs`, `launcher.rs` (the defaulted `Engine::supports_mod_set`, the optional mod-set path in `RunRequest`, the fake launcher), `crates/reforgeon-engine/src/bin/` or the existing fake-engine binary source (only to record the new argument), `crates/reforgeon-engine/tests/` (new tests; the existing launcher and run tests that build a `RunRequest`)
- `crates/reforgeon-cli/src/backend.rs`, `core_backend.rs`, `commands.rs`, `app/mod.rs`, `app/tests.rs`, `handlers/mod.rs`, `handlers/mod_cmd.rs` (new), `crates/reforgeon-cli/tests/` (new tests, golden files, and the existing tests that count commands, flags and codes)

Shared files: the root `Cargo.toml` is never edited. `Cargo.lock` is changed only by `cargo` when `sha2` is added (already in the lock through `reforgeon-disc`), and the hand-off lists the change. Everything else, including `docs/` and `deny.toml`, is read-only; the SDD-050 and other SDD-000 rows (6.2, 10.2, 11.x) are edited by the orchestrator (section 6.1). A change outside this scope is a stop condition.

## 6. Design

### 6.1 Additions to the shared definitions

Ordering matters, as in `EPIC-011`: the test `error_table_matches_sdd_registry` compares section 8.1 with `ERROR_TABLE` and asserts the row count, so the rows land together with the code in `TASK-230`. The expected count is the count at the branch point plus 7; `EPIC-010`, `EPIC-011` and `EPIC-019` also add rows, so the senior reads the current count and re-verifies it after each rebase. Placement: a `MOD` block directly after the last `PATCH` row (or after `RF-NET-003` when `EPIC-011` is not integrated).

New area (the area list of section 8): `MOD`.

| Code | Meaning | Exit |
| --- | --- | --- |
| `RF-MOD-001` | A mod was rejected by validation (manifest, path, size, link, code file, patch line, unlisted file); the detail names the file and the first offending item, never file content | 1 |
| `RF-MOD-002` | Mod not found in the game's mod store | 1 |
| `RF-MOD-003` | A mod with that id already exists (case ignored), or a per-game limit is reached | 1 |
| `RF-MOD-004` | The mod cannot be enabled or used: it targets another game or `disc_version`, changed on disk, or is missing | 1 |
| `RF-MOD-005` | The order given is not a permutation of the installed mod ids | 2 |
| `RF-MOD-006` | Mods are enabled but the engine in use cannot apply them | 20 |
| `RF-MOD-007` | The install source is an archive or another file that is not a folder; unpack it to a folder first | 2 |

Rows for section 6.2 (job kind `none`, no events):

| Command | Purpose | Result in `--json` mode |
| --- | --- | --- |
| `reforgeon mod list <GameId>` | List the game's mods with status, enabled flag, order and the conflicts between enabled mods | `{ game_id, mods, conflicts, ignored, mod_set_sha256 }` |
| `reforgeon mod show <GameId> <mod-id>` | Show one mod with its files and patches | The mod object |
| `reforgeon mod install <GameId> <folder>` | Validate a user-supplied folder and store a copy, disabled | The mod object |
| `reforgeon mod enable <GameId> <mod-id>` | Enable a mod for the game | The mod object |
| `reforgeon mod disable <GameId> <mod-id>` | Disable a mod for the game | The mod object |
| `reforgeon mod order <GameId> <mod-id>...` | Set the full order (later mods win a conflict) | `{ game_id, order }` |
| `reforgeon mod remove <GameId> <mod-id> --yes` | Delete a stored mod and its record | `{ game_id, removed }` |

No new flag is added (`--yes` exists); `RF-MOD-*` joins the `Typical error codes` column of exit codes 1, 2 and 20 in section 6.3. Layout line for section 11.2: `games/<GameId>/mods/index.json   mod records of the game (schema_version)` and `games/<GameId>/mods/<mod-id>/   one installed mod`. Schema rows for section 10.2: `mods/index.json`, current `schema_version` 1; `mod.toml`, `schema_version` 1 (input format, never rewritten by the application).

The caps below are proposed values for SDD-040 section 8.3 (which says "per-file and total size caps" without values): see `limits.rs` in section 7.

### 6.2 `mod.toml` and the stored index

SDD-040 section 8.3 names `kind` in `data-replace` and `memory-patch`; `FR-MOD-001` says the manifest declares replacement files and memory patches (both). The PRD wins: there is no `kind` field, each file has a `role`, so one mod can carry both, and a derived `kinds` is shown in listings. The orchestrator reconciles SDD-040.

Manifest (`mod.toml`, schema 1, unknown keys refused):

| Key | Type | Rule |
| --- | --- | --- |
| `schema_version` | integer | 1; a newer value is `RF-MOD-001` with a version hint |
| `id` | string | `^[a-z0-9][a-z0-9._-]{0,63}$`, no `..`, no trailing `.`, not a Windows device name of the core table (6.3), 1 to 64 bytes |
| `name` | string | 1 to 100 characters, text-field rule of `EPIC-011` (no control, line break or bidirectional character) |
| `version` | string | `MAJOR.MINOR.PATCH` decimal numbers, optionally `-` and an alphanumeric pre-release up to 32 characters; informational |
| `target_game` | string | A `GameId`; must equal the game being installed into, else `RF-MOD-004` |
| `disc_version` | string, optional | When present it must equal the game's `identity.json` `disc_version` at install and at enable (both absent counts as equal) |
| `credits` | string | 0 to 200 characters, text-field rule |
| `licence` | string | 1 to 100 characters, text-field rule; recorded, never interpreted |
| `files` | array of tables | 1 to 256 entries |
| `files[].role` | string | `replace` or `patch` |
| `files[].path` | string | For `replace`: the virtual disc path the file overlays. For `patch`: a patch file name under the `EPIC-011` name rule. See 6.3 |
| `files[].source` | string | Path of the file inside the mod folder, relative, `/` separated, at most 8 components, each `^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$` with no trailing `.`, no device name of the core table and no extension of the forbidden list (6.3), at most 200 bytes in total; two sources equal under ASCII case-fold are refused |
| `files[].sha256` | string, optional | 64 lowercase hex; when present it must match the file, else `RF-MOD-001` |

Stored form: `games/<GameId>/mods/<mod-id>/` holds `mod.toml` and the sources exactly as installed. `games/<GameId>/mods/index.json` (schema 1, at most 1 MiB, 64 records; read by every operation through `read_versioned_readonly(path, policy, MAX_MOD_INDEX_BYTES)`, which never writes and never leaves a migration `.bak`; written with `write_versioned` only by a mutation that holds the game lock) holds, in order: `mod_id`, `name`, `version`, `enabled`, `installed_at`, `disc_version`, `manifest_sha256`, `total_bytes`, and per file `role`, `path`, `source`, `size_bytes`, `sha256`. Every record is revalidated on load with the same functions, so a tampered index is `RF-LIB-003`.

### 6.3 Rules

- Device-name table: core holds exactly one `pub(crate)` copy of the Windows device-name table, the one `EPIC-011` adds beside `reforgeon_core::user_path::screen` (`CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `CLOCK$`, and `COM` or `LPT` followed by `0` to `9`, `¹`, `²` or `³`, compared case-insensitively on the part before the first dot, as in EPIC-010 D-23). This epic uses that table for the mod id, every virtual-path component and every source component, and adds no copy of its own.
- Virtual disc path (`replace` role): `/`-separated, 1 to 8 components, at most 256 bytes, each component `^[A-Za-z0-9_][A-Za-z0-9._-]{0,63}$` (disc names are plain ASCII; space and every other character are refused), no `.` or `..` component, no component ending in `.`, no component that the device-name table matches, no `:` anywhere, no leading or trailing `/`, no backslash. Two virtual paths equal when case is ignored collide, inside one mod (`RF-MOD-001`) and between enabled mods (a conflict, 6.4).
- Source path (every component, directories included): the source-component pattern of 6.2, no component ending in `.` (Windows strips a trailing dot, so `a.` and `a` would name one file), no component that the device-name table matches, and no component with an extension of the forbidden list below; two sources equal under ASCII case-fold are refused, in the manifest and in the walk, because the stored copy may sit on a case-insensitive file system. Each is `RF-MOD-001`.
- Boot executable and code: a `replace` path equal (case-insensitive) to the boot program named in the game's `identity.json` is refused. Forbidden extensions, compared case-insensitively on the last extension of every virtual-path component and every source component: `elf`, `irx`, `prx`, `exe`, `dll`, `so`, `dylib`, `sys`, `drv`, `ocx`, `cpl`, `com`, `scr`, `pif`, `msi`, `msc`, `bat`, `cmd`, `ps1`, `psm1`, `sh`, `command`, `py`, `pyc`, `pyw`, `js`, `jse`, `vbs`, `vbe`, `wsf`, `hta`, `lua`, `jar`, `wasm`, `appimage`, `lnk`, `url`, `reg`. A source file whose first bytes are the ELF magic (`7F 45 4C 46`), `MZ`, `#!`, a Mach-O magic (`FE ED FA CE`, `FE ED FA CF`, `CE FA ED FE`, `CF FA ED FE`, `CA FE BA BF`), the Java class or Mach-O universal magic (`CA FE BA BE`), WebAssembly (`00 61 73 6D`), Lua bytecode (`1B 4C 75 61`), a Windows shortcut (`4C 00 00 00 01 14 02 00`), Dalvik (`64 65 78 0A`) or a ZIP container (`50 4B 03 04`, which covers `jar`, `apk` and archives) is refused whatever its name (`FR-MOD-005`). Patch files are text and are refused by the same magic test.
- Source walk: the folder is read with `symlink_metadata` at every step (never followed); a link, a reparse point (`file_attributes() & 0x400` on Windows), a special file, an entry whose name fails the source-path rule above, a depth above 8, a name containing `:` and a file not listed in `files` are `RF-MOD-001`. Every file, `mod.toml` included, is opened through `open_regular(path, cap)` of EPIC-010 D-24 (pre-check, open without following a reparse point, re-check of the opened handle, reads through `take(cap + 1)`); `mod.toml` is a regular file of at most 262 144 bytes. Unlisted files are refused because hidden content is the thing a data-only rule must prevent.
- Limits: 256 files per mod, 64 MiB per file (`replace`; patch files use the `EPIC-011` caps), 256 MiB per mod, 64 mods per game, 1 GiB stored per game, 262 144 bytes for `mod.toml`, 1 MiB for `index.json`. There is no cap across games: the total is bounded only by the number of games times 1 GiB and by the free space of the disk (residual, section 16).
- User-supplied folder path: the single core function `reforgeon_core::user_path::screen`, which `EPIC-011` implements once for itself, `EPIC-010` and this epic (raw NT check first, `std::path::absolute`, the shape rule with a `Disk` or `VerbatimDisk` prefix, no `?` or `*`, `:` refused in any component, device names of the core table refused in the last component), then the absolute path only. No second screening is written here. A refusal is `RF-IO-004`. Mapped network drives and Unix mounts remain a documented residual. A source that is a regular file is `RF-MOD-007`.
- Install order of operations (confinement and hostile sources): screen the path; `symlink_metadata` the folder (a link is refused); walk and validate the source (read-only pass, caps, names, hashes); take the per-game lock with zero wait (`RF-LIB-006`) and re-check that the game exists and that the id is free (index and directory, case-insensitive, stale `.installing-` entries included); copy each file into `games/<GameId>/mods/.installing-<ulid>/` through a streaming bounded copy that opens each source through `open_regular` (D-24 of EPIC-010), hashes while writing and re-opens nothing by path twice; re-validate the staged tree (the copy, not the source, is what is trusted, because the source can change after the first walk); write the final `index.json` atomically only after renaming the staging directory to `<mod-id>/`; on any failure remove the staging directory with the guarded remove (6.3 below) and leave the index untouched.
- Guarded removal (`remove.rs`): used for failed installs, stale staging and `remove`. It never follows a link, lists each directory with `symlink_metadata`, unlinks files and links (a link itself, never its target), descends only into real directories up to depth 8, stops with `RF-IO-007` on anything unexpected, and removes the directory last. It requires the game lock to be held. Removal order for `remove`: index first, then the directory; a failure in between leaves an unregistered directory that `list` shows under `ignored` and that blocks the id until the user deletes it.
- Status: `incompatible` when `target_game` or `disc_version` differs from the game; `changed` when the size or SHA-256 of `mod.toml` or of any file differs from the record, or when a stored file is no longer a regular file (a link, a reparse point or a special file planted in the store); `missing` when a file or the mod folder is absent; otherwise `ok`. Every re-hash of a stored file (status, `list`, `show`, enable and the run job) opens it through `open_regular(path, recorded size)` (EPIC-010 D-24) with the handle re-check, so a planted link or a grown file is never followed or read past its recorded size. Only an `ok` mod can be enabled (`RF-MOD-004`) and only an `ok` enabled mod enters the active set.
- Conflicts: two enabled `ok` mods with `replace` entries of the same virtual path (case ignored), or two `patch` entries of the same name. The conflict is listed (`{ path, winner, losers }`) and is always resolved by order: the later mod in the order wins. The default order is installation order; `reforgeon mod order` sets it. A conflict never blocks enabling.
- Active set: the enabled `ok` mods in order, each overlay as the virtual path, the absolute stored file path inside the data directory, its size and SHA-256, and each patch file likewise; `mod_set_sha256` is the SHA-256 of the text `reforgeon-mod-set-v1`, a line feed, and for each entry in order `<role>`, NUL, `<mod-id>`, NUL, `<path>`, NUL, `<sha256>` and a line feed. An empty set has no hash and passes nothing.
- Mutations (`install`, `enable`, `disable`, `order`, `remove`) take the game lock with zero wait and fail with `RF-LIB-006` while a job holds it, so the set cannot change under a running game. Reads (`list`, `show`, status) take no lock, read `index.json` only through `read_versioned_readonly(path, policy, MAX_MOD_INDEX_BYTES)` and never write; `write_versioned` is called only by a mutation that holds the lock; every write is atomic.
- Run integration: under the game lock the run job already holds, it computes the active set, re-hashes every file of every enabled mod (a mismatch is `RF-MOD-004` and the run does not start), writes the set file to the run scratch directory, and passes its path to the engine only when the set is not empty. If the engine reports `supports_mod_set() == false` and the set is not empty, the run is refused with `RF-MOD-006`. Residual: a file changed between the re-hash and the engine's read; the mods directory is inside the private data directory, and the engine contract (B-2) shall stage or re-verify by hash.
- Set file (`mod-set.json`, schema 1, derived, never an input): `{ schema_version, mod_set_sha256, overlays: [{ mod_id, path, file, size_bytes, sha256 }], patches: [{ mod_id, name, file, size_bytes, sha256 }] }`, with `file` an absolute path inside the data directory. The engine flag proposed is `--mod-set <file>` (B-2).

### 6.4 Modules and data flow

`reforgeon-core::mods` keeps pure functions (rules, manifest parsing, code-file test, set hashing, status and conflict computation) apart from file operations (`source`, `install`, `remove`, `index`), so the rules are tested without a file system. `ModsApi<'a>` borrows the `Core` services (layout, library, settings, lock manager) and is created by `Core::mods()` in `core_mods.rs`, as `Core::patches()` is.

Data flow of `install`: screen path, walk and validate the source, lock, stage and verify, rename, write the index, re-read and return the mod object. `enabled set` for the run: read index, recompute status, compute the set, hash. The engine receives a path, never mod content.

### 6.5 Divergences between sources, and which wins

| Topic | Sources | Decision |
| --- | --- | --- |
| Manifest `kind` | `SDD-040` 8.3: `kind` is `data-replace` or `memory-patch`; `FR-MOD-001`: both in one manifest | The PRD wins; per-file `role`, no `kind` (6.2). Former Q-1, accepted |
| Error code | `SDD-040` section 11: `RF-LIB-010` for a rejected patch or mod; SDD-000 8.1 has no such code and wins | New area `MOD`; `RF-LIB-010` stays unregistered |
| Archives | `FR-MOD-001`, `FR-MOD-004`, `FR-MOD-008` say folder or archive | Folder only; archive refused with `RF-MOD-007` (B-1) |
| Where enablement and order live | `FR-MOD-006` says per game; `settings.toml` rejects unknown keys | In `mods/index.json`, like `EPIC-011`; no settings key |
| Crates and release | The summary roadmap row lists core, engine and cli, `v0.6.0` | Unchanged; the engine part is a contract addition and the fake launcher |
| Engine mechanism | `SDD-040` O-6 | Not decided here (B-2); the set file is mechanism-neutral |
| Fixture marker | `FR-CHEAT-009` style synthetic marker | Fixture mod ids start with `synthetic-`; fixtures exist only in test code |

## 7. Public contracts

All in `reforgeon-core`, module `mods`, re-exported from the crate root unless noted.

| Item | Shape | Notes |
| --- | --- | --- |
| `Core::mods` | `fn mods(&self) -> ModsApi<'_>` | In `core_mods.rs` |
| `ModsApi::list` | `fn list(&self, id: &GameId) -> Result<ModListing, CoreError>` | `RF-LIB-001` for an unknown game |
| `ModsApi::show` | `fn show(&self, id: &GameId, mod_id: &str) -> Result<ModView, CoreError>` | `RF-MOD-002` |
| `ModsApi::install` | `fn install(&self, id: &GameId, folder: &Path) -> Result<ModView, CoreError>` | Disabled; `RF-MOD-001`, `-003`, `-004`, `-007`, `RF-IO-004` |
| `ModsApi::set_enabled` | `fn set_enabled(&self, id: &GameId, mod_id: &str, enabled: bool) -> Result<ModView, CoreError>` | `RF-MOD-004` when enabling a mod that is not `ok` |
| `ModsApi::set_order` | `fn set_order(&self, id: &GameId, order: &[String]) -> Result<Vec<String>, CoreError>` | `RF-MOD-005` unless a permutation |
| `ModsApi::remove` | `fn remove(&self, id: &GameId, mod_id: &str) -> Result<(), CoreError>` | The CLI requires `--yes` |
| `ModsApi::active_set` | `fn active_set(&self, id: &GameId) -> Result<ActiveModSet, CoreError>` | The engine contract of B-2 |
| `validate_mod_id` | `fn validate_mod_id(id: &str) -> Result<(), ModRejection>` | Pure |
| `validate_virtual_path` | `fn validate_virtual_path(path: &str) -> Result<(), ModRejection>` | Pure |
| `reject_code_file` | `fn reject_code_file(name: &str, head: &[u8]) -> Result<(), ModRejection>` | Pure; extension and magic test |
| `ModManifest` | `{ schema_version, id, name, version, target_game, disc_version, credits, licence, files: Vec<ManifestFile> }` | `Deserialize`, `deny_unknown_fields`; `parse_manifest(bytes: &[u8]) -> Result<ModManifest, ModRejection>` |
| `ModRejection` | `{ item: Option<String>, reason: ModRejectReason }`, `Display` without file content | `reason` is a closed enum |
| `ModView` | `{ id, name, version, status: ModStatus, enabled, order, kinds, files: Vec<ModFileView>, total_bytes, installed_at, credits, licence }` | `Serialize`; no host path |
| `ModStatus` | `Ok`, `Incompatible`, `Changed`, `Missing`; text `ok`, `incompatible`, `changed`, `missing` | |
| `ModListing` | `{ game_id, mods: Vec<ModView>, conflicts: Vec<ModConflict>, ignored: u32, mod_set_sha256: Option<String> }` | |
| `ModConflict` | `{ path: String, winner: String, losers: Vec<String> }` | Overlays and patch names |
| `ActiveModSet` | `{ overlays: Vec<ActiveFile>, patches: Vec<ActiveFile>, sha256: Option<String> }` with `ActiveFile { mod_id, path, file: PathBuf, size_bytes, sha256 }` | Absolute paths inside the data directory; a snapshot, revalidated by the run job |
| `ModSetFile` | the `mod-set.json` shape of 6.3, written by `write_mod_set(&ActiveModSet, dir: &Path) -> Result<PathBuf, CoreError>` | Not re-exported at the crate root |
| `Limits` | `MAX_MOD_FILES` 256, `MAX_MOD_FILE_BYTES` 67 108 864, `MAX_MOD_BYTES` 268 435 456, `MAX_MODS_PER_GAME` 64, `MAX_MODS_STORED_BYTES` 1 073 741 824, `MAX_MANIFEST_BYTES` 262 144, `MAX_MOD_INDEX_BYTES` 1 048 576, `MAX_SOURCE_DEPTH` 8 | `pub const` |
| Error codes | `ErrorCode::MOD_REJECTED`, `MOD_NOT_FOUND`, `MOD_CONFLICT_EXISTS`, `MOD_NOT_USABLE`, `MOD_BAD_ORDER`, `MOD_ENGINE_UNSUPPORTED`, `MOD_NOT_A_FOLDER` | Registered per 6.1 |
| In `reforgeon-engine` | `Engine::supports_mod_set(&self) -> bool` (provided method, default `false`); `RunRequest.mod_set: Option<PathBuf>` (default `None` in every existing constructor) | A defaulted addition: no existing implementor changes |

In `reforgeon-cli` the public surface is unchanged; the `Backend` trait gains the methods of `TASK-243`.

## 8. Tasks

Task rules: one objective, one independent commit, tests with or before the code, an exact verification command and an expected result. Commit message: Conventional Commits with the trailer `Refs: EPIC-012 TASK-NNN`. Test-first: the failing test is written and seen failing before the code in the same commit.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-230` | Register the seven `RF-MOD-*` codes in one commit: constants, registry rows with the exits of 6.1, the seven SDD-000 section 8.1 rows as a `MOD` block, the `MOD` area, and the expected count (count at the branch point plus 7) in the registry test; the test is changed first and seen failing against the unchanged SDD-000 and table | `crates/reforgeon-core/src/error.rs`, `crates/reforgeon-core/src/table.rs`, `docs/sdds/000-shared-definitions.md` (those lines only) | `cargo test -p reforgeon-core error_table_matches_sdd_registry` | Pass; the test is recorded failing before the change; the code order of the SDD and the table match |
| `TASK-231` | Add the limits (`limits.rs`) and the pure rules (`rules.rs`): `validate_mod_id`, `validate_virtual_path`, the source-path rule (6.3), the version rule, the trailing-dot rule, the case-fold collision helper; device names through the one core table of `EPIC-011` (no copy here) | `crates/reforgeon-core/src/mods/mod.rs`, `limits.rs`, `rules.rs`, `crates/reforgeon-core/src/lib.rs` | `cargo test -p reforgeon-core mods::rules` | Pass; corpus, for ids, virtual paths and source paths alike: empty, 64 and 65 byte ids, upper case, `..`, `a/../b`, a leading or trailing `/`, a backslash, `C:x`, `x:s`, `CON`, `con.txt`, `CLOCK$`, `COM0`, `LPT0`, `COM¹`, `lpt³.bin`, `conin$`, a trailing dot (`a.`, `dir./x`), 8 and 9 components, 256 and 257 bytes, a space, a Unicode letter, two paths equal under case-fold; a source component with each forbidden extension in mixed case (`x.LNK`, `dir.lua/x`); a property test: no accepted path contains a separator other than `/`, a colon, `..`, a trailing dot or a device-name component; a test that `rules.rs` holds no device-name list of its own |
| `TASK-232` | Add `ModManifest` and `parse_manifest`: bounded input (the caller passes at most `MAX_MANIFEST_BYTES`), `toml` with unknown keys refused, schema version rule, field rules of 6.2, text-field rule for name, credits and licence (`validate_patch_text` of `EPIC-011`), `files` caps, duplicate virtual path or source inside the manifest refused | `crates/reforgeon-core/src/mods/manifest.rs` | `cargo test -p reforgeon-core mods::manifest` | Pass; a valid fixture parses to the expected fields; unknown key, `schema_version` 2, 257 files, a duplicate path, a duplicate source, a `role` of `exec`, a name with U+202E, a missing `files` and invalid TOML are each `ModRejection` with the item named and no file content in the `Display` |
| `TASK-233` | Add `reject_code_file` (extension list and magic bytes of 6.3) and the boot-executable check helper; add `sha2` (`=0.11.2`, `default-features = false`) only if absent | `crates/reforgeon-core/src/mods/code_files.rs`, `crates/reforgeon-core/Cargo.toml` | `cargo test -p reforgeon-core mods::code_files` | Pass; each listed extension in any case is refused; a file named `data.bin` starting with `7F 45 4C 46`, `MZ`, `#!`, each Mach-O magic (including `CA FE BA BF`), `CA FE BA BE`, `00 61 73 6D`, `1B 4C 75 61`, `4C 00 00 00 01 14 02 00`, `64 65 78 0A` and `50 4B 03 04` is refused; a file shorter than a magic is tested on its available bytes without a panic; a data file starting with other bytes passes; a file named like the boot program is refused; `Cargo.lock` change listed if `sha2` was added |
| `TASK-234` | Add the source reader and validator: screen the user path (`reforgeon_core::user_path::screen`), `symlink_metadata` walk (links, reparse points, special files, bad names under the source-path rule including trailing dots, device names and forbidden extensions, case-fold duplicates, depth, `:` names, unlisted files refused), `mod.toml` and every listed file opened through `open_regular` (EPIC-010 D-24) and read with `take(cap + 1)`, declared hashes compared, patch files validated with `validate_patch_bytes`, code files refused; returns a `ValidatedSource` plan; read-only | `crates/reforgeon-core/src/mods/source.rs` | `cargo test -p reforgeon-core mods::source` | Pass; a valid fixture folder validates; each hostile case of section 10 is refused with the item named; a file that grows while read is cut at the cap and refused; a patch with one invalid line is rejected with file and line; the folder is unchanged afterwards (hash of the tree); the Windows screening corpus of EPIC-010 D-23 is refused by `user_path::screen` with `RF-IO-004` before any open (`#[cfg(windows)]`) |
| `TASK-235` | Add `install`: lock with zero wait, game and id checks (index and directory, case-insensitive, stale staging), staged streaming copy with hashing, re-validation of the staged tree, atomic directory rename, index write, guarded cleanup on failure; add the guarded remove (`remove.rs`) it uses; a source that is a regular file is `RF-MOD-007` | `crates/reforgeon-core/src/mods/install.rs`, `remove.rs`, `crates/reforgeon-core/src/mods/index.rs` (minimal write path used here; completed in `TASK-236`) | `cargo test -p reforgeon-core mods::install` | Pass; the installed tree equals the source file by file; the mod is disabled; a failure injected after two files leaves no staging directory and an unchanged index; a source file swapped for different bytes between walk and copy is caught by the staged re-validation; two installs of one id from two threads: one `RF-MOD-003` or `RF-LIB-006`, no half state; a zip file as the source is `RF-MOD-007`; refused with `RF-LIB-006` while the game lock is held |
| `TASK-236` | Complete the `index.json` model: schema 1, every read through `read_versioned_readonly(path, policy, MAX_MOD_INDEX_BYTES)` (the `cap` parameter of EPIC-010; one bounded read, a link, a special file or an over-cap file refused), `write_versioned` only from the mutations under the game lock, at most 64 records, every record revalidated on load with the rule functions, an unknown newer version refused, `ignored` count of unregistered entries | `crates/reforgeon-core/src/mods/index.rs` | `cargo test -p reforgeon-core mods::index` | Pass; round trip; a tampered index (a `../x` id, an upper-case id, a trailing-dot id, a device-name id, a 65th record, a bad hash length, a file path with a colon, a newer version, a file of 1 048 577 bytes, a link in place of the file) is `RF-LIB-003` and nothing else is read; `list` and `show` over an older-schema index write nothing (no migration `.bak`, file unchanged); the migration backup rule of `write_versioned` does not leave a `.bak` beside an installed mod folder |
| `TASK-237` | Add `list`, `show`, status computation and conflict computation (6.3): re-hash, identity comparison, directory scan for unregistered entries counted in `ignored` and never named when invalid | `crates/reforgeon-core/src/mods/status.rs` | `cargo test -p reforgeon-core mods::status` | Pass; a tampered file is `changed`, a stored file replaced by a link or (on Unix) a FIFO is `changed` and never followed or opened as a FIFO, a stored file grown past its record is `changed` after reading at most the recorded size plus one byte, a deleted one `missing`, another `disc_version` or `target_game` `incompatible`; two enabled mods replacing one path produce one conflict naming the later mod as winner; the same path in different case is the same conflict; listing takes no lock and never writes |
| `TASK-238` | Add `set_enabled`, `set_order` and `remove`: lock, atomicity, `RF-MOD-004` for a non-`ok` mod, `RF-MOD-005` unless the order is a permutation (duplicates, unknown ids and a missing id are refused), remove writes the index first and the directory second through the guarded remove | `crates/reforgeon-core/src/mods/set.rs`, `remove.rs`, `index.rs` | `cargo test -p reforgeon-core mods::set` | Pass; enabling survives a reopen of the core; ordering changes the winner of a conflict; a failure between the two steps of `remove` leaves an unregistered directory counted in `ignored` and blocking the id; removing never follows a link planted inside the mod folder (the link target stays) |
| `TASK-239` | Add `active_set`, `mod_set_sha256` and `write_mod_set` (the set file of 6.3, written into a given directory with `write_atomic`) | `crates/reforgeon-core/src/mods/set.rs` | `cargo test -p reforgeon-core mods::set_hash` | Pass; the hash is independent of timestamps and of disabled mods, changes with order, content or enable state, and an empty set has no hash and writes no file; the written file parses and carries only absolute paths inside the data directory |
| `TASK-240` | Wire `Core::mods()` and the re-exports; test the interplay: `library remove` keeps mods, `remove --everything` deletes them, a game removed from the library cannot receive a mod, reports and the diagnostic bundle contain no mod id, name, hash or count | `crates/reforgeon-core/src/core_mods.rs`, `crates/reforgeon-core/src/lib.rs`, `crates/reforgeon-core/tests/mods_core.rs` | `cargo test -p reforgeon-core --test mods_core` | Pass; a scan of the report JSON and Markdown and of the bundle `summary.json` for the fixture mod ids, names and hashes finds nothing |
| `TASK-241` | Add the engine contract: `Engine::supports_mod_set` (provided, default false), `RunRequest.mod_set: Option<PathBuf>`, the fake launcher and fake engine accepting `--mod-set <file>` and recording it, `ensure_under_data_dir` on the path; the real launchers do not pass the flag (B-2) | `crates/reforgeon-engine/src/contract.rs`, `types.rs`, `launcher.rs`, the fake-engine source, `crates/reforgeon-engine/tests/` | `cargo test -p reforgeon-engine --features test-support --test launcher --test run` | Pass; with `mod_set: None` the fake and the script launcher produce the same arguments as before this task (an equality test over the existing cases); with `Some` the fake receives the flag; a path outside the data directory is refused; no existing implementor or constructor needed a change beyond the new field default |
| `TASK-242` | Integrate the run job (`run.rs`): under the game lock compute the active set, re-hash every enabled file through `open_regular` (`RF-MOD-004` on a mismatch, a link or a non-regular file, before the engine starts), write the set file in the run scratch directory, pass it when the set is not empty, `RF-MOD-006` when the engine cannot apply it; nothing when no mod is enabled | `crates/reforgeon-core/src/run.rs`, `crates/reforgeon-core/tests/mods_run.rs` | `cargo test -p reforgeon-core --test mods_run --test run_job` | Pass with the fake engine: two enabled mods give a set file with overlays in order and the conflict winner last; all mods disabled gives a command line identical to a game that never had mods (`FR-MOD-007`); the hash of the image is unchanged after a run (`FR-MOD-002`); a file edited after enabling stops the run with `RF-MOD-004` and the engine is never started; an engine without support gives `RF-MOD-006`; the existing `run_job` tests pass unchanged |
| `TASK-243` | Extend the CLI `Backend` trait and `CoreBackend` with the mod operations returning JSON values, mapping core errors to codes, hints and exit codes (hints for `RF-MOD-007`: unpack to a folder; `RF-MOD-006`: the engine in use cannot apply mods) | `crates/reforgeon-cli/src/backend.rs`, `crates/reforgeon-cli/src/core_backend.rs` | `cargo test -p reforgeon-cli backend` | Pass; the fake backend and the core backend compile against the trait; each `RF-MOD-*` maps to the exit of 6.1 |
| `TASK-244` | Add the `mod` command group to the command table, the handlers in `handlers/mod_cmd.rs` and the dispatch; human text passes through `human::sanitize`; `mod order` takes the ids as positional arguments; `mod remove` needs `--yes` | `crates/reforgeon-cli/src/commands.rs`, `crates/reforgeon-cli/src/handlers/mod.rs`, `crates/reforgeon-cli/src/handlers/mod_cmd.rs`, `crates/reforgeon-cli/src/app/mod.rs`, `crates/reforgeon-cli/src/app/tests.rs` | `cargo test -p reforgeon-cli commands` and `cargo test -p reforgeon-cli handlers::mod_cmd` | Pass; the command-list tests include the seven commands; `mod remove` without `--yes` is a usage error; the JSON shapes match section 6.1; the `mod` word does not clash with the `mods` library field |
| `TASK-245` | Add golden and matrix tests: human and JSON goldens for `mod list`, `install`, `enable`, `order`, exit-code rows for each `RF-MOD-*`, a privacy scan of outputs and stderr for host paths | `crates/reforgeon-cli/tests/` (new `mod_cmd.rs`, new golden files) | `cargo test -p reforgeon-cli --test mod_cmd` and `cargo test -p reforgeon-cli --test matrix` | Pass; `reforgeon mod install <GameId> <zip file>` exits 2 with `RF-MOD-007`; installing a fixture folder, enabling two conflicting mods and ordering them shows the conflict resolved in `mod list`; no output contains a host path outside the data directory |
| `TASK-246` | Add the hostile corpus over the whole API: every case of section 10 (traversal, absolute and drive-letter paths, device names, alternate data streams, case collisions, links and reparse points inside and as the folder, special files, over-cap files made sparse, a manifest of 262 145 bytes, duplicate keys, an ELF renamed `.bin`, an unlisted file, a patch with a bad line, a tampered index, an interrupted install, concurrent installs; Windows names: a trailing dot in a source and in a virtual component, `CLOCK$`, `COM0`, `LPT0`, `COM¹`, `LPT²`, `CONIN$` as source components with and without extension, every forbidden extension as a source component, two sources equal under case-fold, each new magic of 6.3 under a `.bin` name; a stored file swapped for a link after install, read by `list` and by the run) and the Windows screening corpus of EPIC-010 D-23 as the install source, through `user_path::screen` | `crates/reforgeon-core/tests/mods_hostile.rs` | `cargo test -p reforgeon-core --test mods_hostile` | Pass; every case is refused with its documented code, no byte is written outside `games/<GameId>/mods/`, the source folder is unchanged, no temporary entry remains; Unix-only link cases are compiled on Unix and the hand-off says what Windows did not exercise |
| `TASK-247` | Freeze the contract: document every public item, add a test that uses only the items of section 7, check that no `unsafe`, process-spawning or network code is present in `mods/`, and run the end-to-end CLI test with the fake engine (install, enable, order, build, run, disable, run) | `crates/reforgeon-core/src/mods/mod.rs`, `crates/reforgeon-core/tests/mods_contract.rs`, `crates/reforgeon-cli/tests/mod_cmd.rs` | `cargo test -p reforgeon-core --test mods_contract` and `cargo doc -p reforgeon-core --no-deps` and `cargo test -p reforgeon-cli --test mod_cmd -- end_to_end` | Pass; no documentation warning; `rg -n -e unsafe -e Command::new -e TcpStream crates/reforgeon-core/src/mods` finds nothing; the end-to-end run shows the overlay in the first run and none in the second |
| `TASK-248` | Reserved, `BLOCKED` (B-2): switch the real launchers to pass `--mod-set` and `Engine::supports_mod_set` to true, against the pinned fork once it implements the option | not started | not started | Needs the `EPIC-016` pin and a fork task |
| `TASK-249` | Reserved, `BLOCKED` (B-1): archive install through a reader that feeds the validator of `TASK-234` | not started | not started | Needs a maintainer decision on an archive crate |

## 9. Test strategy

- Unit tests per module as in the task table, written first. Pure rule functions are tested without a file system.
- Property tests (`proptest`, already a dev-dependency): accepted ids and virtual paths never contain a separator other than `/`, a colon, `..` or a device name; the validators never panic and never accept an over-cap input; `mod_set_sha256` is independent of timestamps and changes with any change of the ordered enabled content.
- Integration tests build a data directory in a temporary directory with the existing test support, add a synthetic game, and write fixture mod folders from test code (files of repeated synthetic bytes, ids with the prefix `synthetic-`). No retail data, no real mod content, nothing committed. Large-file cases use sparse files where the platform allows and otherwise lower the cap through a test constructor.
- Fault injection for the order of operations uses the test file-operations double of `atomic.rs` and a failing copy seam.
- The fake engine records the `--mod-set` argument and the set file it was given; no real engine and no socket are used.
- Golden tests in the CLI crate for human and JSON output.
- Not covered, by design: the real engine (B-2), archives (B-1), plugins (B-3), the existence of the overlay target on the disc (B-4), the GUI (B-6). Unix-only tests (symbolic links, permissions) are compiled only on Unix.

## 10. Security

| Boundary or input | Defence | Value or rule | Proving test |
| --- | --- | --- | --- |
| Mod folder (hostile) | Read-only walk with `symlink_metadata` at every step, every file opened through `open_regular` with the handle re-checked, whole-mod rejection | No link, reparse point or special file; names by rule; depth 8; every file listed; sizes capped; hashes verified | `TASK-234`, `TASK-246` |
| Manifest | Bounded open (`open_regular`, 262 144 bytes), `toml` with unknown keys refused, field rules, text-field rule | A manifest never names a path that the rules refuse | `TASK-232`, `TASK-234` |
| Paths inside a mod | Rules of 6.3 for virtual and source paths, the one core device-name table | No absolute path, drive letter, `..`, device name (including `CLOCK$`, `COM0`, `LPT0` and the superscript forms), trailing dot, `:`, backslash, forbidden extension in a source component; case-fold collisions refused for virtual paths and sources | `TASK-231`, `TASK-246` |
| Executable content | Extension list on virtual and source components, magic-byte test, boot executable refusal | `FR-MOD-005`; patch and data files are never interpreted | `TASK-233`, `TASK-246` |
| User-supplied folder path | The single core function `reforgeon_core::user_path::screen` (EPIC-011, with the EPIC-010 D-23 reinforcements), then the absolute path only | Network and device access that `--offline` would not stop is refused; mapped drives and Unix mounts are a documented residual | `TASK-234`, `TASK-246` |
| Source changes during install (time of check, time of use) | The staged copy is re-validated; the copy, not the source, is trusted | A swapped source is caught by the hash | `TASK-235` |
| Confinement | Every write is under `games/<GameId>/mods/`; the final directory appears by one rename; links are never followed for writes or deletes | `RF-IO-004` when a path leaves the tree | `TASK-235`, `TASK-246` |
| `index.json` and `mod.toml` in the store | Untrusted on load: `read_versioned_readonly` with `MAX_MOD_INDEX_BYTES` (one bounded read, never a write) for reads, `write_versioned` only under the lock; stored files re-hashed through `open_regular`; records revalidated | 1 MiB, 64 records; schema rules of SDD-000 section 10 | `TASK-236`, `TASK-237` |
| Disk and memory | Per-game and per-mod limits; streaming copy with a fixed buffer | 256 files, 64 MiB per file, 256 MiB per mod, 64 mods, 1 GiB per game; no cap across games (residual, section 16) | `TASK-235`, `TASK-246` |
| What the engine receives | A set file of absolute paths inside the data directory and hashes, never content; re-hashed under the game lock before launch; passed to the engine only when non-empty | A tampered stored file stops the run (`RF-MOD-004`) | `TASK-242` |
| Code execution | None. No mod file is executed, loaded or interpreted by the core; the manifest is the only thing parsed | `rg` check of `mods/` for process and library loading | `TASK-247` |
| Terminal and logs | User text (id, name, credits, licence) sanitised before display and refused when it holds control or bidirectional characters; error details name a validated item and never content | `human::sanitize`; text-field rule | `TASK-232`, `TASK-245` |
| Reports and bundles | Mods are excluded by the allow-list: no id, name, hash, count or content | The report builder and the bundle are not changed | `TASK-240` |
| Network | None in this epic; install reads a local folder only | No network crate, no socket | `TASK-247` |
| Concurrency | Zero-wait game lock for every mutation; atomic writes; a run holds the lock while it computes the set | A mutation during a run fails with `RF-LIB-006` | `TASK-235`, `TASK-238`, `TASK-242` |

## 11. Performance

No wall-clock budget at this stage: every operation is bounded by the caps of section 6.3 (at most 256 MiB per mod). Memory: files are copied and hashed through a fixed 64 KiB buffer; `mod.toml` and `index.json` are read whole but are capped at 256 KiB and 1 MiB. Listing re-hashes one file at a time. A test uses cap-sized sparse inputs to show termination and bounded memory (a counting reader), and asserts no time. The measurement command, if a budget is later wanted, is `cargo test -p reforgeon-core --release mods::source`.

## 12. Cross-platform

Path handling follows `EPIC-011`: the Windows steps of `reforgeon_core::user_path::screen` are `#[cfg(windows)]`; the trailing-dot, device-name and extension rules of 6.3 apply on every platform, so a mod accepted on Unix stays valid when the data directory moves to Windows; on Unix a name with backslashes is an ordinary file name but the rules of 6.3 still refuse it inside a mod. Case-insensitivity is applied on every platform (the case-fold of `EPIC-010` is not assumed; this epic uses `char::to_lowercase` over ASCII-only names, which the rules guarantee) so a data directory moved between systems gives the same result. Reparse points are checked on Windows with the standard `file_attributes()`; a junction is treated as a link. Unix-only tests (symbolic links, FIFO) are compiled only there; Windows link cases are not created and the hand-off says so. The acceptance evidence comes from the platform the senior runs; no platform is claimed as supported without a real run.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0, no output |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0, no failed or ignored test added by this epic |
| AC-4 | Codes registered | `cargo test -p reforgeon-core error_table_matches_sdd_registry` | Pass with the count at the branch point plus 7 |
| AC-5 | Validation rejects the hostile corpus (`FR-MOD-004`, `FR-MOD-005`) | `cargo test -p reforgeon-core --test mods_hostile` | Pass; each case with its code; nothing written outside the mod folder |
| AC-6 | Invalid patch line rejects the whole mod (`FR-MOD-003`) | `cargo test -p reforgeon-core mods::source` | Pass; file and line named |
| AC-7 | Enable, disable, order, conflicts (`FR-MOD-006`) | `cargo test -p reforgeon-core mods::set mods::status` | Pass |
| AC-8 | All mods disabled: identical engine command line (`FR-MOD-007`) | `cargo test -p reforgeon-core --test mods_run -- disabled` | Pass |
| AC-9 | Overlay mapping reaches the fake engine and the image is unchanged (`FR-MOD-002`) | `cargo test -p reforgeon-core --test mods_run -- overlay` | Pass; image SHA-256 equal before and after |
| AC-10 | Engine contract change is compatible | `cargo test -p reforgeon-engine --features test-support` | Pass; existing tests unchanged |
| AC-11 | CLI group, goldens, exit codes | `cargo test -p reforgeon-cli --test mod_cmd --test matrix` | Pass |
| AC-12 | Interplay and privacy | `cargo test -p reforgeon-core --test mods_core` | Pass |
| AC-13 | No network, process or `unsafe` code in `mods/` | `rg -n -e unsafe -e Command::new -e TcpStream -e UdpSocket crates/reforgeon-core/src/mods` | No match |
| AC-14 | Only allowed dependency change | `git diff <branch point> -- Cargo.lock crates/reforgeon-core/Cargo.toml` | At most `sha2 =0.11.2` and its lock lines |
| AC-15 | Files outside the scope untouched | `git diff --stat <branch point>` | Only the paths of section 5.3 |

## 14. Required evidence

Summaries of the commands above, test counts for `reforgeon-core`, `reforgeon-engine` and `reforgeon-cli` before and after, the dependency change (if any) with the exact version, the list of hostile-corpus cases and their codes, the equality test of the engine command lines, and the platform the evidence comes from. Evidence is metadata only: no fixture content, no host path.

## 15. Definition of done

- Every task committed separately, in order, each green on its own; `TASK-248` and `TASK-249` stay reserved and blocked.
- Every acceptance criterion run again at the final commit and passing.
- No file outside the file scope changed.
- Public contracts of section 7 exist with exactly the listed names.
- Hand-off written; no background process left running.
- Documentation and CHANGELOG entry proposed in the hand-off: the SDD-000 rows of 6.1 (sections 6.2, 10.2, 11.2), the SDD-040 reconciliation (manifest `role`, `RF-LIB-010` superseded), the outline of the modding guide and author guidelines (`FR-MOD-009`, `FR-COMM-014`) from sections 6.2 and 6.3, and the engine option request for the fork (`--mod-set`, B-2).

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The real engine cannot apply overlays the way the contract assumes (B-2) | Medium | High | The contract is mechanism-neutral and tested with the fake engine; `TASK-248` is blocked until the fork confirms; `RF-MOD-006` stops a run that would silently ignore mods |
| A hostile mod hides code in a data file the magic test does not recognise | Medium | Medium | The core never executes mod content; the extension and magic lists are data; the engine (B-2) is the only reader and runs under its own limits |
| Replacement files change game behaviour or corrupt a save | Medium | Medium | Mods are per game, disabled on install, removable, and a run with all mods disabled is identical to no-mod (`FR-MOD-007`); saves are a separate store (`EPIC-010`) |
| Install source changes during the copy | Medium | Low | The staged copy is re-validated (`TASK-235`) |
| `EPIC-011` helpers (`user_path::screen`, the core device-name table, `validate_patch_bytes`) or `EPIC-010` helpers (`open_regular`, the `cap` parameter of `read_versioned_readonly`) are not integrated when this epic starts | Medium | Medium | Dependency on both epics; if absent, stop and report rather than write a second copy |
| Stored mods fill the disk across many games (no global cap) | Low | Medium | Residual, recorded: the caps are per mod and per game (1 GiB); the total grows with the number of games. A global cap, or a free-space check before install, is a later change |
| Manifest format needs fields that the SDD did not name (credits, licence) | Low | Low | Taken from SDD-040 section 8.3; unknown keys are refused so the format cannot drift silently |
| The case rules of ASCII-only names miss a platform folding behaviour | Low | Low | Names are restricted to ASCII letters, digits and `._-`, so only ASCII folding exists |

## 17. Stop conditions

The senior stops and reports (reason, what was tried, options, recommendation) instead of improvising when:

- A premise of this epic is false (a cited file, function or contract does not match the repository, for example `EPIC-011` or `EPIC-010` helpers missing, `user_path::screen` or `open_regular` with another signature, or `read_versioned_readonly` without its `cap` parameter).
- A change outside the file scope, or a dependency outside the allow-list (an archive crate in particular), would be needed.
- A task still fails after three reasoned attempts at its cause.
- A test would have to be disabled, skipped or weakened to pass.
- Implementing a task would need the real engine, a retail disc, a network access or any game data: record it, do not guess.
- The engine contract addition would force a change in an existing implementor that is not defaulted.

## 18. Rollback

The branch is discarded before integration, or the orchestrator reverts the integrated commits in reverse order. Revert `TASK-247` to `TASK-241` before the earlier ones. The `Engine` addition is defaulted, so reverting it is safe. After release, a revert is unsafe only for data on disk: `games/<GameId>/mods/index.json` (schema 1) and installed mod folders would be left behind, ignored by older versions (they read no `mods/` content); a reinstall of this epic reads them again.

## 19. Parallelisation

`EPIC-010`, `EPIC-011` and `EPIC-019` also touch `error.rs`, `table.rs` and SDD-000 section 8.1; their registry commits must be integrated in order and the expected count re-verified after each rebase. This epic waits for `EPIC-011` (validators, `user_path::screen`, the device-name table, `sha2`) and `EPIC-010` (`open_regular`, the `cap` parameter of `read_versioned_readonly`). `EPIC-020` waits for this epic (mod set contract). The engine part touches `reforgeon-engine` only through a defaulted addition, so it can run beside engine fixes if the orchestrator integrates the `RunRequest` change first.

## 20. Hand-off for review

The reviewer receives only: this epic, its acceptance criteria, the public contracts, the diff against the branch point and the final commit identifier. The senior's hand-off lists:

- The commits, one per task, with the verification result of each.
- Each acceptance criterion as pass or fail with the command output summary.
- The dependency changes (crate, exact version, reason) and the `Cargo.lock` note.
- Deviations from the epic with the reason, and open questions.
- What was not verified (the real engine, archives, Windows link cases, platforms other than the one used).

Review severities: BLOCKER, CRITICAL, HIGH, MEDIUM, LOW, NIT, PRE-EXISTING. Approval applies to one commit.

## Open questions

None open for this plan. Resolved on 2026-11-28 by taking the recommendations (owner instruction):

| Id | Question | Resolution |
| --- | --- | --- |
| Q-1 | Does the owner accept per-file `role` instead of the SDD-040 `kind` field (6.5)? | Yes; the orchestrator reconciles SDD-040 |
| Q-2 | Which engine option name and semantics will the fork provide for overlays and mod patches (`--mod-set` is a proposal)? | Decided in `EPIC-016` or a fork task; then `TASK-248` (stays blocked, B-2) |
| Q-3 | Should installing check that a `replace` path exists on the disc (B-4) before enabling? | A follow-up after B-2 shows the engine behaviour |
| Q-4 | Is a blanket ban of the code extensions of 6.3 (`elf`, `irx` and the rest) acceptable for song or asset packs that ship code-adjacent files? | Yes for the MVP (`FR-MOD-005`); revisit with the plugin ADR |
| Q-5 | Should the streaming copy be shared with the `copy_staged` of EPIC-010 once both are integrated? | Yes; the orchestrator dedups after both land |
