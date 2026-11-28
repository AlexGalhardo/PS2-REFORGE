---
name: rust-development
description: Procedure for writing or changing Rust code in the workspace under the project's safety, error and testing rules. Use for any task that edits crates.
---

# Rust development

## When to use

Any change under `crates/`. Read `.agents/rules/rust.md`, `architecture.md`, `testing.md` and `dependencies.md` first.

## Steps

1. Confirm the crate, its layer and the allowed dependencies; do not add a crate outside the allow-list.
2. Define the typed error and the public types first; use canonical names from `docs/sdds/000-shared-definitions.md`.
3. Write tests first: normal cases, boundaries, and truncated, oversized and hostile input for parsers; `proptest` where an invariant exists.
4. Implement without `unwrap`/`expect` or panicking indexing on external-data paths; keep `#![forbid(unsafe_code)]`.
5. Run `cargo fmt --all` (hard tabs), then clippy with `-D warnings`, then the affected tests, then `cargo test --workspace`.
6. Document public items; comment only the why.
7. Update `CHANGELOG.md` `[Unreleased]` and any affected SDD or CLI doc.

## Verification

- The three workspace commands pass; the new test fails without the change.
- `rg "unwrap\(|expect\(" crates/<crate>/src` shows none on external-data paths.

## Stop conditions

- Needs `unsafe`, a new dependency, or a contract change: stop and ask the orchestrator.
- Layering would be violated: stop and propose an alternative.
- Three reasoned attempts failed: record a blocker.
