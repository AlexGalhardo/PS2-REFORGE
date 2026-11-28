# Architecture

- Layering is fixed: `reforge-app` and `reforge-cli` depend only on `reforge-core`; `reforge-core` depends on `reforge-disc`, `reforge-analysis`, `reforge-engine`. Nothing depends upward. Reason: the CLI and GUI must stay thin over one API.
- YAGNI: create a crate only when a task needs it. Planned crates (`reforge-oracle`, `reforge-mcp`, `reforge-ir`, `reforge-translate`, `reforge-runtime`) do not exist until their epic starts.
- The engine runs as a separate process behind the `Engine` trait. Nothing outside `reforge-engine` knows engine internals.
- Universal code contains no per-game logic. Per-game data lives in data files under the game's directory.
- Canonical names (entities, IDs, states, commands, events, error codes, config keys, paths) come from `docs/sdds/000-shared-definitions.md`. If a name is missing, add it there first; never invent a local one.
- Every persisted JSON/TOML file carries `schema_version`.
- A significant decision needs an ADR. Status stays "Proposed" until the maintainers approve it.
- Principles: KISS, YAGNI, DRY, explicit contracts, composition over inheritance, correctness before optimisation, measure before optimising, secure defaults, least privilege.
