# EPIC-017: Distribution and installer

## Summary

- Summary form. Not scheduled for the first release train (`release/v0.1.0`); no senior is assigned.
- Milestone or phase: M2 and phase 9 (9 Public Platform (some M1 and M2 items earlier)). Size L, priority P3.
- Depends on: `EPIC-008`, `EPIC-016`; the offline installer decision (ADR-0005, Proposed part).
- A detailed epic (tasks, contracts, acceptance criteria, evidence) is written when its dependencies are integrated; see the roadmap.
- Use the template `docs/plans/templates/epic.md` then. Nothing in this file is implemented.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-017` |
| Name | Distribution and installer |
| Phase | 9 Public Platform (some M1 and M2 items earlier) |
| Milestone | M2 and phase 9 |
| Priority | P3 |
| Size | L |
| Owner role | Senior, platform and infrastructure |
| Status | `TODO` (not scheduled) |
| Depends on | `EPIC-008`, `EPIC-016`; the offline installer decision (ADR-0005, Proposed part) |
| Crates touched | No crate; packaging, workflows and documentation |
| Target release | `v0.3.0` onward (planned) |
| Task identifier block | Reserved when the detailed epic is written (from `TASK-150` upward, in blocks of 20) |

## 2. Objective

Package the CLI and the GUI for Windows 11 first, then Linux and macOS, with a bill of materials, third-party notices, signed and attested artifacts where real evidence exists, and the installer behaviour decided for the offline case.

## 3. Requirements covered (principal)

`FR-DIST-005` to `FR-DIST-011`, `FR-UPD-001` to `FR-UPD-004`, `FR-VISION-002`, `FR-VISION-005`, `NFR-DIST-001`, `FR-COMM-012`, `FR-COMM-013`, `FR-CHEAT-009`, `NFR-PRIV-001`. The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-017` are the complete list.

## 4. Scope

### 4.1 In scope

- Release packaging and checksums
- Third-party notices and licence checks in the release workflow
- Installer and update flows, after their decisions

### 4.2 Out of scope

- Claiming signing or notarisation without real evidence
- Auto-update before the update policy is decided

## 5. Dependencies

`EPIC-008`, `EPIC-016`; the offline installer decision (ADR-0005, Proposed part).

## 6. Why it is not scheduled yet

- Distribution makes sense only after a GUI exists and the first releases have shown what is packaged.
- The fully offline installer is the Proposed part of ADR-0005 and is decided at the public phase.

## 7. Before it can start

- The dependencies above are integrated and their contracts exist.
- The orchestrator writes the detailed epic from `docs/plans/templates/epic.md` (tasks with exact verification commands, public contracts, security, performance, cross-platform notes, acceptance criteria, evidence, stop conditions, rollback, parallelisation, hand-off) and checks it against the code that exists then.
