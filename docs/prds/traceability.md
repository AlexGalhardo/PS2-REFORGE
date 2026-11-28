# Requirements traceability

## Summary

- One table maps each of the 213 requirements to decision records (ADR), design documents (SDD), provisional epics and the verification method.
- The columns Task and Evidence are added in the roadmap stage, when epics and tasks are fixed; they are intentionally absent now.
- Epic identifiers are provisional (see the stage 4 brief); the final list and numbering are fixed in the roadmap stage.
- ADR-0001 exists; ADR-0002 to ADR-0009 and SDD-000 to SDD-050 are being written and are referenced by number only.
- Partly open after EPIC-008 delivery 1 (see `docs/plans/008-gui-shell-import-build-flow.md`, section 4.3): `FR-IMPORT-001` (path entry only; the file picker and drag and drop are reserved), `FR-LIB-008`, `FR-LIB-009` and `FR-DIST-002` (blocked on core accessors, roadmap blocker B-11).
- A dash in the ADR or SDD column means that no decision record or design document in the current set covers the requirement; these are gaps to review.
- Verification names the method (test, inspection, demonstration, measurement, analysis) and the PRD number that holds the acceptance criterion.

## Decision records and design documents

| Reference | Subject |
| --- | --- |
| ADR-0001 | Project licence |
| ADR-0002 | Engine as external process |
| ADR-0003 | Engine fork in C++ |
| ADR-0004 | Game data and AI agents |
| ADR-0005 | Toolchain distribution |
| ADR-0006 | `unsafe` policy |
| ADR-0007 | AI-assisted contributions |
| ADR-0008 | Runtime reference architecture |
| ADR-0009 | CLI first, MCP later |
| SDD-000 | Shared definitions |
| SDD-010 | Disc |
| SDD-020 | Analysis |
| SDD-030 | Engine adapter |
| SDD-040 | Core |
| SDD-050 | CLI |

## Traceability table

| Requirement | Milestone | ADR | SDD | Epic | Verification |
| --- | --- | --- | --- | --- | --- |
| `FR-VISION-001` | M1 | ADR-0002, ADR-0008 | SDD-000 | EPIC-004, EPIC-005 | Demonstration (000) |
| `FR-VISION-002` | M1 | ADR-0001, ADR-0004, ADR-0005 | — | EPIC-017, EPIC-001 | Test (000) |
| `FR-VISION-003` | M1 | ADR-0002, ADR-0003 | SDD-030 | EPIC-004 | Test (000) |
| `FR-VISION-004` | M1 | ADR-0002, ADR-0009 | SDD-050, SDD-040 | EPIC-005, EPIC-006, EPIC-004 | Demonstration (000) |
| `FR-VISION-005` | M1 | ADR-0002, ADR-0008 | SDD-000 | EPIC-001, EPIC-017 | Test (000) |
| `FR-VISION-006` | M1 | ADR-0008 | SDD-040, SDD-000 | EPIC-006 | Test (000) |
| `FR-VISION-007` | M1 | ADR-0008 | SDD-040 | EPIC-006 | Test (000) |
| `FR-VISION-008` | M1 | ADR-0008 | — | EPIC-014 | Inspection (000) |
| `FR-VISION-009` | M2 | ADR-0002, ADR-0008 | SDD-040 | EPIC-008, EPIC-007 | Demonstration (000) |
| `FR-VISION-010` | M1 | ADR-0005 | SDD-030, SDD-050 | EPIC-004, EPIC-005 | Test (000) |
| `FR-VISION-011` | Phase 7 | ADR-0008 | — | EPIC-020 | Test (000) |
| `FR-VISION-012` | Phase 4 | ADR-0003, ADR-0008 | SDD-030 | EPIC-014, EPIC-016 | Inspection (000) |
| `FR-IMPORT-001` | M1 | — | SDD-010, SDD-040 | EPIC-002, EPIC-007, EPIC-008 | Test (010) |
| `FR-IMPORT-002` | M1 | — | SDD-010 | EPIC-002 | Test (010) |
| `FR-IMPORT-003` | M1 | ADR-0002 | SDD-010, SDD-030 | EPIC-002, EPIC-004 | Test (010) |
| `FR-IMPORT-004` | M1 | — | SDD-010, SDD-050 | EPIC-002, EPIC-005 | Test (010) |
| `FR-IMPORT-005` | M1 | — | SDD-010 | EPIC-002 | Measurement (010) |
| `FR-IMPORT-006` | M1 | — | SDD-010, SDD-040 | EPIC-007 | Test (010) |
| `FR-IMPORT-007` | M2 | — | SDD-040 | EPIC-007, EPIC-009 | Test (010) |
| `FR-IMPORT-008` | M2 | — | SDD-040 | EPIC-007, EPIC-008 | Test (010) |
| `FR-LIB-001` | M1 | — | SDD-040, SDD-000 | EPIC-007 | Test (010) |
| `FR-LIB-002` | M1 | — | SDD-000, SDD-040 | EPIC-007, EPIC-008 | Test (010) |
| `FR-LIB-003` | M1 | — | SDD-040, SDD-000 | EPIC-007 | Test (010) |
| `FR-LIB-004` | M1 | — | SDD-050, SDD-040 | EPIC-005, EPIC-007 | Test (010) |
| `FR-LIB-005` | M1 | — | SDD-000, SDD-040 | EPIC-007, EPIC-005 | Test (010) |
| `FR-LIB-006` | M2 | — | SDD-040 | EPIC-008 | Test (010) |
| `FR-LIB-007` | M2 | — | SDD-040 | EPIC-008 | Test (010) |
| `FR-LIB-008` | M2 | — | SDD-040 | EPIC-008, EPIC-007 | Test (010) |
| `FR-LIB-009` | M2 | — | SDD-040 | EPIC-007, EPIC-008 | Test (010) |
| `FR-LIB-010` | M2 | ADR-0005 | SDD-030, SDD-040 | EPIC-007, EPIC-004 | Test (010) |
| `FR-LIB-011` | M2 | ADR-0005 | SDD-040 | EPIC-008, EPIC-017 | Demonstration (010) |
| `NFR-LIB-001` | M1 | — | SDD-040 | EPIC-007 | Test (010) |
| `NFR-LIB-002` | M2 | — | SDD-000, SDD-040 | EPIC-007 | Test (010) |
| `FR-RECOMP-001` | M1 | ADR-0004 | SDD-020 | EPIC-003, EPIC-005 | Test (020) |
| `FR-RECOMP-002` | M1 | ADR-0002, ADR-0003, ADR-0005 | SDD-010, SDD-020 | EPIC-002, EPIC-003 | Test (020) |
| `FR-RECOMP-003` | M1 | ADR-0005 | SDD-030 | EPIC-004 | Test (020) |
| `FR-RECOMP-004` | M1 | ADR-0005 | SDD-030 | EPIC-004 | Test (020) |
| `FR-RECOMP-005` | M1 | ADR-0002 | SDD-030 | EPIC-004 | Test (020) |
| `FR-RECOMP-006` | M1 | ADR-0002 | SDD-030, SDD-050 | EPIC-004, EPIC-005 | Test (020) |
| `FR-RECOMP-007` | M1 | ADR-0002, ADR-0003, ADR-0005 | SDD-030, SDD-000 | EPIC-004, EPIC-007 | Test (020) |
| `FR-RECOMP-008` | M1 | ADR-0002, ADR-0003, ADR-0005 | SDD-030, SDD-040 | EPIC-004, EPIC-007 | Test (020) |
| `FR-RECOMP-009` | M1 | ADR-0002, ADR-0003, ADR-0005 | SDD-050, SDD-040 | EPIC-005, EPIC-008 | Test (020) |
| `FR-RECOMP-010` | M1 | ADR-0002 | SDD-030, SDD-040 | EPIC-004, EPIC-007, EPIC-005 | Test (020) |
| `FR-RECOMP-011` | M1 | ADR-0002, ADR-0003, ADR-0005 | SDD-030, SDD-040 | EPIC-004, EPIC-007 | Test (020) |
| `FR-RECOMP-012` | M1 | ADR-0002 | SDD-030, SDD-010 | EPIC-004 | Test (020) |
| `FR-RECOMP-013` | M1 | ADR-0002 | SDD-030 | EPIC-004 | Test (020) |
| `FR-RECOMP-014` | M1 | ADR-0002, ADR-0003, ADR-0005 | SDD-030 | EPIC-004, EPIC-005 | Test (020) |
| `FR-RECOMP-015` | M1 | ADR-0005 | SDD-030, SDD-050 | EPIC-004, EPIC-005 | Test (020) |
| `FR-RECOMP-016` | M2 | ADR-0002, ADR-0003, ADR-0005 | SDD-040 | EPIC-007 | Test (020) |
| `FR-RECOMP-017` | M1 | ADR-0003, ADR-0005 | SDD-030 | EPIC-004, EPIC-016 | Test (020) |
| `FR-RUN-001` | M1 | ADR-0002 | SDD-030, SDD-050 | EPIC-004, EPIC-005 | Test (030) |
| `FR-RUN-002` | M1 | ADR-0002, ADR-0008 | SDD-050, SDD-040 | EPIC-005, EPIC-007 | Test (030) |
| `FR-RUN-003` | M2 | ADR-0002, ADR-0008 | SDD-040 | EPIC-007, EPIC-008 | Test (030) |
| `FR-RUN-004` | M2 | ADR-0002, ADR-0008 | SDD-040, SDD-030 | EPIC-009, EPIC-004 | Test (030) |
| `FR-RUN-005` | M1 | ADR-0002, ADR-0008 | SDD-040 | EPIC-007 | Test (030) |
| `FR-RUN-006` | M1 | ADR-0002, ADR-0008 | SDD-030, SDD-040 | EPIC-005, EPIC-008 | Test (030) |
| `FR-RUN-007` | M1 | ADR-0002, ADR-0008 | SDD-030, SDD-040 | EPIC-005, EPIC-007 | Test (030) |
| `FR-RUN-008` | M1 | ADR-0004 | SDD-030 | EPIC-004 | Demonstration (030) |
| `FR-RUN-009` | M1 | ADR-0008 | SDD-030, SDD-040 | EPIC-004, EPIC-006 | Test (030) |
| `FR-RUN-010` | M1 | ADR-0002, ADR-0008 | SDD-050 | EPIC-005, EPIC-014 | Test (030) |
| `NFR-RUN-001` | M2 | ADR-0002 | SDD-030, SDD-040 | EPIC-007, EPIC-004 | Test (030) |
| `FR-COMPAT-001` | M1 | ADR-0008 | SDD-040, SDD-050 | EPIC-006, EPIC-005 | Test (030) |
| `FR-COMPAT-002` | M1 | ADR-0008 | SDD-000, SDD-040 | EPIC-006 | Test (030) |
| `FR-COMPAT-003` | M1 | ADR-0008 | SDD-040 | EPIC-006 | Test (030) |
| `FR-COMPAT-004` | M1 | ADR-0008 | SDD-040 | EPIC-006 | Test (030) |
| `FR-COMPAT-005` | M1 | ADR-0004 | SDD-040 | EPIC-006, EPIC-004 | Test (030) |
| `FR-COMPAT-006` | M1 | ADR-0008 | SDD-040 | EPIC-006, EPIC-013 | Test (030) |
| `FR-COMPAT-007` | M3 | ADR-0008 | SDD-040 | EPIC-006 | Test (030) |
| `FR-COMPAT-008` | M1 | ADR-0004 | SDD-040 | EPIC-006 | Test (030) |
| `FR-COMPAT-009` | M1 | ADR-0008 | SDD-040 | EPIC-006 | Test (030) |
| `FR-COMPAT-010` | M2 | ADR-0008 | SDD-000, SDD-040 | EPIC-008, EPIC-006 | Test (030) |
| `FR-COMPAT-011` | Phase 3 | ADR-0008 | — | EPIC-006 | Test (030) |
| `FR-COMPAT-012` | Phase 3 | ADR-0008 | — | EPIC-014 | Test (030) |
| `FR-COMPAT-013` | Phase 3 | ADR-0008 | SDD-040 | EPIC-006, EPIC-015 | Test (030) |
| `FR-SET-001` | M1 | — | SDD-050, SDD-000 | EPIC-007, EPIC-005 (store, resolver, `config`); EPIC-009 (`unset`, effects) | Test (040) |
| `FR-SET-002` | M1 | — | SDD-040, SDD-000 | EPIC-007 (validation); EPIC-009 (registry drift test, file names in errors, negative values) | Test (040) |
| `FR-SET-003` | M2 | — | SDD-040, SDD-000 | EPIC-009 | Test (040) |
| `FR-SET-004` | M2 | — | SDD-040, SDD-000 | EPIC-009 | Test (040) |
| `FR-SET-005` | M2 | — | SDD-040 | EPIC-009, EPIC-008 | Test (040) |
| `FR-SET-006` | M2 | — | SDD-040 | EPIC-009 | Test (040) |
| `FR-SET-007` | M2 | — | SDD-040 | EPIC-009, EPIC-018 | Test (040) |
| `FR-SAVE-001` | M3 | — | SDD-040, SDD-030 | EPIC-010 | Test (040) |
| `FR-SAVE-002` | M3 | — | SDD-040 | EPIC-010 | Test (040) |
| `FR-SAVE-003` | M3 | — | SDD-040, SDD-050 | EPIC-010, EPIC-005, EPIC-008 | Test (040) |
| `FR-SAVE-004` | M3 | — | SDD-040 | EPIC-010 | Test (040) |
| `FR-SAVE-005` | M3 | — | SDD-040 | EPIC-010 | Test (040) |
| `FR-SAVE-006` | M3 | — | SDD-040, SDD-030 | EPIC-010 | Test (040) |
| `FR-SAVE-007` | M3 | — | SDD-040 | EPIC-010 | Test (040) |
| `FR-SAVE-008` | M3 | — | SDD-040 | EPIC-010 | Test (040) |
| `FR-SAVE-009` | M3 | — | SDD-040 | EPIC-010, EPIC-007 | Test (040) |
| `FR-SAVE-010` | M3 | ADR-0002 | SDD-030, SDD-040 | EPIC-010 | Test (040) |
| `FR-INPUT-001` | M2 | — | SDD-040 | EPIC-013, EPIC-018 | Test (040) |
| `FR-INPUT-002` | M2 | — | SDD-040 | EPIC-013 | Demonstration (040) |
| `FR-INPUT-003` | M2 | — | SDD-040 | EPIC-013, EPIC-018 | Test (040) |
| `FR-INPUT-004` | M2 | ADR-0002 | SDD-040, SDD-030 | EPIC-013, EPIC-009 | Test (040) |
| `FR-INPUT-005` | M2 | — | SDD-040 | EPIC-013 | Test (040) |
| `FR-INPUT-006` | M2 | — | SDD-040 | EPIC-013, EPIC-018 | Test (040) |
| `FR-INPUT-007` | M2 | ADR-0002 | SDD-040, SDD-030 | EPIC-013, EPIC-004 | Test (040) |
| `FR-INPUT-008` | Phase 3 | ADR-0008 | SDD-040 | EPIC-014, EPIC-013 | Test (040) |
| `FR-CHEAT-001` | M4 | — | SDD-040, SDD-030 | EPIC-011 | Test (050) |
| `FR-CHEAT-002` | M4 | — | SDD-040 | EPIC-011 | Test (050) |
| `FR-CHEAT-003` | M4 | — | SDD-040 | EPIC-011 | Test (050) |
| `FR-CHEAT-004` | M4 | — | SDD-040, SDD-050 | EPIC-011, EPIC-005, EPIC-008 | Test (050) |
| `FR-CHEAT-005` | M4 | ADR-0002 | SDD-040, SDD-030 | EPIC-011 | Test (050) |
| `FR-CHEAT-006` | M4 | — | SDD-040 | EPIC-011 | Test (050) |
| `FR-CHEAT-007` | M4 | — | SDD-040 | EPIC-011 | Test (050) |
| `FR-CHEAT-008` | M4 | — | SDD-040, SDD-050 | EPIC-011, EPIC-005 | Test (050) |
| `FR-CHEAT-009` | M4 | ADR-0001 | — | EPIC-011, EPIC-017 | Inspection (050) |
| `FR-CHEAT-010` | M4 | — | SDD-040 | EPIC-011, EPIC-008 | Test (050) |
| `FR-MOD-001` | M5 | ADR-0008 | SDD-040 | EPIC-012 | Test (050) |
| `FR-MOD-002` | M5 | ADR-0002, ADR-0008 | SDD-030, SDD-040 | EPIC-012, EPIC-004 | Test (050) |
| `FR-MOD-003` | M5 | ADR-0008 | SDD-040 | EPIC-012, EPIC-011 | Test (050) |
| `FR-MOD-004` | M5 | ADR-0006 | SDD-040 | EPIC-012 | Test (050) |
| `FR-MOD-005` | M5 | ADR-0006 | SDD-040 | EPIC-012 | Test (050) |
| `FR-MOD-006` | M5 | ADR-0008 | SDD-040, SDD-050 | EPIC-012, EPIC-005, EPIC-008 | Test (050) |
| `FR-MOD-007` | M5 | ADR-0008 | SDD-040, SDD-030 | EPIC-012 | Test (050) |
| `FR-MOD-008` | M5 | ADR-0008 | SDD-040, SDD-050 | EPIC-012, EPIC-005, EPIC-008 | Test (050) |
| `FR-MOD-009` | M5 | ADR-0008 | — | EPIC-012 | Inspection (050) |
| `FR-MOD-010` | Phase 6 | ADR-0008 | SDD-040, SDD-030 | EPIC-012 | Test (050) |
| `FR-PLUGIN-001` | Phase 6 | ADR-0006, ADR-0008 | — | EPIC-012 | Test (050) |
| `FR-PLUGIN-002` | Phase 6 | ADR-0006, ADR-0008 | — | EPIC-012 | Test (050) |
| `FR-PLUGIN-003` | Phase 6 | ADR-0006 | — | EPIC-012 | Test (050) |
| `FR-PLUGIN-004` | Phase 6 | ADR-0006, ADR-0008 | — | EPIC-012 | Test (050) |
| `FR-PLUGIN-005` | Phase 6 | ADR-0001 | — | EPIC-012 | Inspection (050) |
| `FR-GH-001` | Phase 7 | ADR-0008 | — | EPIC-020 | Test (060) |
| `FR-GH-002` | Phase 7 | ADR-0004, ADR-0008 | SDD-040 | EPIC-020 | Test (060) |
| `FR-GH-003` | Phase 7 | ADR-0008 | SDD-040 | EPIC-020, EPIC-015 | Test (060) |
| `FR-GH-004` | Phase 3 | ADR-0004 | — | EPIC-015 | Inspection (060) |
| `FR-GH-005` | Phase 7 | ADR-0001 | — | EPIC-020 | Test (060) |
| `FR-GH-006` | Phase 7 | ADR-0002, ADR-0008 | — | EPIC-020, EPIC-012 | Test (060) |
| `FR-GH-007` | Phase 7 | ADR-0001 | — | EPIC-020 | Test (060) |
| `FR-GH-008` | Phase 7 | ADR-0004, ADR-0008 | SDD-040 | EPIC-020, EPIC-008 | Test (060) |
| `FR-GH-009` | Phase 7 | ADR-0004, ADR-0008 | SDD-040 | EPIC-020, EPIC-009 | Test (060) |
| `FR-GH-010` | Phase 7 | ADR-0008 | — | EPIC-020 | Inspection (060) |
| `FR-GH-011` | Phase 7 | ADR-0001 | — | EPIC-020 | Inspection (060) |
| `FR-GH-012` | Phase 7 | ADR-0004, ADR-0008 | SDD-040 | EPIC-020, EPIC-018 | Test (060) |
| `FR-CLI-001` | M1 | ADR-0009 | SDD-050, SDD-000 | EPIC-005 | Test (070) |
| `FR-CLI-002` | M1 | ADR-0009 | SDD-050, SDD-000 | EPIC-005 | Test (070) |
| `FR-CLI-003` | M1 | ADR-0009 | SDD-050, SDD-000 | EPIC-005 | Test (070) |
| `FR-CLI-004` | M1 | ADR-0009 | SDD-050, SDD-000 | EPIC-005 | Test (070) |
| `FR-CLI-005` | M1 | ADR-0009 | SDD-050 | EPIC-005 | Test (070) |
| `FR-CLI-006` | M1 | ADR-0009 | SDD-050 | EPIC-005 | Test (070) |
| `FR-CLI-007` | M1 | ADR-0009 | SDD-040, SDD-050 | EPIC-001, EPIC-005 | Inspection (070) |
| `FR-CLI-008` | M1 | ADR-0009 | SDD-050 | EPIC-005, EPIC-004 | Test (070) |
| `FR-CLI-009` | M1 | ADR-0002 | SDD-050, SDD-030 | EPIC-005, EPIC-004 | Test (070) |
| `FR-CLI-010` | M1 | ADR-0009 | SDD-050, SDD-000 | EPIC-005 | Test (070) |
| `FR-CLI-011` | M1 | ADR-0004 | SDD-050, SDD-040 | EPIC-005 | Test (070) |
| `FR-CLI-012` | M3 | ADR-0009 | SDD-050 | EPIC-005, EPIC-010, EPIC-011, EPIC-012 | Test (070) |
| `FR-CLI-013` | M1 | ADR-0009 | SDD-050 | EPIC-005 | Test (070) |
| `FR-MCP-001` | Phase 6 | ADR-0009 | SDD-050, SDD-040 | EPIC-019 | Test (070) |
| `FR-MCP-002` | Phase 6 | ADR-0009 | SDD-050 | EPIC-019 | Test (070) |
| `FR-MCP-003` | Phase 6 | ADR-0009 | SDD-050 | EPIC-019 | Test (070) |
| `FR-MCP-004` | Phase 6 | ADR-0004, ADR-0009 | SDD-050, SDD-040 | EPIC-019 | Test (070) |
| `FR-MCP-005` | Phase 6 | ADR-0009 | SDD-050 | EPIC-019 | Test (070) |
| `FR-MCP-006` | Phase 6 | ADR-0009 | SDD-050, SDD-040 | EPIC-019 | Test (070) |
| `FR-MCP-007` | Phase 6 | ADR-0009 | SDD-050, SDD-000 | EPIC-019, EPIC-005 | Test (070) |
| `FR-MCP-008` | Phase 6 | ADR-0009 | SDD-050 | EPIC-019 | Test (070) |
| `FR-DIST-001` | M1 | ADR-0005 | SDD-030 | EPIC-004, EPIC-017 | Test (080) |
| `FR-DIST-002` | M1 | ADR-0005 | SDD-030, SDD-050 | EPIC-004, EPIC-008 | Demonstration (080) |
| `FR-DIST-003` | M1 | ADR-0005 | SDD-030 | EPIC-004 | Test (080) |
| `FR-DIST-004` | M1 | ADR-0005 | SDD-030 | EPIC-004 | Test (080) |
| `FR-DIST-005` | M2 | ADR-0001, ADR-0004 | — | EPIC-017, EPIC-001 | Test (080) |
| `FR-DIST-006` | M2 | ADR-0005, ADR-0001 | — | EPIC-017 | Demonstration (080) |
| `FR-DIST-007` | Phase 9 | ADR-0001, ADR-0003 | — | EPIC-017, EPIC-016 | Inspection (080) |
| `FR-DIST-008` | Phase 9 | ADR-0005 | — | EPIC-017 | Demonstration (080) |
| `FR-DIST-009` | Phase 9 | ADR-0005 | — | EPIC-017 | Inspection (080) |
| `FR-DIST-010` | Phase 9 | ADR-0005, ADR-0001 | — | EPIC-017 | Inspection (080) |
| `FR-DIST-011` | Phase 9 | ADR-0005, ADR-0001 | — | EPIC-017 | Test (080) |
| `FR-DIST-012` | M1 | ADR-0003, ADR-0005 | SDD-030 | EPIC-016, EPIC-017 | Inspection (080) |
| `FR-UPD-001` | Phase 9 | ADR-0005 | — | EPIC-017 | Test (080) |
| `FR-UPD-002` | Phase 9 | ADR-0005 | — | EPIC-017 | Test (080) |
| `FR-UPD-003` | Phase 9 | ADR-0005 | — | EPIC-017 | Demonstration (080) |
| `FR-UPD-004` | Phase 9 | ADR-0005 | SDD-040 | EPIC-017, EPIC-007 | Test (080) |
| `FR-UPD-005` | M2 | ADR-0003, ADR-0005 | SDD-030, SDD-040 | EPIC-004, EPIC-007, EPIC-016 | Test (080) |
| `NFR-PERF-001` | M1 | ADR-0008 | SDD-030 | EPIC-004, EPIC-014 | Measurement (090) |
| `NFR-PERF-002` | M1 | ADR-0008 | — | EPIC-014, EPIC-006 | Measurement (090) |
| `NFR-PERF-003` | M1 | ADR-0008 | — | EPIC-014 | Inspection (090) |
| `NFR-PERF-004` | M2 | ADR-0008 | SDD-040 | EPIC-008 | Measurement (090) |
| `NFR-SEC-001` | M1 | ADR-0006 | SDD-010, SDD-020 | EPIC-002, EPIC-003, EPIC-001 | Test (090) |
| `NFR-SEC-002` | M1 | ADR-0006 | SDD-010, SDD-020 | EPIC-002, EPIC-003 | Test (090) |
| `NFR-SEC-003` | M1 | ADR-0006 | SDD-010, SDD-040 | EPIC-002, EPIC-012 | Test (090) |
| `NFR-SEC-004` | M1 | ADR-0006 | — | EPIC-001 | Inspection (090) |
| `NFR-SEC-005` | M1 | ADR-0002, ADR-0008 | SDD-030 | EPIC-004 | Test (090) |
| `NFR-SEC-006` | M1 | ADR-0005 | SDD-030 | EPIC-004 | Test (090) |
| `NFR-SEC-007` | M1 | ADR-0001, ADR-0006 | — | EPIC-001 | Test (090) |
| `NFR-SEC-008` | M2 | ADR-0009 | — | EPIC-008, EPIC-019 | Inspection (090) |
| `NFR-SEC-009` | Phase 8 | ADR-0002, ADR-0008 | — | EPIC-004 | Test (090) |
| `NFR-PRIV-001` | M1 | ADR-0004 | SDD-030, SDD-040 | EPIC-004, EPIC-017 | Test (090) |
| `NFR-PRIV-002` | M1 | ADR-0004 | SDD-050, SDD-040 | EPIC-005, EPIC-006 | Test (090) |
| `NFR-PRIV-003` | M1 | ADR-0004 | SDD-020 | EPIC-003 | Test (090) |
| `NFR-PRIV-004` | M2 | ADR-0004 | SDD-040 | EPIC-007 | Test (090) |
| `NFR-A11Y-001` | M2 | — | SDD-040 | EPIC-018 | Test (090) |
| `NFR-A11Y-002` | M2 | — | SDD-040 | EPIC-018 | Test (090) |
| `NFR-A11Y-003` | M2 | — | SDD-040 | EPIC-018 | Test (090) |
| `NFR-A11Y-004` | M2 | — | SDD-040 | EPIC-018 | Test (090) |
| `NFR-A11Y-005` | M2 | — | SDD-040 | EPIC-018 | Test (090) |
| `NFR-DIST-001` | M1 | ADR-0005, ADR-0001 | — | EPIC-001, EPIC-017 | Inspection (090) |
| `NFR-DIST-002` | M2 | ADR-0005, ADR-0001 | SDD-040, SDD-030 | EPIC-001 | Test (090) |
| `NFR-DIST-003` | M1 | ADR-0005, ADR-0001 | SDD-040, SDD-030 | EPIC-007, EPIC-004 | Test (090) |
| `FR-COMM-001` | M1 | ADR-0001 | — | EPIC-001 | Inspection (100) |
| `FR-COMM-002` | M1 | ADR-0001 | — | EPIC-001, EPIC-016 | Test (100) |
| `FR-COMM-003` | M1 | ADR-0001, ADR-0007 | — | EPIC-001 | Demonstration (100) |
| `FR-COMM-004` | M1 | ADR-0007 | — | EPIC-001, EPIC-016 | Inspection (100) |
| `FR-COMM-005` | M1 | ADR-0003, ADR-0007 | — | EPIC-016 | Inspection (100) |
| `FR-COMM-006` | M1 | ADR-0003 | — | EPIC-016 | Inspection (100) |
| `FR-COMM-007` | M1 | ADR-0001, ADR-0007 | — | EPIC-001 | Inspection (100) |
| `FR-COMM-008` | M2 | ADR-0001, ADR-0007 | — | EPIC-001 | Inspection (100) |
| `FR-COMM-009` | M2 | ADR-0007 | — | EPIC-001 | Inspection (100) |
| `FR-COMM-010` | M2 | ADR-0001, ADR-0007 | — | EPIC-001, EPIC-006 | Inspection (100) |
| `FR-COMM-011` | M2 | ADR-0001, ADR-0007 | — | EPIC-001 | Inspection (100) |
| `FR-COMM-012` | M1 | ADR-0001, ADR-0007 | — | EPIC-001, EPIC-017 | Test (100) |
| `FR-COMM-013` | Phase 9 | ADR-0001, ADR-0007 | — | EPIC-017 | Inspection (100) |
| `FR-COMM-014` | Phase 6 | ADR-0001, ADR-0007 | — | EPIC-012 | Inspection (100) |

## Requirement count per PRD

| PRD | Requirements |
| --- | ---: |
| 000 | 12 |
| 010 | 21 |
| 020 | 17 |
| 030 | 24 |
| 040 | 25 |
| 050 | 25 |
| 060 | 12 |
| 070 | 21 |
| 080 | 17 |
| 090 | 25 |
| 100 | 14 |
| Total | 213 |
