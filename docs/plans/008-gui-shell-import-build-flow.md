# EPIC-008: GUI shell with import and build flow

## Summary

- Summary form. Not scheduled for the first release train (`release/v0.1.0`); no senior is assigned.
- Milestone or phase: M1b (1 First Native Execution). Size L, priority P0 for M1b.
- Depends on: `EPIC-005` delivery 2, `EPIC-006`, `EPIC-007` delivery 2, and the GUI design gate.
- A detailed epic (tasks, contracts, acceptance criteria, evidence) is written when its dependencies are integrated; see the roadmap.
- Use the template `docs/plans/templates/epic.md` then. Nothing in this file is implemented.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-008` |
| Name | GUI shell with import and build flow |
| Phase | 1 First Native Execution |
| Milestone | M1b |
| Priority | P0 for M1b |
| Size | L |
| Owner role | Senior, Slint UI and UX |
| Status | `TODO` (not scheduled) |
| Depends on | `EPIC-005` delivery 2, `EPIC-006`, `EPIC-007` delivery 2, and the GUI design gate |
| Crates touched | `crates/reforge-app/` (new crate, created only after the GUI design gate) |
| Target release | `v0.2.0` (planned) |
| Task identifier block | Reserved when the detailed epic is written (from `TASK-150` upward, in blocks of 20) |

## 2. Objective

A Slint desktop application, binary `reforge-app`, over `reforge-core` only: import a disc image by file selection or drag and drop, show the library with the shared game states and compatibility levels, start and cancel a build with live stage progress from `Core::subscribe`, start a game, and show the compatibility level of each game. It issues the same operations as the CLI and contains no business logic.

## 3. Requirements covered (principal)

`FR-IMPORT-001` (GUI part), `FR-IMPORT-008`, `FR-LIB-002`, `FR-LIB-006` to `FR-LIB-009`, `FR-VISION-009`, `FR-RECOMP-009` (GUI part), `FR-RUN-003`, `FR-RUN-006`, `FR-COMPAT-010`, `FR-DIST-002`, `NFR-PERF-004`. The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-008` are the complete list.

## 4. Scope

### 4.1 In scope

- Application shell and navigation of the chosen design direction
- Import flow, library list and detail, build configuration and progress, run, compatibility level display
- Reusable Slint components taken from `docs/design/` once the gate has produced it

### 4.2 Out of scope

- Settings screens (EPIC-009), saves, cheats, mods, input navigation (EPIC-010 to EPIC-013), installer (EPIC-017), accessibility audit and localisation (EPIC-018)
- Any change to `reforge-core`: missing capabilities are reported to the orchestrator

## 5. Dependencies

`EPIC-005` delivery 2, `EPIC-006`, `EPIC-007` delivery 2, and the GUI design gate.

## 6. Why it is not scheduled yet

- Blocked on the GUI design gate: the maintainers must choose one of three visual directions (console experience, modern gaming launcher, technical recompilation studio), reject them or combine them. No GUI work is scheduled before that choice, and `reforge-app` does not exist yet.
- It also needs the CLI vertical slice (M1a) integrated, so that every operation the GUI calls already exists and is tested.
- First action when unblocked: consolidate the chosen direction under `docs/design/`, then write the detailed epic with tasks.

## 7. Before it can start

- The dependencies above are integrated and their contracts exist.
- The orchestrator writes the detailed epic from `docs/plans/templates/epic.md` (tasks with exact verification commands, public contracts, security, performance, cross-platform notes, acceptance criteria, evidence, stop conditions, rollback, parallelisation, hand-off) and checks it against the code that exists then.
