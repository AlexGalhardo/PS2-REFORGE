# ADR-0019: Technical identifiers use the name reforgeon

## Summary

- The official name is REFORGEON since 2026-11-28, and the displayed name is already changed. This ADR decides the technical names that still carry the old one.
- **Everything is renamed**: crates become `reforgeon-*`, the programs become `reforgeon` and `reforgeon-app`, and the data directory, release assets, installer, bundle identifier, user agent, environment variables and update manifest use `reforgeon`.
- An existing data directory is migrated once, automatically, and is never deleted by the migration.
- Published versions, their assets and the engine fork's published snapshot keep their names. History is not rewritten.
- The rename is EPIC-028 and is the first epic of the new queue, so that no new work is written with the old names.

## Status

**Accepted** on 2026-11-28 (maintainer, planning interview: "rename everything").

**Deciders:** the maintainers.

This ADR closes the deferred decision "Public name of the project" and the technical-identifier list of `TD-013`.

## Context

- The platform now covers more than one console (ADR-0015). A data directory named after one console would hold the others.
- The old name is in crate names, binary names, the data directory (`ps2-reforge`), asset names (`ps2-reforge-X.Y.Z-...`), the installer identifier, the macOS bundle, the update manifest's product and trusted comment (ADR-0012), the user agent, environment variables with the `REFORGE_` prefix, test fixtures and documents.
- The pin in `v0.5.0` downloads the engine snapshot from the fork's release by a fixed URL. That URL cannot change for a published version (ADR-0014, section 7).
- The launcher update of ADR-0012 reads the latest release by asset name. A rename of asset names changes what an already installed version looks for.

## Decision

| Identifier | Old | New |
| --- | --- | --- |
| Library and application crates | `reforge-disc`, `reforge-analysis`, `reforge-engine`, `reforge-core`, `reforge-cli`, `reforge-app`, `reforge-oracle` | `reforgeon-disc`, `reforgeon-analysis`, `reforgeon-engine`, `reforgeon-core`, `reforgeon-cli`, `reforgeon-app`, `reforgeon-oracle` |
| Programs | `reforge`, `reforge-app` | `reforgeon`, `reforgeon-app` |
| Data directory | `ps2-reforge` | `reforgeon` |
| Release assets | `ps2-reforge-<version>-<system>-<cpu>-...` | `reforgeon-<version>-<system>-<cpu>-...` |
| Installer identity, bundle identifier, update manifest product and trusted comments, user agent | old name | `reforgeon`. The bundle identifier `io.github.alexgalhardo.reforgeon` is the recommendation; it stays **Proposed** until the maintainer answers question Q-3 of EPIC-024 |
| Environment variables | `REFORGE_*` | `REFORGEON_*`; the old names are read for one minor version with a warning, then removed |
| Extension directory and crate | `extensions/gh3` | Unchanged path; its dependency names follow the crates |

Rules:

1. **One mechanical epic.** The rename changes names only. No behaviour, format or public contract changes in the same commits, except the migration below.
2. **Data directory migration.** On first start, if the new directory does not exist and the old one does, the old one is renamed. If the rename fails, the launcher keeps using the old directory, reports the reason and does not copy. If both exist, the new one wins and the old one is left untouched and reported by `doctor`.
3. **Stored files** keep their formats and `schema_version`. A path stored inside a file is rewritten by the migration only where it points into the data directory.
4. **Published versions are immutable.** Tags, release assets, attestations and the changelog history keep the old names. The engine fork keeps its repository name, tags and release assets.
5. **Update path.** If a published version already contains the updater of ADR-0012 when the rename is released, that release also publishes the update manifest under the old asset name, so the installed version can find it; the compatibility asset is dropped two minor versions later. If no published version contains the updater, nothing is needed. EPIC-028 checks which case applies.
6. **Documents** use the new names from the same change. The shared definitions are updated first, as the architecture rule requires.
7. **Order.** EPIC-028 is integrated before any other new epic starts, and open branches are rebased onto it by the orchestrator.

## Decision drivers

- A name that matches what the platform does.
- One large mechanical change now, with a small code base in flux, instead of the same change later with more code and more users.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Rename only what a user sees (data directory, assets, installer) | Recommended by the research as cheaper; the maintainer chose full consistency |
| Rename nothing until the first playable title | The old directory name would start holding other consoles' games |
| Keep the short `reforge` binary as an alias | Two names for one program; rejected to keep one name |

## Trade-offs and consequences

- A very large diff that conflicts with every open branch. It must land when the queue is empty.
- Scripts and shortcuts of existing users that call `reforge` stop working. The release notes say so.
- Old environment variables work for one minor version only.

## Risks

| Risk | Mitigation |
| --- | --- |
| The migration loses or duplicates user data | Rename, never copy and delete; tests for every case of rule 2; `doctor` reports both directories |
| An installed version cannot update across the rename | Rule 5, tested with the manifest of the old name |
| A missed occurrence keeps the old name | A check that searches the tree for the old names, with an allow-list for history, published versions and the fork |
| The mechanical change hides a behaviour change | Rule 1; review of the diff by renamed-file detection; full test suite before and after with equal counts |

## Validation strategy

- The search check of the old names passes with only the allowed occurrences.
- The workspace gates pass; the number of tests is the same before and after the rename commits.
- Migration tests cover: old only, new only, both, rename refused, and a path stored in a file.
- An update test reads a manifest published under the old asset name.

## Conditions for reconsidering

- A trademark conflict with the name is found.
- The crates are to be published on a registry where the names are taken.

## References

- ADR-0011, ADR-0012, ADR-0014, ADR-0015
- `docs/development/tech-debt.md`, entry `TD-013`
- EPIC-028
