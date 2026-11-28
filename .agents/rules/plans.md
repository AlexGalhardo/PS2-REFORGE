# Plans, epics and tasks

- The roadmap is `docs/plans/00-roadmap.md`, grouped by numbered phases; one file per epic (`NN-name.md`) from `templates/epic.md`; numbering is stable.
- An epic lists: metadata (phase, priority, status, size, owner, dependencies, modules), objective, requirements covered, scope and out of scope, contracts, tasks, tests, security, performance, platforms, acceptance criteria, required evidence, definition of done, risks, stop conditions, rollback, parallelisation and review hand-off.
- A task has a single objective, a verification command, an expected result and one independent commit. Forbidden: "implement the runtime", "improve performance", "fix all bugs".
- Keep the matrix Requirement, ADR, SDD, Epic, Task, Verification, Evidence current.
- Never mark an incomplete task done. If an assumption in the plan is false, stop and report; do not silently rescope.
- Plans live only in versioned paths; check `.gitignore` before writing a plan file.
- Changing acceptance criteria needs the orchestrator's approval and a recorded reason.
- Blocked epic: record the reason, options and a recommendation, then move to another epic.
