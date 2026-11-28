# EPIC-010: Saves

## Summary

- Library and command-line parts only. The GUI screens for saves are out of scope and wait for the GUI design gate (`EPIC-008`).
- Adds a saves API to `reforge-core` (`Core::saves()`) and the commands `reforge saves list|backup|export|import|restore|delete`, plus `--everything` for `library remove`. Saves are plain files under `games/<GameId>/saves/`; no engine, disc image or network is needed to implement or test them.
- Crates touched: `reforge-core` and `reforge-cli`. Eighteen tasks (`TASK-150` to `TASK-167`).
- Registry additions to SDD-000 (error codes, commands and flags, settings keys, one stored file schema) are listed in section 6.4. The commands, settings, schema, layout and entity rows may be committed by the orchestrator before `TASK-150`; the four section 8.1 error rows and the `SAVE` area line must land in the same commit as `TASK-150` (a scoped exception, section 5.3), because a test reads them.
- Several parts depend on facts about the real engine that the repository does not document (quick-save location, names of the engine's own backup and quarantine files, the accepted memory-card sizes). They are marked BLOCKED in section 6.3. The epic delivers the mechanism and tests it with injected synthetic values; it does not guess the real ones.
- Safety rules (SDD-040 section 8.1, reconciled in section 6.1): every modifying operation holds the per-game lock and is refused while any job (a run included) holds it; every write is atomic; every change of the card is preceded by a backup of the card; user-supplied names and files are confined and capped; saves never enter reports or diagnostic bundles.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-010` |
| Name | Saves |
| Phase | 2 Universal Launcher MVP |
| Milestone | M3 |
| Priority | P2 |
| Size | L (eighteen tasks; the roadmap says M, and this plan resolves that upward) |
| Owner role | Senior, Rust systems (storage, file safety) |
| Status | `TODO` |
| Depends on | `EPIC-007`, `EPIC-004`, `EPIC-005` (all integrated in `v0.1.0`; verified by the premise checks of section 17) |
| Crates touched | `crates/reforge-core/`, `crates/reforge-cli/` |
| Branch | `epic/010-saves` from `release/v0.2.0` |
| Target release | `v0.2.0` (the roadmap table still says `v0.4.0` planned; the orchestrator updates it) |
| Wave | Not assigned by the roadmap yet; see section 19 for the ordering against `EPIC-009`, `EPIC-011` and `EPIC-012` |
| Task identifier block | `TASK-150` to `TASK-169` (`TASK-150` to `TASK-167` used; `TASK-168` and `TASK-169` spare) |

## 2. Objective

After this epic a user can list a game's memory-card files and backups with size and modification time, back up the card on request and automatically before the first launch after a build changes, keep a configurable number of backups, export the card to a file, import a card from a file, restore a backup, and delete a save, all from `reforge saves ...`. Every operation that changes the card first backs up the current card, is refused while the game is in use, and leaves the previous state intact if it fails. `library remove --everything --yes` is the only way a game removal deletes saves. Saves are never part of a report or diagnostic bundle.

## 3. Value

Closes milestone M3 ("Saves management", PRD 000) for everything that does not need the GUI or knowledge of the real engine, and protects the one kind of data the platform cannot regenerate. The GUI epic later calls the same `Core::saves()` API without new core logic.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-SAVE-001` | The run job already passes `games/<GameId>/saves/card.ps2` to the engine; this epic adds the test and moves the file name into one constant shared with the saves module (`TASK-152`, `TASK-160`) | `ADR-0002` | SDD-040, SDD-030 |
| `FR-SAVE-002` | Test that deleting every build leaves `saves/` unchanged (`TASK-163`) | none | SDD-040 |
| `FR-SAVE-003` | `saves list` with size and modification time (`TASK-154`, `TASK-165`); CLI part only, GUI is `EPIC-008` | none | SDD-040, SDD-050 |
| `FR-SAVE-004` | Manual backup, automatic backup before the first launch after a build changes, retention (`TASK-151`, `TASK-155`, `TASK-161`) | none | SDD-040 |
| `FR-SAVE-005` | Restore verifies the backup, then backs up the current card first; the command needs `--yes` (`TASK-158`, `TASK-164`) | none | SDD-040 |
| `FR-SAVE-006` | Export and import of the card file (`TASK-156`, `TASK-157`). The "card format documented for the engine" part is BLOCKED (B-S1); import and export are byte-exact and structural only | none | SDD-040, SDD-030 |
| `FR-SAVE-007` | Pre-launch card check with an injectable size policy and a blocked launch with `RF-IO-007` (`TASK-160`). The real accepted sizes are BLOCKED (B-S1); with the default policy only structural checks run | none | SDD-040 |
| `FR-SAVE-008` | No saves in bundles or reports (`TASK-163`); `library remove` keeps saves unless `--everything --yes` (`TASK-166`); delete needs the names (`TASK-159`) | none | SDD-040 |
| `FR-SAVE-009` | All modifying operations refused while the game lock is held, `RF-LIB-006` (`TASK-155` to `TASK-159`, `TASK-162`) | none | SDD-040 |
| `FR-SAVE-010` | BLOCKED (B-S3). Only the "unavailable" notice is delivered: the listing carries `quick_saves: "unavailable"` (`TASK-154`) | `ADR-0002` | SDD-030, SDD-040 |
| `FR-CLI-012` (saves part) | The `saves` command group with the flag, output and exit-code conventions of PRD 070 (`TASK-164` to `TASK-167`) | `ADR-0009` | SDD-050 |

Left to other epics: the GUI (`EPIC-008`), patches (`EPIC-011`), mods (`EPIC-012`), the rest of `FR-CLI-012`.

## 5. Scope and out of scope

### 5.1 In scope

- `Core::saves()` returning `SavesApi` with `list`, `backup`, `export`, `import`, `restore`, `delete` and `check_card` (`TASK-152` to `TASK-160`).
- Backup manifest `backup-manifest.json` (stored schema, version 1), backup identifiers, retention, cleanup of incomplete backups (`TASK-154`, `TASK-155`).
- Streaming, size-capped, atomic file copy with SHA-256 (`TASK-153`).
- Two settings keys `saves.backup_retention` and `saves.auto_backup` (`TASK-151`).
- Error codes of section 6.4 in the core table (`TASK-150`).
- Pre-launch card check and automatic pre-run backup inside the run job (`TASK-160`, `TASK-161`).
- Tests of refusal while the game lock is held, of privacy, of hostile input (`TASK-157`, `TASK-162`, `TASK-163`).
- CLI commands, flags, rendering, goldens, end-to-end tests, and `library remove --everything` (`TASK-164` to `TASK-167`).

### 5.2 Out of scope

- GUI screens (`EPIC-008` and later). Cloud sync, save editing, interpretation of card contents: not scheduled, and the project never reads inside a card.
- Quick saves (B-S3) and the engine's own side files (B-S2).
- A format check of the card beyond file kind and size (B-S1).
- Export of a single file out of a backup, partial restore, merging of cards: not scheduled.
- Patches and mods management (`EPIC-011`, `EPIC-012`).
- Editing SDD-000, SDD-040, SDD-050, the roadmap or the traceability matrix: the orchestrator does it (section 6.4 and section 15).

### 5.3 File scope

- May edit: everything under `crates/reforge-core/` and `crates/reforge-cli/`.
- `crates/reforge-core/Cargo.toml` gets one dependency line, `sha2` (allow-listed in `.agents/rules/dependencies.md`), in the exact form already used by the other crates: `sha2 = { version = "=0.11.2", default-features = false }`. The root `Cargo.toml` is never edited. `Cargo.lock` changes only through `cargo` (a new dependency edge for `reforge-core`; no new package, because three other crates already use `sha2`), and the hand-off lists the change. Verify before adding that `0.11.2` is still the version the other crates use; use theirs.
- `crates/reforge-cli/Cargo.toml` is not edited.
- Scoped exception, granted by the orchestrator: `TASK-150` also edits exactly the `SAVE` area line of section 8 and the four rows of section 8.1 in `docs/sdds/000-shared-definitions.md`, and nothing else in that file, in the same commit as `error.rs` and `table.rs`, because `error_table_matches_sdd_registry` reads SDD-000 and the code in one run.
- Everything else is read-only for this epic. A change outside the file scope is a stop condition.

## 6. Design

Follow SDD-040 section 8.1 for the safety rules, SDD-000 for names, shapes and codes, and the existing code for mechanics. Where sources disagree, the decisions below bind this epic.

### 6.1 Decisions

| Id | Divergence or choice | Decision |
| --- | --- | --- |
| D-1 | Error code for a refused or invalid save operation: SDD-040 section 11 says `RF-LIB-011`; SDD-000 section 8.1 stops at `RF-LIB-007` and the epic 007 plan already ruled that SDD-000 wins (EPIC-007 D-1) | A save operation refused because a job holds the game reuses `RF-LIB-006` (detail `job active`), exactly as `LibraryStore::remove` does and as `FR-SAVE-009` asks ("an `RF-LIB-NNN` code"). New failures use the codes of section 6.4. `RF-LIB-008`, `-010` and `-011` of SDD-040 are not registered by this epic |
| D-2 | How "a run is active" is detected. The game state `running` is derived on read and never stored (`state.rs`, `run.rs`), so it cannot be read back from disk | The per-game advisory lock `cache/locks/game-<GameId>.lock` (`LockName::Game`, `locks.rs`). The run job holds it for the whole run (`run.rs`, `RunJob::run_locked`); build, analyze and `LibraryStore::remove` use the same lock. Every modifying saves operation takes it with a zero timeout (`LockManager::with_timeout(Duration::ZERO)`, the pattern of `LibraryStore::remove`) and maps failure to `RF-LIB-006` with detail `job active`. The check therefore also works across processes (a GUI and a CLI) and a killed holder cannot leave it behind |
| D-3 | SDD-040 section 8.1 says all operations refuse while a run is active, including `list` | `list` is read-only metadata and is allowed at any time (it takes no lock and reads no card content). `export` copies card bytes and is refused like the modifying operations, because the engine may be writing the file. This narrows the SDD sentence; the orchestrator reconciles SDD-040 |
| D-4 | Atomic writes: `write_atomic` (`atomic.rs`) takes the whole content as bytes and keeps a `<name>.bak` sibling; a card can be tens of megabytes and a `card.ps2.bak` inside `saves/` would collide with the engine's own side files (B-S2) | A new `pub(crate)` function `copy_atomic` in `atomic.rs` streams from a reader in fixed 64 KiB chunks into a temporary file named with the existing `TEMP_MARKER`, so `cleanup_stale_temps` already removes leftovers, then syncs the file, renames it over the target, syncs the directory, and returns the size and SHA-256 of what it wrote. It never creates a `.bak` sibling. Backups of the previous card are explicit backups (`backups/<BackupId>/`), not siblings. `copy_atomic` is a thin composition of two `pub(crate)` primitives that share one implementation: `copy_staged(reader, dir, cap) -> Result<Staged, CoreError>` (writes the temporary file in `dir`, syncs it, returns `Staged { temp: PathBuf, size, sha256 }`, removes the temp on any failure; a staged file is removed on drop unless committed) and `commit_staged(staged, target, mode)` where `mode` is `Replace` (rename over the target, then directory sync) or `CreateNew` (no-replace commit, D-17). `copy_atomic` is `copy_staged` then `commit_staged(.., Replace)`. The reader, the writer and the commit step go through small seams (`Read`, a writer factory, a commit function) that tests replace, so that a full disk and a failing or racing rename can be injected |
| D-5 | Backup layout. SDD-040: `saves/backups/<UTC>/` with a manifest | `games/<GameId>/saves/backups/<BackupId>/` holds the copied files under their own names and `backup-manifest.json`. `BackupId` is the UTC creation time `YYYYMMDDTHHMMSSZ`, with a suffix `-2`, `-3` and so on when the same second is taken (checked under the lock). Ordering is by (time, suffix as a number), not by string. A backup is committed by writing its manifest last (atomically); a directory without a valid manifest is incomplete, is listed as damaged, is never restored from, and is removed by the next backup operation when older than `STALE_TEMP_AGE`, through the guarded helper of D-16. Suffix limit: `-999` is the last; when `-999` is taken the backup fails with `RF-IO-007` (detail `backup id space exhausted`) and the counter never wraps. Backwards clock: when the clock's second is not later than the newest existing id's time, the new id is the newest id's time with the next suffix, so a new backup always sorts last; ordering is by (time, suffix) as numbers, and a test injects the clock |
| D-6 | Which files a backup holds | Every regular file directly inside `saves/` that is not a temporary file of the atomic writer, up to 64 files, 64 MiB each and 256 MiB in total (section 10). Links, directories (`backups/` included) and special files are skipped and counted in the listing. The names `card-backup` and `card-damaged` of SDD-040 are not guessed (B-S2): files other than the card are listed with kind `other`. Hard links: a regular file with more than one link is accepted (std exposes no portable link count and the data directory is private). Reparse points that `is_symlink()` does not report are refused where the platform exposes them (D-18) |
| D-7 | Validation of the card: SDD-040 says the size shall match a size the engine accepts | BLOCKED for the real size list (B-S1). `CardPolicy { max_bytes: u64, accepted_sizes: Option<Vec<u64>> }` with the default `max_bytes` 64 MiB and `accepted_sizes: None`. With `None` only these checks run: regular file, not a link, not a directory, within `max_bytes`; for import also not empty. The real list is one constant added when B-S1 is answered. Tests inject `Some(sizes)` with synthetic values. `CoreDeps::with_card_policy` sets it |
| D-8 | SDD-040 says import validates the extension | Dropped. Import always writes the card name (`card.ps2`, the file the run job passes to the engine), so the source name is irrelevant, and no public document in the repository fixes the extensions users have. The check is not replaced by a guess. The orchestrator reconciles SDD-040 |
| D-9 | Confirmation. `LibraryStore::remove` has no confirmation parameter; the CLI parser enforces `--yes` before the core is opened | Same split here. `restore`, `delete` and `library remove --everything` need `--yes`, enforced by the parser. The core `delete` additionally takes the confirmed name and fails with `RF-CFG-004` unless it equals the name to delete, so a front end cannot delete without naming the file ("naming them", `FR-SAVE-008`). Export refuses an existing destination unless `overwrite` is set (the CLI flag `--overwrite`) |
| D-10 | Retention (`FR-SAVE-004`) | `saves.backup_retention`, integer 1 to 100, default 5, global and per game. After a backup the oldest backups beyond the limit are deleted. All reasons count. A restore never prunes the backup it restores from, and a new backup is never pruned, so the count can exceed the limit by one during a restore with a limit of 1. Pruning runs only after the whole operation (copy, manifest, rename sequence) succeeded, never after a failed or partial one, and only under the confinement rules of D-16 |
| D-11 | Automatic backup before the first launch after a build changes | `saves.auto_backup`, boolean, default `true`, global and per game. The run job, after taking the game lock and before starting the engine, creates a backup with reason `pre-run` and the build id when a card exists and no existing `pre-run` backup names the same build id. A failure of this backup is logged as a warning (`job.log`, level `warn`) and does not stop the run, because refusing to play is worse than a missing convenience copy; the card check of D-7 does stop the run. Repeated launches of the same build id make no further `pre-run` backup (accepted: the backup guards the first launch after a change, and the user can run `saves backup` at any time); a manually deleted `pre-run` backup makes the next launch create one again |
| D-12 | Saves operations are synchronous documents (`library list` style), not jobs | No new `JobKind`, no new event. They return the result directly. A GUI that wants a progress indicator calls them from a worker; none is needed for files of this size |
| D-13 | Naming user-supplied entries | A name is resolved only by exact match against the entries of a fresh directory scan, never by joining the string onto the path, and it must also pass `plain_save_name` (section 10). Backups are addressed as `backups/<BackupId>` in listings and delete, and by `<BackupId>` in restore |
| D-14 | Quick saves | BLOCKED (B-S3). The listing field `quick_saves` is the constant string `"unavailable"`, which is the "interface states it does not" half of `FR-SAVE-010` |
| D-15 | Restore semantics: overlay or replace | Overlay with a reported remainder. Restore writes every file of the manifest over the current one of the same name; current top-level files that are not in the backup are left in place (they may be engine side files, B-S2, and deleting what is not understood is the worse error) and are named in the result (`kept`). They are inside the `pre-restore` backup. A full replace is not offered. Each staged file is verified by size and hash before the first rename |
| D-16 | Retention and cleanup confinement; manifest checks on read | Retention and stale cleanup consider only entries of `backups/` whose name parses as `BackupId` and which are real directories by `symlink_metadata` (a link, a file or any other name is skipped and never touched). Removal never follows links: entries inside are listed with `symlink_metadata`, files and links are unlinked (the link itself), directories are descended only when they are real directories, and the backup directory is removed last. A foreign directory (a name that is not a `BackupId`) is never touched. `damaged` backups are pruned like any other by (time, suffix) of their id, are never chosen as a restore source, and count toward retention. Stale incomplete directories, retention and `delete` all go through one guarded helper `remove_backup_dir`. Manifest checks on read (list and restore): duplicate names refused, names equal after case folding refused (`RF-LIB-003`), at most `MAX_BACKUP_FILES` entries, each size at most `MAX_SAVE_FILE_BYTES`, total at most `MAX_BACKUP_BYTES`, every name passes `plain_save_name`, and the manifest list must equal the set of regular files in the backup directory other than the manifest (a missing or altered file is `RF-SAVE-003`; an extra file makes the backup `damaged`) |
| D-17 | Export without overwrite is create-new | A check followed by a rename can replace a file created in between (`std::fs::rename` replaces). `CreateNew` commits by `hard_link(temp, destination)`, which fails with `AlreadyExists` when the destination exists, then removes the temp. Where hard links are refused (some network or FAT file systems) the fallback is an exclusive placeholder (`OpenOptions::create_new`) followed by a copy into it, removed again on failure. `AlreadyExists` maps to `RF-SAVE-002`. With `overwrite`, `Replace` is used. A `.tmp-` file left in the user's destination directory by a crash is outside `cleanup_stale_temps`, which walks only the data directory: the error detail names the temp file's name, and the documented recovery is that the user deletes it. Disk full (`RF-IO-003`) is produced and tested through the injectable writer of D-4 |
| D-18 | Reparse points and links | `symlink_metadata().file_type().is_symlink()` reports symbolic links and, in current std for Windows, directory junctions; it does not report every reparse point (cloud placeholders, mount points). On Windows the scan also checks `std::os::windows::fs::MetadataExt::file_attributes() & 0x400` (`FILE_ATTRIBUTE_REPARSE_POINT`), which is std and needs no `unsafe`, and treats a set bit as a link (skipped and counted). Hard links are accepted (D-6). The std behaviour relied on is cited in the code comment and the evidence |
| D-19 | A `saves/` that exceeds a cap: the escape path | Backup, import and restore need the whole file set under the caps, so a `saves/` above them would fail with `RF-IO-007` forever. Escape: `export` of a single file stays possible, and `delete` of a named save file proceeds without the `pre-delete` backup when the backup would exceed the caps (the exact-name confirmation is still required and the result says no backup was made). `import` and `restore` on an over-cap `saves/` fail with `RF-IO-007` and a detail naming the escape (`export the files to keep, then delete the large ones`). Caps are never raised silently |
| D-20 | `list` takes no lock | `list` and `check_card` read without the game lock and may see partial states while another job writes: a backup directory without a manifest (shown `damaged` until the manifest lands), a card either old or new but never half (atomic commit), a temporary file (skipped and counted). A `damaged` flag on a backup that is being written is therefore expected, and the CLI help says so |

### 6.2 Layout and module plan

Planned inside `crates/reforge-core/src/`:

- `saves.rs` (module root, `SavesApi`, public types, `Core::saves`), `saves/names.rs` (`plain_save_name`, `BackupId`), `saves/scan.rs` (directory scan and kinds), `saves/manifest.rs` (`BackupManifest`, schema policy), `saves/ops.rs` (backup, export, import, restore, delete, retention), `saves/card.rs` (`CardPolicy`, `check_card`).
- `layout.rs` gains `backups_dir(&GameId)` and `backup_dir(&GameId, &BackupId)`; both are inside `saves_dir`.
- `atomic.rs` gains `copy_staged`, `commit_staged` and `copy_atomic` (D-4, D-17); `saves/ops.rs` holds `remove_backup_dir` (D-16).
- `table.rs` and `error.rs` gain the codes of section 6.4.
- `settings.rs` gains two entries in `KEYS`; the `config list` goldens of `reforge-cli` change with them (`TASK-151`).
- `run.rs` loses its private `MEMORY_CARD` constant in favour of `saves::CARD_FILE` (same value `card.ps2`), calls the card check and the pre-run backup.
- `core.rs` gains `Core::saves()` and a `CardPolicy` field in the services.

Planned inside `crates/reforge-cli/src/`: new entries in `commands.rs`, flags in `args.rs`, methods in `backend.rs` and `core_backend.rs`, dispatch in `app/mod.rs`, rendering in `render/` and `handlers/`, goldens under `tests/golden/`.

### 6.3 Blocked parts

These need knowledge of the real engine, an undocumented format or game data. None is guessed in code or tests.

| Id | What is blocked | Why | What this epic does instead | Unblocked by |
| --- | --- | --- | --- | --- |
| B-S1 | The accepted memory-card sizes and any format check; the "card format documented for the engine" of `FR-SAVE-006`; the real detection of a truncated card in `FR-SAVE-007` | The repository documents only that the card is "a PCSX2-compatible `.ps2` file" and marks that a developer claim (`docs/research/recompilers.md`, `docs/research/ps2-hardware.md`). No size is cited in a document the repository trusts, and reading the engine or any card is outside what a plan can use | Structural checks only (regular file, not a link, within a cap, non-empty for import) plus the `CardPolicy.accepted_sizes` hook. The truncated-card acceptance test of `FR-SAVE-007` runs with an injected synthetic size list; the real list is a one-line change when confirmed | Engine investigation answering SDD-030 O-10 and SDD-040 O-1 |
| B-S2 | Names and kinds of the engine's own side files in `saves/` (backup copies and quarantined cards: `card-backup`, `card-damaged` in SDD-040) | SDD-040 O-1: the exact names are unknown | Every regular file other than the card is listed as `other` and is backed up and restored with the card. No file name besides `card.ps2` is assumed | SDD-040 O-1 |
| B-S3 | Quick saves: their location, how the engine exposes them, `FR-SAVE-010` | SDD-030 O-10 and SDD-040 O-1 | `quick_saves: "unavailable"` in the listing; no create or list operation for them | SDD-030 O-10, an engine contract that declares quick-save support |
| B-S4 | A second card name (multiple cards per game) | The run job passes one card file; no document names others. `FR-SAVE-003` speaks of "two cards" | Every regular top-level file in `saves/` is listed, so two files appear as two entries; only `card.ps2` has kind `card` | The engine contract |
| B-S5 | Whether the engine writes the card atomically, and whether it keeps the file open exclusively while running (SDD-040 states atomic engine-side writes; the research marks it a developer claim) | Not verifiable without the engine | The core never relies on it: it refuses to touch the card while the game lock is held and copies only while it is free | Engine investigation |

### 6.4 Additions to the shared definitions

Two groups with different timing.

Group A, in the `TASK-150` commit (the exception of section 5.3): the `SAVE` area line and the four section 8.1 rows below. `error_table_matches_sdd_registry` in `crates/reforge-core/src/error.rs` compares SDD-000 8.1 to `ERROR_TABLE` in order and asserts `sdd.len() == 42` at the branch point; rows committed earlier would turn the release red until `TASK-150`. So `TASK-150` first changes the test and records it failing against the unchanged SDD-000 and table, then adds `error.rs`, `table.rs` and the SDD-000 lines together and records it passing. Because `EPIC-009` and `EPIC-011` may add codes before or after this epic, every count is written as "the count at the branch point plus 4" and is re-verified after each rebase.

Group B (section 6.2 commands, 9.1 keys, 10.2 schema, 11.2 layout, 2.1 entity, 13.4): no test reads these rows, so the orchestrator may commit them on `release/v0.2.0` before `TASK-150`.

Section 8 intro (Group A): add the area `SAVE` to the list of areas.

Section 8.1 (Group A), four rows. Place the three `RF-SAVE-*` rows between `RF-LIB-007` and `RF-CFG-001`, and `RF-IO-007` after `RF-IO-006` (the table in `table.rs` follows the same order):

| Code | Meaning | Exit |
| --- | --- | --- |
| `RF-SAVE-001` | Save file or backup not found (no card to back up, unknown name, unknown backup identifier) | 1 |
| `RF-SAVE-002` | Export destination exists and overwriting was not confirmed | 1 |
| `RF-SAVE-003` | A backup does not match its manifest (a listed file is missing, or its size or SHA-256 differs) | 1 |
| `RF-IO-007` | A save or memory-card file failed validation (not a regular file, a link or special file, over the size cap, empty on import, or a size the card policy does not accept) | 30 |

Section 6.3 (exit codes): row 1 typical errors gain `RF-SAVE-*`; row 30 gains `RF-IO-007` (already covered by `RF-IO-*`). A corrupt or too-new `backup-manifest.json` uses the existing `RF-LIB-003`; a refusal because a job holds the game uses the existing `RF-LIB-006`; a missing confirmation, a malformed `BackupId` or a mismatched delete confirmation uses the existing `RF-CFG-004`; a path that escapes uses `RF-IO-004`; a full disk uses `RF-IO-003`.

Section 6.2 (commands, Group B), six rows plus one changed row. All five are documents (job kind `none`):

| Command | Purpose | Job kind | Result in `--json` mode |
| --- | --- | --- | --- |
| `reforge saves list <GameId>` | List the card, other save files and backups with size and modification time | none | `{ game_id, quick_saves, entries, truncated }` |
| `reforge saves backup <GameId>` | Back up every save file now | none | `{ backup_id, reason, created_at, files, pruned }` |
| `reforge saves export <GameId> <name> <destination> [--overwrite]` | Copy one save file out to a path the user chose | none | `{ name, destination, size, sha256 }` |
| `reforge saves import <GameId> <source>` | Replace the card with a file the user chose, after backing up the current card | none | `{ name, size, sha256, previous_backup, pruned }` |
| `reforge saves restore <GameId> <BackupId> --yes` | Restore a backup over the current files, after backing up the current files; files not in the backup are kept; needs `--yes` | none | `{ backup_id, restored, kept, previous_backup, pruned }` |
| `reforge saves delete <GameId> <name> --yes` | Delete one save file or one backup; a save file is backed up first; needs `--yes` | none | `{ deleted, backup }` |

Changed row: `reforge library remove <GameId> [--everything]` (needs `--yes`; with `--everything` it also deletes saves, patches, mods, settings and reports; without it saves are kept). Result `{ "removed": "<GameId>", "everything": <bool> }`; the existing key `removed` is unchanged and `everything` is new.

Section 6.2, last sentence: "Additional flags are limited to those in the table (`--build`, `--game`, `--yes`, `--overwrite`, `--everything`)". `--yes` now also confirms `saves restore` and `saves delete`; `--overwrite` is valid only for `saves export`; `--everything` only for `library remove`.

Section 9.1 (configuration keys, Group B), two rows:

| Key | Type | Default | Scope | Meaning |
| --- | --- | --- | --- | --- |
| `saves.backup_retention` | integer, 1 to 100 | `5` | global and per game | Number of save backups kept per game; older ones are deleted after a new backup |
| `saves.auto_backup` | boolean | `true` | global and per game | Back up the card before the first launch after the build changes |

Section 10.2 (stored schemas, Group B): row `backup-manifest.json`, current `schema_version` 1.

Section 11.2 (layout): below `games/<GameId>/saves/` add `games/<GameId>/saves/backups/<BackupId>/   copied save files and backup-manifest.json`. New section 11.8 `backup-manifest.json` (shape in section 7 of this plan). Section 2.1 (entities): add `BackupId`, format `YYYYMMDDTHHMMSSZ` with an optional `-N` suffix, `N` from 2 to 999.

Section 13.4 (core): the facade `Core::saves() -> SavesApi` with the operations of section 7 of this plan. SDD-040 section 8.1 is reconciled with D-1, D-3 and D-8 of this plan; SDD-050 gains a `saves` section.

## 7. Public contracts

Later epics (the GUI, `EPIC-008`, and the MCP server) may use only what is listed here. All items are exported from `reforge_core`; paths in the second column are the defining modules.

```rust
// planned; crate reforge-core, module saves
pub const CARD_FILE: &str = "card.ps2";                    // saves::CARD_FILE; also used by run.rs
pub const MAX_SAVE_FILE_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_BACKUP_FILES: usize = 64;
pub const MAX_BACKUP_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_SCANNED_ENTRIES: usize = 4096;
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

impl Core { pub fn saves(&self) -> SavesApi<'_>; }          // core.rs

pub struct SavesApi<'a> { /* borrows the Core */ }
impl SavesApi<'_> {
    pub fn list(&self, game: &GameId) -> Result<SavesListing, CoreError>;
    pub fn backup(&self, game: &GameId) -> Result<BackupSummary, CoreError>;                       // reason Manual
    pub fn export(&self, game: &GameId, name: &str, destination: &Path, overwrite: bool) -> Result<ExportSummary, CoreError>;
    pub fn import(&self, game: &GameId, source: &Path) -> Result<ImportSummary, CoreError>;
    pub fn restore(&self, game: &GameId, backup: &BackupId) -> Result<RestoreSummary, CoreError>;
    pub fn delete(&self, game: &GameId, name: &str, confirmed_name: &str) -> Result<DeleteSummary, CoreError>;
    pub fn check_card(&self, game: &GameId) -> Result<CardCheck, CoreError>;                       // read-only, no lock
}

pub struct BackupId(/* YYYYMMDDTHHMMSSZ[-N] */);            // parse(&str) -> Result<_, CoreError> (RF-CFG-004), as_str(), Ord by (time, N)
pub enum BackupReason { Manual, PreImport, PreRestore, PreDelete, PreRun }   // serde kebab-case: manual, pre-import, ...
pub enum SaveKind { Card, Other, Backup }                   // serde lowercase

pub struct SaveEntry {
    pub kind: SaveKind, pub name: String,                   // top-level file name, or "backups/<BackupId>"
    pub size: u64, pub modified_at: Option<String>,         // RFC 3339 UTC; None when the platform gives none
    pub backup: Option<BackupInfo>,                         // Some only for kind Backup
    pub damaged: bool,                                      // backup without a readable manifest
}
pub struct BackupInfo { pub id: BackupId, pub reason: Option<BackupReason>, pub created_at: Option<String>, pub build_id: Option<String>, pub files: u32 }
pub struct SavesListing { pub game_id: String, pub quick_saves: &'static str /* "unavailable" */, pub entries: Vec<SaveEntry>, pub skipped: u32, pub truncated: bool }

pub struct BackupFile { pub name: String, pub size: u64, pub sha256: String }
pub struct BackupSummary  { pub backup_id: BackupId, pub reason: BackupReason, pub created_at: String, pub files: Vec<BackupFile>, pub pruned: Vec<BackupId> }
pub struct ExportSummary  { pub name: String, pub size: u64, pub sha256: String }
pub struct ImportSummary  { pub name: String, pub size: u64, pub sha256: String, pub previous_backup: Option<BackupId>, pub pruned: Vec<BackupId> }
pub struct RestoreSummary { pub backup_id: BackupId, pub restored: Vec<String>, pub kept: Vec<String>, pub previous_backup: Option<BackupId>, pub pruned: Vec<BackupId> }
pub struct DeleteSummary  { pub deleted: String, pub backup: Option<BackupId> }
pub struct CardCheck      { pub present: bool, pub size: Option<u64>, pub valid: bool, pub reason: Option<String> }

pub struct CardPolicy { pub max_bytes: u64, pub accepted_sizes: Option<Vec<u64>> }   // Default: 64 MiB, None
impl CoreDeps { pub fn with_card_policy(self, policy: CardPolicy) -> Self; }
```

All summary and listing types derive `Serialize`; their JSON field names equal the Rust field names. Stored file, written by `backup`, read by `restore` and `list`:

```json
{
  "schema_version": 1,
  "backup_id": "20261128T120000Z",
  "created_at": "2026-11-28T12:00:00Z",
  "reason": "manual",
  "game_id": "SLUS-21672",
  "build_id": null,
  "files": [ { "name": "card.ps2", "size": 8, "sha256": "<64 lowercase hex>" } ]
}
```

`build_id` is a string for reason `pre-run` and `null` otherwise. The manifest holds no path and no content. Readers accept version 1 and reject a newer version or a corrupt file with `RF-LIB-003` without modifying it (SDD-000 section 10.2); the schema policy is `SchemaPolicy::new(1)` as for the other records.

Partial failure: if the rename sequence of a restore fails at file N, the files before N are already restored, the error is the failure's own code (`RF-IO-005`), and its detail carries `previous_backup` (the `pre-restore` `BackupId`) and the number of files already renamed, so the user can run `saves restore <previous_backup> --yes` to return to the state before the attempt. The same holds for any change preceded by a backup.

`ErrorCode` gains `SAVE_NOT_FOUND`, `SAVE_EXISTS`, `SAVE_BACKUP_MISMATCH` and `IO_VALIDATION` (`RF-SAVE-001`, `-002`, `-003`, `RF-IO-007`).

CLI contract (crate `reforge-cli`): the commands of section 6.4, each a document, exit code from the core's `exit_code()` through the existing `ExitStatus`, messages without paths other than those the user typed. No change to the `Backend` trait other than the new methods `saves_list`, `saves_backup`, `saves_export`, `saves_import`, `saves_restore`, `saves_delete` (each returning `Result<Value, BackendError>`) and the extra argument of `library_remove`.

## 8. Tasks

Task rules: one objective, one independent commit, tests with or before the code, an exact verification command and an expected result. Commit message: Conventional Commits with the trailer `Refs: EPIC-010 TASK-NNN`. Every task also keeps `cargo fmt --all --check` and `cargo clippy -p <crate> --all-targets -- -D warnings` green. Test file names are planned; the filter strings in the commands are the names the tests shall have.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-150` | Register the four codes in one commit: (1) first change `error_table_matches_sdd_registry` (expected count becomes the count at the branch point plus 4, rows in section 6.4 order), add the exit-code test, and extend `every_named_constant_is_registered` with the four constants; run and record the failure; (2) then add the `ErrorCode` constants, the `ERROR_TABLE` rows (exit 1, 1, 1, 30) and, in the same commit, the `SAVE` area line and the four rows in SDD-000 sections 8 and 8.1 | `crates/reforge-core/src/error.rs`, `crates/reforge-core/src/table.rs`, `docs/sdds/000-shared-definitions.md` (only the lines of section 6.4 Group A) | `cargo test -p reforge-core error_table`, `cargo test -p reforge-core error` and `cargo test -p reforge-core --lib` | Before the change the extended tests fail (recorded). After: `error_table_matches_sdd_registry` and `every_named_constant_is_registered` pass; `exit_code_for("RF-IO-007") == Some(30)` and `exit_code_for("RF-SAVE-001") == Some(1)`; the test fails if a row is missing on either side; the whole core lib passes; the count is re-checked after each rebase |
| `TASK-151` | Add settings keys `saves.backup_retention` (`Int { min: 1, max: 100 }`, default 5, per game) and `saves.auto_backup` (`Bool`, default true, per game) to `KEYS`; both are applied (`not_applied: false`); in the same commit update `defaults_follow_the_registry` (expected key count becomes the count at the branch point plus 2) and the two `config list` goldens | `crates/reforge-core/src/settings.rs`, `crates/reforge-cli/tests/golden/config-list.human.txt`, `crates/reforge-cli/tests/golden/config-list.json.txt` | `cargo test -p reforge-core settings` and `cargo test -p reforge-cli --test golden` | New cases: defaults resolve with source `default`; per-game overrides global; `0`, `101` and `yes` give `RF-CFG-002`; unknown-key behaviour unchanged; the existing settings tests still pass |
| `TASK-152` | Create the saves module foundation: `CARD_FILE`, limits, `plain_save_name`, `BackupId` (parse, display, order, creation from a UTC string and a counter), `BackupReason`, `SaveKind`, `CardPolicy` with `Default`, `Layout::backups_dir` and `backup_dir`; `run.rs` uses `CARD_FILE`; `Core::saves()` returns an empty `SavesApi` | `crates/reforge-core/src/saves.rs`, `crates/reforge-core/src/saves/names.rs`, `crates/reforge-core/src/saves/card.rs`, `crates/reforge-core/src/layout.rs`, `crates/reforge-core/src/run.rs`, `crates/reforge-core/src/core.rs`, `crates/reforge-core/src/lib.rs` | `cargo test -p reforge-core saves::names` and `cargo test -p reforge-core layout` | Name corpus: accepted `card.ps2`, `a b.bin`; rejected (`RF-IO-004`) empty, `.`, `..`, leading dot, trailing dot or space, separators, `:`, `*`, control characters, NUL, over 128 bytes, `CON`, `nul.txt`, `COM1`, `lpt9.x`; `BackupId` round trip, ordering `-2` before `-10`, malformed ids give `RF-CFG-004`; new layout helpers stay inside the root; the existing run tests still pass |
| `TASK-153` | Add the staging primitives of D-4 with `sha2` (dependency line of section 5.3): `copy_staged(reader, dir, cap) -> Staged`, `commit_staged(staged, target, Replace or CreateNew)` and `copy_atomic(reader, target, cap) -> Result<(u64, String), CoreError>` built from them: 64 KiB chunks, temporary file with `TEMP_MARKER` created exclusively (mode 0600 on Unix), cap enforced while reading (a source that grows is cut off), `sync_all`, rename (`Replace`) or `hard_link` then remove the temp (`CreateNew`, D-17), directory sync, temp removed on any failure and on drop, no `.bak` sibling; injection seams for reader, writer and commit step | `crates/reforge-core/src/atomic.rs`, `crates/reforge-core/Cargo.toml` | `cargo test -p reforge-core atomic::copy` | Tests: byte-exact copy and correct SHA-256 of a known vector; replacing an existing file; a reader that yields more than the cap fails with `RF-IO-007` and leaves target and directory unchanged; a reader that errors mid-way leaves the target unchanged and no temp file; no file other than the target remains; a counting reader over a 32 MiB source asserts that no read request exceeds 64 KiB; an injected writer that fails with disk full gives `RF-IO-003`, no temp and the target unchanged; `copy_staged` then a failing `commit_staged` leaves the target unchanged and no temp; `CreateNew` with a file created by an injected hook between staging and commit fails with `AlreadyExists` and does not touch that file; the hard-link-refused fallback is exercised by an injected refusal; the temp name is recognised by `cleanup_stale_temps` |
| `TASK-154` | Implement `SavesApi::list`: scan `saves/` and `saves/backups/` with `symlink_metadata`, skip links, special files, directories other than backup directories and temp files (counted in `skipped`), cap at `MAX_SCANNED_ENTRIES` (`truncated`), classify `card` and `other`, read each backup manifest (size cap `MAX_MANIFEST_BYTES` checked before parsing, `read_versioned` with `SchemaPolicy::new(1)`), mark unreadable ones `damaged` (manifest checks of D-16), return `quick_saves: "unavailable"`; unknown game `RF-LIB-001`; missing `saves/` gives an empty listing | `crates/reforge-core/src/saves/scan.rs`, `crates/reforge-core/src/saves/manifest.rs`, `crates/reforge-core/src/saves.rs`, `crates/reforge-core/tests/saves_list.rs` | `cargo test -p reforge-core --test saves_list` | Fixture with two card-like files and three backups lists five entries with size and `modified_at`; kinds right; sorted by kind then name (backups newest first); a symlink (created where the platform allows it) is skipped and counted; a backup directory without manifest is `damaged`; a manifest of version 2 is `damaged` and the file is not rewritten; 5,000 files give `truncated: true`; a file with the Windows reparse attribute is skipped (skipped with a message where it cannot be created); listing runs while the game lock is held by another handle and takes no lock (D-20) |
| `TASK-155` | Implement `SavesApi::backup` and the internal `backup_locked`: game lock with zero timeout (`RF-LIB-006`, detail `job active`), collect files (D-6 caps), create `backups/<BackupId>/` privately, `copy_atomic` each file, write the manifest last with `write_versioned`, apply retention (D-10), remove incomplete backup directories older than `STALE_TEMP_AGE` through `remove_backup_dir` (D-16); retention only after the manifest is written and only on `BackupId` real directories; id exhaustion and backwards clock per D-5; no card and no files gives `RF-SAVE-001`; internal entry takes a held `LockGuard` so the run job and the other operations do not re-acquire (a second acquisition would violate the lock order) | `crates/reforge-core/src/saves/ops.rs`, `crates/reforge-core/src/saves.rs`, `crates/reforge-core/tests/saves_backup.rs` | `cargo test -p reforge-core --test saves_backup` | Backup file equals the card byte for byte and the manifest hash matches; with retention 3 the fourth backup removes the oldest and keeps three; two backups in one second get `-2`; more than 64 files or one file over the cap is `RF-IO-007` and creates nothing; a failure injected after two files through the reader seam (fail on the third open or read; file permissions are not deterministic on Windows) leaves no manifest and the next backup removes the incomplete directory once it is old (age lowered through the existing `cleanup_stale_temps_older_than` style helper); the card is unchanged by every case; no card gives `RF-SAVE-001`; retention with a foreign directory (`notes`) and a symlinked directory (where creatable, else skipped with a message) in `backups/`: both survive and the link target is untouched; `-999` taken gives `RF-IO-007`; an injected backwards clock still sorts the new backup last; a failed backup prunes nothing |
| `TASK-156` | Implement `SavesApi::export`: name resolved by exact match against a fresh scan (D-13), game lock, destination rules (the destination is outside the game's `saves/` tree after resolving its parent, else `RF-IO-004`; a directory, link or special file is `RF-IO-007`; an existing regular file needs `overwrite` or gives `RF-SAVE-002`), `copy_staged` into the destination directory then `commit_staged` with `CreateNew` (or `Replace` with `overwrite`), D-17, result with size and SHA-256 | `crates/reforge-core/src/saves/ops.rs`, `crates/reforge-core/tests/saves_export.rs` | `cargo test -p reforge-core --test saves_export` | Exported file equals the source; an unknown name is `RF-SAVE-001`; `../x`, `backups`, `CON` and a link name are refused before any read; existing destination without overwrite is `RF-SAVE-002` and unchanged; with overwrite it is replaced; a destination created by an injected hook between staging and commit is not clobbered (`RF-SAVE-002`); an injected full disk is `RF-IO-003` with no temp left in the destination; destination inside `saves/` is `RF-IO-004`; refused with `RF-LIB-006` while the game lock is held |
| `TASK-157` | Implement `SavesApi::import`: validate the source (`symlink_metadata` is a regular file, size within `CardPolicy.max_bytes`, not empty, `accepted_sizes` when set; else `RF-IO-007`; missing source `RF-IO-001` family), game lock, `backup_locked` of an existing card with reason `pre-import` (a failed backup aborts the import), `copy_atomic` over `saves/card.ps2`, retention; a hostile corpus test | `crates/reforge-core/src/saves/ops.rs`, `crates/reforge-core/tests/saves_import.rs` | `cargo test -p reforge-core --test saves_import` | Export then import of a fixture card gives a byte-identical card; the previous card is in a `pre-import` backup; a directory, a symlink, an empty file, a file one byte over the cap (a sparse file is created where the platform supports it, else the cap is lowered through `CardPolicy`), and a size outside an injected `accepted_sizes` are `RF-IO-007` and change nothing; a source that grows while being read is cut off at the cap; with no existing card no backup is made; a failed copy leaves the old card |
| `TASK-158` | Implement `SavesApi::restore`: game lock; read the manifest (`RF-LIB-003` when corrupt or too new, `RF-SAVE-001` when the id is unknown); verify every listed file (regular, size, SHA-256) before touching anything (`RF-SAVE-003`); manifest names pass `plain_save_name` and the caps; `backup_locked` of the current files with reason `pre-restore`; overlay semantics of D-15: stage every file with `copy_staged` into `saves/`, verify size and SHA-256 of each staged file against the manifest, then `commit_staged(.., Replace)` them in turn; on a failing rename the error carries `previous_backup` and the count already renamed (section 7); files not in the backup are kept and returned in `kept`; manifest checks of D-16; retention only after success, never pruning the source or the new backup; an over-cap `saves/` is `RF-IO-007` with the escape detail (D-19) | `crates/reforge-core/src/saves/ops.rs`, `crates/reforge-core/tests/saves_restore.rs` | `cargo test -p reforge-core --test saves_restore` | Backup then change the card then restore gives the original bytes and a `pre-restore` backup holds the changed card; a tampered backup file (one byte) is `RF-SAVE-003` with the card untouched and no new backup; a manifest listing `../card.ps2` or a link is refused; an unknown id is `RF-SAVE-001`; retention 1 keeps the restored-from backup; a current extra file not in the backup survives, is in `kept` and is in the `pre-restore` backup; manifests with duplicate or case-colliding names, with a list that differs from the directory contents, or over the count or size caps are refused; a failure injected at the Nth rename (N = 1 and N = 2 of three files) returns the error with `previous_backup`, and restoring that backup returns the original state; refused with `RF-LIB-006` while the lock is held and nothing changes |
| `TASK-159` | Implement `SavesApi::delete`: `confirmed_name` must equal `name` (else `RF-CFG-004`); name resolved against a scan; for a save file the game lock and a `pre-delete` backup first, then `remove_file`; for `backups/<BackupId>` remove that backup directory only through `remove_backup_dir` (D-16: no link followed, the entries inside are removed one by one, the directory last); the last remaining backup may be deleted; the over-cap escape of D-19 | `crates/reforge-core/src/saves/ops.rs`, `crates/reforge-core/tests/saves_delete.rs` | `cargo test -p reforge-core --test saves_delete` | Wrong confirmation changes nothing; deleting `card.ps2` leaves a `pre-delete` backup that restores it; deleting a backup removes only it; unknown name `RF-SAVE-001`; traversal names refused; refused with `RF-LIB-006` while the lock is held; deleting through a replaced symlink never removes the link target |
| `TASK-160` | Implement `check_card` (read-only; regular file, cap, `accepted_sizes`) and run it in the run job after the game lock is taken and before the engine starts: an invalid card fails the job with `RF-IO-007` and a detail naming the newest valid backup id (`restore available: <BackupId>`), the card file untouched; no card is not an error; add the test of the memory-card path (`FR-SAVE-001`) | `crates/reforge-core/src/saves/card.rs`, `crates/reforge-core/src/run.rs`, `crates/reforge-core/tests/saves_run.rs` | `cargo test -p reforge-core --test saves_run card` and `cargo test -p reforge-core --test run_job` | With an injected policy `Some([16])` a 15-byte card fails the run job with `RF-IO-007`, the file is byte-identical afterwards and the detail names the backup; with the default policy the same card runs; a directory named `card.ps2` fails; the fake runner's request names `games/<GameId>/saves/card.ps2` under the data directory. The test file includes the test-local fake engine `crates/reforge-core/tests/support/fake_engine.rs` (`FakeEngine`, `RunScript`, with `FakeProcesses`) with `#[path = "support/fake_engine.rs"] mod fake_engine;` as `tests/run_job.rs` does; it adds no new engine fake and does not use `reforge-engine`'s `test-support` |
| `TASK-161` | Implement the automatic backup in the run job (D-11): when `saves.auto_backup` is true, a card exists and no `pre-run` backup names this build id, call `backup_locked` with reason `pre-run` and the build id before the engine starts; a failure logs a warning and the run continues | `crates/reforge-core/src/run.rs`, `crates/reforge-core/tests/saves_run.rs` | `cargo test -p reforge-core --test saves_run auto_backup` | First run of a build makes one `pre-run` backup naming the build id; the second run of the same build makes none; a run of a different build makes another; a third run of the first build makes none (D-11); `saves.auto_backup=false` makes none; a backup failure injected through the reader seam makes the backup fail, the run still succeeds and a `job.log` warning was emitted; retention is applied |
| `TASK-162` | Cross-process refusal test: for each modifying operation (`backup`, `export`, `import`, `restore`, `delete`) a separate process (the existing `lock_holder` helper) holds `LockName::Game`; the operation fails with `RF-LIB-006` and a snapshot of `saves/` (names, sizes, SHA-256) is identical before and after; also a run job blocked inside the test-local fake runner (`tests/support/fake_engine.rs`) holds the lock in-process | `crates/reforge-core/tests/saves_active.rs` | `cargo test -p reforge-core --test saves_active` (the features flag is not needed: the helpers are test-local) | Five operations times two holders all give `RF-LIB-006` with detail `job active` and identical snapshots; after the holder exits each operation succeeds; `list` and `check_card` work while held |
| `TASK-163` | Privacy and independence tests: a sentinel string placed in the card and in a backup; run `Core::doctor` (the bundle under `diagnostics/`), render a compatibility report from the existing builders, and assert that neither output tree contains the sentinel content, any file name that exists under `saves/` (the card name and the backup ids) or any backup id; deleting every build directory leaves `saves/` byte-identical (`FR-SAVE-002`); `library remove` without `--everything` leaves `saves/` and with `RemoveScope::Everything` removes it; index recovery keeps saves | `crates/reforge-core/tests/saves_privacy.rs` | `cargo test -p reforge-core --test saves_privacy` | All assertions hold; the test lists the files it scanned so that an empty scan cannot pass |
| `TASK-164` | CLI command table and parser: add the `saves` group and its five leaves, the flags `--overwrite` (only `saves export`) and `--everything` (only `library remove`), make `--yes` required for `saves restore`, `saves delete` and for `library remove --everything` (table-driven instead of the string comparison on `library remove`), add `Invocation::overwrite` and `Invocation::everything`; update the existing `--yes` test that says it is accepted by `library remove` only, because the rule legitimately widens | `crates/reforge-cli/src/commands.rs`, `crates/reforge-cli/src/args.rs`, `crates/reforge-cli/tests/golden/` (help and reference goldens that list commands, re-blessed locally with `REFORGE_BLESS_GOLDEN=1` in this same commit) | `cargo test -p reforge-cli --lib` and `cargo test -p reforge-cli --test golden` | In the same commit as the table change, the fixed-list tests of `commands.rs` that the new group breaks are updated to the new rows and flags, never loosened: `commands_match_sdd_000_section_6_2_exactly`, `command_flags_are_exactly_build_game_and_yes_where_registered`, `no_unregistered_flag_appears_anywhere` (which today forbids the literal `--everything`) and the `help_contains...` tests; Group B of section 6.4 must already be present. New cases: the five commands parse; arity errors; `saves restore X ID` without `--yes` is a usage error naming `--yes`; `--overwrite` rejected outside `export`, `--everything` outside `library remove`; `--everything` without `--yes` rejected; a malformed `GameId` is rejected before the core opens; existing cases pass unchanged except the one named above |
| `TASK-165` | Backend and dispatch: add the six `saves_*` methods to `Backend` and the `unused_documents!` stand-ins, implement them in `core_backend.rs` over `Core::saves()` (type conversion, `BackupId::parse`, error conversion through the existing `convert`), dispatch in `app/mod.rs`; human and JSON rendering of each result (no path other than the typed destination or source) | `crates/reforge-cli/src/backend.rs`, `crates/reforge-cli/src/core_backend.rs`, `crates/reforge-cli/src/app/mod.rs`, `crates/reforge-cli/src/app/tests.rs`, `crates/reforge-cli/src/render/human.rs`, `crates/reforge-cli/src/render/json.rs`, `crates/reforge-cli/src/handlers/mod.rs` | `cargo test -p reforge-cli --lib app` | With the in-memory fake backend each command reaches the right method with the right arguments; a backend error renders its code and exit code (`RF-LIB-006` gives 1, `RF-IO-007` gives 30, `RF-SAVE-001` gives 1); `--json` output is one document |
| `TASK-166` | Wire `library remove --everything`: `library_remove` gets the scope, the core backend calls `RemoveScope::Everything` or `Entry`, the result carries `everything`; the human line states what was kept or removed | `crates/reforge-cli/src/backend.rs`, `crates/reforge-cli/src/core_backend.rs`, `crates/reforge-cli/src/app/mod.rs`, `crates/reforge-cli/src/render/human.rs`, `crates/reforge-cli/tests/wired_saves.rs` | `cargo test -p reforge-cli --test wired_saves everything` | Without `--everything` the card and backups survive and the line says saves were kept; with `--everything --yes` the game directory is gone; without `--yes` exit code 2 and nothing is removed; a held game lock gives `RF-LIB-006` |
| `TASK-167` | End-to-end CLI tests and goldens: the real binary on a temporary data directory with a game added from a synthetic image (existing helpers in `tests/support`), then each of list, backup, export, import, restore and delete as its own invocation, with `--json` and human output; refusal while a lock holder runs; every code appears in the registry check of `matrix.rs`, whose lists are extended for the new commands and codes; regenerate the help goldens (`REFORGE_BLESS_GOLDEN=1`, only locally) and add goldens for the saves outputs | `crates/reforge-cli/tests/wired_saves.rs`, `crates/reforge-cli/tests/golden.rs`, `crates/reforge-cli/tests/golden/` (new and changed files), `crates/reforge-cli/tests/matrix.rs` (the registry check and the list of commands and codes it enumerates) | `cargo test -p reforge-cli --test wired_saves --test golden --test matrix` | Round trip: backup, change card, restore gives the original card; export then import is byte-identical; delete then restore brings it back; exit codes 0, 1, 2 and 30 occur where section 6.4 says; goldens match; privacy scan of stdout and stderr finds no data-directory path; `help` lists the `saves` group |

## 9. Test strategy

- Unit tests live next to the code (`saves::names`, `atomic::copy`, `settings`, `error_table`); integration tests are the `tests/saves_*.rs` files of `reforge-core` and `tests/wired_saves.rs` of `reforge-cli`. All use `tempfile` data directories.
- Fixtures are built in test code from synthetic bytes (for example a repeating pattern with a sentinel string, a few hundred bytes to a few mebibytes; one 32 MiB case for the streaming test, read through a counting reader). They are not memory-card images and do not imitate any format: the project never interprets card contents, so the tests need none. No retail data, no engine, no network.
- Tests that need a size policy inject `CardPolicy` with made-up sizes; no test asserts a real card size (B-S1).
- Property tests (`proptest`, already a dev-dependency): `plain_save_name` never accepts a string containing a separator, `..`, a control character or a reserved device name, and `BackupId::parse(id.to_string()) == id` for generated ids; a backup then restore returns the original bytes for random contents and sizes up to 64 KiB.
- Malformed input: hostile corpus for names, manifests (too big, wrong version, wrong shape, hash not hex, name with separators, too many files), import sources (directory, link, empty, over cap, growing), tampered backups.
- Fault injection through seams, never through file permissions (an unreadable file is not deterministic on Windows): a reader factory that fails on the Nth open or read, a writer that reports disk full, a commit step that fails or races at the Nth call, an injectable clock for `BackupId`; the existing `FileOps` fault helpers are used for `write_versioned` of the manifest.
- Concurrency and refusal: the cross-process `lock_holder` helper and an in-process blocked fake run (`TASK-162`).
- Platform-specific cases (symlinks, sparse files, Unix modes) run where the platform allows and are skipped with an explicit message elsewhere; the skip counts are reported in the evidence. A skip on the platform of record is not allowed for the cases that guard a security property: the symlink case runs on Windows when the process may create links, and otherwise the evidence says so.
- The only tasks that use a fake engine are `TASK-160`, `TASK-161` and `TASK-162` (the run job), through the test-local `crates/reforge-core/tests/support/fake_engine.rs` (`FakeEngine`, `RunScript`, `FakeProcesses`) included with `#[path]` as `tests/run_job.rs` does; all other tasks need no engine.
- Not covered and why: real card contents and sizes (B-S1), the engine's side files (B-S2), quick saves (B-S3), real engine behaviour while it writes the card (B-S5), the GUI.

## 10. Security

Trust boundaries: the save files and backups under `games/<GameId>/saves/` are user data that the engine may have written; the import source and the export destination are user-chosen paths outside the data directory; `backup-manifest.json` is data on disk that an attacker (or an older or newer version) may have changed.

- Path confinement. All save paths derive from `DataDirLayout::saves_dir(&GameId)` with a validated `GameId`. A user-supplied entry name is never joined onto a path: it must equal the name of an entry in a fresh scan and must pass `plain_save_name` (1 to 128 bytes, no control characters, none of `/ \ : * ? " < > |`, no leading dot (the temp files of the atomic writer start with a dot), no trailing dot or space, not a Windows device name such as `CON`, `NUL`, `COM1` to `COM9`, `LPT1` to `LPT9` with or without an extension). A violation is `RF-IO-004`. Manifest names go through the same check before restore. The `BackupId` grammar is fixed, so a backup path cannot contain a separator. Proven by `TASK-152`, `TASK-156`, `TASK-158`, `TASK-159`.
- Links and special files. Scans and copies use `symlink_metadata` and, on Windows, the reparse-point attribute (D-18); a symbolic link (std also reports Windows junctions) or a special file is never opened for reading by a scan, never followed for a write or a delete, and is skipped and counted. The import source must be a regular file; after opening it, the handle's metadata is checked again (regular file, size) so that a swap between the check and the open is caught. The residual window on the import source (a user-owned file) is documented; the data-directory side is protected by the game lock. Proven by `TASK-154`, `TASK-157`, `TASK-159`.
- Caps (values are project limits, not claims about the card format): 64 MiB per file, 64 files and 256 MiB per backup, 4,096 scanned entries, 1 MiB manifest (checked on the file size before parsing), 128 bytes per name, retention at most 100 backups. Reads stop at the cap even when the file grows. Proven by `TASK-153`, `TASK-155`, `TASK-157`.
- Refusal while a run is active (D-2). Modifying operations and export take the game lock with a zero timeout; the run job holds it from before the card check until the engine exits. The lock is an operating-system advisory lock, so a crashed holder releases it, and it works across processes. Order of locks stays `game` only (saves operations never take the library lock), which cannot violate the order rule in `locks.rs`. Proven by `TASK-162`.
- Atomic writes. Every write into `saves/` or a backup directory goes through `copy_atomic` or `write_versioned` (temp, sync, rename, directory sync). A failed operation leaves the previous card in place; a failed backup leaves no manifest and is cleaned up. Restore stages (`copy_staged`) and verifies all files before the first `commit_staged`, and always holds a `pre-restore` backup; a rename sequence that fails part way reports `previous_backup` and the count renamed and is recoverable by restoring that backup. Export without overwrite commits create-new (D-17), so a file created meanwhile is never replaced. Proven by `TASK-153`, `TASK-155`, `TASK-158`.
- Backups before change. Import, restore and delete of a save file each back up the current files first; if that backup fails the operation does not proceed.
- No saves in reports or bundles. The diagnostic bundle (`doctor.rs`) is built from an allow-list: it reads only `games/<id>/identity.json` and `games/<id>/analysis.json` and a fixed list of settings keys (none of the new keys is in it, and the two new keys hold no path); the compatibility report is built from the typed `ReportInput` (`report/`), which has no saves field. This epic adds no field to either. `TASK-163` proves it with a sentinel scan, and the existing `report_privacy` golden tests keep proving the report side. Backup manifests contain names, sizes and hashes of save files, so they stay under `saves/` and are never read by the report or bundle code.
- Never logged or stored: save contents, absolute paths of the data directory, the source or destination paths beyond what the user typed (the CLI echoes the typed destination once in its own result). Event and error messages name the entry, never a path.
- Errors never include file contents. Hashes are of save files and appear only in the manifest and the command result.

## 11. Performance

- No hard time budget at this stage; saves are small and the operations are one-shot. Memory is bounded: copies and hashing use one 64 KiB buffer, no file is read whole except a manifest (at most 1 MiB). Backup of a 32 MiB fixture and restore of it are timed once in the evidence (`cargo test -p reforge-core --test saves_backup -- --nocapture`), not asserted, because timing assertions on shared machines are flaky.
- `list` reads directory metadata and at most 100 manifests plus the unmanaged ones up to the scan cap; listing 4,096 entries is covered by `TASK-154`.

## 12. Cross-platform

- Windows 11 x86-64 (platform of record for the evidence), Linux x86-64, macOS ARM64. No platform other than the one of the run is claimed.
- Rename over an existing file is atomic on Linux and macOS; on Windows `std::fs::rename` replaces an existing target but fails if another process holds the file open. That cannot happen for the card while the game lock is held, and the failure is `RF-IO-005`, with the previous file intact.
- Windows reserved device names, case-insensitive file systems and alternate data stream syntax (`:`) are handled by `plain_save_name` and by matching names exactly against the scan (a name that differs only in case does not match). Linux and macOS accept more characters than the rule allows; the stricter rule is used everywhere so that a data directory can move between systems.
- `hard_link` for the create-new commit (D-17) works on NTFS, ext4 and APFS; where a file system refuses it the exclusive-placeholder fallback is used.
- Directory sync after rename is best-effort on Windows (already the behaviour of `write_atomic`); the residual risk is documented there.
- Modes: new files are 0600 and new directories 0700 on Unix; Windows uses the profile's inheritance.
- Timestamps are UTC with seconds precision (`utc_from_unix`); a file system that cannot report a modification time gives `modified_at: null`.
- Output uses `\n` only; relative names use `/` on every platform (`backups/<BackupId>`).
- Symlink and sparse-file tests depend on privileges and file-system support and say so when they skip (section 9).

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0, no output |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0, no failed or ignored test added by this epic |
| AC-4 | Registry and table agree | `cargo test -p reforge-core error_table` | Passes with the count at the branch point plus 4 codes; the Group A rows of section 6.4 are in the same commit as the code; `cargo test -p reforge-core --lib` passes |
| AC-5 | List with size and time (`FR-SAVE-003`) | run separately: `cargo test -p reforge-core --test saves_list`; `cargo test -p reforge-cli --test wired_saves list` | Five entries for two cards and three backups, each with size and time, in the core and in the CLI output |
| AC-6 | Backup and retention (`FR-SAVE-004`) | run separately: `cargo test -p reforge-core --test saves_backup`; `cargo test -p reforge-core --test saves_run auto_backup` | Backup equals the card; with retention 3 a fourth backup removes the oldest; one automatic backup per build |
| AC-7 | Restore with pre-backup (`FR-SAVE-005`) | run separately: `cargo test -p reforge-core --test saves_restore`; `cargo test -p reforge-cli --test wired_saves restore` | Restore without `--yes` exits 2 and changes nothing; confirmed restore leaves a `pre-restore` backup |
| AC-8 | Export and import round trip (`FR-SAVE-006`, structural part) | run separately: `cargo test -p reforge-core --test saves_export`; `cargo test -p reforge-core --test saves_import` | Byte-identical card; hostile sources refused with `RF-IO-007` and nothing changed |
| AC-9 | Card check before launch (`FR-SAVE-007`, with the injected policy only) | `cargo test -p reforge-core --test saves_run card` | Run fails with `RF-IO-007`, the file is unchanged, the detail names a backup |
| AC-10 | Saves excluded and deletion confirmed (`FR-SAVE-008`) | run separately: `cargo test -p reforge-core --test saves_privacy`; `cargo test -p reforge-core --test saves_delete`; `cargo test -p reforge-cli --test wired_saves everything` | No sentinel in bundle or report; delete needs the exact name; `library remove` keeps saves unless `--everything --yes` |
| AC-11 | Refusal while the game is in use (`FR-SAVE-009`) | `cargo test -p reforge-core --test saves_active` | Five operations refused with `RF-LIB-006` under both holders, snapshots identical |
| AC-12 | Saves independent of builds (`FR-SAVE-002`) | `cargo test -p reforge-core --test saves_privacy independent` | Deleting every build leaves `saves/` identical |
| AC-13 | CLI conventions (`FR-CLI-012`) | run separately: `cargo test -p reforge-cli --lib`; `cargo test -p reforge-cli --test wired_saves`; `cargo test -p reforge-cli --test golden`; `cargo test -p reforge-cli --test matrix` | Output, exit-code and error-code tests pass; every new code is in SDD-000 section 8.1 with its exit code |
| AC-14 | Streaming copy is bounded and atomic | `cargo test -p reforge-core atomic::copy` | Passes, including the cap, the failure, disk-full, create-new race and counting-reader cases |
| AC-15 | One dependency edge added, nothing else | `git diff <branch point>..HEAD -- Cargo.lock crates/reforge-core/Cargo.toml crates/reforge-cli/Cargo.toml` | Only the `sha2` line in the core manifest and the matching dependency edge in `Cargo.lock`; no new package |
| AC-16 | File scope respected | `git diff --stat <branch point>..HEAD` | Paths limited to `crates/reforge-core/` and `crates/reforge-cli/` |
| AC-17 | No `unsafe`, no panic on external data | search for `unsafe`, `unwrap(` and `expect(` outside `#[cfg(test)]` in the new and changed files | No match on external-data paths (an infallible case needs a comment saying why) |
| AC-18 | Blocked parts not guessed | search the diff for a literal memory-card size other than test-injected values and for any engine side file name | No match outside tests; `accepted_sizes` defaults to `None` |

## 14. Required evidence

Outputs of AC-1 to AC-18 (summarised); test counts for `reforge-core` and `reforge-cli` before and after; the list of new test files and the number of tests in each; the hostile corpus lists (names, manifests, import sources) as counts; platform and the skipped platform-specific cases with the reason; the timing of the 32 MiB backup and restore (informational); the dependency change (`sha2`, exact version, `Cargo.lock` edge); the help golden diff; the deviations of section 6.1 as implemented. Evidence is metadata only: no card contents, no hashes of real files.

## 15. Definition of done

- Every task committed separately, in order, each green on its own.
- Every acceptance criterion run again at the final commit and passing.
- No file outside the file scope changed (`git diff --stat` against the branch point shows only allowed paths).
- Public contracts of section 7 exist with exactly the listed names.
- The Group A SDD-000 rows of section 6.4 are in the `TASK-150` commit; Group B rows are in place before the task that first needs them.
- Hand-off written; no background process left running.
- The hand-off proposes, for the orchestrator to edit: the SDD-040 section 8.1 reconciliation (D-1, D-3, D-8), an SDD-050 `saves` section, the roadmap row (target `v0.2.0`, size L, block `TASK-150` to `TASK-167`), the traceability rows of `FR-SAVE-*` (task identifiers and the blocked parts), the CLI reference, and a CHANGELOG entry.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The real card sizes or the engine's side files turn out to conflict with the structural-only checks (for example the engine keeps an extra file that must not be restored over a newer card) | Medium | Medium | Everything other than `card.ps2` is treated uniformly and always backed up first; B-S1 and B-S2 close with one constant and one scan rule; the pre-restore backup makes any restore reversible |
| `rename` over a card still open by another process fails on Windows | Low | Medium | The game lock excludes the engine; the failure is `RF-IO-005` with the old file intact; tested with an open handle in `TASK-153` where the platform allows it |
| Retention deletes a backup the user wanted | Medium | Medium | Default 5, range 1 to 100, deletion only after a successful new backup, the restore source is never pruned, the CLI result lists `pruned` ids |
| Another epic changes `settings.rs`, `commands.rs`, `args.rs` or `backend.rs` at the same time | Medium | Medium | Section 19: serialise integration; the rebase conflicts are mechanical |
| The pre-run backup slows or breaks a launch | Low | Medium | A failure only warns (D-11); data size is capped at 256 MiB |
| A hidden dependency of the CLI on the string `library remove` in the parser (`TASK-164`) breaks goldens | Low | Low | Table-driven change with the existing golden and argument tests |
| The premise that EPIC-005 and EPIC-007 are integrated as described is false on `release/v0.2.0` | Low | High | Stop condition 1 and the checks of section 17 |

## 17. Stop conditions

The senior stops and reports (reason, what was tried, options, recommendation) instead of improvising when:

- A premise of this epic is false. Check before `TASK-150`: `crates/reforge-core/src/locks.rs` has `LockName::Game` and `LockManager::with_timeout`; `crates/reforge-core/src/run.rs` takes the game lock for the whole run and passes `saves/card.ps2`; `LibraryStore::remove` uses a zero-timeout game lock and `RemoveScope::Everything` deletes `games/<GameId>/`; `crates/reforge-core/src/atomic.rs` exports `cleanup_stale_temps`; `crates/reforge-cli/src/commands.rs` has the `COMMANDS` table; the SDD-000 rows of section 6.4 exist.
- The SDD-000 additions are missing or differ from section 6.4.
- A change outside the file scope, or a dependency other than `sha2` at the allow-listed version, would be needed.
- Implementing a task would need the real engine, a real memory card, a card format or size, or any game data (B-S1 to B-S5): record it, do not guess.
- A task still fails after three reasoned attempts at its cause.
- A test would have to be disabled, skipped (beyond the platform cases of section 9) or weakened to pass.

## 18. Rollback

Discard the branch before integration. After integration the orchestrator reverts the task commits in reverse order (`TASK-167` first); each commit builds on its own. Reverting leaves no stored data of the application behind except what a user created: backup directories and `backup-manifest.json` files under `saves/backups/` (schema version 1) remain on disk and are ignored by the reverted code, which treats `saves/backups/` as an ordinary directory it never touches. That is the one thing that makes a revert after release unsafe in spirit: a user who relied on automatic pre-run backups loses the automation but keeps the files. The two settings keys disappear from the schema; a `settings.toml` that already contains them would then be rejected as an unknown key (`RF-CFG-001`), so a revert after release needs a migration note. Before integration neither applies.

## 19. Parallelisation

- Depends on the integrated `EPIC-007` (core), `EPIC-004` (run request and fake engine) and `EPIC-005` (CLI skeleton), all in `v0.1.0`.
- File-scope overlap with other epics that edit the same files: `EPIC-009` (settings keys in `settings.rs`), `EPIC-011` and `EPIC-012` (new commands in `commands.rs`, `args.rs`, `backend.rs`, `core_backend.rs`, new codes in the registry). These must not be integrated at the same time as this one; the orchestrator integrates one at a time and rebases the next. `EPIC-010` touches `run.rs` and `layout.rs`, which the other epics do not need to change.
- The new registry rows of section 6.4 and those of `EPIC-011` and `EPIC-012` (`RF-LIB-010` and similar in SDD-040) must be allocated together so that numbers are not reused; this plan uses a new area `SAVE` precisely so that it does not compete for `RF-LIB-NNN`.
- Waits for it: the GUI saves screens (`EPIC-008` follow-up), the MCP server tool list (`EPIC-019`, read-only listing first).
- The orchestrator integrates first the optional Group B SDD-000 commit of section 6.4, then this branch.
- `EPIC-009`, `EPIC-011` and this epic are integrated one at a time, in either order, and all three touch `error.rs`, `table.rs`, settings `KEYS`, `commands.rs` and the goldens. Every count in this plan is "the count at the branch point plus N" (error codes plus 4, settings keys plus 2, `COMMANDS` plus the `saves` group). After each rebase the senior re-verifies and records: `cargo test -p reforge-core --lib`, `cargo test -p reforge-cli --lib`, `cargo test -p reforge-cli --test golden`; goldens are re-blessed only when the diff is exactly this epic's lines. The `RF-SAVE` area and the `saves` group are new names, so no number or command is contested.

## 20. Hand-off for review

The reviewer receives only: this epic, its acceptance criteria, the public contracts of section 7, the diff against the branch point and the final commit identifier. The senior's hand-off lists:

- The commits, one per task, with the verification result of each.
- Each acceptance criterion as pass or fail with the command output summary.
- The dependency change (`sha2`, exact version, reason) and the `Cargo.lock` note.
- Deviations from the epic with the reason, and open questions.
- Which parts stayed BLOCKED (B-S1 to B-S5) and what the unblocking facts would change in code (the `CardPolicy` default, the scan rule for side files, the listing kinds).
- What was not verified: the real engine, real card sizes and contents, other operating systems, the GUI.

Review severities: BLOCKER, CRITICAL, HIGH, MEDIUM, LOW, NIT, PRE-EXISTING. Approval applies to one commit.
