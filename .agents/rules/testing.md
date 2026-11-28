# Testing

- Every bug fix and every non-trivial logic change ships with a test that fails without the change. Security findings get a regression test.
- Never disable, skip, loosen or delete a test or acceptance criterion to make a run pass. Fix the cause.
- Public CI uses only synthetic fixtures and redistributable homebrew. Tests that use the user's games run locally only and never send discs or proprietary data to CI.
- Fixtures are generated or hand-built; no disc content, BIOS, or game assets in the repository.
- Parsers get tests for truncated, oversized, zeroed and hostile input; add `proptest` properties where an invariant exists. Fuzzing, mutation testing, Miri, sanitizers and coverage tools are adopted only after checking maturity and need.
- Tests are deterministic: no wall-clock, network or ordering dependence; use `tempfile` for scratch directories.
- Run the narrowest affected test while working and the full workspace set before hand-off (`AGENTS.md`).
- A compatibility level claim (C0 to C9) needs recorded evidence: engine reference, date, what was run, what was observed, fallback fraction.
- Absence of failures found does not prove absence of bugs; state test limits in the hand-off.
- QA campaigns run per phase and record one `BUG-NNN` per problem; reproduce before fixing.
