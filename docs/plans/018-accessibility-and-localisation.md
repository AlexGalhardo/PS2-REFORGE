# EPIC-018: Accessibility and localisation

## Summary

- Summary form. Not scheduled for the first release train (`release/v0.1.0`); no senior is assigned.
- Milestone or phase: M2 (2 Universal Launcher MVP). Size M, priority P2.
- Depends on: `EPIC-008`, `EPIC-009`, `EPIC-013`.
- A detailed epic (tasks, contracts, acceptance criteria, evidence) is written when its dependencies are integrated; see the roadmap.
- Use the template `docs/plans/templates/epic.md` then. Nothing in this file is implemented.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-018` |
| Name | Accessibility and localisation |
| Phase | 2 Universal Launcher MVP |
| Milestone | M2 |
| Priority | P2 |
| Size | M |
| Owner role | Senior, Slint UI |
| Status | `TODO` (not scheduled) |
| Depends on | `EPIC-008`, `EPIC-009`, `EPIC-013` |
| Crates touched | `crates/reforge-app/` |
| Target release | `v0.3.0` (planned) |
| Task identifier block | Reserved when the detailed epic is written (from `TASK-150` upward, in blocks of 20) |

## 2. Objective

Make the GUI meet the accessibility requirements (contrast, text scaling, keyboard and screen-reader support, no colour-only information) and provide interface localisation through `ui.language`.

## 3. Requirements covered (principal)

`NFR-A11Y-001` to `NFR-A11Y-005`, `FR-INPUT-001`, `FR-INPUT-003`, `FR-INPUT-006`, `FR-SET-007`, `FR-GH-012`. The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-018` are the complete list.

## 4. Scope

### 4.1 In scope

- Accessibility audit and fixes of the shipped screens
- Localisation mechanism and the first translations

### 4.2 Out of scope

- CLI localisation (messages stay English in this plan)

## 5. Dependencies

`EPIC-008`, `EPIC-009`, `EPIC-013`.

## 6. Why it is not scheduled yet

- It audits and extends screens that do not exist until the GUI design gate is passed and `EPIC-008` is done.

## 7. Before it can start

- The dependencies above are integrated and their contracts exist.
- The orchestrator writes the detailed epic from `docs/plans/templates/epic.md` (tasks with exact verification commands, public contracts, security, performance, cross-platform notes, acceptance criteria, evidence, stop conditions, rollback, parallelisation, hand-off) and checks it against the code that exists then.
