# PRD 070: CLI and MCP

## Summary

- The CLI `reforgeon` is the first interface (ADR-0009); the MCP server is a later, thin wrapper over the same core operations.
- JSON output, JSON Lines events, stable exit codes and stable `RF-<AREA>-NNN` error codes are part of the contract.
- The CLI depends only on `reforgeon-core` and holds no logic of its own.
- The MCP server never returns game content and makes no network connection of its own.
- This PRD holds 21 requirements (`FR-CLI-001` to `013`, `FR-MCP-001` to `008`).

## Commands

| Command | Purpose |
| --- | --- |
| `reforgeon identify <image>` | Read the disc and print serial, region, version, boot executable and image hash |
| `reforgeon analyze <image or GameId>` | Produce `analysis.json` |
| `reforgeon library add, list, show, remove` | Manage the library |
| `reforgeon engine status, prepare, verify` | Show, download and verify, or re-verify the engine and toolchain |
| `reforgeon build <GameId>` | Recompile through the engine |
| `reforgeon run <GameId> [--build <BuildId>]` | Start the built game |
| `reforgeon report <GameId>` | Write the compatibility report |
| `reforgeon config get, set, list` | Settings |
| `reforgeon doctor` | Environment diagnosis and local diagnostic bundle |

## Exit codes

0 success, 1 unspecified failure, 2 usage error, 10 invalid or unreadable image, 11 unsupported image format, 12 not a PS2 disc, 20 engine not prepared, 21 engine build failed, 22 engine run failed, 30 I/O error, 40 cancelled, 50 network needed but disabled.

## Events

`job.started`, `job.progress`, `job.log`, `job.finished`, `job.failed`, `engine.download.progress`, `engine.verify.result`, `build.stage`, `run.started`, `run.exited`, written as JSON Lines with the field `event`.

## Requirements

Each requirement is one testable statement. Milestones M1 to M5 and phases are defined in PRD 000; priorities are must, should or could. Epic identifiers are provisional and are fixed in the roadmap stage. Traceability to decisions, design documents and verification is in `traceability.md`.

| ID | Requirement | Milestone | Priority | Epics | Acceptance criterion |
| --- | --- | --- | --- | --- | --- |
| `FR-CLI-001` | The platform shall provide a binary `reforgeon` with the commands `identify`, `analyze`, `library`, `engine`, `build`, `run`, `report`, `config` and `doctor`, and the global flags `--json`, `--data-dir`, `--offline`, `--verbose` and `--quiet`. | M1 | must | EPIC-005 | `reforgeon --help` lists all commands and flags, and `reforgeon <command> --help` returns exit code 0 for each. |
| `FR-CLI-002` | The CLI shall print machine-readable results with `--json`: one JSON object for a result and JSON Lines with an `event` field for events. | M1 | must | EPIC-005 | Every line of `reforgeon build --json` parses as JSON and every event line carries an `event` value from the defined set. |
| `FR-CLI-003` | The CLI shall return the exit codes 0, 1, 2, 10, 11, 12, 20, 21, 22, 30, 40 and 50 with the meanings in the shared definitions. | M1 | must | EPIC-005 | A test matrix triggers each code with a fixture and checks the value returned. |
| `FR-CLI-004` | The CLI shall report each failure with a stable `RF-<AREA>-NNN` code in its JSON output and in its text output, and each code shall be documented. | M1 | must | EPIC-005 | Each code returned by the test matrix appears in the error-code table of the documentation; a test fails when a code is undocumented. |
| `FR-CLI-005` | The CLI shall write results to standard output and logs and diagnostics to standard error, and shall honour `--quiet`, `--verbose` and `REFORGEON_LOG`. | M1 | should | EPIC-005 | With `--json`, standard output contains only JSON; `--quiet` removes progress text from standard error. |
| `FR-CLI-006` | The CLI shall never prompt for input and shall refuse a destructive operation unless the explicit confirmation flag of that command is given. | M1 | must | EPIC-005 | `library remove <GameId>` without the flag returns exit code 2 and changes nothing; with the flag it succeeds. |
| `FR-CLI-007` | The CLI crate shall depend on no workspace crate other than the core crate, and shall contain no application logic of its own. | M1 | must | EPIC-001, EPIC-005 | `cargo tree -p reforgeon-cli` lists `reforgeon-core` as the only workspace dependency, checked in continuous integration. |
| `FR-CLI-008` | The CLI shall honour `--data-dir` and `--offline` in every command, and shall return exit code 50 when a command needs the network while it is disabled. | M1 | must | EPIC-005, EPIC-004 | For each command, `--data-dir` moves all files, and `--offline` on a command that needs a download returns exit code 50. |
| `FR-CLI-009` | The CLI shall treat an interrupt as cancellation: it shall cancel the running job, end child processes and return exit code 40. | M1 | must | EPIC-005, EPIC-004 | Sending an interrupt to a running stand-in build ends with exit code 40 and no engine process left. |
| `FR-CLI-010` | The CLI shall include `schema_version` in every JSON output and shall change a documented JSON schema only by adding fields within a major version. | M1 | should | EPIC-005 | A schema-compatibility test compares each output against the previous release's schema and fails on removed or retyped fields within a major version. |
| `FR-CLI-011` | The `doctor` command shall diagnose the environment and write a local diagnostic bundle that excludes game content, generated code, saves, disc images and user-identifying names. | M1 | should | EPIC-005 | The bundle listing for a fixture data directory contains none of `builds/`, `saves/` or any image, and a scan finds no user or host name. |
| `FR-CLI-012` | The CLI shall provide commands for saves, patches and mods, following the same conventions for flags, output and exit codes, with names fixed in the CLI design. | M3 | should | EPIC-005, EPIC-010, EPIC-011, EPIC-012 | Each command added for M3 to M5 passes the output, exit-code and error-code tests of this PRD. |
| `FR-CLI-013` | The project shall generate the CLI reference from the command definitions and shall fail the documentation check when the reference is out of date. | M1 | should | EPIC-005 | Changing a flag description without regenerating the reference makes the documentation check fail. |
| `FR-MCP-001` | The MCP server shall be a thin wrapper over the same core operations as the CLI and shall contain no operation that the core does not offer. | Phase 6 | should | EPIC-019 | A contract test maps every MCP tool to a core operation and fails on a tool without a counterpart. |
| `FR-MCP-002` | The MCP server shall use standard input and output as its default transport and, if a network transport is offered, shall bind only to the loopback interface and require authentication. | Phase 6 | should | EPIC-019 | A test starts the optional transport and finds the socket bound to loopback and rejecting an unauthenticated request. |
| `FR-MCP-003` | The MCP server shall expose read-only tools first (identify, analyze, library list and show, report, config get) and shall enable mutating tools (build, run, config set, library add and remove) only when the user turns them on. | Phase 6 | should | EPIC-019 | By default, the tool list contains no mutating tool; after the setting is enabled, the mutating tools appear. |
| `FR-MCP-004` | The MCP server shall never return game content, disassembly, generated code, secrets or absolute paths outside the data directory. | Phase 6 | must | EPIC-019 | A contract test scans the responses of every tool for fixture content, secrets and out-of-data-directory paths and finds none. |
| `FR-MCP-005` | The MCP server shall make no outgoing network connection of its own. | Phase 6 | must | EPIC-019 | A network capture during a session with all tools in use shows connections only from engine downloads the user started. |
| `FR-MCP-006` | The MCP server shall limit request size and rate and shall treat the cancellation of a tool call as the cancellation of its job. | Phase 6 | should | EPIC-019 | An oversized request is refused; cancelling a build call ends the job in state `cancelled`. |
| `FR-MCP-007` | The MCP server shall use the same JSON schemas, error codes and event names as the CLI. | Phase 6 | should | EPIC-019, EPIC-005 | A shared test suite validates the outputs of the CLI and the MCP server against the same schemas. |
| `FR-MCP-008` | The MCP server shall expose job events as a resource that a client can read. | Phase 6 | could | EPIC-019 | During a stand-in build, a client reads the job resource and receives the `build.stage` events. |

## Open points

- The command table has no commands for saves, patches, mods or cheats (`FR-CLI-012`), and the error-code areas have no area for them; both must be added to the shared definitions.
- The phase of the MCP server is not fixed by the project decisions; Phase 6 is proposed here.

## References

References: `docs/research/index.md`, `docs/research/spike-s1.md`, `docs/adrs/0001-project-license.md`; shared names are defined in `docs/sdds/000-shared-definitions.md`.
