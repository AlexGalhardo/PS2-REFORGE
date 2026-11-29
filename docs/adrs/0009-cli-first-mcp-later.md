# ADR-0009: CLI first, MCP server later

## Summary

- Every GUI capability exists first in the CLI (`reforgeon`) with JSON output.
- The GUI and the CLI both call only `reforgeon-core` and contain no business logic.
- The MCP server (`reforgeon-mcp`) comes later as a thin wrapper over the same `reforgeon-core` API.

## Status

Accepted on 2026-11-28. The maintainers approved this decision.

**Deciders:** the maintainers.

## Context

The platform has a GUI for general players, but its first milestone (M1) is a vertical slice that shall be drivable from the command line. The project is developed with automated tools and agents, which need a scriptable interface with a stable machine-readable output. An MCP server is a possible later interface for agents and external tools; the research on reverse-engineering workflows noted that an MCP wrapper that exposes too much brings privacy risk ([ADR-0004](0004-game-data-and-ai-agents.md)).

The layering of the workspace already puts all application logic in `reforgeon-core` and lets `reforgeon-app` and `reforgeon-cli` depend only on it ([`../architecture/overview.md`](../architecture/overview.md), section 2).

## Decision

1. **CLI first.** Every capability that the GUI offers shall exist first as a `reforgeon` command with `--json` output (results as one JSON document, events as JSON Lines), as defined in [`../sdds/000-shared-definitions.md`](../sdds/000-shared-definitions.md), sections 6 and 7.
2. **One API.** The CLI and the GUI call only `reforgeon-core`. Neither contains business logic; anything both need goes to `reforgeon-core`.
3. **Stable contract.** With `--json`, shapes are stable within a `schema_version`; exit codes and error codes follow the registry. A new command or flag is added to the shared definitions before it is implemented.
4. **MCP later.** `reforgeon-mcp` is a later crate, a thin wrapper over the same `reforgeon-core` API. It adds no logic and no capability that the CLI lacks.
5. **Metadata by default.** Tools exposed through the CLI or a future MCP server return aggregates and metadata by default, following [ADR-0004](0004-game-data-and-ai-agents.md). No default "print game code" operation exists.
6. **No telemetry.** Neither interface sends data off the machine except the opt-in patch lookup and the toolchain preparation described in [ADR-0005](0005-toolchain-distribution.md).

## Decision drivers

- Testability: a CLI with JSON output is the easiest surface to test end to end.
- The first-phase exit criterion is a title reaching gameplay through the project's own CLI.
- One implementation of the logic, several front-ends.
- Agents and scripts need a stable machine interface.

## Alternatives considered

| Option | Why not chosen |
| --- | --- |
| GUI first, CLI afterwards | The GUI is created only after the design gate; the logic would risk living in the GUI |
| MCP server first | Premature; adds a protocol surface and privacy risk before the API is stable |
| A separate HTTP or daemon API | No need identified; more moving parts |
| Logic duplicated in CLI and GUI | Divergence; violates the layering rule |

## Trade-offs

- The CLI constrains the API to operations that can be expressed as commands and JSON, in return for testability and reuse.
- A GUI feature cannot ship before its CLI equivalent exists, which may slow GUI work.
- The MCP server arrives later than some users might want.

## Consequences

- `reforgeon-core` exposes `Core` with job handles and an event stream ([shared definitions](../sdds/000-shared-definitions.md), section 13.4) that suit all three front-ends.
- Documentation of the CLI is the reference for the JSON shapes until a separate schema document exists.
- The MCP crate requires a design document and a privacy review before it is created (EPIC-019).
- Acceptance tests of milestones run through the CLI.

## Risks

- The CLI contract grows ad hoc. Mitigation: additions go to the shared definitions first.
- Human output is not stable; scripts that parse it break. Mitigation: only `--json` is a contract.
- A future MCP wrapper exposes more than the CLI. Mitigation: the rule that it adds nothing the CLI lacks, and the metadata-by-default rule.

## Validation strategy

- End-to-end tests of each command in `--json` mode against schemas.
- A dependency check in CI that `reforgeon-app` and `reforgeon-cli` depend only on `reforgeon-core`.
- A parity checklist per GUI feature: the equivalent CLI command and JSON shape exist.
- Review of the MCP design against this ADR before implementation.

## Conditions for reconsidering

- A front-end needs an operation that cannot be expressed through `reforgeon-core` without logic in the front-end.
- A protocol other than MCP becomes the practical standard for agent interfaces.
- The CLI's JSON contract proves too limiting for streaming or interactive operations.

## References

- [`../architecture/overview.md`](../architecture/overview.md), section 2
- [`../sdds/000-shared-definitions.md`](../sdds/000-shared-definitions.md), sections 6, 7 and 13
- [`../research/reverse-engineering.md`](../research/reverse-engineering.md), sections 5 and 6
- [`0004-game-data-and-ai-agents.md`](0004-game-data-and-ai-agents.md), [`0005-toolchain-distribution.md`](0005-toolchain-distribution.md)
