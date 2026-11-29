# ADR-0012: Launcher auto-update

## Summary

- The launcher can update itself, but only when the user turns it on: the setting `network.auto_update` is `false` by default, and `--offline` and `REFORGEON_OFFLINE` always win. A manual "Check now" works with the toggle off.
- The app trusts one thing: a minisign (Ed25519) signature, in the default prehashed form, over a small `update-manifest-<platform>.json` published as a GitHub Release asset. After the signature it trusts only the size and SHA-256 of the artefact, the portable zip of ADR-0011.
- The public keys (one primary, one recovery) are built into the binary. The private keys never touch the repository. The primary signs from a protected GitHub environment in `release.yml`; the recovery key signs offline only.
- No telemetry and no new HTTP crate. A check is two plain `GET`s of fixed URLs, no query, no identifier, no version, through the system `curl` that the engine downloader already uses.
- One new dependency, `minisign-verify` (MIT, no dependencies), in `reforgeon-core` only.
- Nothing is applied while a job or game runs. The old version keeps the previous files for rollback.
- This ADR supersedes the owner questions Q-5 and Q-6 of ADR-0011. It records decisions only: the code is EPIC-023 and the real keys are the owner's manual task `TASK-449`.

## Status

**Proposed.** The owner made the decisions in the EPIC-023 plan on 2026-11-28 and closed its questions Q-1 to Q-9 as recommended. The orchestrator accepts this ADR before the code tasks that depend on it merge.

**Deciders:** the maintainers.

## Context

A launcher that cannot update is stale within weeks: the engine pin, the compatibility knowledge and the security fixes all arrive through releases. An updater is also the most dangerous code a project can ship, because it is remote code execution by design. The project promises no telemetry (`NFR-PRIV-001`), no administrator rights and no system-wide change (ADR-0005), and its releases are unsigned portable archives (ADR-0011, Q-3). ADR-0011 left updates as a manual check with a signature primitive still to decide; the owner then decided an opt-in automatic update with minisign. Plan: [`../plans/023-launcher-auto-update.md`](../plans/023-launcher-auto-update.md). Design in permanent form: [`../release/update-design.md`](../release/update-design.md).

## Decision

| Id | Topic | Decision |
| --- | --- | --- |
| D-1 | Default and gates | `network.auto_update` defaults to `false`. A network call happens only if, in this order: not offline; for a background check the key is true (a manual check does not need it); the install supports updates; no job or game runs; the schedule allows it. Disabling the toggle cancels a running download and deletes a staged update that was not applied |
| D-2 | Key name | `network.auto_update`, boolean, global only. The `network.` prefix makes the existing resolver force it false when offline, with the source reported |
| D-3 | Source | The project's GitHub Releases, two fixed URLs per platform (`releases/latest/download/update-manifest-windows-x64.json` and the same name plus `.minisig`). The artefact URL comes from the signed manifest and must match one exact pattern (host, path, version, name). Redirects stay HTTPS-only, at most five, and the final host must be in a constant allow-list |
| D-4 | Manifest and signature | JSON, at most 16 KiB, unknown fields refused. Signature: minisign detached, default prehashed form `ED`, legacy form refused. The trusted comment must equal `reforgeon update <platform> <version>`; `SHA256SUMS` is signed with the distinct comment `reforgeon sha256sums <version>`. Verify first over the exact received bytes, then parse the same buffer, then compare the comment with the parsed fields |
| D-5 | HTTP | No new crate. The engine downloader's `curl` argument builder is extracted into a generic HTTPS-only, size- and time-bounded fetch |
| D-6 | Code location | A module of `reforgeon-core`, not a new crate |
| D-7 | Privacy | Exactly two `GET`s per check plus one for the artefact. No query, cookie, `Authorization`, `Referer` or version; a constant `User-Agent: reforgeon-update`. A loopback test compares the raw request with a golden |
| D-8 | Keys | Up to two trusted public keys built in: a primary and a recovery key. The recovery secret is generated offline and never put on GitHub; it signs only a rotation manifest, which may carry `revoked_key_ids` and is exempt from `highest_seen_version`. Until real keys are committed the built-in set is empty and every verification fails closed |
| D-9 | Frequency | At most one automatic check per 24 hours, exponential back-off up to 24 hours on failure, no probe request, manual check at most once per 60 seconds |
| D-10 | Downgrade and replay | Refused: not newer than installed, below `highest_seen_version`, blocked, other platform or product, `released_at` more than 24 hours ahead, `minimum_version` above the installed version |
| D-11 | Artefact | Size, SHA-256, member list validation, extraction into `.reforgeon-update/<X.Y.Z>.part/`, every file checked against the signed `files` list and the fixed allow-list, then an atomic rename. Nothing unverified is executed |
| D-12 | Applying | A running executable can be renamed. At the start of `reforgeon-app`, under the update lock and with no work running, a journaled transaction renames each file to `name.rfold` and moves the staged file in. Any failure replays the journal backwards. Per-install state lives in `<install>/.reforgeon-update/`, machine-wide state in `<data dir>/update/` |
| D-13 | Never during work | Apply and restore require the engine lock with zero wait, no known job and no other process holding the update lock; otherwise the update stays staged |
| D-14 | Which installs update | Only a portable folder with a matching `MANIFEST.json`, a matching version and a writable directory. Anything else, including the per-user installer of ADR-0011, reports "updates are not available for this installation" until a later decision |
| D-15 | Data safety | The update code writes only below `<install>/.reforgeon-update/`, the known files of the install directory and `<data dir>/update/` |
| D-16 | Confirmation | The new version confirms after its window was shown for 10 seconds; two unconfirmed starts restore the previous version and block the bad one |
| D-17 | Limits | Manifest 16 KiB, signature 1 KiB, artefact 256 MiB, expanded 512 MiB, 32 entries, 10 minutes for the artefact and 30 seconds for each small file |
| D-18 | Test transport | Production fetches HTTPS only; tests use a `test-support` feature with a loopback server. Signature fixtures are made once with the real `minisign` tool and a throwaway key whose secret is destroyed; the fixture key is trusted only by test code |
| D-19 | Signing in CI | A job `sign` in `release.yml` in the protected environment `release-signing`, `contents: read` only, no cache, secret in one step only, the signing tool pinned by version and SHA-256, verify after signing, files handed to `publish` as an artefact |
| D-20 | Vocabulary | Seven `RF-UPD-*` codes and the user-visible states of the design record |

## Signing tool candidate review

Re-verified on 2026-11-28 against the primary sources named in each row. Nothing here is a dependency of the repository.

| Candidate | Role | Latest stable observed | Licence | Download SHA-256 | Result |
| --- | --- | --- | --- | --- | --- |
| Official `minisign` command-line tool (`https://github.com/jedisct1/minisign`) | Recommended signer in CI | 0.12, released 2025-01-15 (no newer release) | ISC (the `LICENSE` file of tag 0.12 and the repository metadata) | `minisign-0.12-win64.zip`, 252505 bytes, `37b600344e20c19314b2e82813db2bfdcc408b77b876f7727889dbd46d539479` (a fresh download hashed on 2026-11-28, never run; the release asset has no published digest and a detached `.minisig` exists whose verification is not done) | Recommended. `TASK-448` re-verifies on its day and pins the version and hash |
| `rsign2` (`https://github.com/jedisct1/rsign2`) | Fallback signer | 0.6.5, released 2025-11-03 | MIT (repository metadata) | not verified | Alternative only; compiling a signer in the job is a larger supply-chain surface |
| `minisign-verify` (crates.io) | Verifier built into `reforgeon-core` | 0.3.0, updated 2026-09-25 (crates.io API, maximum stable version) | MIT | the crates.io checksum recorded by `TASK-431` | Approved by the owner for `reforgeon-core` only; `TASK-431` repeats the source read |
| Sigstore or GitHub attestations as the update trust root | Rejected for the app | not applicable | not applicable | not applicable | The app would need a certificate-chain verifier and a transparency log client; the ADR-0011 attestation stays as an independent provenance record |

## Decision drivers

- An update that is not signed by a trusted key must never run.
- Privacy by default: no request unless the user asks or opts in.
- No new HTTP stack, no new `unsafe`, no elevation.
- A failed update must leave the old version working.

## Alternatives considered

| Option | Why not chosen |
| --- | --- |
| Manual check only (ADR-0011 Q-5) | The owner chose an opt-in automatic update with a manual check kept |
| Windows code signing as the trust root | No certificate exists (ADR-0011, Q-3); minisign protects the update path only and is never described as an Authenticode signature |
| An HTTP client crate | `curl` is already supervised and bounded in the engine downloader; a crate adds a large surface |
| A new crate for the updater | One consumer; a module of `reforgeon-core` is enough |
| Generating test keys inside tests | The default prehashed signature needs BLAKE2b, which no approved crate computes; committed fixtures from a destroyed throwaway key test the production path |

## Trade-offs

- Windows `curl.exe` and `tar.exe` must be present (Windows 10 1803 and later); a machine without them gets a clear error and the manual download link.
- A user two key rotations behind cannot verify the newest release and must download it by hand.
- The new binary cannot roll itself back if it cannot even reach `main`; the manual rename of `*.rfold` files is documented.
- Compromise of the recovery key is total, and compromise of the primary cannot be undone for clients if the attacker acts first. The design record says so plainly.

## Consequences

- The release pipeline gains `gen_update_manifest.py`, `check_update_key.py` and a `sign` job; `publish` attaches three more files and still holds no secret.
- `FR-UPD-001` to `FR-UPD-004` are covered by EPIC-023 tests once the code lands; nothing is claimed before then, and the real release channel is a manual owner check (`TASK-449`).
- Installer installs report "unsupported" until the installer and the updater are reconciled.

## Risks

- A bug in the swap code of the old version cannot be corrected by an update. Mitigation: a small module, fault-injection tests, the journal, a documented manual path.
- A poisoned cache or workflow change reaching the signing job. Mitigation: no cache in `sign`, the lint rules of `TASK-448`, environment approval, branch and tag protection.
- Real keys do not exist yet. Until they are committed the built-in key set is empty and every update is refused with `RF-UPD-002`.

## Validation strategy

- Unit tests of version, manifest, policy and schedule without a disk.
- Signature fixtures for every negative case, a loopback server for the raw request and the data-safety and fault-injection tests.
- The release tools: `gen_update_manifest.py` and `check_update_key.py` with synthetic inputs, byte-stable output.
- A manual rehearsal on two real signed releases on a clean Windows 11 profile (`TASK-449`).

## Conditions for reconsidering

- `minisign-verify` or the signing tool changes licence, gains a dependency, or its download hash cannot be verified.
- GitHub changes how `releases/latest/download` behaves.
- A Windows certificate becomes available and the project wants Authenticode in addition.
- A second platform needs its own updater.

## References

- [`../plans/023-launcher-auto-update.md`](../plans/023-launcher-auto-update.md)
- [`../release/update-design.md`](../release/update-design.md)
- [`0005-toolchain-distribution.md`](0005-toolchain-distribution.md)
- [`0011-distribution-and-updates.md`](0011-distribution-and-updates.md)
