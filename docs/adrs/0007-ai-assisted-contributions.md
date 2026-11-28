# ADR-0007: AI-assisted contributions

## Summary

- AI-assisted contributions are allowed in this repository and in the engine fork, with disclosure in the pull request and human review.
- Third-party repositories follow their own rules on AI-assisted contributions.
- No issue or pull request is opened in a third-party repository without maintainer approval.

## Status

Accepted on 2026-11-28. The maintainers approved this decision.

**Deciders:** the maintainers.

## Context

The project is developed with AI agents among other tools. The provenance rule of [ADR-0001](0001-project-license.md) already says that people and agents implementing permissively licensed crates work from specifications and permissively licensed sources. [ADR-0004](0004-game-data-and-ai-agents.md) limits what game-derived data an agent may see.

Third-party projects have their own policies on AI-generated contributions, and some forbid them. Opening an issue or a pull request in someone else's repository speaks for the project and, in the case of the engine's upstream, may affect the relationship with its author ([ADR-0003](0003-engine-fork-in-cpp.md)).

## Decision

1. **This repository and the engine fork.** AI-assisted contributions are allowed. Each pull request discloses the use of AI assistance (what kind and where, in a sentence or a template field), and a human reviews and takes responsibility for the whole change.
2. **Human review is mandatory.** A change is merged only after a human has read it, and the validation relevant to the change has been run (tests, lint, type check). A report by an agent is a claim, not evidence.
3. **Provenance still applies.** Contributors, human or agent, follow the provenance rule of ADR-0001 and the data rule of ADR-0004. Disclosure does not replace them.
4. **Third-party repositories** follow their own rules on AI-assisted contributions. Where those rules forbid it, the project does not contribute that way.
5. **No outward contributions without approval.** No issue, pull request, comment or review is opened in a third-party repository (including the engine's upstream) without maintainer approval for that specific item. This holds for humans and for agents.
6. The fork's upstream contributions remain case by case with maintainer approval (ADR-0003); this ADR adds the AI disclosure requirement and the upstream's own policy on top.

## Decision drivers

- Use AI assistance productively while keeping accountability with people.
- Respect other projects' policies and maintainers' time.
- Keep provenance and data rules enforceable.
- Be transparent with future contributors.

## Alternatives considered

| Option | Why not chosen |
| --- | --- |
| Forbid AI-assisted contributions | Contradicts how the project is developed |
| Allow without disclosure | Reviewers cannot calibrate review; harder to audit provenance |
| Allow agents to open issues and pull requests upstream | Speaks for the project without approval; may break the upstream's policy |
| Different rules for the fork and for this repository | Same maintainers and same code review; one rule is simpler |

## Trade-offs

- Disclosure adds a line to every pull request.
- Mandatory human review limits throughput.
- Approval for outward contributions slows down upstreaming.

## Consequences

- The pull request template shall include an AI-assistance disclosure field.
- Contribution documents state the rule for third parties who contribute to this repository.
- Agents working on the project are briefed not to contact third-party repositories.
- Review responsibility is explicit: the human who merges owns the change.

## Risks

- Disclosure is not enforceable by tooling; it relies on honesty. Mitigation: review and the provenance checklist do not depend on it.
- AI-generated code may reproduce licensed code. Mitigation: provenance rule, `cargo-deny` licence checks, review of unusual code.
- Policies of third parties change. Mitigation: check the target's policy each time before contributing.

## Validation strategy

- The pull request template contains the disclosure field; CI or review checks that it is filled.
- Spot checks of merged pull requests for review evidence.
- A periodic check that no outward issue or pull request was opened without approval (the maintainers' own accounts and the project's agent accounts, if any).

## Conditions for reconsidering

- Legal developments on AI-generated code change the risk.
- A significant provenance incident.
- The upstream of the engine adopts a policy that makes the case-by-case rule unnecessary or unworkable.

## References

- [`0001-project-license.md`](0001-project-license.md)
- [`0003-engine-fork-in-cpp.md`](0003-engine-fork-in-cpp.md)
- [`0004-game-data-and-ai-agents.md`](0004-game-data-and-ai-agents.md)
- [`../research/licensing.md`](../research/licensing.md), section 4
