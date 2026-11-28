---
name: integrate-agent-work
description: Orchestrator procedure to verify and integrate an approved agent branch into the release branch with linear history. Use after a specialist approves a specific commit.
---

# Integrate agent work

## When to use

A senior hand-off exists and a specialist approved a specific commit with no open BLOCKER, CRITICAL or HIGH finding.

## Steps

1. Confirm the approved commit hash equals the branch head; if newer commits exist, require a delta review.
2. Check the working tree is clean and the target is the active `release/vX.Y.Z`.
3. Review `git diff --stat` against the briefing's file scope; reject out-of-scope changes.
4. Rebase the branch onto the release branch (linear history); resolve conflicts by understanding both sides, never by discarding either.
5. Run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
6. Run the epic's acceptance commands again on the integrated result.
7. Fast-forward the release branch; update roadmap, `CHANGELOG.md` and the traceability matrix.
8. Checkpoint state; stop the agent and remove its worktree only when its work is fully integrated.
9. Push (orchestrator only) and verify the remote state.

## Verification

- Remote head equals the local release head; CI is green on it.
- Each integrated commit carries a `Refs: EPIC-NNN TASK-NNN` trailer.

## Stop conditions

- Tests fail after integration: do not push; find the cause or return to the senior.
- Conflicting work from two agents: stop, serialise them.
- Never force push, never discard local changes.
