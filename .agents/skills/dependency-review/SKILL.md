---
name: dependency-review
description: Review a proposed or changed dependency against the allow-list, licence, maintenance and supply-chain rules. Use when a task wants a new crate, tool, image or version bump.
---

# Dependency review

## When to use

Any change to a manifest, `Cargo.lock`, toolchain pin, workflow action or downloaded tool.

## Steps

1. Check `.agents/rules/dependencies.md`: is the crate on the allow-list? If not, it is a blocker needing maintainer approval; prepare the request and stop.
2. Verify the exact version is a stable release (no alpha, beta, rc, nightly, canary), pinned exactly, and present in `Cargo.lock`.
3. Record: purpose, alternatives considered, licence (compatible with ADR-0001, no GPL/LGPL/AGPL linked), maintenance status, size, build scripts, `unsafe` use, transitive additions.
4. Check enabled features are the minimum needed.
5. For actions and downloads: pinned by commit SHA or SHA-256, least-privilege permissions.
6. Run `cargo deny check` and `cargo audit` when configured; run the workspace tests.
7. Update `THIRD_PARTY_NOTICES.md` if the component ships with the app.

## Verification

- `git diff Cargo.lock` shows only the intended additions.
- Licence and advisory checks pass.

## Stop conditions

- Not on the allow-list, a pre-release version, an unclear or copyleft licence, an abandoned project: stop and report to the orchestrator.
- Do not add the dependency without approval.
