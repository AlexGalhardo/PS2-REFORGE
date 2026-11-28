# PRD 050: Mods, cheats and plugins

## Summary

- Cheats and patches come from user-supplied files (milestone M4); an online lookup is off by default and opt-in per game.
- Mods in the MVP (milestone M5) are data-file replacement and memory patches only; mods never contain executable code.
- Function hooks and plugins are later (Phase 6) and require isolation: separate process or capability-less sandbox.
- The project distributes no cheat database, no patch file (other than synthetic test fixtures) and no mod.
- This PRD holds 25 requirements (`FR-CHEAT-001` to `010`, `FR-MOD-001` to `010`, `FR-PLUGIN-001` to `005`).

## Scope

| Feature | Phase | Mechanism |
| --- | --- | --- |
| Cheats and patches | M4 | Memory patches from files in `games/<GameId>/patches/`, applied at launch |
| Online patch lookup | M4 | Opt-in per game; sends the serial and the executable CRC |
| Mods | M5 | Data-file replacement and memory patches from `games/<GameId>/mods/` |
| Function hooks | Phase 6 | Replace or wrap recompiled functions |
| Plugins | Phase 6 | Isolated third-party extensions with declared capabilities |

## Security stance

Mods and patches are untrusted input. The platform validates them before use, confines their paths, rejects executable code in the MVP, and never changes the disc image or the build (see `NFR-SEC-001` to `003`).

## Requirements

Each requirement is one testable statement. Milestones M1 to M5 and phases are defined in PRD 000; priorities are must, should or could. Epic identifiers are provisional and are fixed in the roadmap stage. Traceability to decisions, design documents and verification is in `traceability.md`.

| ID | Requirement | Milestone | Priority | Epics | Acceptance criterion |
| --- | --- | --- | --- | --- | --- |
| `FR-CHEAT-001` | The platform shall load patches and cheats from user-supplied files in `games/<GameId>/patches/` in the formats listed in the engine contract. | M4 | must | EPIC-011 | A valid fixture patch file placed in `patches/` is listed for the game and passed to the stand-in engine at launch. |
| `FR-CHEAT-002` | The platform shall validate a patch file for syntax, size and address range before use and shall reject an invalid file as a whole, naming the file and line. | M4 | must | EPIC-011 | A fixture with a bad line at line 7 is rejected with a message naming line 7 and none of its entries is passed to the engine. |
| `FR-CHEAT-003` | The platform shall bind a patch to a `GameId` and `disc_version` and shall show a mismatching patch as incompatible without applying it. | M4 | must | EPIC-011 | A patch declared for another `GameId` is listed as incompatible and absent from the engine options. |
| `FR-CHEAT-004` | The platform shall let the user enable and disable each patch per game from the CLI and the GUI and shall keep the choice in the per-game settings. | M4 | must | EPIC-011, EPIC-005, EPIC-008 | Disabling a patch removes it from the engine options at the next launch; the choice survives a restart. |
| `FR-CHEAT-005` | The platform shall apply patches only as memory patches at launch and shall not modify the disc image or the build. | M4 | must | EPIC-011 | After a run with patches, the image hash and the build directory content hash are unchanged. |
| `FR-CHEAT-006` | The platform shall query a patch server only when both `network.allow_patch_lookup` and the per-game opt-in are enabled, and shall tell the user before the first query what is sent and to whom. | M4 | must | EPIC-011 | With defaults, a network capture shows no lookup; with only one of the two switches on, still none; with both, one request that contains only the serial and the executable CRC. |
| `FR-CHEAT-007` | The platform shall store lookup results as ordinary patch files marked with their origin, disabled until the user reviews and enables them. | M4 | must | EPIC-011 | A downloaded fixture patch appears in `patches/` with an origin field and an enabled flag set to false. |
| `FR-CHEAT-008` | The platform shall return exit code 50 for a patch lookup requested while `--offline` is set. | M4 | should | EPIC-011, EPIC-005 | A lookup with `--offline` returns exit code 50 and makes no connection. |
| `FR-CHEAT-009` | The project shall not distribute cheat databases or patch files, other than clearly synthetic fixtures for tests. | M4 | must | EPIC-011, EPIC-017 | The release-content check finds no patch file outside the test fixtures, which carry a synthetic marker. |
| `FR-CHEAT-010` | The GUI shall list each patch with description, author, origin, enabled state and incompatibility warnings. | M4 | should | EPIC-011, EPIC-008 | A GUI test with three fixture patches finds all five attributes for each. |
| `FR-MOD-001` | The platform shall accept as a mod a folder or archive in `games/<GameId>/mods/` with a manifest declaring id, name, version, target `GameId` and `disc_version`, replacement files and memory patches. | M5 | must | EPIC-012 | A valid fixture mod is listed with its manifest fields; a mod without a manifest is rejected with an `RF-LIB-NNN` code. |
| `FR-MOD-002` | The platform shall provide data-file replacement by overlaying the mod's files on the disc content when the game reads them, without modifying the disc image. | M5 | must | EPIC-012, EPIC-004 | With a mod that replaces one file, the stand-in engine receives the overlay mapping, and the image hash is unchanged after a run. |
| `FR-MOD-003` | The platform shall apply a mod's memory patches under the same validation rules as user patches. | M5 | must | EPIC-012, EPIC-011 | A mod with an invalid patch line is rejected as a whole with the file and line named. |
| `FR-MOD-004` | The platform shall reject a mod whose manifest or archive contains an absolute path, a parent-directory reference, a drive letter, a link leaving the mod folder, or an expansion above the configured size limit. | M5 | must | EPIC-012 | Fixtures with each of these cases are rejected with an `RF-IO-NNN` code and nothing is written outside the mod folder. |
| `FR-MOD-005` | The platform shall not accept executable code in a mod package in the MVP and shall reject a package that declares or contains native-code or script file types. | M5 | must | EPIC-012 | Fixtures containing an executable, a library and a script are rejected; a data-only fixture is accepted. |
| `FR-MOD-006` | The platform shall let the user enable, disable and order mods per game and shall report a conflict when two enabled mods replace the same file. | M5 | must | EPIC-012, EPIC-005, EPIC-008 | Two fixture mods replacing one file produce a conflict report; setting an explicit order resolves it and the overlay mapping follows that order. |
| `FR-MOD-007` | The platform shall make a game with all mods disabled behave as without the mod feature, passing no overlay or mod patch to the engine. | M5 | must | EPIC-012 | With the stand-in engine, the command line with all mods disabled is identical to the command line of a game that never had mods. |
| `FR-MOD-008` | The platform shall install a mod from a local folder or archive through the CLI and the GUI and shall not download mods from the internet in the MVP. | M5 | should | EPIC-012, EPIC-005, EPIC-008 | Installing a fixture folder and a fixture archive creates the same mod entry; a network capture of the install shows no connection. |
| `FR-MOD-009` | The project shall publish a modding guide that describes the package format, the validation rules and the legal rule that no game content is shared. | M5 | should | EPIC-012 | The guide exists in the documentation set, passes the documentation lint, and each manifest field of the schema appears in it. |
| `FR-MOD-010` | The platform shall support function hooks that replace or wrap recompiled game functions as a later extension of the mod format. | Phase 6 | should | EPIC-012 | Planned acceptance: a mod that wraps one function of a synthetic fixture program changes the program's output and is removed by disabling the mod; the criteria are fixed in the epic. |
| `FR-PLUGIN-001` | The platform shall run any third-party plugin outside the launcher process or inside a sandbox that grants no capability by default, never in-process with full access. | Phase 6 | should | EPIC-012 | A test plugin that tries to read an arbitrary file and to open a network connection fails both attempts without a granted capability. |
| `FR-PLUGIN-002` | The platform shall require each plugin to declare its capabilities in a manifest and shall grant them only after the user approves them. | Phase 6 | should | EPIC-012 | A plugin declaring a capability is inactive until approved; an approval for one capability does not grant another. |
| `FR-PLUGIN-003` | The platform shall limit the memory and run time of a plugin and end a plugin that exceeds the limits or fails, showing the plugin name to the user, without affecting the launcher. | Phase 6 | should | EPIC-012 | A fixture plugin that loops forever, one that allocates without bound and one that panics are each ended with a notice naming the plugin, and the launcher keeps running. |
| `FR-PLUGIN-004` | The platform shall version the plugin interface with SemVer and shall refuse a plugin built for an incompatible major version. | Phase 6 | should | EPIC-012 | A fixture plugin declaring the next major version is refused with an error naming both versions. |
| `FR-PLUGIN-005` | The public plugin interface shall not expose types of the graphical toolkit. | Phase 6 | could | EPIC-012 | The dependency tree of the plugin interface crate contains no graphical-toolkit crate. |

## Open points

- The patch file formats and whether the engine can overlay replacement files at run time are defined by the engine contract; both are unconfirmed and affect `FR-CHEAT-001` and `FR-MOD-002`.
- No decision record covers plugin isolation yet; a new one is needed before Phase 6.

## References

References: `docs/research/index.md`, `docs/research/spike-s1.md`, `docs/adrs/0001-project-license.md`; shared names are defined in `docs/sdds/000-shared-definitions.md`.
