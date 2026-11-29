# EPIC-025: edits to the shared definitions

> **Proposed text, NOT applied to the SDDs.** This file only holds wording for a later merge by the orchestrator. No SDD, rule or registry was changed by adding it. The checks below keep the state seen on 2026-11-28; `epic/021-in-game-menu`, `epic/013-input-app` and `epic/024-macos` have since been partly integrated into `release/v0.6.0`, so the anchors must be checked again before merging.

Exact text for the orchestrator to merge **before `TASK-472`** (the registry drift tests read SDD-000, so the rows must exist first). Nothing here is applied. Anchors are neighbouring rows, not line numbers, because `epic/021-in-game-menu`, `epic/013-input-app` and the EPIC-023 plan edit the same files; insert at the anchor on whichever branch is current.

Checks made on 2026-11-28 against `release/v0.6.0`, `epic/021-in-game-menu`, `epic/013-input-app`, `epic/024-macos` and the EPIC-023 plan branch:

- `RF-OUT-001` to `-003` and `RF-NET-004` are used nowhere (`RF-NET-004` is the first free `NET` number; EPIC-023 uses its own area `UPD`, `RF-UPD-001` to `-007`).
- `RF-ENGINE-010` to `-013`, `-020`, `-021`, `-030` and `-040` were numbers of earlier drafts of SDD-030 section 12 and SDD-050 section 7. They are not codes of the program or of SDD-000 (plan 004 D-2: SDD-000 wins, and those documents now use `RF-ENGINE-001` to `-009`), and they are not reused. EPIC-024 D-10 fixes "unsupported system" as `RF-ENGINE-001` (exit 20), so this epic adds no engine code.
- Area `OUT` is new. SDD-000 section 8 lists the areas, so the sentence changes. EPIC-021 adds `SAVE` to that sentence and EPIC-023 adds `UPD`; the merged sentence must hold all of them.
- The new job kind, event and settings key are additive. Consumers that match exhaustively (CLI renderers, the app's job view, `exit_code_for` and its table test, the registry drift test, the SDD-050 exit table test) are changed in the task that adds the contract (`TASK-472`, `TASK-477`, `TASK-478`); the plan lists them.

## SDD-000 (shared definitions)

### Section 4, job kinds: add a row after `scan`

```text
| `simple-build` | `make`, the launcher's Build button | `games/<GameId>/identity.json` and `analysis.json`, `builds/<GameId>/<BuildId>/`, `engine/<12 digits>/` on first use, and one new folder in the folder the user chose | `job.*`, `simple.phase`, `engine.download.progress`, `engine.verify.result`, `build.stage` |
```

### Section 6.2, commands: add a row after `reforgeon build <GameId>` (or after the last row, if the table has been reordered)

```text
| `reforgeon make <image> --out <folder> [--allow-download]` | Prepare the build tools if needed (only with `--allow-download`), import, identify, analyse and build the game, then save a game folder inside `<folder>`. The disc image is only read; nothing in `<folder>` is replaced or deleted. Fails on a system that cannot build games before doing anything | `simple-build` | The `simple-result` object (SDD-040 section 3.2) |
```

In the sentence that follows the table ("Additional flags are limited to those in the table (...)"), add `--out` and `--allow-download` to the list, and one clause: "`--out` and `--allow-download` are valid only for `make`; `--allow-download` never overrides `--offline` or `REFORGEON_OFFLINE`."

### Section 6.3, exit codes

Replace the cells of two rows:

```text
| 30 | I/O error | `RF-IO-*`, `RF-OUT-*`, `RF-ENGINE-009` |
| 50 | Network needed but disabled, or a download that was not agreed | `RF-NET-001`, `RF-NET-004` |
```

### Section 7.2, events: add a row after `build.stage`

```text
| `simple.phase` | `phase` (`prepare`, `read`, `check`, `build`, `save`), `index` (integer 1 to 5), `of` (integer, 5), `status` (`started`, `ok`, `failed`, `skipped`), `duration_ms` (integer or null until `ok` or `failed`) | A phase of a `simple-build` job. A phase that is not needed (`prepare` on a prepared engine) is `skipped` |
```

The rules under section 7.2 stay: a consumer shall tolerate unknown events.

### Section 8, error code areas

Change the sentence to (keeping every area the current branch already lists; `UPD` and `SAVE` shown because their epics add them):

```text
Format `RF-<AREA>-NNN`. Areas: `DISC`, `ELF`, `ENGINE`, `LIB`, `SAVE`, `CFG`, `IO`, `NET`, `PATCH`, `UPD`, `OUT`. Codes are stable strings; the message text may change, the code and its meaning never. A retired code is never reused.
```

### Section 8.1, registry: add after `RF-NET-003` and before the `PATCH` rows

```text
| `RF-NET-004` | A download is needed and was not agreed (`reforgeon make` without `--allow-download`, or a job started without the user's consent); offline mode is `RF-NET-001` | 50 |
```

and a block of rows for the new area, after the last row of the current file order (or after `RF-IO-007`, as the maintainer's current order prefers):

```text
| `RF-OUT-001` | The output folder was refused or the output name could not be placed. The detail is one of a fixed list: missing, not a folder, not local, link, unsupported character, name taken, drive cannot hold the files | 30 |
| `RF-OUT-002` | The output path would be too long (more than 240 characters on Windows) | 30 |
| `RF-OUT-003` | The build output cannot be saved safely (a link, device or other entry in it, a missing listed file, a size or count over the cap, or a file that changed while it was copied) | 30 |
```

`RF-IO-002` (permission denied) and `RF-IO-003` (no space) are reused for the output step. No `RF-ENGINE-nnn` row is added.

### Section 9.1, configuration keys: add a row after `paths.library_dirs`

```text
| `paths.output_dir` | string (absolute path) | `""` | global | The folder last used to save a game folder. Written only after a successful save; offered again when it still passes the path screening, otherwise dropped. Hidden from the settings screen; a path, redacted in reports and diagnostics |
```

The row of `engine.commit` already says "the commit pinned by the release". No change; `TASK-471` makes the code match it. Add the word "global" for the key `network.auto_update` only in EPIC-023's edit, not here.

### Section 10.2, stored file schemas: add a row after `backup-manifest.json`

```text
| `reforgeon-export.json` (in an exported game folder, not in the data directory) | 1 |
```

### Section 11, new subsection 11.10 after `backup-manifest.json`'s subsection

```text
### 11.10 Exported game folder and `reforgeon-export.json`

A successful `simple-build` creates one folder inside the folder the user chose, named by the game serial (`SLUS-00000`, then `SLUS-00000 (2)` and so on; an existing name is never reused). It is created as `reforgeon-part-<JobId>` and renamed when complete. It is outside the data directory and is the user's own; the program never modifies or deletes it after the job ends.

    <SERIAL>/
      Start <SERIAL>.cmd      Windows start file (absent when the data directory name is not safe to write into it)
      native/                 the runner and the files named by the exact list of EPIC-025 section 6.3
      game/                   the per-game folder of the build (the runner writes into it)
      saves/                  memory card of this folder only (card.ps2); empty when made
      README.txt              plain-words description and limits
      reforgeon-export.json     the record below

`reforgeon-export.json`: `schema_version` (1), `game_id`, `build_id`, `engine` (`kind`, `commit`, `toolchain_manifest_sha256`), `disc_sha256` (the image hash that names the private disc copy), `created_at` (UTC, RFC 3339), `bytes`, `files`, `start_file` (boolean), `needs_reforgeon_data_dir` (always true). No host path and no game content. The folder works only on the computer that made it and only while the data directory and its private disc copy exist. It is made from the user's disc and is for the user's own use; the project never distributes it.
```

The indented block above is shown with four spaces only to keep this document's code fences simple; in SDD-000 it is a fenced `text` block.

## SDD-030 (engine contract)

### Section 10, running: add a paragraph after the one that ends "the run-time path the spike did not exercise"

```text
An exported game folder (SDD-000 section 11.10) is started by a generated start file, not by the adapter. The start file runs `native\ps2run.exe` from `game\` with the same arguments as `run_spec` gives for a build in the data directory, with the disc argument pointing to the private copy in `cache/disc` and the card argument pointing to its own `saves\card.ps2`, and puts the toolchain's compiler folder first on `PATH`. The arguments of the start file are derived from `run_spec` and a test compares the two, so an argument added to `run_spec` reaches the start file. What a copied runner needs at run time: the thread library (`libwinpthread-1.dll`, found through `PATH`; not linked in unless `PS2_WIN_STATIC` is on), `SDL2.dll` beside it, `dxcompiler.dll` and `dxil.dll` beside it when present, a writable `game\` (live libraries, logs, key bindings), and, for code it meets at run time, a compiler found through `PS2_VU_CXX`, `compiler\` beside the runner, the absolute path baked in at build time, `CXX` or `PATH`, in that order. None of this is a change to the engine.
```

### Section 12, failure modes: no row is added

Add one sentence under the table: "The `RF-ENGINE-001` to `RF-ENGINE-009` rows follow SDD-000 and the code of the engine crate; the older numbers `RF-ENGINE-010` to `-013`, `-020`, `-021`, `-030` and `-040` are not codes of the program. An operating system without a pinned toolchain is `RF-ENGINE-001` (EPIC-024 D-10); the launcher also checks it before any request (SDD-040 `simple_support`)."

## SDD-040 (core)

### Section 3.1, facade: add after `report`

```rust
    // simple build flow (EPIC-025)
    pub fn simple_support(&self) -> Support;                                            // no I/O; Windows x86-64 only today
    pub fn simple_plan(&self, image: &Path) -> Result<SimplePlan, CoreError>;           // no network, no job
    pub fn simple_check_output(&self, parent: &Path, image_bytes: u64) -> Result<OutputCheck, CoreError>;
    pub fn simple_build(&self, req: SimpleRequest) -> Result<JobHandle, CoreError>;     // job `simple-build`
```

and in `JobRequest` add `SimpleBuild { request: SimpleRequest }`.

### New section 3.2 after 3.1: types and result of the simple flow

```text
Support { Available, UnavailableOnThisSystem }
OutputCheck { folder, free_bytes (optional), needed_bytes, synced_online }
DownloadConsent { NotGiven, Given }   Given allows one run to download; it never overrides offline mode
SimpleRequest { image, output_parent, download }
DownloadItem { name, file, host, size_bytes, cached }
DownloadBlock { OfflineFlag, Configuration }
EngineNeed { Ready, Download { items, remaining_bytes, installed_estimate_bytes }, NotConfigured, UnsupportedSystem }
SimplePlan { engine, blocked (optional), space }
SpaceReport { needed_bytes, free_bytes (optional), drive, estimate_is_partial }

`simple-result` (job result, schema_version 1): game_id, build_id, output_dir (absolute path; redacted in reports),
folder_name, bytes, files, elapsed_ms, start_file, synced_online, leftover (name or null), warnings (fixed sentences),
phases (list of { phase, status, duration_ms }).
```

Behaviour, in one list: `simple_plan` and `simple_support` never open a connection; `simple_build` without `DownloadConsent::Given` on an unprepared engine fails with `RF-NET-004` before any request; offline mode fails with `RF-NET-001` whatever the consent; the phases are `prepare`, `read`, `check`, `build`, `save`; an existing `RF-LIB-002` (already added) continues; nothing in the chosen folder is replaced or deleted and the only deletion is the job's own staging folder (EPIC-025 section 6.3).

### Section 6.1, job classes: change the Heavy row

```text
| Heavy | `engine-prepare`, `build`, `simple-build` | One at a time across the whole data directory (CPU, disk, and the engine root are exclusive) |
```

### Section 9.2, locks: add one sentence after the lock-order sentence

```text
A `simple-build` job takes the engine lock alone for its `prepare` phase, the library lock briefly for `read`, and from `check` on the game lock, with the engine lock under it for `build`, so the order above holds; it holds no lock between phases that it does not hold in the existing jobs.
```

### Section 9.3 or a new 9.6: the private disc copy

```text
The private disc copy `cache/disc/<image hash>.iso` may be in use by a game started from an exported folder (SDD-000 section 11.10). A build or run shall not remove or rewrite an existing copy whose hash is right, and no cache cleanup, uninstall helper or diagnostic tool shall delete a file of `cache/disc` without the user's explicit request naming it.
```

### Section 11, error handling: add under the table

```text
The registry in SDD-000 section 8.1 wins. For the simple build flow: `RF-OUT-001` to `RF-OUT-003` (exit 30) report the output step; `RF-NET-004` (exit 50) reports a download that was not agreed; `RF-IO-002` and `RF-IO-003` are reused for a folder that cannot be written and a full drive.
```

## SDD-050 (command line)

### New section 6.10 after 6.9 (`reforgeon doctor`)

```text
### 6.10 `reforgeon make <image> --out <folder> [--allow-download]`

Runs the whole flow of the launcher's Build button: prepare the engine if needed, import, identify, analyse and build the game, then save a game folder inside `<folder>`. It is the command-line face of `Core::simple_build`.

| Flag | Behaviour |
| --- | --- |
| `<image>` | A disc image path (screened like every user path) |
| `--out <folder>` | Required. An existing local folder. One new folder is created inside it; nothing in it is replaced or deleted |
| `--allow-download` | Allows this run to download the build tools if they are missing. Without it a missing engine fails with `RF-NET-004` (exit 50) after printing the plan: names, sizes and hosts. It never overrides `--offline` or `REFORGEON_OFFLINE` (exit 50, `RF-NET-001`) |

Before doing anything the command checks that this system can build games (`simple_support`); if not it prints the sentence of the launcher, makes no request and exits with 20. The plan is printed in the first lines (human mode) or as the first event (`--json`). Events: the usual job events and `simple.phase`; the result is the `simple-result` object. Exit codes follow section 7 and SDD-000 section 6.3; `RF-OUT-*` is exit 30.

Example, human mode (values fictional):

    $ reforgeon make disc.iso --out D:\Games
    plan: download needed, 10 files, 360,947,417 bytes; run again with --allow-download
    error: a download is needed and was not agreed [RF-NET-004]
```

### Section 7, exit codes and error mapping: add to the table

```text
| RF-OUT-001 to RF-OUT-003 | 30 |
| RF-NET-004 | 50 |
```

and in the row that lists `RF-IO-xxx, RF-ENGINE-009` keep it as is (it was `RF-ENGINE-030` in earlier drafts). The mapping stays one exhaustive function with a table test (`TASK-478`).

## Documents outside the SDDs

- `.agents/rules/dependencies.md` and `THIRD_PARTY_NOTICES.md`: the rows of plan section 6.5.4.
- `docs/prds/`: the five proposed requirements `FR-FLOW-001` to `FR-FLOW-005` of plan section 4.2 and their rows in `docs/prds/traceability.md`.
- `docs/engine/export-smoke.md` is written by `TASK-470` itself.

## Second set, 2026-11-29: the safe copy (D-094 to D-117, ADR-0021)

> **Proposed text, NOT applied to SDD-000.** The first set above has since been merged into the SDDs. This second set holds the text that must wait for the code, because a test or the code mirrors it. The normative text is plan section 6.3.2. A part of the decisions that does not touch a table that code mirrors was written straight into SDD-000 section 7.2 (rules) and section 11.10, SDD-040 section 3.2 and SDD-050 section 6.10, each marked "agreed, not implemented".

Checked on 2026-11-29 against `release/v0.8.0` (`452f148`): the rows of SDD-000 section 8.1 that start with `` | `RF- `` are read by `error::tests::error_table_matches_sdd_registry` and by `error_table_has_no_duplicate_codes` (codes and their count) in `reforgeon-core`, by `sdd_registry` in `crates/reforgeon-cli/tests/matrix.rs` (the code cell and the exit cell, found by splitting the row at `|`, so a description must hold no `|`), and by the registry test of `reforgeon-disc` (`include_str!`). Section 9.1 is read by `settings_registry` and `settings_registry_drift`. **No test reads the description cell of `RF-OUT-001`**, but `crates/reforgeon-core/src/table.rs` repeats it as `meaning`, and the two must stay equal. The text below is merged in the commit that changes `table.rs`, `Reason` and the tests (`TASK-474`).

### SDD-000 section 8.1: replace the row of `RF-OUT-001`

```text
| `RF-OUT-001` | The output folder was refused or the output name could not be placed. The detail is one of a fixed list: missing, not a folder, not local, link, unsupported character, name taken, drive cannot hold the files, not this job's folder, too many temporary folders, search not finished | 30 |
```

The three new reasons are agreed: `not this job's folder` (D-100 a), `too many temporary folders` (the limit of 3, D-094 b, D-110 a) and `search not finished` (D-095 c, D-110 a, D-111 a). The exit code stays 30 and no new code is added, so no exit table, count or test of codes changes. **Why this row is not applied to SDD-000 now:** the maintainer allowed it only if no test reads the text. No test reads the description cell (checked above), but `crates/reforgeon-core/src/table.rs` holds a copy of the same meaning, and that copy changes with the code of `TASK-474` (the enum `Reason`, its `as_str` and the tests). If SDD-000 changed first, the registry would say something that the code does not do, and this branch must not claim that. The row and `table.rs` change in the same commit.

### SDD-000 section 11.10, SDD-040 section 3.2, SDD-050 section 6.10

Already written, as "agreed, not implemented". No more text waits here.

### The lists of fixed reasons that code and tests keep

The code must change these lists in the same commit as the text above (`TASK-474`, `TASK-481`): `Reason` and `Reason::as_str` in `output/target.rs`; the `meaning` of `RF-OUT-001` in `table.rs`; the uses of `Reason::Link` for an identity or marker mismatch in `output/copy.rs`; the asserts of `crates/reforgeon-core/tests/output_hostile.rs` for a marker of another job, a missing marker, a marker that changes while the rename waits, a marker that changes with the first collision and a folder that took the staging name; the reason rows and test of the plain text catalogue (`TASK-481`); the copy deck keys `folder.foreign`, `folder.limit` and `folder.search`; and `MAX_FOLDERS` in `output/select.rs` (80 becomes 79, D-116 a).
