# Commits

- Conventional Commits in English: `feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `perf:`, `build:`, `ci:`, `chore:`; optional scope such as `feat(disc):`.
- Subject in the imperative, at most 72 characters, no trailing period.
- Every commit ends with a trailer: `Refs: EPIC-NNN TASK-NNN` (use `BUG-NNN` for fixes).
- One logical change per commit; the tree builds and tests pass at every commit.
- The body explains why, not what; mention verification when it is not obvious.
- Disclose AI assistance in the PR description.
- No local paths, secrets, game content or hashes of discs in messages.
- Breaking changes use `!` or a `BREAKING CHANGE:` footer and an entry in `CHANGELOG.md`.
- Do not amend or rewrite commits that were already handed off or reviewed; add a new commit.

Example:

```text
feat(disc): parse SYSTEM.CNF boot entry

Refs: EPIC-002 TASK-004
```
