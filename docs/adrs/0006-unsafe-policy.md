# ADR-0006: Policy on `unsafe` Rust

## Summary

- `#![forbid(unsafe_code)]` applies to all current crates: `reforgeon-disc`, `reforgeon-analysis`, `reforgeon-engine`, `reforgeon-core`, `reforgeon-cli` (and `reforgeon-app` when created).
- Future own-engine crates that manage emulated memory, executable memory or FFI may use isolated `unsafe` with `// SAFETY:` invariants, tests and specialist review. That part is **Proposed**.
- Generated code has its own policy, because it is not Rust.
- The policy differs from methodologies that forbid `unsafe` everywhere.

## Status

Accepted on 2026-11-28 for the current crates. The part about future own-engine crates is **Proposed** and needs maintainer approval before those crates are created (it is also gate criterion G7 for the own engine).

**Deciders:** the maintainers.

## Context

The foundation workspace contains crates that parse untrusted input, run child processes and keep application state. None of them needs `unsafe`. The engine is driven as an external process ([ADR-0002](0002-engine-as-external-process.md)), so there is no FFI.

The `migrate-to-rust` methodology reviewed in the research ([`../research/testing.md`](../research/testing.md), section 1) defines done as a crate with `forbid(unsafe_code)` and a "0 unsafe blocks" metric. A translator and runtime for a console cannot meet that everywhere: guest memory access, code pages (JIT or an AOT cache loaded by an own loader) and FFI need `unsafe`. The research proposed `forbid` in the analysis, decoding, IR and CLI crates, and `deny` with justified exceptions in the emulated-memory, executable-code and FFI crates, with Miri on the isolated pieces ([`../research/compiler-architecture.md`](../research/compiler-architecture.md), section 6).

## Decision

1. **Current crates.** Every crate in the foundation workspace has `#![forbid(unsafe_code)]` at the crate root: `reforgeon-disc`, `reforgeon-analysis`, `reforgeon-engine`, `reforgeon-core`, `reforgeon-cli`, and `reforgeon-app` when it is created. A change to this rule needs a new ADR.
2. **Dependencies** may contain `unsafe`; the rule covers the project's own code. New dependencies are listed with their licence and reviewed (see [ADR-0001](0001-project-license.md)).
3. **Future own-engine crates (Proposed).** `reforgeon-ir`, `reforgeon-translate` and `reforgeon-runtime`: the IR and translator front-end keep `forbid(unsafe_code)`. Only the crate or module that manages emulated guest memory, executable memory or FFI may use `unsafe`, under these conditions:
   - the crate uses `deny(unsafe_code)` and each exception is a narrow `#[allow(unsafe_code)]` on the smallest item possible;
   - every `unsafe` block carries a `// SAFETY:` comment stating the invariant it relies on;
   - the unsafe surface is isolated behind a small safe API;
   - tests cover each unsafe piece, including property tests where practical, and Miri runs on the isolated pieces that Miri can check;
   - a specialist reviews every change that adds or modifies `unsafe`;
   - the number of unsafe blocks is tracked as a metric, not driven to zero.
4. **Generated code.** Code emitted by a translator is not Rust source of the project and is covered by its own policy: it is generated from the project's permissively licensed templates, built with warnings enabled, never contains hand-edited parts, and is tested by differential tests. The policy for generated code is written together with the translator, not before.

## Decision drivers

- Memory safety for code that parses untrusted discs and images.
- A rule that a compiler enforces (`forbid`) instead of one that depends on reviewers.
- An honest allowance for the places where a runtime really needs `unsafe`.
- Reviewability: isolated, documented, tested exceptions.

## Alternatives considered

| Option | Why not chosen |
| --- | --- |
| `forbid(unsafe_code)` in every crate forever (the `migrate-to-rust` methodology) | Not achievable for emulated memory, executable memory or FFI in an own engine |
| Allow `unsafe` anywhere with review | Weakens the guarantee for crates that parse untrusted input |
| Make the whole decision for future crates now | Those crates do not exist; the policy would be written without evidence; marked Proposed instead |
| `deny` instead of `forbid` in current crates | Allows local overrides with `#[allow]`; `forbid` cannot be overridden |

## Trade-offs

- `forbid` in current crates means a needed `unsafe` use there requires an ADR and a crate split, which is slower.
- Isolating `unsafe` in few crates costs API design effort, in return for a small audit surface.
- Tracking unsafe blocks as a metric accepts that the count is not zero in the engine crates.

## Consequences

- CI shall check that the five current crates contain `#![forbid(unsafe_code)]` (and the app crate once it exists).
- The `reforgeon-oracle` and `reforgeon-mcp` crates, when created, follow rule 1 unless an ADR says otherwise.
- The Proposed part is part of the own-engine gate; the gate cannot pass without an Accepted version of it.
- Miri and specialist review are costs of the future engine, to be budgeted at the gate.

## Risks

- Dependencies with `unsafe` can still introduce memory-safety bugs. Mitigation: dependency review and licence checks; `cargo-deny` and `cargo-audit` in CI.
- Future exceptions grow unnoticed. Mitigation: metric, narrow `#[allow]`, specialist review.
- Miri cannot check FFI to arbitrary native code. Mitigation: isolate FFI and cover it with tests and review.

## Validation strategy

- A CI check (a script or lint configuration) failing when a current crate lacks `forbid(unsafe_code)`.
- `cargo geiger` or an equivalent report of unsafe usage in the project's own crates, recorded per release once the future crates exist.
- Miri runs on the isolated unsafe pieces in the future crates.
- Review checklist: every `unsafe` has a `// SAFETY:` comment; every exception is narrow.

## Conditions for reconsidering

- A current crate demonstrably needs `unsafe` (for example a performance measurement that cannot be met otherwise).
- The own-engine gate is approached and the Proposed rules prove too loose or too strict in the spike.
- The Rust language adds mechanisms that make some current exceptions unnecessary.

## References

- [`../research/testing.md`](../research/testing.md), section 1
- [`../research/compiler-architecture.md`](../research/compiler-architecture.md), section 6
- [`../architecture/overview.md`](../architecture/overview.md), sections 6 and 9 (criterion G7)
- [`../sdds/000-shared-definitions.md`](../sdds/000-shared-definitions.md), sections 13 and 13.7
- [`0001-project-license.md`](0001-project-license.md), [`0002-engine-as-external-process.md`](0002-engine-as-external-process.md)
