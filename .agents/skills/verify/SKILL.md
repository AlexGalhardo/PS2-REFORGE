---
name: verify
description: Collect real evidence that a change works - run checks, record commands and outputs, state what was and was not verified. Use before any hand-off or completion claim.
---

# Verify

## When to use

Before reporting a task done, before approving, and after integrating.

## Steps

1. List the acceptance criteria of the task.
2. For each criterion, pick the command or observation that proves it.
3. Run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; capture exit codes and summary lines.
4. Run the task-specific commands (CLI invocations with `--json`, targeted tests).
5. Confirm the new tests fail without the change when feasible.
6. Run `git diff --stat` and `git status`; check scope and that no local-only or generated files are staged.
7. Write the evidence: command, result (summarised), and a list of what was not verified (platforms, games, performance, long runs).

## Verification

- Every criterion maps to a recorded command and result.
- A build, a report, a screenshot or reaching a menu is not accepted as proof of correctness or "playable".

## Stop conditions

- A check fails: fix the cause and rerun; never skip, disable or weaken it.
- A criterion cannot be verified in the environment: record it as unverified, never as passed.
