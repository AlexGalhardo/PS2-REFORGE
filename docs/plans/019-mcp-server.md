# EPIC-019: MCP server

## Summary

- Summary form. Not scheduled for the first release train (`release/v0.1.0`); no senior is assigned.
- Milestone or phase: Phase 6 (6 Modding and Extensions). Size M, priority P3.
- Depends on: `EPIC-005`, `EPIC-007`; a decision on the protocol implementation dependency.
- A detailed epic (tasks, contracts, acceptance criteria, evidence) is written when its dependencies are integrated; see the roadmap.
- Use the template `docs/plans/templates/epic.md` then. Nothing in this file is implemented.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-019` |
| Name | MCP server |
| Phase | 6 Modding and Extensions |
| Milestone | Phase 6 |
| Priority | P3 |
| Size | M |
| Owner role | Senior, Rust systems |
| Status | `TODO` (not scheduled) |
| Depends on | `EPIC-005`, `EPIC-007`; a decision on the protocol implementation dependency |
| Crates touched | `crates/reforge-mcp/` (new crate) |
| Target release | Not assigned |
| Task identifier block | Reserved when the detailed epic is written (from `TASK-150` upward, in blocks of 20) |

## 2. Objective

A thin MCP server over the same `Core` API and JSON shapes as the CLI, with the same privacy rules (metadata only, no secrets) and no business logic of its own.

## 3. Requirements covered (principal)

`FR-MCP-001` to `FR-MCP-008`, `NFR-SEC-008`. The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-019` are the complete list.

## 4. Scope

### 4.1 In scope

- Tool definitions mirroring the CLI commands
- Result and event mapping from `Core`

### 4.2 Out of scope

- Capabilities that do not exist in the CLI first (ADR-0009: CLI first, MCP later)

## 5. Dependencies

`EPIC-005`, `EPIC-007`; a decision on the protocol implementation dependency.

## 6. Why it is not scheduled yet

- ADR-0009 orders the work: every capability exists in the CLI with JSON output first.
- An MCP or JSON-RPC implementation is outside the dependency allow-list and needs maintainer approval of a crate or an own minimal implementation.
- Phase 6; not needed for the first releases.

## 7. Before it can start

- The dependencies above are integrated and their contracts exist.
- The orchestrator writes the detailed epic from `docs/plans/templates/epic.md` (tasks with exact verification commands, public contracts, security, performance, cross-platform notes, acceptance criteria, evidence, stop conditions, rollback, parallelisation, hand-off) and checks it against the code that exists then.
