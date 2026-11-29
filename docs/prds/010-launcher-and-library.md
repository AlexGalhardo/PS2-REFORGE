# PRD 010: Launcher and library

## Summary

- Covers importing a disc image, the library index, game states and the GUI library, detail and first-run screens.
- Import opens images read-only, derives the `GameId` from disc content, and never modifies the user's file.
- CLI and GUI share the same state names (with the one exception in `FR-LIB-002`) and the same operations through the core.
- The GUI follows the GUI design gate; the library views are M2, the import and build flow is M1.
- This PRD holds 21 requirements (`FR-IMPORT-001` to `008`, `FR-LIB-001` to `011`, `NFR-LIB-001` and `002`).

## Scope

Importing disc images (ISO, and CHD through the disc library), identifying them, storing them in the library, showing and filtering them, and keeping the library file safe. Building is in PRD 020, running in PRD 030, per-game settings in PRD 040.

## Game states

| State | Meaning |
| --- | --- |
| `imported` | Identified and in the library; not analysed |
| `analysis-pending` | Analysis queued |
| `analyzing` | Analysis job running |
| `building` | Build job running |
| `build-failed` | The latest build failed; earlier builds remain usable |
| `built` | A build exists; compatibility not yet judged |
| `playable`, `experimental`, `unsupported` | Derived from the compatibility level (see PRD 030, `FR-COMPAT-010`) |
| `running` | The game process is alive |
| `update-available` | The newest build was made with another engine reference than the pinned one |

## Out of scope

- Cover art or title databases shipped with the product: the platform does not ship or download game art; the user may add a local image.
- Online library sync or accounts.

## Requirements

Each requirement is one testable statement. Milestones M1 to M5 and phases are defined in PRD 000; priorities are must, should or could. Epic identifiers are provisional and are fixed in the roadmap stage. Traceability to decisions, design documents and verification is in `traceability.md`.

| ID | Requirement | Milestone | Priority | Epics | Acceptance criterion |
| --- | --- | --- | --- | --- | --- |
| `FR-IMPORT-001` | The platform shall import a disc image in ISO or CHD format by file path from the CLI and by file selection or drag-and-drop in the GUI. | M1 | must | EPIC-002, EPIC-007, EPIC-008 | `reforgeon library add <image>` on an ISO and on a CHD fixture each creates a library entry in state `imported`; the GUI flow produces the same entry. |
| `FR-IMPORT-002` | The platform shall derive the `GameId` and `disc_version` from the disc content (`SYSTEM.CNF`), never from the file name. | M1 | must | EPIC-002 | Renaming a fixture image changes neither its `GameId` nor its `disc_version` in `identity.json`. |
| `FR-IMPORT-003` | The platform shall open every user disc image read-only and shall never modify, rename or move it. | M1 | must | EPIC-002, EPIC-004 | After import, analysis, build and run, the image file has an unchanged SHA-256, size, modification time and attributes, and its hard-link count is unchanged. |
| `FR-IMPORT-004` | The platform shall reject an unreadable, truncated, unsupported or non-PS2 image with the stable error code and exit code defined for the case, leaving the library unchanged. | M1 | must | EPIC-002, EPIC-005 | Fixture images return exit code 10 (invalid or unreadable), 11 (unsupported format) and 12 (not a PS2 disc) with an `RF-DISC-NNN` code in the JSON error, and `library.json` is byte-identical afterwards. |
| `FR-IMPORT-005` | The platform shall compute the image SHA-256 by streaming with memory use that does not grow with image size, and shall report progress while doing so. | M1 | must | EPIC-002 | Hashing two fixtures that differ tenfold in size shows peak memory within 10 percent of each other, and `job.progress` events are emitted during the run. |
| `FR-IMPORT-006` | The platform shall detect an image that is already in the library by image hash and `GameId` and shall not create a second entry for it. | M1 | should | EPIC-007 | Adding the same fixture twice leaves one entry and returns a non-error result naming the existing `GameId`; adding a different image with the same `GameId` records it as an additional image of that game. |
| `FR-IMPORT-007` | The platform shall scan the folders listed in `paths.library_dirs` and import the disc images found, skipping files that are not supported images. | M2 | should | EPIC-007, EPIC-009 | A folder with three fixture images and two unrelated files yields three entries and logs two skipped files. |
| `FR-IMPORT-008` | The platform shall store the image path and hash without copying the image, and shall mark an entry whose image is missing or changed and offer to relocate it. | M2 | should | EPIC-007, EPIC-008 | Moving a fixture image makes `library show` report an image-missing condition; relocating to the same file clears it, and relocating to a file with a different hash is refused. |
| `FR-LIB-001` | The platform shall keep a library index with one entry per `GameId` in `library.json`, carrying a `schema_version`, that survives restarts of the application. | M1 | must | EPIC-007 | After `library add` and a process restart, `library list --json` returns the entry; `library.json` contains `schema_version`. |
| `FR-LIB-002` | The platform shall use the same game state names in the CLI and the GUI: `imported`, `analysis-pending`, `analyzing`, `building`, `build-failed`, `built`, `playable`, `experimental`, `unsupported`, `running`, `update-available`. One exception, approved on 2026-11-28: library tiles, rows and the game page header of the launcher may show the plain words of `docs/design/launcher-reforgeon.md` section 7.9, with the canonical name in Details and in the accessible description. | M1 | must | EPIC-007, EPIC-008 | Every state value in `library show --json` belongs to the set above, and a GUI test shows the canonical name in Details and in the accessible description for each state reached, and the plain word of section 7.9 on tiles, rows and the game page header. |
| `FR-LIB-003` | The platform shall allow only the defined transitions between game states and shall return a `running` game to its previous state when the game process ends. | M1 | must | EPIC-007 | A table-driven test covers each state pair; undefined transitions are rejected with an `RF-LIB-NNN` error and a game that exits returns to its previous state. |
| `FR-LIB-004` | The platform shall provide the commands `library add`, `list`, `show` and `remove`, where `remove` deletes the library entry but never the user's disc image. | M1 | must | EPIC-005, EPIC-007 | After `library remove <GameId>`, the entry is gone and the image file is present with an unchanged hash. |
| `FR-LIB-005` | The platform shall store all application data under one data directory chosen by `--data-dir`, `REFORGEON_DATA_DIR` or the platform default, using the layout in the shared definitions. | M1 | must | EPIC-007, EPIC-005 | With `REFORGEON_DATA_DIR` set to a temporary directory, a full identify, analyse and report run creates files only under that directory. |
| `FR-LIB-006` | The GUI shall present the library as a grid and as a list with search by name and serial, filtering by game state and compatibility level, and sorting. | M2 | must | EPIC-008 | A GUI test with 20 fixture entries applies each search, filter and sort and checks the visible set. |
| `FR-LIB-007` | The GUI shall provide a game detail view with identity, state, compatibility level, builds, last-played date, settings, saves, patches, mods and reports. | M2 | must | EPIC-008 | A GUI test opens the detail view for a fixture game and finds each of the listed sections populated or marked empty. |
| `FR-LIB-008` | The platform shall let the user set a display name and a cover image from a local file for each game, and shall not ship or download cover art. | M2 | should | EPIC-008, EPIC-007 | Setting a name and a local image persists across restart; the release-content check finds no cover images, and no network connection is made to obtain art. |
| `FR-LIB-009` | The platform shall keep several builds per game, let the user choose the active build, and let the user delete an inactive build while showing its disk usage. | M2 | should | EPIC-007, EPIC-008 | Two builds of a fixture game exist, switching the active build changes the one `run` uses, and deleting the inactive one frees its directory and leaves the active build intact. |
| `FR-LIB-010` | The platform shall set the state `update-available` for a game whose newest build was made with an engine reference different from the pinned one, and shall not start a rebuild automatically. | M2 | should | EPIC-007, EPIC-004 | After changing the pinned engine reference in a test configuration, the game shows `update-available` and no job is created. |
| `FR-LIB-011` | The GUI shall show a first-run introduction that states the requirement to own the disc, lets the user choose the data and library folders, and asks consent before any download. | M2 | should | EPIC-008, EPIC-017 | On first start with an empty data directory, the introduction appears and no network connection is made until the user confirms. |
| `NFR-LIB-001` | The platform shall write `library.json`, `config.toml`, settings files and job records atomically, so that a crash or power loss leaves either the old or the new content. | M1 | must | EPIC-007 | A fault-injection test that aborts the process between write and rename leaves a file that parses and equals the old or the new content. |
| `NFR-LIB-002` | The platform shall migrate files with an older `schema_version` to the current one after making a backup copy, and shall refuse to open files with a newer major version. | M2 | should | EPIC-007 | A test with a version-1 fixture produces a migrated file and a backup; a fixture with a future major version is refused with an `RF-LIB-NNN` error and left untouched. |

## Open points

- The source of the display name of a title is not defined by the project decisions. This PRD allows a user-set name and a serial-based fallback only; see `FR-LIB-008`.
- The mapping from compatibility level to `playable`, `experimental` and `unsupported`, and the exact trigger of `update-available`, must be fixed in `docs/sdds/000-shared-definitions.md`.

## References

References: `docs/research/index.md`, `docs/research/spike-s1.md`, `docs/adrs/0001-project-license.md`; shared names are defined in `docs/sdds/000-shared-definitions.md`.
