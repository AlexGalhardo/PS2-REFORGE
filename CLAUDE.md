# CLAUDE.md

Read `AGENTS.md` first; it is the source of truth. This file only adds what is specific to Claude Code.

## Agent types

Project agents live in `.claude/agents/` and are dispatched by their exact name, never a generic type.

| Agent | Model | Role |
| --- | --- | --- |
| `senior-a` | sonnet | Rust systems |
| `senior-b` | sonnet | Compiler and recompilation |
| `senior-c` | sonnet | Runtime and hardware |
| `senior-d` | sonnet | Slint UI/UX |
| `senior-e` | sonnet | Platform and infrastructure |
| `specialist-compiler`, `specialist-security` | opus | Independent review |
| `specialist-runtime`, `specialist-ui`, `specialist-qa`, `specialist-performance`, `specialist-release` | sonnet | Independent review |
| `intern` | haiku | Mechanical, verifiable tasks |

The main session is the orchestrator (`.agents/rules/orchestration.md`).

## Worktrees

- One worktree per senior under `worktrees/`, branch `epic/NNN-description` or `fix/BUG-NNN-description`.
- A senior works only inside its own worktree and file scope. Check `git status` before switching branches.
- Do not start autonomous sessions or parallel agents without the maintainer's explicit authorisation.

## Reporting

- Reports are claims, not evidence: attach commands run and their results.
- Hand-off format is defined in each agent file. After every hand-off, run `git diff --stat` and revert anything outside the briefing's scope.
- Persist state to the local state file after every hand-off, review and integration.
- Do not leave background processes running when finished.
