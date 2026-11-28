---
name: ci-preflight
description: Run locally what CI will run before pushing or handing off, so failures are found early. Use before every hand-off, integration and release.
---

# CI preflight

## When to use

Before hand-off, before the orchestrator pushes, and before a release tag.

## Steps

1. Ensure the tree is clean of unrelated changes and the pinned toolchain is active (`rustc --version` matches `rust-toolchain.toml`).
2. Run in order and stop at the first failure:

   ```bash
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

3. Run the other checks the workflows define once they exist (`cargo deny check`, `cargo audit`, markdown lint, docs build, Windows and Linux builds); read `.github/workflows/` for the current list.
4. Confirm `Cargo.lock` is committed and unchanged unless a dependency change was intended.
5. Confirm no file under `games/`, `bios/`, `development/` or `references/` is staged.
6. After push, check the remote CI result; do not assume it is green.

## Verification

- Exit codes are 0 for each command; record the output summary.

## Stop conditions

- A failure that only reproduces in CI: collect the log, reproduce locally if possible, otherwise record a blocker.
- Never skip hooks or checks, and never edit a workflow to make it pass.
