# EPIC-023: Launcher auto-update

## Summary

- Detailed plan, written on 2026-11-28 against `release/v0.5.0`, the EPIC-008, EPIC-009 and EPIC-017 plans as finalised, ADR-0002 and ADR-0005. Nothing in this file is implemented. It supersedes owner questions Q-5 and Q-6 of EPIC-017 (manual check only, signature primitive undecided), by the owner decisions of 2026-11-28 recorded in section 6.1.
- Goal: the launcher (`reforge-app`, Windows 10 and 11 x64 first) can update itself. A setting "Automatic updates" is **off by default** (no network unless the user enables it; `--offline` and `REFORGE_OFFLINE` always win). When it is on, the machine is online and a newer release exists, the launcher downloads it, verifies it, stages it and swaps it in at the next start, keeping the previous version for rollback. A manual "Check now" exists for users who keep the toggle off.
- Trust chain: the app trusts one thing, a **minisign (Ed25519) signature** over a small `update-manifest-<platform>.json` published as a GitHub Release asset. The manifest names the version, artefact URL, size, SHA-256, minimum version and release time. After the signature, the app trusts only the size and SHA-256 of the artefact (the EPIC-017 portable zip). The public key is built into the binary; the private key never leaves the owner and signs from a protected GitHub environment in the release workflow (an addition to the EPIC-017 `release.yml`).
- One new dependency, `minisign-verify` (owner-approved, MIT, no dependencies, section 6.2), in `reforge-core` only. **No HTTP client crate is added**: the engine downloader already runs the system `curl` (HTTPS only, supervised, size-bounded) and the archive handling already runs the system `tar` with a member-path validator; this epic extracts a generic HTTPS fetch out of `CurlSource` and reuses both (D-5).
- No telemetry: one plain `GET` of two fixed URLs, no query string, no identifier, no version, no cookie, a constant user agent. At most one check per 24 hours, exponential back-off to 24 hours on failure, no probe request, a check never starts while a job or a game runs, an update is never applied while one runs, and a version lower than or equal to the installed one (or lower than the highest ever seen) is refused.
- Twenty tasks (`TASK-430` to `TASK-449`, all used), one commit each: `TASK-430` to `TASK-444` and `TASK-447` are startable now (engine and core work, no GUI), `TASK-445` and `TASK-446` wait for EPIC-008 delivery 1, `TASK-448` waits for EPIC-017 `TASK-321`, `TASK-449` is a manual owner session (key generation, secret, then the rehearsal on two real releases). Seven new `RF-UPD-*` codes and one new settings key are registered in the same commit as the code (section 6.6).

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-023` |
| Name | Launcher auto-update |
| Phase | 9 Public Platform (the code is built earlier, shipped when a signed release pair exists) |
| Milestone | none (phase 9) |
| Priority | P3 |
| Size | L (up to 1 week of work, more calendar time for the manual items) |
| Owner role | Senior, runtime and platform (`senior-c`): core, engine helper, Python release tools, workflow. The two `reforge-app` tasks go to the Slint UI role |
| Status | `TODO` |
| Depends on | `EPIC-004` (downloader and extractor, integrated), `EPIC-007` (core, locks, atomic writes), `EPIC-009` (settings registry), `EPIC-008` delivery 1 for `TASK-445` and `TASK-446` (the app shell and settings screen), `EPIC-017` `TASK-321` (`release.yml`) for `TASK-448` |
| Crates touched | `reforge-engine` (generic HTTPS fetch, tests), `reforge-core` (new `update` module, one dependency), `reforge-app` (startup step, update card); no change to `reforge-cli` |
| Other paths | `tools/release/` (manifest generator, key check), `.github/workflows/release.yml` (sign job), `deny.toml`, `THIRD_PARTY_NOTICES.md`, `docs/adrs/0012-*`, `docs/release/` |
| Branch | `epic/023-launcher-auto-update` from `release/v0.5.0` (or the release branch that follows it when the epic is scheduled) |
| Target release | not assigned (planned after `v0.5.0`); the feature ships only with a release signed by the real key |
| Task identifier block | `TASK-430` to `TASK-449` (all twenty used) |

## 2. Objective

After this epic, on Windows 10 or 11 x64 with a portable install (the EPIC-017 archive extracted anywhere the user can write):

- Settings has a toggle "Automatic updates", default off. Off means the launcher never contacts a server on its own. The About and Settings screens show the update state in words and a "Check now" button that works with the toggle off (an explicit user action, `FR-UPD-001`).
- With the toggle on, the machine online and no `--offline`, the launcher checks at most once a day, and when a newer signed release exists it downloads, verifies and stages it without interrupting anything, shows "Update to X.Y.Z ready, applied at the next start" and applies it at the next start, before any job can exist. A "Restart now" button is offered; the launcher never restarts itself.
- Every refusal is explained with a code (`RF-UPD-*`, `RF-NET-*`): bad signature, wrong size or hash, not newer, needs a manual step, cannot write here, work in progress.
- The previous version stays on disk, a "Restore previous version" action exists, and a new version that fails to confirm that it started twice is rolled back by the next start. User data (the data directory) is never modified by an update; only its own `update/` folder is written.
- All of this is proven by tests with a local fake server over loopback and signature fixtures made with a throwaway key; the real key is never in a test.

## 3. Value

A launcher that cannot update is stale within weeks: the engine pin, the compatibility knowledge and the security fixes all arrive through releases. An updater is also the most dangerous code a project can ship (it is remote code execution by design), so the value is as much in what it refuses as in what it does: unsigned, replayed, downgraded, oversized, mismatched, unexpected-content and mid-job updates are all refused by tests. The opt-in default and the plain request keep the project's privacy promise (`NFR-PRIV-001`) while still giving users who want it a one-switch experience.

## 4. Requirements covered

### 4.1 Closed or partly closed by this epic

| Requirement | Coverage | ADR | SDD |
| --- | --- | --- | --- |
| `FR-UPD-001` | Contact only on a manual check or with the toggle on; no identifying data in the request: the request is two plain GETs of fixed URLs, golden-tested on loopback (`TASK-441`). The "network capture over a day of idle use shows nothing" evidence is the manual item of `TASK-449` | ADR-0005, ADR-0012 | SDD-000 |
| `FR-UPD-002` | Signature then size and SHA-256 before anything is applied; a failed verification keeps the installation untouched (`TASK-436`, `TASK-440`, `TASK-442`) | ADR-0012 | SDD-000 |
| `FR-UPD-003` | Previous version kept (`*.rfold` files), a restore action, automatic restore after two unconfirmed starts (`TASK-442`, `TASK-445`) | ADR-0012 | SDD-000 |
| `FR-UPD-004` | Before-and-after hash comparison of a fixture data directory over check, stage, apply and restore: only the `update/` folder changes (`TASK-443`). The backed-up migration of `NFR-LIB-002` is not touched by this epic | ADR-0012 | SDD-000 |
| `NFR-PRIV-001` (part) | No background request without the toggle; no telemetry; the disclosure text next to the toggle | ADR-0005 | none |
| `NFR-SEC-*` (part) | Hostile manifest, hostile archive, replay, downgrade, path and link handling, bounded sizes and times (section 10) | ADR-0006 | threat model |

### 4.2 Left to other epics or blocked

| Item | Where |
| --- | --- |
| `FR-UPD-005` (pinned engine change marks games `update-available`) | EPIC-004, EPIC-007, EPIC-016; unrelated to updating the launcher |
| Per-user installer (Inno Setup) and its interaction with in-place updates | EPIC-017 `TASK-324`; installer installs get "updates unavailable for this installation" until a later task decides (Q-8) |
| Linux and macOS updaters, code signing and notarisation | later; the manifest has a platform field so they fit without a format change |
| A `reforge update` CLI command | not planned; the CLI is not updated by a command, only as part of the portable folder; a new command needs SDD-000 6.2 first |
| Update channels (beta, nightly), delta updates, background services | not planned (stable only, full archive only) |

## 5. Scope and out of scope

### 5.1 In scope

- ADR-0012 (Proposed) and `docs/release/update-design.md` (this plan's design in permanent form; it replaces EPIC-017 `TASK-328`), the review of `minisign-verify` and of the signing tool.
- The dependency `minisign-verify` in `reforge-core`, the settings key `network.auto_update`, the seven `RF-UPD-*` codes.
- `reforge-engine`: a generic, HTTPS-only, size- and time-bounded fetch extracted from `CurlSource`; a check and tests that the existing `tar` extractor and its member validator handle the portable zip.
- `reforge-core` `update` module: version type, manifest model, signature verification with built-in keys, state file and schedule, policy evaluation, check, download, extraction and staging, apply, rollback and recovery, work-in-progress gate, the `Core::update()` facade.
- `reforge-app`: a startup step (apply, confirm, auto-rollback), a background check thread honouring the gates, an update card with the states of section 6.5, the toggle shown by the generic settings screen.
- Release side: `tools/release/gen_update_manifest.py`, `tools/release/check_update_key.py`, a `sign` job in `release.yml`, the key procedures (`docs/release/update-signing.md`).

### 5.2 Out of scope

- Any telemetry, identifier, version or platform in a request, any request when the toggle is off and no manual check was made.
- Update channels, pre-releases, delta patches, silent restarts, elevation, services, scheduled tasks.
- Updating data, engine toolchains or saves (the engine toolchain has its own pinned download, EPIC-004).
- A second platform. Code is written portably where free, but only Windows is tested and claimed.
- Code signing of the Windows executables (EPIC-017 Q-3: shipped unsigned and labelled). The minisign signature protects the update path only; it is not an Authenticode signature and is never described as one.

### 5.3 File scope

The senior may edit exactly:

- `docs/adrs/0012-launcher-auto-update.md`, `docs/adrs/README.md` (index row), `docs/release/update-design.md`, `docs/release/update-signing.md` (new)
- `crates/reforge-engine/src/prepare.rs` and a new `crates/reforge-engine/src/https_fetch.rs`, `crates/reforge-engine/src/lib.rs` (module declaration and re-exports only), `crates/reforge-engine/tests/` (new tests only)
- `crates/reforge-core/src/update/` (new directory: `mod.rs`, `version.rs`, `manifest.rs`, `verify.rs`, `keys.rs`, `state.rs`, `policy.rs`, `check.rs`, `stage.rs`, `apply.rs`, `work.rs`), `crates/reforge-core/src/core_update.rs` (new; `Core::update`)
- `crates/reforge-core/keys/update-public.pub` (new; the production public key, `TASK-449`)
- `crates/reforge-core/src/error.rs`, `table.rs`, `settings.rs`, `locks.rs`, `layout.rs`, `lib.rs` (new codes, registry rows, the new key, one lock name, the `update/` path accessor, module declaration and re-exports only)
- `docs/sdds/000-shared-definitions.md`, only for `TASK-432`: the section 8.1 rows, the `UPD` area in the area list, the key row of section 9.1, and the `update/` entry of section 11, as the orchestrator grants for that one commit (section 6.6)
- `crates/reforge-core/Cargo.toml` (`minisign-verify`, `TASK-431`; and `test-support` feature wiring for the loopback transport, `TASK-441`), `deny.toml`, `THIRD_PARTY_NOTICES.md` (one row)
- `crates/reforge-core/tests/update_*.rs` and `crates/reforge-core/tests/fixtures/update/` (new)
- `crates/reforge-app/src/update.rs`, `main.rs`, `bridge.rs`, `backend.rs`, `ui/components/update_card.slint`, `ui/screens/settings.slint`, `crates/reforge-app/tests/update_*.rs` (only after EPIC-008 delivery 1; edits to existing files are limited to wiring)
- `tools/release/gen_update_manifest.py`, `tools/release/check_update_key.py`, `tools/release/check_workflows.py` (new rules), `tools/release/tests/` (new tests), `.github/workflows/release.yml` (the `sign` job only)

Shared files: the root `Cargo.toml` is never edited; `Cargo.lock` is changed only by `cargo` for `minisign-verify` and the hand-off lists it; `.agents/rules/dependencies.md` gets its approval row from the orchestrator (not the senior). EPIC-017 owns `release.yml`: this epic adds one job and does not reorder its others.

## 6. Design

### 6.1 Decisions

| Id | Question | Decision |
| --- | --- | --- |
| D-1 | Default and gates | The toggle `network.auto_update` defaults to `false`. A network call happens only in these cases, evaluated in this order, the first failing one stops it: (1) offline (`--offline`, `REFORGE_OFFLINE`; the settings store already forces every `network.*` key to false and wins) gives `RF-NET-001` for a manual check and silence for the background; (2) for a background check the key is true; a manual check does not need it; (3) the installation supports updates (portable layout of D-14, release build, not a development version); (4) no job or game runs; (5) the schedule allows it (D-9). Disabling the toggle cancels a running download and deletes a staged update that was not applied |
| D-2 | Key name | `network.auto_update`, boolean, global only (not per game), default `false`. The owner's example was `update.auto`; the `network.` prefix is chosen because the resolver already forces every `network.*` key to false when offline, with the source reported, and a test proves it, so the offline rule needs no new code and cannot be forgotten. `update.channel` does not exist (stable only). Alternative in Q-4 |
| D-3 | Update source | The project's GitHub Releases. Two fixed URLs per platform, no API (no rate limit, no JSON listing, no token): `https://github.com/AlexGalhardo/PS2-REFORGE/releases/latest/download/update-manifest-windows-x64.json` and the same name plus `.minisig`. `releases/latest` resolves to the newest published, non-draft, non-prerelease release, so a draft (EPIC-017 D-13) is invisible until the owner publishes it. The artefact URL comes from the signed manifest and must match `https://github.com/AlexGalhardo/PS2-REFORGE/releases/download/v<version>/<name>` exactly (host, path prefix, version and name checked, no other host, no query), so a signed manifest cannot be redirected to another host by a typo or a later key misuse. Redirects stay HTTPS-only (the existing curl flags), at most five |
| D-4 | Manifest | JSON, `update-manifest-<platform>.json`, at most 16 KiB, UTF-8, unknown fields refused: `schema_version` (1), `product` (`ps2-reforge`), `platform` (`windows-x64`), `version` (`X.Y.Z` digits only), `minimum_version` (oldest installed version that may apply it in place), `released_at` (UTC, `YYYY-MM-DDTHH:MM:SSZ`), `artefact` with `name`, `url`, `size` (bytes, at most 256 MiB), `sha256` (64 lowercase hex), and an optional `revoked_key_ids` (D-8). Signature: a minisign detached `.minisig` in the default prehashed form (algorithm `ED`); the legacy form is refused (`allow_legacy = false`). The trusted comment must equal `ps2-reforge update <platform> <version>` and is compared with the manifest's own fields, so a valid signature over another file (the same key also signs `SHA256SUMS`) can never be accepted as a manifest. Verification order: size cap, signature over the exact received bytes, trusted comment, then parse (never parse before the signature verifies, never re-serialise) |
| D-5 | HTTP without a new crate | The workspace has no HTTP crate. The engine downloader (`crates/reforge-engine/src/prepare.rs`) runs the system `curl` through `supervise` with `-q`, `--fail`, `--max-redirs 5`, `--proto =https`, `--proto-redir =https`, `--max-filesize`, a scratch directory as `HOME`, a wall-clock limit and a cancel flag, and maps curl failures to errors with scrubbed host paths. `TASK-433` extracts its argument builder and run loop into `https_fetch.rs` (`HttpsFetch { url, max_bytes, wall_clock, user_agent }`) used by `CurlSource` (behaviour and its existing tests unchanged) and by the update code. `curl.exe` ships with Windows 10 1803 and later; a machine without it gets `RF-NET-002` with the existing "no trusted location for curl" wording. No crate is added; Q-5 is not needed |
| D-6 | Where the code lives | A module of `reforge-core`, not a new crate: `reforge-app` depends only on `reforge-core` (architecture rule), the code needs the settings store, locks, atomic writes and the engine helpers that core already composes, and `minisign-verify` is approved for `reforge-core`. The pure parts (version, manifest, policy, schedule) have no I/O so they test without a disk. A separate crate is Q-5 |
| D-7 | Request content and privacy | Exactly two `GET`s per check (manifest, signature), plus one `GET` of the artefact when an update is chosen. No query string, no cookie, no `Authorization`, no `Referer`, a constant `User-Agent: ps2-reforge-update` with no version (a version in the header would be an identifier of the install base), default `Accept`. GitHub sees the user's IP address and the time like any download; the disclosure beside the toggle says so in plain words. No identifier is stored on the machine other than the local state file, which never leaves it. A loopback test captures the raw request and compares it with a golden |
| D-8 | Keys, rotation and revocation | The binary embeds up to two trusted public keys (`keys.rs` reads `crates/reforge-core/keys/update-public.pub`, one primary and one **recovery** key; the file has two lines). The primary signs every routine release from CI. The recovery key's secret is generated offline, never put on GitHub, and only ever signs a **rotation manifest**. A manifest may carry `revoked_key_ids` only if the key that signed it is not in that list and is the recovery key; the app then records the ids in the state file and refuses them from then on. Rotation: (1) generate the new primary offline; (2) release N, signed by the old primary, embeds old and new primary and the recovery key; (3) release N+1 is signed by the new primary; (4) release N+2 drops the old one. Users two releases behind cannot verify N+1 and see `RF-UPD-002` with the manual download instruction (accepted). Compromise of the primary: the owner revokes the GitHub secret, deletes or replaces the affected release assets, publishes a release signed by the recovery key that lists the compromised id and embeds a new primary, and issues a security advisory; clients that already trust the compromised key cannot be saved if the attacker acts first, which the document states plainly. Loss of the primary without compromise: same path with the recovery key. Loss of both: every user reinstalls by hand. Until the real public keys are committed (`TASK-449`) the built-in set is empty and every verification fails closed with `RF-UPD-002` ("no trusted key built in") |
| D-9 | Frequency and back-off | One automatic check at start-up after the window is up, then at most one every 24 hours while the app stays open (the thread wakes every 15 minutes and compares the local clock with `next_check_at`; waking costs no request). After a success `next_check_at = now + 24h`. After a failure (`RF-NET-002`, `RF-NET-003`, `RF-UPD-001` to `RF-UPD-003`) `next_check_at = now + min(24h, 1h * 2^(failures-1))`: 1, 2, 4, 8, 16, 24, 24 hours; the counter resets on a success. A manual check ignores `next_check_at` but is limited to one per 60 seconds and does not change the counter on a user error. A stored `next_check_at` more than 48 hours in the future (clock moved back) is clamped to `now + 24h`. There is no "am I online" probe: the first failed request is the probe |
| D-10 | Downgrade and replay | Refused with `RF-UPD-004`: `version <= installed`; `version < highest_seen_version` (the state file keeps the highest version ever verified, so an old signed manifest replayed by a mirror or a cache after a newer one was seen is refused); a version in `blocked_versions` (a version rolled back automatically, D-12); `platform` or `product` not matching; `released_at` more than 24 hours in the future; `minimum_version` greater than the installed version (the update needs an intermediate or a manual install: `RF-UPD-004` with the minimum named). Deleting the state file lowers the floor only to the installed version, never below it. A freeze attack (withholding newer releases) cannot be detected offline; the About screen shows the last successful check date so the user can see staleness |
| D-11 | Artefact | The EPIC-017 portable zip. After the signature, in this order: size from the manifest (curl `--max-filesize` and an exact-length check), SHA-256 streamed over the file with `sha2`, the member list through `SystemTarExtractor::list_*` and `validate_listing` (no absolute path, `..`, link, device name, stream colon; at most 32 entries, 512 MiB expanded), extraction into `<install>/.reforge-update/<X.Y.Z>.part/`, then every extracted file against the inner `MANIFEST.json` (size and SHA-256) and against the fixed ten-file allow-list of EPIC-017 D-2/6.4 (nothing else, no directory except the top folder), a `MZ` header on the two executables, then an atomic rename of `.part` to `<X.Y.Z>`. The staged `reforge-app.exe --version` may be run only after all of these pass (a sanity check that prints the target version, 10 seconds limit), never earlier. Anything unverified is never executed |
| D-12 | Applying on Windows | A running exe cannot be overwritten or deleted, but it **can be renamed**. The swap is a step at the very start of `reforge-app` (before the window, before the core is opened for jobs), done by the old version's code: take the update lock, prove no work (D-13), re-verify the staged files against the staged `MANIFEST.json` (the directory is user-writable), write `update/journal.json`, then per file of the ten: rename `name` to `name.rfold`, rename the staged file to `name`; any failure replays the journal backwards (all `.rfold` back) and returns `RF-UPD-006`; then record phase `unconfirmed`, `previous_version`, `launch_attempts = 0`, spawn the new `reforge-app.exe` by its absolute path with no arguments, exit. Staging lives next to the executable (same volume, so renames are atomic and cheap); the data directory only holds `update/state.json` and `update/journal.json`. Retries of 5 x 200 ms on a sharing violation (antivirus). A journal found at start means a crash mid-swap: roll back first, then continue normally. The CLI `reforge.exe` is part of the folder and is swapped in the same transaction; a running `reforge.exe` is renamed like the app (the rename-of-a-running-image behaviour is proven by a test on the Windows CI image in `TASK-442`) |
| D-13 | Never while work runs | The check and download may run any time (they only create files under `.reforge-update`); the apply and the restore require, with the update lock held: the engine lock (`LockName::Engine`) acquirable with zero wait (builds, `prepare` and runs hold it; `TASK-443` verifies this in `engine_service.rs` and `run.rs` and, if a run does not hold it, adds the live-child check from the pid records of `recovery.rs`), no job known to the scheduler, and no other `reforge-app` or `reforge` process holding the update lock. If anything is busy the update stays staged and the state says "waiting: work in progress" (`RF-UPD-005`); it is retried at the next start and when the UI becomes idle. The swap runs at start-up, so inside a normal launch no job of this process exists yet; the check protects against a second instance and against a CLI job |
| D-14 | Which installs update | Only an install whose directory contains a `MANIFEST.json` with `product = ps2-reforge` next to the running executable, a version equal to the compiled version, and a directory the process can write (probed with a create-new file under `.reforge-update`, removed). Anything else (cargo run, a development build with a pre-release version, a read-only folder, a managed install, the future installer) shows "updates are not available for this installation" with the reason and the manual download link; never an elevation prompt. The extracted folder name still carries the old version after an update (`ps2-reforge-0.5.0` holding 0.6.0); `README-PORTABLE.txt` and the About screen say the version of record is the one the app prints |
| D-15 | Data safety | The update code writes only below `<install>/.reforge-update/`, the ten known files of the install directory, and `<data dir>/update/`. It never opens another path under the data directory (a test with a data directory made read-only except `update/` proves it, where the platform allows, and a before-and-after hash proves it otherwise). The data schema migration of `NFR-LIB-002` happens when the new version opens the data directory, with its existing backup; `minimum_version` exists so a release can forbid skipping a version that a migration requires |
| D-16 | Confirmation and rollback | The new version, once its window has been shown for 10 seconds, calls `confirm`: phase `idle`, `launch_attempts` cleared, `.rfold` kept as the previous version (one generation; the next successful update replaces it). At every start with phase `unconfirmed` the counter increases; at the second unconfirmed start the step restores the `.rfold` files, adds the bad version to `blocked_versions` (never retried automatically; a higher version clears the block), phase `rolled_back`, and the app starts the old version. "Restore previous version" (About) does the same on request at the next start, if the `.rfold` set verifies against its recorded hashes. If the new version cannot even reach `main` (missing library, antivirus), the step never runs: `README-PORTABLE.txt` documents the manual rename of `*.rfold` (listed honestly as a known limit, section 16) |
| D-17 | Progress, cancel, limits | The download and extraction run on the app's own thread through `Core::update()` with a cancel flag and a progress callback in bytes; cancelling removes `.part` files. Limits: manifest 16 KiB, signature 1 KiB, artefact 256 MiB, expanded 512 MiB, 32 entries, wall clock 10 minutes for the artefact and 30 seconds for each small file, one update operation at a time (the update lock, zero wait: a second one gets `RF-UPD-005`), at most one staged version (a newer one replaces it after verification) |
| D-18 | Test transport | Production fetches HTTPS only. For tests, `reforge-core` has a `test-support` feature (the existing convention) in which the fetch can target `http://127.0.0.1:<port>` of a `std::net::TcpListener` thread; the production constructor cannot, and a test proves `http://` and any non-loopback address are refused when the feature is not used for the call. The signature fixtures are produced once with the real `minisign` tool and a **throwaway key whose secret is destroyed**; only the public key, the signed manifests and their signatures are committed (Q-2 explains why test-time key generation was not chosen) |
| D-19 | Signing in CI | A job `sign` in `release.yml`: `environment: release-signing` (the owner configures required reviewers, so the secret is released only on approval), `permissions: contents: read`, no checkout of any code from a pull request or tag input beyond the tagged commit, the secret reaches exactly one step as an environment variable, the signing tool is the official `minisign` release binary pinned by version and SHA-256 (`TASK-448` re-verifies and records both; Q-3), the job downloads the `build` artefacts, re-verifies `SHA256SUMS`, runs `gen_update_manifest.py`, signs the manifest and `SHA256SUMS`, verifies both with the public key of the repository (`minisign -V`, key from `crates/reforge-core/keys/update-public.pub`) and fails if either check fails, and uploads the manifest, its `.minisig` and `SHA256SUMS.minisig` to the draft release. The secret never appears in logs or artefacts; the passphrase is a second secret. Nothing is published by the workflow (EPIC-017 D-13): the manifest becomes visible when the owner publishes the draft |
| D-20 | Error and state vocabulary | Section 6.5 and 6.6. The app never shows raw curl output; messages come from the code table with the existing host-path scrubbing |

### 6.2 Dependency review (re-verified by `TASK-431` before it is added)

Observed on 2026-11-28 through the crates.io API; the senior re-checks that it is still the latest stable on the day of the task.

| Item | Observed |
| --- | --- |
| Crate | `minisign-verify`, exact pin `=0.3.0` (`max_stable_version` 0.3.0, no newer version, no pre-release in use) |
| Published | 2026-09-25 (previous: 0.2.5, 2026-03-03) |
| Licence | MIT (on the `deny.toml` allow-list; compatible with ADR-0001) |
| Dependencies | none (the crates.io dependency list of 0.3.0 is empty) |
| Features | none; `rust_version` not declared |
| Download size | 24 140 bytes; checksum recorded in `Cargo.lock` (crates.io checksum `871285dc19d8d0ebe0eef3d0e99a205f2a71363b122632cbbfa4a6c370a960ce`, to be compared with the lock on the day) |
| Not verified here | presence of `unsafe`, a `build.rs`, a procedural macro, maintenance status beyond the release dates. `TASK-431` reads the unpacked source in the cargo registry and records the result; any `unsafe` or build script is a stop condition |
| Use | `PublicKey::from_base64`, `Signature::decode`, `PublicKey::verify(&bytes, &signature, false)` in `update/verify.rs` only; the crate verifies, it never signs, so no key material is handled by the app |
| Approval | by the owner on 2026-11-28 for `reforge-core` only; the orchestrator adds the row to `.agents/rules/dependencies.md` and the pin row to the roadmap |

Candidate review for the signing tool (D-19), recorded by `TASK-430` and re-verified by `TASK-448` against the primary sources:

| Candidate | Role | Note |
| --- | --- | --- |
| Official `minisign` command-line tool (release binary of the upstream project) | Recommended signer in CI | Pinned release and SHA-256 of the download, verified before use; the version, licence and date are recorded on the day (not verified in this plan). Produces the default prehashed `ED` signatures that the verifier requires |
| `rsign2` (Rust, `cargo install --locked`) | Alternative | Compiles in CI, a larger supply-chain surface for a signing job |
| Sigstore or GitHub attestations as the update trust root | Rejected for the app | The app would need a certificate-chain verifier and a transparency log client, outside the approved crate. The EPIC-017 attestation stays as an independent provenance record |

### 6.3 Data flow

```text
settings (network.auto_update) --+
offline flags -------------------+--> gate (D-1) --> schedule (D-9)
                                                        |
        https_fetch (curl) <-- fixed URLs (D-3) <-------+
              |
   manifest bytes + .minisig --> verify (built-in keys, D-8) --> parse (D-4) --> policy (D-10)
              |                                                        | newer, allowed
              v                                                        v
   artefact (size cap) --> size, SHA-256 --> list + validate --> extract to .reforge-update/X.Y.Z.part
              --> inner MANIFEST.json + allow-list --> rename to X.Y.Z   [phase: staged]
              ...next start, before the window...
   update lock + no work (D-13) --> re-verify staged --> journal --> rename name->name.rfold, staged->name
              --> state: unconfirmed --> spawn new exe, exit
   new exe: shown 10 s --> confirm   |   two unconfirmed starts --> restore .rfold, block version
```

### 6.4 Files and layout

| Path | Owner | Content |
| --- | --- | --- |
| `<install>/reforge-app.exe`, `reforge.exe`, the eight other files of EPIC-017 6.4 | the update, as one transaction | the installed version |
| `<install>/*.rfold` | the update | the previous version, one generation |
| `<install>/.reforge-update/<X.Y.Z>/` | the update | the verified, staged tree; `.part` while incomplete |
| `<data dir>/update/state.json` | core | `schema_version`, `last_check_at`, `next_check_at`, `consecutive_failures`, `highest_seen_version`, `blocked_versions`, `revoked_key_ids`, `phase` (`idle`, `staged`, `unconfirmed`, `rolled_back`), `staged_version`, `previous_version`, `launch_attempts`; written with `write_atomic`; size-checked before parsing; an unreadable file is renamed `state.json.bad` and replaced by a fresh one (floor = installed version) with a log warning |
| `<data dir>/update/journal.json` | core | the transaction of D-12, present only during a swap |
| `<data dir>/cache/locks/update.lock` | core | the new `LockName::Update` |

### 6.5 User-visible states

One enum `UpdateStatus` in the core, rendered by the app card; each state has a one-line text, an optional code and the actions that make sense.

| State | Text (English source) | Actions |
| --- | --- | --- |
| `Disabled` | "Automatic updates are off." (with the last check date if any) | Check now, turn on |
| `Offline` | "Offline mode is on; no update check is made." | none |
| `Unsupported(reason)` | "Updates are not available for this installation: <reason>." | open the download page text |
| `Idle(last_check)` | "Up to date. Last checked <date>." | Check now |
| `Checking` | "Checking for updates." | cancel |
| `Available(version)` | "Version X.Y.Z is available." (toggle off) | Download and stage |
| `Downloading(done, total)` | "Downloading X.Y.Z." with a bar | cancel |
| `Verifying` | "Verifying X.Y.Z." | none |
| `Staged(version)` | "X.Y.Z is ready and will be applied at the next start." | Restart now, discard |
| `WaitingForWork` | "X.Y.Z is ready; it waits for the running job to finish." (`RF-UPD-005`) | none |
| `Applied(version)` | "Updated to X.Y.Z." until confirmed, then "Up to date" | Restore previous version |
| `RolledBack(version)` | "X.Y.Z did not start correctly and was removed; the previous version was restored." (`RF-UPD-006`) | none |
| `Failed(code)` | the code text and a hint, for example "The update was not signed by a trusted key and was discarded." (`RF-UPD-002`) | Check now |

All strings go through the localisation catalogue of EPIC-018 when it lands; until then they are the English source strings, and the strings never include server text or host paths.

### 6.6 Additions to the shared definitions (orchestrator, before `TASK-432`)

The orchestrator adds first the parts no test compares with code: the section 9.1 key row, the section 10 and 11 rows (the `update-state` and `update-manifest` schema entries, the `update/` directory in the data-directory tree). The 8.1 error rows and the `UPD` area are added in the same commit as the code (`TASK-432`), because the test `error_table_matches_sdd_registry` compares section 8.1 with `ERROR_TABLE` row by row and asserts the count. The senior reads the current count and adds seven.

| Code | Meaning | Exit |
| --- | --- | --- |
| `RF-UPD-001` | The update manifest or its signature file is malformed, too large, of an unknown schema, or names an artefact location that is not allowed | 1 |
| `RF-UPD-002` | Signature verification failed: bad signature, unknown or revoked key, trusted comment mismatch, legacy signature form, or no trusted key built into this build | 1 |
| `RF-UPD-003` | The downloaded artefact failed verification: size or SHA-256 mismatch, unexpected, missing or unsafe content, inner manifest mismatch | 1 |
| `RF-UPD-004` | The update was refused by policy: not newer than the installed or highest seen version, blocked version, other platform or product, needs a newer minimum version | 1 |
| `RF-UPD-005` | The update cannot be applied now: a job or game is running, another update operation holds the lock, the install is not updatable, or the folder is not writable | 1 |
| `RF-UPD-006` | Applying the update failed and the previous version was restored, or a new version failed to confirm and was removed | 1 |
| `RF-UPD-007` | Restoring the previous version is not possible (no previous version, it failed verification) or failed; the detail names the manual steps | 1 |

Existing codes reused: `RF-NET-001` (offline, exit 50), `RF-NET-002` (request failed), `RF-NET-003` (TLS or certificate failure; the curl exit codes 35, 51, 58, 60 map to it), `RF-IO-*` (write failures). Key row: `network.auto_update`, boolean, default `false`, global, "Check for, download and stage launcher updates automatically. Off by default. `--offline` and `REFORGE_OFFLINE` force it false". The `applied` flag is true (the app reads it). No new command, flag or event.

## 7. Public contracts

All in `reforge-core`, module `update`, re-exported from the crate root unless noted; nothing else is public. `reforge-engine` adds `HttpsFetch` and `fetch_https`.

| Item | Shape | Notes |
| --- | --- | --- |
| `Core::update` | `fn update(&self, install_dir: &Path) -> UpdateApi<'_>` | In `core_update.rs`; `install_dir` is the directory of the running executable, given by the app |
| `UpdateApi::status` | `fn status(&self) -> Result<UpdateStatus, CoreError>` | Pure read of state and files; no network |
| `UpdateApi::check` | `fn check(&self, mode: CheckMode, cancel: &AtomicBool) -> Result<CheckOutcome, CoreError>` | `CheckMode::{Manual, Background}`; applies the gates of D-1 and D-9; `RF-NET-001`, `RF-NET-002`, `RF-NET-003`, `RF-UPD-001`, `-002`, `-004` |
| `UpdateApi::download` | `fn download(&self, offer: &UpdateOffer, cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<StagedUpdate, CoreError>` | Size, hash, listing, extraction, inner check; `RF-UPD-003`, `RF-IO-*`, cancellation leaves nothing |
| `UpdateApi::discard` | `fn discard(&self) -> Result<(), CoreError>` | Removes the staged tree and resets the phase |
| `UpdateApi::apply_staged` | `fn apply_staged(&self) -> Result<ApplyOutcome, CoreError>` | Called by the startup step only; `ApplyOutcome::{NothingStaged, Applied { version }, Waiting, RolledBack { version }}`; `RF-UPD-005`, `RF-UPD-006` |
| `UpdateApi::confirm` | `fn confirm(&self) -> Result<(), CoreError>` | Clears the unconfirmed phase |
| `UpdateApi::request_restore` | `fn request_restore(&self) -> Result<(), CoreError>` | Schedules the restore for the next start; `RF-UPD-007` when impossible |
| `UpdateApi::work_in_progress` | `fn work_in_progress(&self) -> Result<bool, CoreError>` | D-13 |
| `UpdateStatus`, `CheckOutcome`, `UpdateOffer`, `StagedUpdate`, `ApplyOutcome`, `CheckMode` | enums and records of section 6.5; `Serialize` | `UpdateOffer { version, size, sha256, released_at }` carries no URL the caller can change |
| `Version` | `{ major: u16, minor: u16, patch: u16 }`, `FromStr` (digits only, no leading zeros, no pre-release), `Ord` | In `update::version` |
| `Manifest` | the D-4 record; `Manifest::parse(bytes: &[u8]) -> Result<Manifest, CoreError>` after `verify` only | `pub(crate)` constructor; the public type is read-only |
| `verify_manifest` | `fn verify_manifest(manifest: &[u8], signature: &str, keys: &[TrustedKey]) -> Result<VerifiedManifest, CoreError>` | The only way to obtain a `VerifiedManifest`; `TrustedKey { id, public: PublicKey, role: KeyRole }`; tests inject keys, the production set is `keys::builtin()` |
| `evaluate` | `fn evaluate(m: &VerifiedManifest, installed: &Version, state: &UpdateState, now: Timestamp) -> Result<UpdateOffer, CoreError>` | Pure, `RF-UPD-004` |
| `next_check` | `fn next_check(now: Timestamp, failures: u32, success: bool) -> Timestamp` | Pure, D-9 |
| `HttpsFetch` (engine) | `{ url: String, max_bytes: u64, wall_clock: Duration, user_agent: Option<String> }` and `fn fetch_https(curl: &Path, req: &HttpsFetch, dest: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<(), EngineError>` | HTTPS only; `CurlSource` becomes a caller |
| Limits | `MAX_MANIFEST_BYTES` 16 384, `MAX_SIGNATURE_BYTES` 1 024, `MAX_ARTEFACT_BYTES` 268 435 456, `MAX_EXPANDED_BYTES` 536 870 912, `MAX_ENTRIES` 32, `CHECK_INTERVAL` 24 h, `MAX_BACKOFF` 24 h, `MANUAL_MIN_GAP` 60 s | `pub const` |
| Error codes | `ErrorCode::UPD_MANIFEST`, `UPD_SIGNATURE`, `UPD_ARTEFACT`, `UPD_POLICY`, `UPD_BUSY`, `UPD_APPLY`, `UPD_RESTORE` | Registered per section 6.6 |

`reforge-app` adds no public API: `update.rs` holds the check thread (the D-9 loop, off the UI thread, results moved to the UI thread with the existing bridge rule) and the startup step.

## 8. Tasks

Task rules: one objective, one independent commit, tests with or before the code, an exact verification command and expected result. Commit message: Conventional Commits with the trailer `Refs: EPIC-023 TASK-NNN`. Test-first: the failing test is written and seen failing before the code in the same commit. Commands run from the repository root. `PY` means `python -I`.

### 8.1 Group A: records, dependency, registration

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-430` | ADR-0012 as Proposed and `docs/release/update-design.md`: the decisions D-1 to D-20, the threat table of section 10, the key procedures, the signing-tool candidate review re-verified against primary sources (version, licence, date observed, download SHA-256), and a line in the design that it replaces EPIC-017 `TASK-328`; no code | `docs/adrs/0012-launcher-auto-update.md`, `docs/adrs/README.md`, `docs/release/update-design.md` | `bunx markdownlint-cli2@0.24.2 --config .markdownlint.jsonc docs/adrs/0012-launcher-auto-update.md docs/adrs/README.md docs/release/update-design.md` | 0 errors; every candidate has a source, a date and a licence or the words "not verified"; each of `FR-UPD-001` to `FR-UPD-004` has a verification sketch; the index row exists |
| `TASK-431` | Add `minisign-verify` (`=0.3.0` after re-checking `cargo search minisign-verify` and the crates.io `max_stable_version`) to `reforge-core` with `default-features = false`; read the unpacked source for `unsafe`, `build.rs` and macros; record licence, size, and the empty dependency list; add the notices row; confirm `cargo deny` accepts it | `crates/reforge-core/Cargo.toml`, `Cargo.lock` (by cargo), `THIRD_PARTY_NOTICES.md`, `deny.toml` only if a per-crate entry is needed | `cargo build -p reforge-core --locked` and `cargo tree -p reforge-core -e normal -i minisign-verify` and `cargo deny check licenses bans sources` | Builds; the tree shows `minisign-verify` with no children; deny passes; the commit message states version, MIT, date observed, `unsafe` and `build.rs` findings. Any `unsafe` or build script stops the task |
| `TASK-432` | Register in one commit: the seven `RF-UPD-*` constants, `ERROR_TABLE` rows (exit 1), the seven section 8.1 rows after the last `NET` or `PATCH` row in the current file order, the `UPD` area in the area list, the key `network.auto_update` in the registry (boolean, default false, global, applied) with its SDD-000 9.1 row if the orchestrator has not added it, the `LockName::Update` variant (file `update.lock`, rank above `Engine`), the `update_dir()` accessor in `DataDirLayout` and the expected row count (count at the branch point plus 7) | `crates/reforge-core/src/error.rs`, `table.rs`, `settings.rs`, `locks.rs`, `layout.rs`, `lib.rs`, `docs/sdds/000-shared-definitions.md` (those lines only) | `cargo test -p reforge-core error_table_matches_sdd_registry` and `cargo test -p reforge-core settings` and `cargo test -p reforge-core locks` | Pass; registry test counts the new rows; with `REFORGE_OFFLINE=1` the key resolves to false with the offline source (the existing network-key rule, now covering the new key); the key defaults to false in a fresh data directory |

### 8.2 Group B: engine helper

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-433` | Extract `HttpsFetch` and `fetch_https` from `CurlSource` (argument builder, scratch directory, supervision, failure text) into `https_fetch.rs`: the same flags (`-q` first, `--fail`, `--silent`, `--show-error`, `--location`, `--max-redirs 5`, `--proto =https`, `--proto-redir =https`, `--max-filesize`), plus `--user-agent` (constant when given, otherwise curl's default is suppressed with an empty value), `--max-time` from the wall clock, `--connect-timeout 15`, and no other header; `CurlSource::command_args` and `fetch` call it with their current values so the existing argument-list test passes unmodified; map curl exit 35, 51, 58 and 60 to a TLS error kind and the rest to a transfer error | `crates/reforge-engine/src/https_fetch.rs`, `prepare.rs`, `lib.rs`, tests | `cargo test -p reforge-engine prepare` and `cargo test -p reforge-engine https_fetch` | All existing `prepare` tests pass unchanged; new tests: argument list is exact for a manifest request, `http://` and a missing size cap are refused, the user agent carries no version, a TLS exit code is distinguished from a transfer one, and the scratch directory is removed on every path |
| `TASK-434` | Prove the existing `SystemTarExtractor` and `validate_listing` handle the portable zip of EPIC-017 6.4: a minimal "stored" zip writer in test code builds the ten-file layout and hostile variants (absolute path, `..`, backslash, drive letter, stream colon, duplicate case-folded names, a symbolic-link entry, more than 32 entries, an expanded size over the cap); a helper `list_zip_members(tar, archive) -> Result<Vec<Member>, EngineError>` returns names and sizes with the 32 and 512 MiB caps. If the Windows system `tar` cannot list or extract zip the task stops (Q-1) | `crates/reforge-engine/src/prepare.rs` (helper), `crates/reforge-engine/tests/zip_listing.rs` | `cargo test -p reforge-engine --test zip_listing` | Pass on the Windows CI image: the ten-file zip lists and extracts into a temporary directory with the expected sizes; each hostile variant is refused before extraction with the member named and no host path; a test is skipped with a visible message only when no `tar` exists on the machine |

### 8.3 Group C: core, pure parts first

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-435` | `Version` (digits only, no leading zeros, each part at most 9999, ordering) and `Manifest::parse` of D-4: size cap before parsing, unknown field refused, schema version 1 only, `product` and `platform` literals, `released_at` format, `minimum_version <= version`, `artefact.url` must equal the pattern of D-3 for the given version and name, `size` in `1..=MAX_ARTEFACT_BYTES`, `sha256` 64 lowercase hex, `revoked_key_ids` format; error detail names the field, never echoes the content | `crates/reforge-core/src/update/mod.rs`, `version.rs`, `manifest.rs`, `lib.rs` | `cargo test -p reforge-core update::version` and `cargo test -p reforge-core update::manifest` | Pass; table tests cover every refusal including a URL on another host, with a query, with `..`, with a different version, upper-case hash, BOM, duplicate keys, 16 KiB plus one, nesting; a property test: parsing never panics on arbitrary bytes |
| `TASK-436` | Signature verification and keys: `verify_manifest` over the exact bytes with `minisign-verify` (`allow_legacy = false`), key selection by key id, trusted comment equal to `ps2-reforge update <platform> <version>` and to the manifest's own fields (parse after verify), revocation rules of D-8, `keys::builtin()` reading `keys/update-public.pub` (empty set while the file is a placeholder, fail closed with the "no trusted key built in" detail). Fixtures under `tests/fixtures/update/` made once with the real `minisign` tool and a throwaway key (secret destroyed, never committed): valid, tampered body, tampered trusted comment, other key, legacy-form signature, truncated signature, signature of another file with a valid key (the `SHA256SUMS` case), revocation signed by primary (ignored) and by recovery (honoured) | `crates/reforge-core/src/update/verify.rs`, `keys.rs`, `tests/fixtures/update/` (public key, manifests, `.minisig`, and a README with the generation steps), `crates/reforge-core/tests/update_verify.rs` | `cargo test -p reforge-core --test update_verify` | Pass; every negative fixture gives `RF-UPD-002` (malformed ones `RF-UPD-001`); the hand-off lists the fixture key id and states that no secret key is in the repository (`git ls-files` scan for the minisign secret-key header); an empty built-in set refuses everything |
| `TASK-437` | State file and schedule: `UpdateState` with `schema_version`, `read_versioned` size cap, atomic write, corrupt file reset (`.bad` copy, floor = installed version), `next_check` (D-9: 24 h, 1, 2, 4, 8, 16, 24 h, reset on success, clamp of a far-future `next_check_at`), the manual minimum gap, injected clock | `crates/reforge-core/src/update/state.rs`, `mod.rs` | `cargo test -p reforge-core update::state` | Pass; table of failures 0 to 10 gives the exact intervals; clock moved back is clamped; a manual check inside 60 seconds is refused without a request; unknown newer `schema_version` refused; a corrupt file never lowers `highest_seen_version` below the installed version |
| `TASK-438` | `evaluate` of D-10 as a pure function: not newer, below the highest seen, blocked, product or platform mismatch, `released_at` in the future, `minimum_version`, installed is a pre-release (development build); returns `UpdateOffer`; updates `highest_seen_version` only through an explicit returned value, never inside the function | `crates/reforge-core/src/update/policy.rs` | `cargo test -p reforge-core update::policy` | Pass; table covers equal, lower, higher, skipping, replay after a newer one was seen, block cleared by a higher version, minimum above installed; each refusal is `RF-UPD-004` with the versions named and nothing else |

### 8.4 Group D: core, I/O parts

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-439` | The check pipeline `check`: gates in the order of D-1, schedule, update lock, manifest and signature fetched through a trait `UpdateTransport` (production: `https_fetch`; tests: an in-memory fake), `verify_manifest`, `evaluate`, state update (`last_check_at`, failures, `highest_seen_version` only after a verified manifest), cancellation; background failures are silent in the UI but recorded | `crates/reforge-core/src/update/check.rs`, `mod.rs` | `cargo test -p reforge-core update::check` | Pass with the fake transport: offline means zero calls; toggle off and background means zero calls; manual with toggle off works; a bad signature records a failure and stages nothing; a replayed older manifest is refused after a newer was seen; two simultaneous checks give `RF-UPD-005` for the second |
| `TASK-440` | Download and staging `download`: size cap and exact length, streamed SHA-256, zip listing and validation (`TASK-434` helper), extraction into `.reforge-update/<X.Y.Z>.part`, inner `MANIFEST.json` and ten-file allow-list check, `MZ` header check, atomic rename, replacement of an older staged version, progress and cancel (removes `.part`), disk-full mapping to `RF-IO-003`, writability probe of D-14 | `crates/reforge-core/src/update/stage.rs` | `cargo test -p reforge-core update::stage` | Pass; one-byte change in size, hash, an inner file or the inner manifest gives `RF-UPD-003` and leaves no `.part`; an extra file, a missing file, a nested archive, a link, `reforge-app.exe` without `MZ` are refused; cancelling mid-way leaves nothing; an unwritable install directory gives `RF-UPD-005` before any download |
| `TASK-441` | The loopback test over real `curl`: a `TcpListener` thread serves the manifest, signature and artefact from fixtures (`test-support` feature, D-18); assertions: the raw request is exactly the golden (request line, `Host`, `User-Agent: ps2-reforge-update`, `Accept`, nothing else, no query, no cookie), a redirect to `http://` is refused, an endless body is cut at the cap, a stalled server hits the wall clock, a 404 and a 500 map to `RF-NET-002`, a body of the wrong length is `RF-UPD-003`, a manifest over 16 KiB is refused unread past the cap; production constructors refuse `http://` and non-loopback hosts | `crates/reforge-core/tests/update_loopback.rs`, `crates/reforge-core/Cargo.toml` (feature wiring), `crates/reforge-core/tests/support/` | `cargo test -p reforge-core --features test-support --test update_loopback` | Pass on the Windows and Linux CI images (curl present on both; the test fails, not skips, when curl is missing in CI); the golden request is committed; the hand-off states that TLS failure mapping is covered by the exit-code unit test of `TASK-433` and the real-network check of `TASK-449`, not by loopback |
| `TASK-442` | Apply, restore and recovery: journal transaction of D-12 over the ten files (rename away, rename in, retry on sharing violation), full rollback on any injected failure at every step (the file-operations double of `atomic.rs` extended for renames), crash recovery from a journal found at start, `confirm`, the unconfirmed counter, automatic restore at the second unconfirmed start with `blocked_versions`, `request_restore`; a `#[cfg(windows)]` test copies the test executable to a temporary folder, starts it blocked on a pipe, renames it and renames another file into its name while it runs, and proves the rename of a running image on the CI image | `crates/reforge-core/src/update/apply.rs`, `mod.rs`, `crates/reforge-core/tests/update_apply.rs` | `cargo test -p reforge-core --test update_apply` | Pass; a fault injected before, between and after each of the ten renames always ends with the old tree intact and `RF-UPD-006`; killing the process between steps (simulated by returning early) and re-running the start step restores the old tree; the running-image test passes on Windows (if it does not, the task stops: the whole design of D-12 depends on it) |
| `TASK-443` | The work-in-progress gate and the data-safety proof: `work_in_progress` from the `Engine` lock with zero wait plus the scheduler and, if a run does not hold the lock, the live-child records of `recovery.rs` (the senior reads `engine_service.rs`, `run.rs`, `recovery.rs` and records which source decides); `apply_staged` returns `Waiting` while a fake job holds the lock; a fixture data directory (library, a game with saves, patches, settings, reports) is hashed file by file before check, download, apply and restore and after each: only `update/` differs | `crates/reforge-core/src/update/work.rs`, `crates/reforge-core/tests/update_data_safety.rs` | `cargo test -p reforge-core --test update_data_safety` | Pass; the before-and-after hash lists zero differences outside `update/` over the full cycle and over a rollback; while the lock is held the apply returns `Waiting` with `RF-UPD-005` and nothing is renamed; the hand-off names the exact lock or record used |
| `TASK-444` | The `Core::update()` facade and wiring: `UpdateApi` methods of section 7 over the modules, the `status()` computation of section 6.5, the toggle and offline reading from the settings store, disabling the toggle discards a staged update and cancels a download, re-exports; an end-to-end test with the fake transport from check to staged to applied to confirmed, and to restored | `crates/reforge-core/src/core_update.rs`, `lib.rs`, `crates/reforge-core/tests/update_core.rs` | `cargo test -p reforge-core --test update_core` and `cargo test -p reforge-core` | Pass; every state of 6.5 is reached by a test; `REFORGE_OFFLINE=1` gives `Offline` and zero transport calls even with the toggle on; the existing core tests stay green; reports and the diagnostic bundle contain no update data (scan test) |

### 8.5 Group E: the launcher

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-445` | Startup step in `reforge-app` (waits for EPIC-008 delivery 1): before the window, resolve the install directory from the executable path, call `apply_staged`, on `Applied` spawn the new executable by its absolute path and exit, call `confirm` ten seconds after the first window is shown, handle `RolledBack`; arguments from the command line are never forwarded to the spawned process; `--offline` is honoured; a development build skips the step | `crates/reforge-app/src/update.rs`, `main.rs`, `crates/reforge-app/tests/update_startup.rs` | `cargo test -p reforge-app --test update_startup` | Pass with a fake core: nothing staged means no spawn; applied means one spawn with an absolute path and no arguments, then exit; waiting means a normal start with the state recorded; a confirm timer that never fires leaves `unconfirmed`; no panic path (the lint table of EPIC-008 forbids it) |
| `TASK-446` | Update card and background thread: the states and actions of 6.5 in `update_card.slint` using the existing components, in About and in Settings under the generic toggle row (the toggle itself comes from `registry()`), the disclosure text beside the toggle (what is requested, from where, what GitHub sees), a background thread that wakes every 15 minutes, applies the D-1 gates through `Core::update()` and moves results to the UI thread; focus order and the high-contrast theme honoured; "Check now", "Download and stage", "Restart now", "Discard", "Restore previous version" | `crates/reforge-app/ui/components/update_card.slint`, `ui/screens/settings.slint`, `src/update.rs`, `bridge.rs`, `backend.rs`, `crates/reforge-app/tests/update_ui.rs` | `cargo test -p reforge-app --test update_ui` | Pass with `i-slint-backend-testing`: each state renders its text and enables exactly its actions, the toggle off shows `Disabled` and the check thread makes no call, offline shows `Offline`, a code is shown with its hint, keyboard reaches every action; gallery frame updated |

### 8.6 Group F: release side

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-447` | `gen_update_manifest.py` (standard library): from the portable zip and its `SHA256SUMS` produce `update-manifest-windows-x64.json` of D-4 (size and hash measured, never typed, `released_at` from the tag commit time, `minimum_version` from an argument), re-verifying the sums first; the trusted-comment string builder; `check_update_key.py`: the committed public key file has exactly the two expected lines and the key ids match the ones documented | `tools/release/gen_update_manifest.py`, `check_update_key.py`, `tools/release/tests/test_update_manifest.py`, `test_update_key.py` | `PY -m unittest discover -s tools/release/tests -p "test_update_*.py"` | Pass; output is byte-stable between runs; a changed hash, a wrong name, a version that disagrees with the tag, a missing sum, an oversize artefact each fail; the output parses with the Rust fixture manifests of `TASK-436` (a shared example file) |
| `TASK-448` | The `sign` job in `release.yml` (D-19) and its lint rules, plus `docs/release/update-signing.md` (generation of both keys offline, secret and environment setup, rotation and compromise procedures of D-8, what to do on loss): re-verify the signing tool's version, licence and download SHA-256 from its primary source and record them in the commit; `check_workflows.py` proves the secret appears only in the `sign` job and only in one step's `env`, the job names the environment, has `contents: read` only, runs after `build`, signs with `-S` and verifies with `-V` against the repository key, publishes nothing, and that no step echoes the variable | `.github/workflows/release.yml`, `tools/release/check_workflows.py`, `tools/release/tests/test_check_workflows.py`, `docs/release/update-signing.md` | `PY -m unittest discover -s tools/release/tests -p "test_check_workflows.py"` and `PY tools/release/check_workflows.py .github/workflows/release.yml` and `bunx markdownlint-cli2@0.24.2 --config .markdownlint.jsonc docs/release/update-signing.md` | Pass; mutation tests (secret in another job, missing environment, extra permission, unpinned tool, missing verify step) each fail the lint; the first real run is the manual item of `TASK-449`; starts after EPIC-017 `TASK-321` |
| `TASK-449` | Manual, owner and orchestrator. Part 1 (before the first release that carries the feature): generate the primary and recovery keys offline with the pinned `minisign`, keep the recovery secret offline, create the `release-signing` environment with a required reviewer and the two secrets, commit the two public keys to `crates/reforge-core/keys/update-public.pub` (a commit by the orchestrator), run `check_update_key.py`. Part 2, after two signed releases exist: on a clean Windows 11 standard-user profile install release N, turn the toggle on, publish N+1, observe the check, download, staging, apply, confirmation, the restore action and the data directory comparison; with the toggle off, a full day idle with a packet capture shows no request to the update URLs; a deliberately corrupted copy of the signature on a private test release is refused. Record `docs/release/test-records/<version>-update-windows-x64.md` (aggregates only) | `crates/reforge-core/keys/update-public.pub`, `docs/release/test-records/` | checklist of section 9 | Part 1 done and recorded before any claim of the feature; part 2 pass or fail per item with the tool used for the capture; until then the feature is described as "implemented, untested against the real release channel" |

Startable now: `TASK-430` to `TASK-444` and `TASK-447` (fake engine, fake transport, no GUI, no real key). `TASK-431` before `TASK-436`; `TASK-433` and `TASK-434` before `TASK-440`; `TASK-435` before `TASK-436` and `TASK-438`; `TASK-436` to `TASK-438` before `TASK-439`; `TASK-442` before `TASK-443`; `TASK-444` last of the core. Waiting: `TASK-445`, `TASK-446` (EPIC-008 delivery 1 and `TASK-444`), `TASK-448` (EPIC-017 `TASK-321`, `TASK-447`). Manual: `TASK-449` (part 1 before the first signed release, part 2 after two).

## 9. Test strategy

- Unit tests per module as in the task table, written first. Pure functions (`Version`, `Manifest::parse`, `evaluate`, `next_check`) are table-driven with an injected clock; no sleep appears anywhere.
- Property tests (`proptest`, already a dev-dependency): manifest parsing and signature decoding never panic on arbitrary bytes; the version order is a total order consistent with the string form; the back-off is monotonic and capped.
- Signature fixtures: produced once with the real `minisign` tool and a throwaway key, secret destroyed, only public data committed. Every negative case of `TASK-436` has a fixture. The real public key is never used by a test; tests inject their key through the `TrustedKey` list, and one test asserts the built-in set refuses the fixtures.
- Fake transport for the pipeline; a loopback `TcpListener` server with the real `curl` for the transport itself (D-18). The server is a std thread, closed at the end of each test, bound to port 0.
- Apply tests use real files in a temporary directory and the fault-injecting file-operations double; the Windows running-image rename test runs on the Windows CI image.
- The data-safety test hashes a fixture data directory built in test code (synthetic, nothing from `games/`).
- UI tests with `i-slint-backend-testing`; no real window.
- Manual checklist (`TASK-449`): key ceremony recorded without the key; Windows 11 standard user, no administrator prompt; end-to-end on two real releases; idle capture with the toggle off; corrupted signature refused; restore action; install folder on a path with spaces and a non-ASCII user name; Defender on.
- Not covered by design: Linux and macOS updaters, an installer-based install, a proxy or captive portal, TLS failure on loopback, long-running clock skew.

## 10. Security

An updater is remote code execution authorised by one key. Notes for `specialist-security`, with the control and the test of each.

| Threat | Control | Test |
| --- | --- | --- |
| Man in the middle replaces manifest or artefact | HTTPS only (curl flags), then the signature on the manifest and size plus SHA-256 on the artefact; TLS is not the trust root | `TASK-436`, `TASK-440`, `TASK-441` |
| GitHub account, repository or release assets compromised | Assets cannot pass without the key; the key lives in a protected environment with a required reviewer, a passphrase in a second secret; the workflow file is the trust anchor, so branch and tag protection and review of `release.yml` changes matter (documented, owner actions) | `TASK-448` lint, document |
| Signing key leaked | Recovery key and revocation list of D-8; honest limit: clients cannot be rescued if the attacker acts first | `TASK-436` revocation fixtures |
| Replay, downgrade, freeze | Version monotonicity, `highest_seen_version`, `blocked_versions`, `minimum_version`; freeze is visible only as a stale "last checked" date | `TASK-438` |
| Signature reuse across files | Trusted comment bound to product, platform and version; manifest parsed only after verification; the same key signs `SHA256SUMS` and a fixture proves it is not accepted as a manifest | `TASK-436` |
| Legacy or weaker signature form | `allow_legacy = false` | `TASK-436` |
| Redirect or URL manipulation | URL pattern pinned to host, path, version and name; HTTPS-only redirects; the caller of `download` cannot supply a URL | `TASK-435`, `TASK-441` |
| Resource exhaustion (manifest, artefact, archive bomb, slow server) | Size caps, entry and expanded-size caps, wall clocks, one operation at a time, cancel | `TASK-434`, `TASK-440`, `TASK-441` |
| Zip slip, links, device names, duplicate names | The existing `validate_listing` before extraction, plus the ten-name allow-list after | `TASK-434`, `TASK-440` |
| TOCTOU between staging and apply (user-writable directory) | Re-hash at apply against the staged inner manifest; a process able to write there can already replace the executable, so this is defence in depth, stated as such | `TASK-442` |
| Half-applied update (crash, power loss, antivirus lock) | Journal, full rollback, start-up recovery, retries | `TASK-442` |
| Update during a job | Update lock and the engine-lock probe; apply only at start | `TASK-443` |
| Bad new version bricks the launcher | Confirmation, automatic restore, manual restore, documented manual rename; limit when the new binary cannot reach `main` | `TASK-442`, `TASK-449` |
| Privacy leak | Plain GET, no identifiers, constant user agent, golden request, opt-in default, offline wins, no stored identifier | `TASK-441`, `TASK-444` |
| Environment of curl (proxy and certificate variables, `curlrc`) | `-q`, scratch `HOME`, the existing `supervise` environment; the senior records which variables it passes and whether a proxy variable is honoured (needed behind corporate proxies) and `RF-NET-002` explains the failure; Windows `curl.exe` uses the system certificate store | `TASK-433` note |
| Update bypasses SmartScreen reputation (files written by `curl` and `tar` carry no mark of the web) | Accepted and stated: the minisign check replaces it for this path; the first-install SmartScreen note of EPIC-017 stays | document |
| The signing job in CI | Environment gate, pinned tool, minimal permissions, secret in one step, no untrusted input interpolated into a shell, verification with the repository key after signing | `TASK-448` |

Also: no secret, key or token in code, logs, fixtures (a scan test looks for the minisign secret-key header), prompts or reports; a security finding gets a regression test; reports go through `SECURITY.md`. The app never shows server-provided text.

## 11. Performance

- A check is two small requests every 24 hours; the thread wakes every 15 minutes and does only a clock comparison. No work happens on the UI thread.
- Download and hashing stream with a fixed buffer; peak memory is independent of the archive size. A 256 MiB cap bounds disk use; staging needs about twice the archive size (zip plus extracted tree), and the stage is deleted after apply.
- The swap is ten renames; target well under one second on the test machine, measured and recorded, not a budget.

## 12. Cross-platform

- Windows 10 and 11 x64 are the only target here. `curl.exe` and `tar.exe` are part of Windows from 1803 and 1803 respectively; the trusted-location lookup of the engine helper applies.
- Linux and macOS: renaming over a running binary works on both, the code avoids Windows-only calls except where marked, and the manifest platform field and per-platform asset names leave room. Not tested and not claimed; macOS needs signing and notarisation first (EPIC-017 `TASK-329`).
- The core modules are portable; the running-image test is `#[cfg(windows)]`.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected result |
| --- | --- | --- | --- |
| AC-1 | Workspace gates green | `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` | All pass |
| AC-2 | Default off and offline wins | `cargo test -p reforge-core --test update_core` | Fresh data directory: `network.auto_update` false, zero transport calls; with the key true and `REFORGE_OFFLINE=1`, zero calls and `Offline` |
| AC-3 | Only a valid signature is trusted | `cargo test -p reforge-core --test update_verify` | Every negative fixture refused with the right code; empty built-in set refuses all |
| AC-4 | Artefact verified before use | `cargo test -p reforge-core update::stage` | Size, hash, inner manifest, content and header failures all give `RF-UPD-003` and leave no staged tree |
| AC-5 | No downgrade, no replay | `cargo test -p reforge-core update::policy` | Equal, lower, replayed after newer, blocked and below-minimum manifests refused with `RF-UPD-004` |
| AC-6 | Request content | `cargo test -p reforge-core --features test-support --test update_loopback` | Raw request equals the golden; no query, cookie or version; `http://` refused in production constructors |
| AC-7 | Atomic apply and rollback | `cargo test -p reforge-core --test update_apply` | Fault at every step leaves the old tree; recovery from a journal; two unconfirmed starts restore and block; running-image rename passes on Windows |
| AC-8 | Data untouched | `cargo test -p reforge-core --test update_data_safety` | No difference outside `update/` over the full cycle |
| AC-9 | Never during work | same test | `Waiting` and `RF-UPD-005` while the engine lock is held; nothing renamed |
| AC-10 | No HTTP crate, one dependency | `cargo tree -p reforge-core -e normal` and `cargo deny check` | Only `minisign-verify` added, with no children; no `reqwest`, `ureq`, `hyper` or similar in the tree |
| AC-11 | Layering | `cargo tree -p reforge-app -e normal --depth 1` | `reforge-app` depends on `reforge-core` among workspace crates and not on `reforge-engine` or the new dependency directly |
| AC-12 | Launcher states | `cargo test -p reforge-app --test update_ui --test update_startup` | Each state of 6.5 renders; the startup step spawns exactly once with an absolute path and no arguments |
| AC-13 | Release side | `PY -m unittest discover -s tools/release/tests` and `PY tools/release/check_workflows.py .github/workflows/release.yml` | Pass; secret confined to the `sign` job |
| AC-14 | No key, no game data in the diff | `git diff --stat release/v0.5.0...HEAD` and a scan for the secret-key header | Only files of section 5.3; no secret key; no game data |
| AC-15 | Real channel | `TASK-449` checklist | Manual; the hand-off says whether it ran. Until then the feature is not claimed to work end to end |

## 14. Required evidence

- Per task: the verification command output summary and the commit hash.
- The dependency record of `TASK-431` (version, licence, date, `unsafe` and `build.rs` finding), and the `cargo tree` proof that no HTTP crate exists.
- The golden request file, the fixture list with the throwaway key id, and the statement that no secret key is committed.
- The Windows CI run showing the running-image rename test.
- For `TASK-449`: the checklist record without keys, tokens or personal paths; the key ids; the date.

## 15. Definition of done

- Every task committed with its verification passing; the acceptance criteria AC-1 to AC-14 pass; AC-15 is recorded as done or as not run.
- `cargo fmt`, `clippy -D warnings`, workspace tests and the markdown lint pass; `cargo deny check` passes.
- ADR-0012 exists as Proposed; `docs/release/update-design.md` and `update-signing.md` exist; no game data, key or secret in the diff.
- No new `unsafe`; no dependency beyond `minisign-verify`; contracts of section 7 unchanged or the deviation recorded.
- Hand-off written, with the CHANGELOG proposal (linked commits only) and the roadmap row updates; no background process left running.

## 16. Risks

| Risk | Effect | Mitigation |
| --- | --- | --- |
| The Windows `tar` cannot list or extract zip as assumed | No extraction without a crate | `TASK-434` is first and decides; fallback Q-1 |
| A running `reforge.exe` or antivirus blocks a rename | Update fails or half-applies | Retries, journal, full rollback, `RF-UPD-005` and `RF-UPD-006`; test on the CI image; Defender included in `TASK-449` |
| The swap code of the old version has a bug | Cannot self-correct | Small module, fault-injection tests, documented manual path; the owner can ship a manual-download notice |
| The new binary cannot reach `main`, so auto-rollback never runs | The user must rename `*.rfold` by hand | Documented in `README-PORTABLE.txt`; accepted limit; `TASK-449` rehearses it |
| Key loss or compromise | Updates stop or an attacker could ship code | Recovery key, offline backup, environment approval, rotation procedure; the limit is stated, not hidden |
| `curl.exe` missing or an old build | No updates on that machine | Clear `RF-NET-002` text and the manual download link |
| GitHub changes the `releases/latest/download` behaviour | Check fails | Failure back-off; URLs are constants in one place; real-channel check in `TASK-449` |
| Extracted folder name keeps the old version | Cosmetic confusion | D-14 statement in the readme and About |
| Installer installs (EPIC-017 `TASK-324`) and portable installs diverge | Wrong uninstall metadata | Installers report unsupported until Q-8 is decided |
| Two epics edit `error.rs`, `table.rs`, `settings.rs` and the registry test counts | Merge conflicts | Section 19: orchestrator integrates in order; the senior reads the current row count |
| The throwaway-key fixtures cannot test a signature over a manifest created at test time | Fewer policy variants exercised end to end | Policy and parsing are pure and tested without signatures; the signed path uses the fixture set; Q-2 |

## 17. Stop conditions

- `minisign-verify` has `unsafe`, a build script, a dependency, or a newer stable version than the owner approved: stop, report (`TASK-431`).
- The system `tar` cannot handle the portable zip, or the rename of a running image fails on the Windows CI image: stop, report; the design assumes both.
- A run does not hold the engine lock and `recovery.rs` offers no live-child record: stop (`TASK-443`); the "never during a job" guarantee has no basis.
- Any step would execute, load or trust a file before the verification chain completed, or would need `unsafe`, elevation or a new crate: stop.
- A request would need an identifier, the version or a query string: stop and ask.
- The real private key, or anything that looks like one, appears in a diff, log or prompt: stop, do not commit, report to the owner.
- Three reasoned failures on one task: record a blocker.

## 18. Rollback

- The code is additive behind a default-off key; reverting the epic commits removes it. A release that shipped it keeps working with the toggle off, since nothing runs.
- A bad update channel is closed by deleting the manifest asset from the latest release (clients then fail the check and back off) or by publishing a higher version; yanking a signed release is never done by re-signing an older version (the policy would refuse it).
- A compromised signing key follows D-8 and `docs/release/update-signing.md`, with the stated limits.
- Revert commits only; no history rewrite, no force push.

## 19. Parallelisation

- Sequential inside the epic by the dependencies of section 8; `TASK-447` and `TASK-430` can run beside the core work.
- Shared registries with other epics in `reforge-core` (`error.rs`, `table.rs`, `settings.rs`, `lib.rs`) and the registry tests that count rows: EPIC-010, EPIC-012, EPIC-019 and EPIC-021 also add codes or keys. The orchestrator integrates the SDD-000 additions of section 6.6 first and serialises the branches that touch those files; the senior always reads the current counts.
- `reforge-engine`: `TASK-433` touches `prepare.rs`, which EPIC-016 and EPIC-004 follow-ups also edit; integrate after any pending engine branch.
- EPIC-017 owns `release.yml` and `tools/release/check_workflows.py`; `TASK-448` waits for `TASK-321` and edits only the `sign` job and its lint rules.
- EPIC-008 and EPIC-018: `TASK-445` and `TASK-446` wait for the app shell and the settings screen; the strings are catalogued when EPIC-018 lands.
- Supersession: EPIC-017 `TASK-328` (design record) is replaced by `TASK-430`; EPIC-017 Q-5 and Q-6 are superseded by this epic.

## 20. Hand-off for review

The reviewer receives this epic, its acceptance criteria, the contracts of section 7, the diff against the branch point and the final commit. The hand-off lists the commits with the verification result of each, each acceptance criterion as pass or fail, the dependency record, the fixture list and the golden request, the Windows CI evidence for the running-image rename, deviations with reasons, and what was not verified: Linux, macOS, the installer, a proxy, TLS on loopback, the real release channel (`TASK-449`), a day-long idle capture, Defender behaviour, and any behaviour of the real key.

Review severities: BLOCKER, CRITICAL, HIGH, MEDIUM, LOW, NIT, PRE-EXISTING. Approval applies to one commit. `specialist-security` reviews first, from the notes of section 10.

## Open questions

Owner decisions already taken (2026-11-28, binding) are in section 6.1. These remain; each has a default the senior takes if no answer arrives.

| Id | Question | Recommendation (default taken) | Effect |
| --- | --- | --- | --- |
| Q-1 | If the Windows system `tar` cannot list and extract the zip (`TASK-434` fails), how is the payload shipped? | Publish an additional `ps2-reforge-X.Y.Z-windows-x64-update.tar.gz` built by `package_windows.py` and name that file in the manifest; no crate | Only `TASK-434`, `TASK-440`, `TASK-447` change |
| Q-2 | Test signatures: committed fixtures from a throwaway key, or generate key pairs in tests? | Fixtures. The default minisign signature is prehashed with BLAKE2b, which no approved crate computes, so test-time signing needs either the legacy form (which production refuses) or a new development-only Ed25519 and BLAKE2b crate; fixtures test the exact production path with no new dependency, and policy tests do not need signatures. Revisit only if a dev-only crate is approved | `TASK-436`, section 9 |
| Q-3 | Which tool signs in CI? | The official `minisign` release binary, pinned by version and SHA-256 (`rsign2` as the fallback). Re-verified in `TASK-430` and `TASK-448` | `TASK-448` |
| Q-4 | The settings key name: `network.auto_update` (offline forcing for free) or the example `update.auto` (needs a small special case in the resolver)? And a dormant recovery key from the first release? | `network.auto_update`; yes to the recovery key, with its secret kept offline | `TASK-432`, `TASK-436`, `TASK-449` |
| Q-5 | Keep the update code as a module of `reforge-core`, or a new crate `reforge-update` that `reforge-core` re-exports? | A module now (YAGNI, the dependency approval is for `reforge-core`); split later if a second consumer appears | Crate layout of section 5.3 |
| Q-6 | Is a manual "Check now" allowed with the toggle off (user-initiated, `FR-UPD-001`)? | Yes; it makes one check and, on the user's click, one download | `TASK-439`, `TASK-446` |
| Q-7 | Should "Restart now" exist? | Yes, a button only; the app never restarts itself | `TASK-446` |
| Q-8 | How do installer-based installs (EPIC-017 `TASK-324`) update? | Not at all in this epic ("unsupported" state); decide with the installer, possibly the same swap into `%LOCALAPPDATA%\Programs\ps2-reforge` plus an uninstall-entry version update | Later task |
| Q-9 | Who holds the offline copy of the recovery key and the passphrase backup, and is the environment reviewer the owner alone? | The owner, an encrypted offline copy, owner as the only reviewer; this is an owner action, not a task | `TASK-449` part 1 |
