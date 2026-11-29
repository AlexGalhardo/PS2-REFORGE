# EPIC-040: Launcher feedback of v0.6.0

## Summary

- Answers the maintainer's feedback after a manual test of v0.6.0 on Windows on 2026-11-28, where no other epic already covers it.
- The launcher window gets the REFORGEON icon and opens **without a terminal**. Errors at start-up become visible in a window, and no child process opens a terminal.
- A game enters the library with a **name taken from its file name**, which the user can edit. The user can set a **cover from a local image** in Game settings.
- Nothing is downloaded, and no title database or cover ships with the project.
- Two requests stay where they are: the built-in engine default and the automatic preparation (EPIC-025, `TASK-471` onwards, and EPIC-026), and the system dialog that picks the disc image (`TASK-487`).
- Delivery 1 is small and app-only. Delivery 2 changes the core, so it waits for the core tasks of EPIC-025.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-040` |
| Name | Launcher feedback of v0.6.0 |
| Phase | M-A |
| Milestone | M-A |
| Priority | P1 |
| Size | M (delivery 1 is S, delivery 2 is M) |
| Owner role | Delivery 1: Slint UI (`senior-d`). Delivery 2: Rust systems for core and CLI, then Slint UI |
| Status | `TODO` |
| Depends on | 028. Delivery 2 also depends on the core tasks of 025 (`TASK-471` to `TASK-479`) and on 030 delivery 2 for its app tasks |
| Crates touched | Delivery 1: `reforgeon-app`, and one function in `reforgeon-engine`. Delivery 2: `reforgeon-core`, `reforgeon-cli`, `reforgeon-app` |
| Branch | `epic/040-launcher-feedback` (delivery 1), `epic/040-names-and-covers` (delivery 2) |
| Target release | `v0.7.0` for delivery 1; delivery 2 when it fits, never ahead of work that leads to M-A |
| Wave | delivery 1 before 030 delivery 2 (same crate); delivery 2 after 025 core |
| Task identifier block | `TASK-840` to `TASK-859` |

## 2. Objective

A user starts the launcher from Explorer and sees one window with the project's icon and no terminal. When start-up fails, they read why. Imported games have readable names, and the user can change the name and the cover.

## 3. Value

A serial such as `SLUS-00000` does not tell a person which game it is, and a terminal next to the window looks like an error. Hiding the terminal without showing errors would make failures silent, so both change together.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-LIB-008` (display name and cover from a local file) | Delivery 2. `TASK-845` adds the name taken from the file name to the requirement and to PRD-010 | none | `SDD-000` 11.7, `SDD-040`, `SDD-050` |
| Roadmap blocker B-11, the name and cover accessors only | Delivery 2 | none | `SDD-040` |
| Maintainer feedback of 2026-11-28: icon, no terminal | Delivery 1 | none | none |

## 5. Scope and out of scope

### 5.1 In scope

- The window icon (title bar and task bar) from the versioned brand asset.
- The Windows graphical subsystem for release builds of `reforgeon-app`, visible start-up errors, and no visible child terminals.
- A check that identifying a large image shows real progress.
- A name from the file name at import, editing it, and a cover from a local image, in the core and the CLI first and then in the launcher.

### 5.2 Out of scope

- The engine default, preparing the engine and the simple flow (EPIC-025, EPIC-026).
- The system dialog for the disc image (`TASK-487`) and the simple-flow screens.
- A title database, any download of names or covers, and reading names from the disc's content.
- Running the engine inside the launcher process (ADR-0002 and ADR-0014).
- Any change to the published v0.6.0.

### 5.3 File scope

- Delivery 1: `crates/reforgeon-app/src/main.rs`, `crates/reforgeon-app/src/startup.rs` (new), `crates/reforgeon-app/ui/app.slint`, `crates/reforgeon-app/ui/startup.slint` (new), `crates/reforgeon-app/ui/assets/` (the icon copy, if the embedding needs one), `crates/reforgeon-app/tests/`, `crates/reforgeon-engine/src/process.rs` (`run_utility` only) with its tests, and `tools/release/` (the subsystem check and its tests). `TASK-844` may also change the import progress in `controller.rs` and its test, if the audit finds a fault.
- Delivery 2: `crates/reforgeon-core/src/library.rs`, `crates/reforgeon-core/src/title.rs` and `cover.rs` (new), `src/error.rs`, `src/layout.rs` and `src/lib.rs` (declare and re-export only); the CLI files of one new command group and its goldens; in the app, the Game settings screen, the tile and game page, and their view models and tests; `docs/sdds/000-shared-definitions.md`, `040-core.md` and `050-cli.md`; `docs/prds/010-launcher-and-library.md` and `traceability.md`.
- The root `Cargo.toml` and `Cargo.lock` are not edited. A change outside this scope is a stop condition.

## 6. Design

1. **Icon.** The `Window` gets `icon: @image-url(...)`, from a copy of `docs/assets/brand/icon-512.png` or from the file itself, whichever the embedding supports. A test compares a copy with the source, byte for byte. The icon of the `.exe` file needs a Windows resource, so `TASK-841` records whether that needs a crate. If it does, that part waits for the maintainer's approval.
2. **No terminal.** `#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]` in `main.rs` only. Debug builds keep the terminal. `--version` must still print to a redirected output, because release checks read it.
3. **Visible start-up errors.** Every early exit in `main` that a double click can reach shows the code and a plain message in a small Slint window, and still writes to stderr. If no window can be created at all, the same text goes to a file in the system temporary directory, with no other content. The exit codes do not change. The `--version` request never opens a window.
4. **Warnings** from `args` and the migration notice are also invisible without a terminal. They are shown once in the launcher's existing notice mechanism after the window opens.
5. **Child processes.** `run_utility` in `reforgeon-engine` sets `CREATE_NO_WINDOW` on Windows, as the job launcher already does. A source test lists every place that starts a process in non-test code of `reforgeon-core`, `reforgeon-engine` and `reforgeon-app`, and fails on a Windows path without that flag.
6. **Name from the file name.** A pure function takes the file stem. It drops trailing groups in round or square brackets only when every part of the group is on a fixed list (regions, languages, disc, version and revision marks). It turns underscores into spaces, removes control and bidirectional format characters, collapses spaces and limits the length. If nothing readable is left, or the result is only the serial, the result is `None` and the serial is shown. It runs only when a game is first added, and never replaces a stored name. Existing entries keep their state; there is no batch rename.
7. **Editing.** Setting a name validates and cleans the text with the same rules; an empty text clears it and the serial is shown again.
8. **Cover.** The core reads the chosen file through the existing path screening and bounded reads, accepts PNG and JPEG by content and not by extension, checks the size in bytes and the width and height from the header, and copies it into the game's directory with an atomic write. The stored file has a fixed name; no path of the user's original is kept. Removing a cover brings the generated one back. The decoder that draws the file runs on untrusted input, so the limits apply before decoding, and a file that fails to decode shows the generated cover. `TASK-849` first records which decoder and formats the pinned Slint features already include; a new feature or crate is a stop condition.

## 7. Public contracts

| Contract | Change |
| --- | --- |
| `library.json` | No new field. `title` is filled at import from the file name; its meaning text in SDD-000 11.7 changes in `TASK-845`. `schema_version` does not change |
| Core | New operations to set and clear a name, and to set, clear and read a cover. Their exact names and error codes are added to SDD-000 and SDD-040 in `TASK-845`, before any code uses them |
| Data layout | One optional cover file in each game's directory, added to SDD-040 |
| CLI | One command group for names and covers, with JSON output, defined in SDD-050 by `TASK-845` |
| `reforgeon-app` | Release builds on Windows use the graphical subsystem. Options and exit codes do not change |

## 8. Tasks

Commit trailer: `Refs: EPIC-040 TASK-NNN`. For every task that changes code, the test comes first and is seen to fail without the change.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-840` | Delivery 1: a guard for processes started without a hidden window, and the fix of `run_utility` | `crates/reforgeon-engine/src/process.rs`, `crates/reforgeon-engine/tests/` | `cargo test -p reforgeon-engine hidden_window` | The guard fails before the fix and passes after it; it names each place it checked |
| `TASK-841` | Delivery 1: the window icon; record whether the `.exe` icon needs a crate | `crates/reforgeon-app/ui/app.slint`, `ui/assets/`, `crates/reforgeon-app/tests/` | `cargo test -p reforgeon-app window_icon` | The icon is embedded and equals the brand asset; the dependency question is answered with evidence |
| `TASK-842` | Delivery 1: visible start-up errors and warnings | `crates/reforgeon-app/src/main.rs`, `src/startup.rs`, `ui/startup.slint`, `crates/reforgeon-app/tests/` | `cargo test -p reforgeon-app startup` | Each early exit maps to a window with its code and text; the text contains no path; exit codes are unchanged; `--version` opens no window |
| `TASK-843` | Delivery 1: the graphical subsystem in release builds, and its check in the release tools | `crates/reforgeon-app/src/main.rs`, `tools/release/` | `cargo build --release -p reforgeon-app`, `python -I -m unittest discover -s tools/release/tests`, and the new check on the built program | The check reads `gui` for the launcher and `console` for the command line, and fails on a console launcher; redirected `--version` prints the version |
| `TASK-844` | Delivery 1: audit the progress shown while a large image is identified; fix it only if it is missing or frozen | a note in the hand-off, plus the narrow fix and its test if needed | `cargo test -p reforgeon-app identify_progress` if code changes; otherwise the recorded event-to-screen trace | Either the evidence that real progress reaches the screen, or a fix with a test that failed before |
| `TASK-845` | Delivery 2: canonical names, error codes, layout and requirement text before the code | `docs/sdds/000-shared-definitions.md`, `040-core.md`, `050-cli.md`, `docs/prds/010-launcher-and-library.md`, `docs/prds/traceability.md` | markdownlint | 0 errors; every contract of section 7 is defined; PRD-010 allows the name from the file name and still excludes title databases and downloads |
| `TASK-846` | Delivery 2: the name function and its use when a game is added | `crates/reforgeon-core/src/title.rs`, `library.rs`, `lib.rs` | `cargo test -p reforgeon-core title` | Table and property tests pass, including Unicode, bidirectional marks, long names, names that are only marks, and a real title that contains brackets; a stored name is never replaced |
| `TASK-847` | Delivery 2: set and clear a name in the core | `crates/reforgeon-core/src/library.rs`, `error.rs` | `cargo test -p reforgeon-core set_title` | The name persists across a reopen; locks and atomic writes are used; other fields are unchanged |
| `TASK-848` | Delivery 2: store, clear and read a cover in the core | `crates/reforgeon-core/src/cover.rs`, `layout.rs`, `error.rs`, `lib.rs` | `cargo test -p reforgeon-core cover` | Valid PNG and JPEG round trip; wrong content, truncated headers, oversized files and dimensions, links, device and network paths are refused; a failed replacement keeps the old cover |
| `TASK-849` | Delivery 2: the command line for names and covers; record the image formats the pinned Slint features decode | `crates/reforgeon-cli/src/`, goldens, hand-off note | `cargo test -p reforgeon-cli wired_names_and_covers` | Human and JSON output, exit codes and a reopen are covered; the format list has its evidence from the pinned sources |
| `TASK-850` | Delivery 2: show and edit the name in Game settings, on tiles and on the game page | `crates/reforgeon-app/src/`, `ui/`, tests | `cargo test -p reforgeon-app game_name` | Keyboard and gamepad reach the field; saving updates every screen; the serial stays visible on the game page |
| `TASK-851` | Delivery 2: "Choose a cover image" and "Remove cover" in Game settings, through the system dialog of `TASK-487` | same pattern | `cargo test -p reforgeon-app game_cover` | With a fake dialog: choose, cancel, refuse and remove; a file that cannot be decoded shows the generated cover |
| `TASK-852` | **Manual, maintainer:** start the release build from Explorer, read one start-up error, rename a game and set a cover | none | The checklist the hand-off prepares | Signed off by the maintainer |

`TASK-853` to `TASK-859` are spare. `TASK-851` waits for `TASK-487`.

## 9. Test strategy

- Unit and property tests for the name and the cover checks. The images are tiny files generated by the tests; no real cover is used.
- Headless Slint tests for the icon, the start-up window, the name and the cover.
- The release tools read the subsystem of a synthetic program in their tests and of the real one in `TASK-843`.
- Not covered automatically: what Explorer and the task bar show, and whether a terminal flashes. Both are in `TASK-852`.

## 10. Security

- A cover is untrusted input: it uses the path screening, bounded reads, limits before decoding, and no link or network path. `specialist-security` reviews `TASK-848` and `TASK-851`.
- A name is untrusted text: control and bidirectional format characters are removed, the length is limited, and it is shown as plain text only. A name is never used to build a path.
- Start-up messages carry the error code and no path. The fallback file has the same content.
- File names, names and covers stay on the machine. Logs, reports and diagnostics of this epic do not add them.

## 11. Performance

Checking a cover reads a bounded file once. The name costs nothing measurable. Covers must not slow the library's scrolling; if they do, record the measurement before changing the design.

## 12. Cross-platform

The subsystem, the hidden windows and the window flag are Windows only, behind `cfg(windows)`. The start-up window, names and covers work on every host. Unix code that this machine does not compile is proven by CI only.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | All tests pass | `cargo test --workspace` | Exit code 0 |
| AC-4 | The release launcher is a graphical program and reports its version | the check of `TASK-843` | `gui`, and the version on redirected output |
| AC-5 | No child process opens a terminal | `cargo test -p reforgeon-engine hidden_window` | Pass, with each checked place named |
| AC-6 | Names and covers persist and are refused as designed (delivery 2) | the commands of `TASK-846` to `TASK-851` | Pass |
| AC-7 | A person confirms it | `TASK-852` | Signed off by the maintainer |

## 14. Required evidence

For each task, the failing output before the change and the passing output after it. For `TASK-841`, the answer on the `.exe` icon. For `TASK-844`, the trace or the fix. For `TASK-849`, the decoder and formats with their source lines. For delivery 1, the subsystem that the release check reads.

## 15. Definition of done

Delivery 1: `TASK-840` to `TASK-844` done and AC-1 to AC-5 pass. Delivery 2: `TASK-845` to `TASK-851` done and AC-6 passes. The epic closes after AC-7. Each delivery is reviewed on its own commit.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Start-up fails silently without the terminal | High without the design | High | `TASK-842` is integrated before `TASK-843` |
| The name from the file name is wrong | Medium | Low | The user can edit it; only known marks are removed; the serial stays visible |
| A hostile image reaches the decoder | Medium | High | Limits and content checks before decoding, security review, generated cover on failure |
| The same work is done here and in 025 | Medium | Medium | Section 5.2, and the system dialog is used only through `TASK-487` |
| Delivery 2 delays M-A | Medium | High | It waits for its slot and never goes ahead of M-A work |

## 17. Stop conditions

Stop and report when: a new crate, a new Slint feature or `unsafe` is needed (including for the `.exe` icon or a start-up message without Slint); a stored schema has to change; the decoder cannot be limited before it runs; a file outside section 5.3 is needed; or another agent owns the crate.

## 18. Rollback

Delivery 1: revert its commits; `TASK-843` is the last one, and reverting it alone brings the terminal back. Delivery 2: revert its commits. Stored names stay valid for older versions, which already have the field, and older versions ignore a cover file.

## 19. Parallelisation

Delivery 1 owns `reforgeon-app` and `run_utility`, so it is integrated before EPIC-030 delivery 2, and it is sequenced with any other work in `reforgeon-engine`. Delivery 2 owns `reforgeon-core` and `reforgeon-cli` only after the core tasks of EPIC-025, and `reforgeon-app` only after EPIC-030 delivery 2. The shared definitions have one editor at a time.

## 20. Hand-off for review

Each review receives this epic, the diff and one commit. `specialist-ui` reviews the app tasks, `specialist-release` reviews `TASK-843`, and `specialist-security` reviews `TASK-840`, `TASK-842`, `TASK-848` and `TASK-851`. Approval applies to one commit.
