# Documentation

- Public documents are in English, with one H1, a Summary of at most 10 lines after the title, ATX headings, blank lines around headings/lists/tables, fenced code blocks with a language, no trailing spaces. Run the markdown linter.
- Do not present unimplemented things as implemented. Use "shall" for requirements and "planned" for the rest. Never claim a platform is supported without a real test on it.
- No local paths of any machine, no machine names, no personal data, no disc or executable hashes, no file listings of discs, no disassembly, no assets.
- Cross-reference instead of repeating; one fact has one home. Canonical names live in `docs/sdds/000-shared-definitions.md`.
- Update docs in the same change as the behaviour. Keep the traceability matrix (requirement, ADR, SDD, epic, task, verification, evidence) current.
- Technical claims record source, date consulted, version or commit, evidence, limits, confidence, and a classification: verified fact, developer claim, inference, hypothesis, or locally proven result.
- A decision awaiting approval is "Proposed", never "Accepted".
- Do not create empty folders or placeholder files. `CHANGELOG.md` follows Keep a Changelog.
