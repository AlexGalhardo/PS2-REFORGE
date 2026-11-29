# Launcher update design

## Summary

- Design only: no update code exists yet. `FR-UPD-001` to `FR-UPD-004` are not claimed until the EPIC-023 tests and the manual rehearsal pass.
- This record replaces the EPIC-017 `TASK-328` design record. The decisions are in [ADR-0012](../adrs/0012-launcher-auto-update.md) (Proposed); this file is their permanent, readable form.
- Off by default. A check is two plain `GET`s of fixed URLs with no identifier. The manifest is verified with a minisign signature before it is parsed, and the artefact by size and SHA-256 before anything is extracted or run.
- An update is applied only at the start of the launcher, with no job running, by a journaled rename of the install files; the previous version is kept.
- The signing keys are the owner's. No key exists in the repository and none is created by this work.

## 1. What the user sees

| State | Meaning | Actions |
| --- | --- | --- |
| Disabled | Automatic updates are off | Check now, turn on |
| Offline | Offline mode is on; no check is made | none |
| Unsupported | This installation cannot be updated (not a writable portable folder, development build, installer install) | download page text |
| Idle | Up to date, with the last check date | Check now |
| Checking | A manifest request is running | cancel |
| Available | A newer version exists and the toggle is off | Download and stage |
| Downloading, Verifying | Progress in bytes; verification of the signature, size, hash and content | cancel |
| Staged | The update is ready and is applied at the next start | Restart now, discard |
| WaitingForWork | Staged, but a job is running | none |
| Applied | Updated, not yet confirmed | Restore previous version |
| RolledBack | The new version did not start correctly and was removed | none |
| Failed | A refusal with its code and a hint | Check now |

The launcher never restarts itself. Messages never include server text or host paths.

## 2. Request

Two `GET`s per check: the manifest `update-manifest-windows-x64.json` and its `.minisig`, from `https://github.com/AlexGalhardo/reforgeon/releases/latest/download/`. A third `GET` fetches the artefact when an update is chosen, from the exact URL pattern `https://github.com/AlexGalhardo/reforgeon/releases/download/v<version>/reforgeon-<version>-windows-x64.zip`.

| Property | Value |
| --- | --- |
| Query string, cookie, `Authorization`, `Referer` | none |
| `User-Agent` | the constant `reforgeon-update`, no version |
| Redirects | HTTPS only, at most five, final host in a constant allow-list |
| Identifier stored on the machine | none beyond the local state files, which never leave it |

GitHub sees the user's IP address and the time, like any download; the text next to the toggle says so. A day of idle use with the toggle off shows no request to these URLs (`FR-UPD-001`).

## 3. Manifest and signature

A JSON document of at most 16 KiB with unknown fields refused. Fields: `schema_version` (1), `product`, `platform`, `version`, `minimum_version`, `released_at`, `artefact` (`name`, `url`, `size`, `sha256`), `files` (the eleven files of the archive layout, `THIRD_PARTY_LICENSES.txt` included, `MANIFEST.json` included, each with `name`, `size`, `sha256`; the archive is `reforgeon-<version>-windows-x64-portable.zip`) and an optional `revoked_key_ids`.

The signature is a minisign detached `.minisig` in the default prehashed form. The trusted comment is `reforgeon update <platform> <version>` for the manifest and `reforgeon sha256sums <version>` for `SHA256SUMS`, so a signature over one file can never be accepted as the other.

The public keys are built into the binary from `crates/reforgeon-core/keys/update-public.pub`: a primary key and a recovery key. While that file is a placeholder the trusted set is empty and every verification fails with `RF-UPD-002`.

## 4. Verification order

1. Size caps on the manifest and the signature.
2. Select the key by the signature's key id among the trusted keys; unknown or revoked keys fail.
3. Verify the signature over the exact received bytes, refusing the legacy form.
4. Parse the same bytes (nothing is parsed, logged or displayed before this point).
5. Compare the trusted comment with the parsed `platform` and `version`.
6. Apply the policy: newer than installed and than the highest version seen, not blocked, right platform and product, `released_at` not far in the future, `minimum_version` satisfied.
7. Download the artefact within the signed size, then SHA-256.
8. List and validate the archive members, extract into `<install>/.reforgeon-update/<X.Y.Z>.part/`.
9. Check every extracted file against the signed `files` list and the fixed allow-list of the archive layout; plain files only, no links or reparse points; `MZ` header on the two executables.
10. Rename `.part` to `<X.Y.Z>`; keep the manifest bytes and signature next to it.

Anything unverified is never executed.

## 5. Applying and rolling back

| Step | Rule |
| --- | --- |
| When | At the very start of `reforgeon-app`, before the window, with the update lock held |
| Gate | Engine lock acquirable with zero wait, no known job, no other process holding the update lock; otherwise stay staged |
| Re-check | Verify the kept manifest again with the built-in keys and re-hash every staged file |
| Journal | Write `<install>/.reforgeon-update/journal.json` (old and new hashes per file) and flush it before the first rename |
| Swap | For each file: rename `name` to `name.rfold`, then rename the staged file to `name`. Any failure replays the journal backwards |
| Crash | Recovery hashes what is on disk and puts the old content back under each name |
| Relaunch | Spawn the new executable by absolute path with only `--offline`, `--data-dir` and `--reduced-motion`, each as its own argument |
| Confirm | After the window has been shown for 10 seconds the new version marks itself confirmed |
| Auto rollback | At the second unconfirmed start the previous files are restored and the bad version is blocked |
| Manual restore | "Restore previous version" does the same at the next start if the `.rfold` set verifies |

Layout of one installation (the file list is the archive layout of ADR-0011):

```text
<install>/
  reforgeon.exe  reforgeon-app.exe  <the other files of the archive>
  *.rfold                          previous version, one generation
  .reforgeon-update/
    <X.Y.Z>/                       verified staged tree, manifest bytes and signature
    install-state.json             phase, previous version, launch attempts
    journal.json                   only during a swap or a restore
    discarded/                     files replaced by a swap or a restore
<data dir>/update/state.json       schedule, failures, highest seen version, blocked and revoked ids
```

## 6. Keys and procedures

- The primary key signs every routine release from the protected environment `release-signing`. The recovery key is generated offline, its secret never reaches GitHub, and it signs only rotation manifests.
- Rotation: generate the new primary offline; release N, signed by the old primary, embeds old and new primary and the recovery key; release N+1 is signed by the new primary; release N+2 drops the old one. A user two releases behind sees `RF-UPD-002` and the manual download instruction.
- Compromise of the primary: revoke the GitHub secret, replace the affected release assets, publish a release signed by the recovery key that lists the compromised key id and embeds a new primary, and issue an advisory. Clients that already trust the compromised key cannot be rescued if the attacker acts first.
- A recovery-signed manifest is checked only against the installed version; it resets the highest version seen. This prevents a freeze by a compromised primary signing a huge version.
- Compromise of the recovery key is total.
- The step-by-step procedures are written by `TASK-448` in `docs/release/update-signing.md`.

## 7. Threat table

In scope: a network attacker, a compromise of the GitHub account, repository, assets or CI, a hostile or corrupt artefact, a leaked or lost key. Out of scope: an attacker who already writes files as the same Windows user.

| Threat | Control |
| --- | --- |
| Man in the middle | HTTPS, then the signature and the artefact hash; TLS is not the trust root |
| Compromised release assets | Assets cannot pass without the key |
| Replay, downgrade, freeze | Version floors, blocked versions, minimum version; staleness shows as the last check date |
| Signature reuse across files | Distinct trusted comments |
| Redirect manipulation | Pinned URL pattern and final-host allow-list |
| Resource exhaustion | Size, entry and time caps, one operation at a time |
| Zip slip, links, devices | Member validation before extraction and the allow-list after |
| Half-applied update | Journal, backward replay, start-up recovery |
| Update during a job | Update lock and engine lock probe |
| Bad new version | Confirmation and automatic rollback |
| Privacy leak | Plain requests, opt-in default, offline wins |

## 8. Verification sketch per requirement

| Requirement | Verification sketch | State |
| --- | --- | --- |
| `FR-UPD-001` | A loopback server records the raw request: a default start and a simulated day produce no request; the manual action produces exactly the golden request without query, cookie or version. A real packet capture over a day is the manual item `TASK-449` | Design only, not implemented |
| `FR-UPD-002` | Fixtures: a flipped signature byte, a manifest altered after signing, a wrong trusted comment, the legacy form, an unknown key, a signature over `SHA256SUMS`, an artefact with a wrong size or hash. Each is refused with the right code and the installed version still starts | Design only, not implemented |
| `FR-UPD-003` | Install A, update to B, check the `.rfold` set exists and verifies, restore, start A; two unconfirmed starts restore automatically | Design only, not implemented |
| `FR-UPD-004` | Hash a fixture data directory before and after check, stage, apply and restore; only `update/` changes | Design only, not implemented |

## 9. Not decided or not done

| Item | State |
| --- | --- |
| Real public and recovery keys | The owner's manual task `TASK-449`; none exist in the repository |
| The `sign` job and the signing procedures | `TASK-448` |
| Installer installs | Report "unsupported" until a later decision |
| Linux and macOS | Not designed beyond a platform field in the manifest |
| Update channels, delta updates, services | Not planned |

## 10. Compatibility with the rename (ADR-0019 rule 5)

Decision: **not needed.** No published version contains the updater, so no installed version looks for a manifest under the old asset name, and the release that renames the assets publishes no compatibility asset.

Evidence, gathered on 2026-11-28 in the repository with the tags `v0.1.0` to `v0.6.0` (`v0.6.0` is `3d7e2a5`):

| Check | Command | Result |
| --- | --- | --- |
| The verifier dependency of the updater is absent | `git grep -c -i minisign <tag> -- Cargo.lock crates` for each tag | no match in any of the six tags |
| The public key file is absent | `git ls-tree -r --name-only <tag>` filtered for `update-public.pub` | none in any of the six tags |
| No code reads a manifest or the latest release | `git grep -c -i -E "releases/latest\|update-manifest\|UpdateManifest" <tag> -- crates` | no match in any of the six tags |
| The design says so itself at `v0.6.0` | `git show v0.6.0:docs/release/update-design.md` | "Design only: no update code exists yet" |

The updater (EPIC-023) is not implemented at the commit that renames the assets either, so the first release that contains it already uses the new asset names. Revisit this section only if a version with the updater is published under the old names before then.

## References

- [ADR-0012](../adrs/0012-launcher-auto-update.md)
- [ADR-0011](../adrs/0011-distribution-and-updates.md)
- [`../plans/023-launcher-auto-update.md`](../plans/023-launcher-auto-update.md)
