# ADR-0004: Game-derived data in AI agent contexts

## Summary

- AI agents working on the project see metadata only: addresses, sizes, counts, names and short strings.
- Game code itself stays out of an agent's context.
- One narrow exception: short disassembly excerpts of IOP middleware modules (for example audio streaming drivers) during a time-boxed investigation, with logging.
- Tools the project builds shall return aggregates and metadata by default.

## Status

Accepted on 2026-11-28. The maintainers approved this decision (research option P1, with the narrow exception described below).

**Deciders:** the maintainers.

## Context

An AI agent backed by a cloud model sends off the machine everything a tool prints and everything the agent reads. This applies to any reverse-engineering tool connected to an agent through MCP or CLI ([`../research/reverse-engineering.md`](../research/reverse-engineering.md), section 6). Short metadata is inherent to inventory work with an agent. Full-function pseudocode or disassembly is a proprietary translation of the game's code and should not leave the machine.

The project's rules already forbid sending dumps, extracted executables or other proprietary content to external services. The open question was where the line sits for derived data. The research listed four options: P1 metadata only, P2 short excerpts on demand, P3 unrestricted, P4 a local model for game code. P1 was recommended.

Spike S1 showed a concrete need: the Guitar Hero III stall appears right after an audio-streaming IOP module loads, and understanding it may need a few instructions of that middleware. That module is middleware, not the game's own logic.

## Decision

1. **Metadata only.** Agents see addresses, sizes, counts, names and short strings. Analysis of game code stays with local scripts that return aggregates.
2. **What counts as metadata:** function boundaries, call-graph edges, counts and histograms of instruction classes, section and segment layout, module names and sizes, serials, region, hashes of the project's own artefacts, exit codes, durations, frame statistics, error codes, and short strings (a log line, a symbol name).
3. **What never leaves the machine:** disc images, BIOS, extracted executables, generated code and recompiled binaries, disassembly or decompiler output of game code, game assets (images, audio, video, text tables), saves, and the contents of `builds/`.
4. **Narrow exception.** Short disassembly excerpts of IOP middleware modules, such as audio streaming drivers, are allowed in an agent's context when all of the following hold: the investigation is time-boxed and its purpose is written down first; the excerpts are short; each excerpt is logged (what, how many lines, why, when); and the exception is not extended to the game's own code or to any other module class without a new decision.
5. **Tool design.** Tools built by the project (CLI commands, scripts, a future MCP server) return aggregates and metadata by default. A tool shall not offer "decompile function" or "print disassembly" in its default mode. A mode that prints excerpts, if ever added, needs an explicit flag, a line limit and a log entry, and is available only for the exception in rule 4.
6. **Evidence in the repository follows the same rule.** Compatibility reports, manifests and diagnostics bundles hold metadata only (see the shared definitions, sections 5 and 11).
7. Local models for game code (option P4) are not excluded for the future, but are not part of this decision.

## Decision drivers

- Do not send proprietary content to external services.
- Keep reverse-engineering work productive enough to diagnose runtime gaps.
- A rule that tools can enforce, rather than a rule that depends on memory.
- The project's reports and diagnostics must stay safe to share.

## Alternatives considered

| Option | Why not chosen |
| --- | --- |
| P2: short excerpts of any code on demand | Opens the door to game code in cloud contexts; harder to bound and audit |
| P3: unrestricted | Contradicts the project's rule on proprietary content |
| P4: local model for game code only | No data leaves the machine, but infrastructure cost and lower quality; left for later |
| P1 with no exception | Cannot diagnose a middleware driver problem such as the Guitar Hero III stall without writing a fully local analysis for each case |

## Trade-offs

- Productivity of agent-assisted reverse engineering is lower than with unrestricted access; the project accepts this.
- The exception is judged by what the module is (middleware versus game code), which needs a reviewer's judgment and a written purpose.
- Logging adds a small cost per excerpt.

## Consequences

- Analysis scripts return JSON metadata (functions, call graph, unresolved jumps), not code. `reforgeon-analysis` never returns instruction text or code bytes ([shared definitions](../sdds/000-shared-definitions.md), section 13.2).
- A `reverse-engineering` skill or equivalent describes the limits and what never to do.
- The log of exception excerpts is kept by the maintainers and reviewed when an investigation ends.
- Contributors using agents on the project follow this rule in addition to [ADR-0007](0007-ai-assisted-contributions.md).

## Risks

- Metadata can still hint at game content (long strings, symbol names). Mitigation: strings are short and reviewed; long strings are not sent.
- The exception drifts to game code. Mitigation: time box, written purpose, log, and a new decision for any extension.
- Agent tooling outside the project's control prints more than intended. Mitigation: tools default to aggregates; work happens in directories the agent cannot read beyond metadata outputs where practical.

## Validation strategy

- Review of tool outputs against the metadata definition in rule 2 when a tool is added or changed.
- Tests asserting that `analysis.json` and compatibility reports contain only the documented fields.
- A periodic check of the exception log against rule 4.
- A check in code review that no fixture or document contains disassembly, hashes of discs or executables, or assets.

## Conditions for reconsidering

- A local model of sufficient quality makes P4 practical.
- A class of investigation needs more than metadata and the middleware exception cannot cover it; a new decision with its own limits is needed.
- Counsel advises a stricter or looser line.

## References

- [`../research/reverse-engineering.md`](../research/reverse-engineering.md), section 6
- [`../research/spike-s1.md`](../research/spike-s1.md)
- [`../architecture/overview.md`](../architecture/overview.md), section 5
- [`../sdds/000-shared-definitions.md`](../sdds/000-shared-definitions.md), sections 5, 11 and 13.2
- [`0007-ai-assisted-contributions.md`](0007-ai-assisted-contributions.md)
