---
name: specialist-review
description: Independent specialist review of a commit against epic criteria and project rules, with severity-graded findings. Use when a senior hand-off is ready for review.
---

# Specialist review

## When to use

The orchestrator dispatches a specialist with only: epic, acceptance criteria, contracts, diff and commit hash. If anything else (such as the implementer's conclusions) is included, disregard it.

## Steps

1. Record the commit hash under review and check it out read-only.
2. Read the criteria and contracts before the diff.
3. Rerun `cargo fmt --all --check`, clippy and the tests; run the criteria commands yourself.
4. Check each criterion against evidence, not the claims.
5. Hunt for regressions, boundary and malformed-input cases, error handling, and violations of architecture, security, licensing, provenance and performance rules.
6. Check tests are meaningful (fail without the change) and none were disabled or weakened.
7. Check for stubs, silent failures, new `unsafe` or dependencies, game data and local paths.
8. Report findings with severity BLOCKER, CRITICAL, HIGH, MEDIUM, LOW, NIT or PRE-EXISTING; each with location, evidence and suggested fix.
9. Verdict: approve the specific commit or request changes.

## Verification

- The report names the commit and lists the commands rerun with results.
- Every BLOCKER, CRITICAL and HIGH has reproducible evidence.

## Stop conditions

- Cannot build or run the tests: report as a BLOCKER, do not approve.
- Criteria unclear or contradictory: report to the orchestrator instead of guessing.
- Do not edit code.
