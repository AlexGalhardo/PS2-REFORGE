# EPIC-013: Input and controller navigation

## Summary

- Summary form. Not scheduled for the first release train (`release/v0.1.0`); no senior is assigned.
- Milestone or phase: M2 (2 Universal Launcher MVP). Size M, priority P2.
- Depends on: `EPIC-008`, `EPIC-009`, `EPIC-004`.
- A detailed epic (tasks, contracts, acceptance criteria, evidence) is written when its dependencies are integrated; see the roadmap.
- Use the template `docs/plans/templates/epic.md` then. Nothing in this file is implemented.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-013` |
| Name | Input and controller navigation |
| Phase | 2 Universal Launcher MVP |
| Milestone | M2 |
| Priority | P2 |
| Size | M |
| Owner role | Senior, Slint UI and input |
| Status | `TODO` (not scheduled) |
| Depends on | `EPIC-008`, `EPIC-009`, `EPIC-004` |
| Crates touched | `crates/reforge-app/`, `crates/reforge-core/` (input settings) |
| Target release | `v0.3.0` (planned) |
| Task identifier block | Reserved when the detailed epic is written (from `TASK-150` upward, in blocks of 20) |

## 2. Objective

Make the launcher fully usable with a keyboard and a gamepad (focus order, visible focus, controller navigation of every screen), store controller mappings, and provide the input recording that evidence for levels C5 and C6 needs.

## 3. Requirements covered (principal)

`FR-INPUT-001` to `FR-INPUT-008`, `FR-COMPAT-006` (recording part). The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-013` are the complete list.

## 4. Scope

### 4.1 In scope

- Gamepad and keyboard navigation of the GUI
- Mapping storage and per-game profiles
- Input recording format shared with the compatibility evidence

### 4.2 Out of scope

- Engine-side input handling (the engine's own controller code)
- Accessibility audit and localisation (`EPIC-018`)

## 5. Dependencies

`EPIC-008`, `EPIC-009`, `EPIC-004`.

## 6. Why it is not scheduled yet

- It operates on GUI screens that do not exist until the GUI design gate is passed and `EPIC-008` and `EPIC-009` are done.
- Engine-side input options are unconfirmed (SDD-030 O-10).

## 7. Before it can start

- The dependencies above are integrated and their contracts exist.
- The orchestrator writes the detailed epic from `docs/plans/templates/epic.md` (tasks with exact verification commands, public contracts, security, performance, cross-platform notes, acceptance criteria, evidence, stop conditions, rollback, parallelisation, hand-off) and checks it against the code that exists then.
