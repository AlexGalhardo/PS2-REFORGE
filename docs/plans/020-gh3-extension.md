# EPIC-020: Guitar Hero III extension

## Summary

- Summary form. Not scheduled for the first release train (`release/v0.1.0`); no senior is assigned.
- Milestone or phase: Phase 7 (7 Guitar Hero III Extension). Size L, priority P3.
- Depends on: `EPIC-015`, `EPIC-012`, `EPIC-008`.
- A detailed epic (tasks, contracts, acceptance criteria, evidence) is written when its dependencies are integrated; see the roadmap.
- Use the template `docs/plans/templates/epic.md` then. Nothing in this file is implemented.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-020` |
| Name | Guitar Hero III extension |
| Phase | 7 Guitar Hero III Extension |
| Milestone | Phase 7 |
| Priority | P3 |
| Size | L |
| Owner role | Senior, runtime and UI |
| Status | `TODO` (not scheduled) |
| Depends on | `EPIC-015`, `EPIC-012`, `EPIC-008` |
| Crates touched | Independent extension components (to be defined); no change to universal code |
| Target release | Not assigned |
| Task identifier block | Reserved when the detailed epic is written (from `TASK-150` upward, in blocks of 20) |

## 2. Objective

An extension for the rhythm title (song library, import of music, note-chart handling) that stays independent of the core and follows the data policy of ADR-0004; per-game logic never enters universal code.

## 3. Requirements covered (principal)

`FR-GH-001` to `FR-GH-012`, `FR-VISION-011`. The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-020` are the complete list.

## 4. Scope

### 4.1 In scope

- Song library and import flow as an extension of the launcher
- Per-game data files under the game's directory

### 4.2 Out of scope

- Changes to `reforge-core`, `reforge-disc`, `reforge-analysis` or `reforge-engine` for one title

## 5. Dependencies

`EPIC-015`, `EPIC-012`, `EPIC-008`.

## 6. Why it is not scheduled yet

- Phase 7. It depends on the title running (`EPIC-015`), on the mod and plugin model (`EPIC-012`) and on the GUI.
- Its requirements are written but no design exists yet.

## 7. Before it can start

- The dependencies above are integrated and their contracts exist.
- The orchestrator writes the detailed epic from `docs/plans/templates/epic.md` (tasks with exact verification commands, public contracts, security, performance, cross-platform notes, acceptance criteria, evidence, stop conditions, rollback, parallelisation, hand-off) and checks it against the code that exists then.
