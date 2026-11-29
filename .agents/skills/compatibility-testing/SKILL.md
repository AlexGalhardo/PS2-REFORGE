---
name: compatibility-testing
description: Test a title locally and record its compatibility level C0 to C9 with evidence, without leaking game data. Use when a task needs a compatibility result for a test title.
---

# Compatibility testing

## When to use

Assessing a test title through the project's own CLI. Games are local only (`.agents/rules/game-data.md`).

## Steps

1. Identify the title by public name and serial only; never record paths, hashes of discs in public docs, or machine names.
2. Record the engine reference (kind, commit, toolchain manifest hash) and the environment (OS, GPU class, date).
3. Run in order: `reforgeon identify`, `reforgeon analyze`, `reforgeon build`, `reforgeon run`, using `--json` and keeping the event stream.
4. Determine the highest level reached using the definitions: C1 identified, C2 analysed, C3 recompiled, C4 boots, C5 menus, C6 gameplay started, C7 30 minutes stable with frame time, C8 campaign, C9 documented per-game criteria.
5. Record the fraction of executed code that came from a run-time fallback. A fallback to an emulator is not a successful recompilation.
6. For levels C4 and above, a human observation or a recorded, reproducible measure is required; a build or exit code alone is not proof.
7. Write the report (`reforgeon report`) and update the per-game compatibility page with level, evidence, issues and next steps; open a `BUG-NNN` per problem.

## Verification

- Level claims cite the commands run, the date, the engine reference and the observation.
- Nothing proprietary (images, assets, disassembly, generated code) is attached to the page.

## Stop conditions

- The disc is unreadable or unsupported: record the exit code and stop.
- A step would upload game data or generated code: stop.
- Uncertain level: record the lower one.
