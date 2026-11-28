# EPIC-009: Settings

## Summary

- Summary form. Not scheduled for the first release train (`release/v0.1.0`); no senior is assigned.
- Milestone or phase: M2 (2 Universal Launcher MVP). Size M, priority P1.
- Depends on: `EPIC-007` (the settings store is delivered there), `EPIC-004`, `EPIC-005`; GUI parts need `EPIC-008`.
- A detailed epic (tasks, contracts, acceptance criteria, evidence) is written when its dependencies are integrated; see the roadmap.
- Use the template `docs/plans/templates/epic.md` then. Nothing in this file is implemented.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-009` |
| Name | Settings |
| Phase | 2 Universal Launcher MVP |
| Milestone | M2 |
| Priority | P1 |
| Size | M |
| Owner role | Senior, Rust systems and Slint |
| Status | `TODO` (not scheduled) |
| Depends on | `EPIC-007` (the settings store is delivered there), `EPIC-004`, `EPIC-005`; GUI parts need `EPIC-008` |
| Crates touched | `crates/reforge-core/` (settings effects), `crates/reforge-cli/`, `crates/reforge-app/` |
| Target release | `v0.3.0` (planned) |
| Task identifier block | Reserved when the detailed epic is written (from `TASK-150` upward, in blocks of 20) |

## 2. Objective

Make settings take effect: per-game and global values reach build and run requests (scale, fullscreen, backend, jobs), unsupported keys are marked as not applied until the engine supports them, the later keys (audio, input mapping) are registered in the shared definitions first, and the GUI offers the screens.

## 3. Requirements covered (principal)

`FR-SET-003` to `FR-SET-007`, `FR-IMPORT-007` (library directory scan), `FR-RUN-004`, `FR-INPUT-004`. The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-009` are the complete list.

## 4. Scope

### 4.1 In scope

- Application of resolved settings to `BuildRequest` and `RunRequest`
- Registration and implementation of the later keys, after their addition to `docs/sdds/000-shared-definitions.md`
- Settings screens in the GUI

### 4.2 Out of scope

- The settings store, validation and precedence resolver (done in `EPIC-007`, see roadmap inconsistency I-11)
- Controller mapping logic (`EPIC-013`)

## 5. Dependencies

`EPIC-007` (the settings store is delivered there), `EPIC-004`, `EPIC-005`; GUI parts need `EPIC-008`.

## 6. Why it is not scheduled yet

- Milestone M2 comes after the M1 vertical slice.
- Whether `run.backend` and `run.fullscreen` have an engine-side equivalent is unconfirmed (SDD-030 open question O-10); the epic cannot be specified precisely before that is answered.
- The GUI screens wait for the GUI design gate.

## 7. Before it can start

- The dependencies above are integrated and their contracts exist.
- The orchestrator writes the detailed epic from `docs/plans/templates/epic.md` (tasks with exact verification commands, public contracts, security, performance, cross-platform notes, acceptance criteria, evidence, stop conditions, rollback, parallelisation, hand-off) and checks it against the code that exists then.
