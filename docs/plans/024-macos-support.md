# EPIC-024: macOS support for the project binaries (Apple Silicon first)

## Summary

- Written on 2026-11-28 against `v0.5.0` (commit `ad5dc25`). Tasks `TASK-450` to `TASK-469`, twenty identifiers, all used. EPIC-024 takes over the macOS half of `TASK-329` of EPIC-017 (the Linux half stays reserved there).
- Goal: the two project binaries, `reforge` (command line) and `reforge-app` (Slint on winit), build, pass their tests and start on an Apple Silicon Mac (`aarch64-apple-darwin`), are checked by a fixed GitHub-hosted Apple Silicon runner on every change, and ship in a deterministic archive with an app bundle that is ad-hoc signed and is **not notarised**. Nothing in this repository declares macOS "supported": the only wording allowed is **experimental, untested on real hardware** until the owner's session on an M1 Mac (`TASK-466`) passes.
- Two scopes are kept apart on purpose. (a) The project binaries are in scope and mostly done by this epic's first delivery (`TASK-450` to `TASK-459`). (b) The recompilation engine (`engine prepare`, `build`, `run`) is Windows-only today; this epic only assesses it (section 7) and makes the refusal on macOS clear (`TASK-462`, a crate patch for the owner of `reforge-engine`). It does not implement it and promises no game build on macOS.
- Delivered here: this plan, the deployment target in one file, a Mach-O reader and checker, a CI job on `macos-15` (arm64), and the packaging tool with its templates, tests, content check and the owner's M1 checklist. Phase 2 (`TASK-460` to `TASK-465`) is wiring that depends on files other agents own (`release.yml`, `check_content.py`, the crates) and is specified in section 9.
- No crate, `Cargo.toml`, `Cargo.lock` or `deny.toml` change. No new dependency. Standard-library Python only.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-024` |
| Name | macOS support for the project binaries |
| Phase | 9 Public Platform (packaging) with a CI part that runs earlier |
| Priority | P2 (the owner tests on an M1 Mac after `v0.6.0`) |
| Size | M for delivery 1 (this branch); phase 2 is S to M and waits for other agents |
| Owner role | Platform and infrastructure (`senior-e`); crate patches are routed to `senior-c` (`reforge-core`, `reforge-engine`, `reforge-cli`) and `senior-d` (`reforge-app`); release wiring to `senior-b` |
| Status | `IN PROGRESS (senior-e, 2026-11-28)`, delivery 1 only |
| Depends on | EPIC-017 (`tools/release`, `release.yml`, integrated in `v0.5.0`), EPIC-008 (the app, integrated), ADR-0005, ADR-0011 |
| Crates touched | none in delivery 1 (see section 8 for the findings) |
| Other paths | `.github/workflows/ci.yml` (one new job), new files in `tools/release/`, `docs/release/`, `docs/plans/` |
| Branch | `epic/024-macos` from `ad5dc25` (the `v0.5.0` release commit) |
| Target release | `v0.6.0` |
| Task identifier block | `TASK-450` to `TASK-469` |

## 2. Objective and value

After delivery 1: `ci.yml` has a job `macos (arm64)` on the fixed image `macos-15` that installs the toolchain from `rust-toolchain.toml`, runs `cargo fetch --locked`, clippy with `-D warnings`, the workspace tests, a release build of both binaries, their `--version`, and checks the Mach-O architecture, the minimum macOS version and the ad-hoc signature of both with Apple's own tools and with the project's reader. `tools/release/package_macos.py` builds `ps2-reforge-X.Y.Z-macos-arm64-portable.zip` with a launcher bundle, the CLI, the licences, notices, SBOM and manifest, and `tools/release/check_content_macos.py` checks it with an allow-list, at least as strictly as the Windows check. The owner has an exact checklist for the M1 session. The value: the owner can test the project on the Mac the day after `v0.6.0`, and a failure shows up as a red job with a precise cause instead of a surprise on the machine.

## 3. Scope

### 3.1 In scope

- The deployment target, in one file (`TASK-452`).
- A Mach-O reader and checker in Python (`TASK-453`) used by the CI job, the packager and the content check.
- The CI job (`TASK-454`).
- Templates (`Info.plist`, README), an `.icns` writer from the brand PNG, the packager, the content check and their tests (`TASK-455` to `TASK-458`).
- User documentation: how to open the app that Apple's Gatekeeper blocks, and the M1 checklist (`TASK-459`).
- The assessment of the engine on macOS as evidence (section 7).

### 3.2 Out of scope

- The engine on macOS: no Windows archive or script is ever tried; the work is a separate epic (owner question Q-7).
- Intel Macs (`x86_64-apple-darwin`, Rust Tier 2). Universal binaries.
- Developer ID signing, notarisation, stapling, a `.dmg`, the Mac App Store (owner question Q-1).
- Any edit of `release.yml`, `release-check.yml`, `check_content.py`, `allowlist.toml` or the other existing files in `tools/release/` (owned by `senior-b`), and of any crate.
- Declaring macOS supported, anywhere.

### 3.3 File scope

New files only, plus `ci.yml` (one new job, no change to the other jobs), `docs/plans/00-roadmap.md` (rows) and `docs/plans/017-distribution-and-installer.md` (one note). The exact list is in section 8.

## 4. Decisions

| Id | Question | Decision and reason |
| --- | --- | --- |
| D-1 | Which runner image? | `macos-15`, arm64. It is a fixed label (never `macos-latest`, which now means macOS 26 and will move again). Source: `actions/runner-images` README, table of images, row "macOS 15 Arm64": architecture arm64, labels `macos-15` or `macos-15-xlarge`; image readme `images/macos/macos-15-arm64-Readme.md`: macOS 15.8.2 (24H232), kernel Darwin 24.6.0, image version `20261123.0558.1`, Xcode 16.4 default, Rust 1.100.0 preinstalled (the job still installs the pinned toolchain), Python 3.15.2. Both read on 2026-11-28 from the `main` branch of that repository. The same README says only the two newest OS versions are supported, so `macos-15` is supported until a macOS 27 image arrives; the upstream engine fork's CI already uses `macos-15` and notes that `macos-14` was retired on 2026-11-02. Re-check this decision at every release. |
| D-2 | Deployment target | **11.0**, stored in `tools/release/macos-deployment-target.txt`, the only place. Reasons: macOS 11 Big Sur is the first macOS that runs on Apple Silicon, so no arm64 binary can need less; Rust's documented minimum for `aarch64-apple-darwin` is macOS 11.0 and `rustc 1.100.1 --print deployment-target` for that target prints `MACOSX_DEPLOYMENT_TARGET=11.0` (observed 2026-11-28); winit 0.30.13 documents macOS 10.11 or higher (`src/platform/macos.rs`), which is below 11.0; Slint 1.19.1 states no minimum in the crates used here, so the effective floor is the highest of the three, 11.0. The file feeds CI (exported as `MACOSX_DEPLOYMENT_TARGET`), `Info.plist` (`LSMinimumSystemVersion`) and the content check, and CI verifies the result in the binaries with `otool -l` and with the project's reader. "Built for 11.0" is not "tested on 11.0": the only operating system versions tested are the runner's 15.x and the owner's. |
| D-3 | Archive format | A deterministic **zip** (`ps2-reforge-X.Y.Z-macos-arm64-portable.zip`), like the Windows archive, so that the same checks and the same attestation apply. Executable bits are kept through the zip's Unix mode and are checked. No `.dmg` (`hdiutil` is not deterministic and is macOS-only), no `.pkg`. |
| D-4 | Layout | One top-level folder `ps2-reforge-X.Y.Z/` holding `PS2-REFORGE.app` (bundle with `reforge-app`), the `reforge` CLI at the top, and the documents. No symbolic link anywhere (the Windows check forbids them and Apple's `ditto` and Archive Utility handle plain trees without surprises). |
| D-5 | Signing | **Ad hoc only.** On arm64 the Rust linker signs every executable ad hoc (`linker-signed`); the packager re-signs the bundle ad hoc with `codesign --force --sign - --timestamp=none` on the macOS runner (phase 2) so that the bundle has a resource seal. Ad hoc means "no identity": it gives integrity, not trust. The archive and the README say so, in these words: signed ad hoc, not notarised, Gatekeeper blocks the first start. |
| D-6 | How a user opens it | Apple's documented way, "Safely open apps on your Mac" (`support.apple.com/en-us/102445`, page dated 2026-05-27, read 2026-11-28): try to open the app, then System Settings, Privacy & Security, scroll down, "Open Anyway", confirm. The documents never tell anybody to turn Gatekeeper off, to change "Allow apps from" globally, or to run `spctl --master-disable`. Building from source on the Mac (documented in the checklist) avoids the download quarantine altogether. |
| D-7 | Bundle identity | Bundle id `io.github.alexgalhardo.ps2-reforge` (owner question Q-3: it cannot change later without losing the Mac's per-app permissions), executable `reforge-app`, name `PS2-REFORGE`, category `public.app-category.utilities`, `NSHighResolutionCapable` true, `LSMinimumSystemVersion` from D-2, version from the workspace `Cargo.toml`. |
| D-8 | Icon | `AppIcon.icns` written by the packager itself with the standard library: an `icns` container with one `ic09` chunk (512 by 512 PNG) taken from `docs/assets/brand/icon-512.png`. No `iconutil`, no new tool. A 1024 pixel source for Retina sharpness is owner question Q-4. |
| D-9 | Content check | A new `check_content_macos.py` with its own `allowlist_macos.toml`, reusing the pure functions of `check_content.py` (names, canonical form, deny rules, magic numbers, limits) by import, plus the macOS rules of section 6.3. `check_content.py` itself is not changed: its allow-list is flat and PE-only. Folding the two together is phase 2 (`TASK-461`). |
| D-10 | Engine commands on macOS | Until an engine for macOS exists, `engine prepare` on macOS fails before any download with the registered code `RF-ENGINE-001` ("Engine is not prepared", exit 20), with a message that says the toolchain is pinned for Windows only. No new code is needed. This is a crate patch for `senior-c` (`TASK-462`, section 8.1). |
| D-11 | What the CI job proves | That the code compiles, passes its tests and links into signed arm64 binaries that report their version. It cannot prove that a window opens: the runner has no display session for a user. That, and everything a person sees, is the owner's M1 session. |

## 5. Evidence: the project binaries on macOS

### 5.1 Checked from this Windows machine (2026-11-28, rustc 1.100.1)

`rustup target add aarch64-apple-darwin` was done. No Apple SDK was installed or needed: these checks compile and lint but do not link.

| Command (with `CARGO_BUILD_JOBS=4`) | Crates | Result |
| --- | --- | --- |
| `cargo check --locked --target aarch64-apple-darwin -p <crate>` | `reforge-disc`, `reforge-analysis`, `reforge-engine`, `reforge-core`, `reforge-cli`, `reforge-app` | all finish without a warning |
| `cargo clippy --locked --target aarch64-apple-darwin -p <crate> --all-targets -- -D warnings` | the same six | all pass |
| `cargo clippy --locked --workspace --all-targets --target aarch64-apple-darwin -- -D warnings` | the whole workspace (seven crates, `reforge-oracle` included) | passes, no warning |

Not possible here: linking, running any test, `codesign`, `otool`, anything that needs macOS. The Slint macOS stack (`objc2`, `objc2-app-kit`, `muda`, `arboard`, `glutin` with the OpenGL renderer of `femtovg`) type-checks for the target.

### 5.2 Things to watch, found by reading the code (not failures)

| Item | File and reason | Who can prove it |
| --- | --- | --- |
| Data directory is `~/Library/Application Support/ps2-reforge` | `crates/reforge-app/src/args.rs` (macOS branch) and `crates/reforge-cli/src/env.rs`; already implemented | the runner (unit tests), then the M1 |
| Temporary directories are under `/var/folders`, a symbolic link to `/private/var` | tests that compare a raw temporary path with a canonical one, or reject a link on the way, could fail on macOS only (`crates/reforge-core/src/layout.rs`, `confine`) | the runner |
| The default file system is case-insensitive and normalisation-insensitive (APFS) | tests that create names differing only in case or in Unicode form (`crates/reforge-core/src/scan.rs` test `odd_names_are_returned_as_plain_names` uses NFC names) | the runner |
| Crash recovery does nothing on macOS | `crates/reforge-core/src/process.rs`: `start_token` and `terminate` are Linux-only and return `None` and `false` elsewhere; documented in the file; it compiles and is safe | by design |
| Graphics: the app selects `renderer-femtovg`, which draws through OpenGL | `crates/reforge-app/Cargo.toml`; Apple deprecated OpenGL in macOS 10.14 and it still works on Apple Silicon today, but it is the first suspect if a window is blank | the M1 |
| Process groups and `/bin/kill -s TERM -- -<pgid>` in the engine supervisor | `crates/reforge-engine/src/process.rs` (Unix branch); `/bin/kill` exists on macOS | the runner (engine tests) |

## 6. Design of the delivery

### 6.1 The CI job

`ci.yml` gets a new job `macos` named `macos (arm64)` that is independent of the others (no `needs`, no matrix change, the Ubuntu and Windows jobs are untouched). `runs-on: macos-15`, `timeout-minutes: 60`, `permissions: contents: read`, the same pinned `actions/checkout` and `Swatinem/rust-cache` as the other jobs, `persist-credentials: false`. Steps, in order: print `uname -m`, `sw_vers`, `xcodebuild -version` and `rustup --version` (evidence in the log) and fail unless `uname -m` is `arm64`; read the deployment target from its file into `MACOSX_DEPLOYMENT_TARGET`; install the toolchain from `rust-toolchain.toml`; `cargo fetch --locked`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo test --workspace --locked`; `cargo build --release --locked -p reforge-cli -p reforge-app`; `target/release/reforge --version` and `reforge-app --version`; `file` on both (must say `Mach-O 64-bit executable arm64`); `codesign --verify --strict` on both and `codesign -dv` (must say `Signature=adhoc`); `otool -l` (must show `minos` equal to the file); the project's own `check_macho.py` on both (independent reader of the same facts); the new Python tests; and, last, a packaging dry run that builds the SBOM and licence file, runs `package_macos.py --adhoc-sign`, checks the archive with `check_content_macos.py`, opens the unpacked bundle with `codesign --verify --deep --strict`, and uploads nothing.

### 6.2 The packager

`tools/release/package_macos.py --version X.Y.Z --target-dir target/release --out dist/ [--sbom] [--licenses] [--commit] [--icon] [--adhoc-sign]`. It reads the version from the workspace `Cargo.toml` and refuses a different `--version`. It stages the tree in a private temporary directory, refuses any Mach-O that is not 64-bit arm64, not an executable, not built for the deployment target, or not ad-hoc signed (and refuses a binary that carries a certificate, because this epic claims nothing beyond ad hoc), builds `Info.plist` from the template with `plistlib`, writes the `.icns`, writes `README-MACOS.txt`, `MANIFEST.json` and the licence files, runs the optional ad-hoc signing through `/usr/bin/codesign` only when asked and only on macOS, writes the zip deterministically (sorted entries, fixed times from `SOURCE_DATE_EPOCH`, fixed modes 0755 for directories and executables and 0644 for the rest, fixed compression level) and runs the content check on the staged tree and on the zip. Exit codes follow `package_windows.py` (0, 1, 2).

### 6.3 The content check (`check_content_macos.py`)

Allow-list first, fail closed, nothing extracted. Rules: one top-level folder `ps2-reforge-X.Y.Z`; every entry on the allow-list of `allowlist_macos.toml`, with its kind (file or directory) and exact mode; no symbolic link, no setuid or setgid or sticky bit, no encrypted entry, no duplicate after case and Unicode folding, no Windows-reserved or path-traversal name (the functions of `check_content.py`); the Windows deny rules for game, disc, BIOS and toolchain names apply; the limits of `allowlist.toml` apply; the two executables are Mach-O 64-bit arm64 executables with the pinned minimum macOS, an ad-hoc code signature and no certificate; no other file starts with a Mach-O, ELF or PE magic number, and no nested archive magic number appears in any file; `Info.plist` parses and holds exactly the allowed keys with the allowed values (executable name, identifier, version equal to the folder, `LSMinimumSystemVersion` equal to the file, high-resolution flag, no environment overrides, no network exceptions, no document types); `AppIcon.icns` is a well-formed `icns` container; the SBOM and the manifest are valid JSON; the manifest lists every file with its SHA-256 and each hash matches. Compared with `check_content.py` it adds: modes, Mach-O facts, the plist, the icon and the manifest hashes. Anything `check_content.py` checks is checked here too.

### 6.4 The documents

`docs/release/macos.md` (what the archive is, what "ad hoc" and "not notarised" mean, Apple's supported way to open it with its source and date, how to build from source, where the data lives, how to uninstall) and `docs/release/macos-test-checklist.md` (the exact M1 session). `README-MACOS.txt` in the archive repeats the user part from a template. The wording everywhere: experimental, untested on real hardware, not notarised, ad-hoc signed.

## 7. Evidence: the engine on macOS (scope b, assessed, not implemented)

Source: the tracked files of the fork at the pinned commit `955a125` (read with `git show reforge/base:<path>` and `git grep`; nothing was built or run), and the nine archives of `docs/engine/pin-record.md`.

### 7.1 What the fork already supports

| Fact | Where in the fork |
| --- | --- |
| The upstream fork's own CI builds and tests on `macos-15` (arm64) next to Linux: it installs bash, ninja, SDL2 and ccache with Homebrew, runs `scripts/setup.sh --native-only`, builds the runtime and about ten test programs, and runs the tests that need no disc and no GPU, plus one free test program | `.github/workflows/ci.yml` (matrix lines for `macos-arm64`, steps "Tools", "Runtime and test programs", "Tests without a disc") |
| The README names an upstream macOS maintainer who "builds and tests it on an Apple Silicon Mac" and says "macOS since my changes" is not checked yet (by the fork's author) | `README.md` lines about the macOS maintainer and "Not checked yet" |
| The CMake build links Metal, QuartzCore, Foundation, CoreFoundation, IOKit and IOSurface on Apple | `CMakeLists.txt` (`if(APPLE)` blocks) |
| The window code creates a Metal view through SDL2 | `host/window.cpp` (`SDL_Metal_CreateView`, `SDL_WINDOW_METAL`) |
| The crash handler and memory statistics have Apple branches, including arm64 registers | `host/crash.cpp` (`__APPLE__` and `__aarch64__`), README note on Mach statistics |
| wgpu-native for `macos-aarch64` is pinned in the fork's own script with a SHA-256 | `scripts/fetch_wgpu.sh` (`macos-aarch64` case) |
| The compiler probe accepts Apple's clang | `scripts/cxx.sh`, `CMakeLists.txt` (message "Clang, AppleClang, llvm-mingw") |
| Vector code has non-x86 paths in the places that use `__x86_64__` or `_mm_` (about 70 hits, mostly `runtime/include/ps2/vu_ops.hpp` and `runtime/src/vif.cpp`) | not read in full: whether every one has an arm64 path is **not verified** |

### 7.2 What does not support macOS

| Fact | Where |
| --- | --- |
| The toolchain installer is a PowerShell script for Windows | `scripts/portable.ps1` (all six tools are Windows builds) |
| `setup.sh` fetches SDL2 and DXC only on MinGW or MSYS; on macOS it expects SDL2 from the system | `scripts/setup.sh`, `scripts/fetch_sdl2.sh` (mingw development package), `scripts/fetch_dxc.sh` (Windows only) |
| `port.sh` and `setup.sh` stop with an error under the bash 3.2 that macOS ships; bash 4 or newer is required | first lines of both scripts |
| This project's `prepare` knows only the `windows` toolchain table and runs the Windows scripts | `crates/reforge-engine/src/builtin_pin.toml`, `src/native.rs` (`engine_for`), `src/prepare_engine.rs` |

### 7.3 The nine pinned archives on macOS

| Archive | Verdict on macOS |
| --- | --- |
| `llvm-mingw` | Not applicable (it cross-compiles to Windows). The replacement is Apple's clang with the macOS SDK, installed by the user with the Command Line Tools or Xcode; it cannot be downloaded or pinned by this project (Apple's licence) |
| `cmake` | A macOS build is published by its vendor (universal); a pin is possible after its file name and hash are checked |
| `ninja` | A macOS build is published by its vendor; a pin is possible after the same check |
| `python` | The embeddable package is Windows-only. macOS ships a `python3` with the Command Line Tools; a pinned replacement would be a new decision |
| `mingit` | Not applicable. The need it served is bash 4 or newer, which macOS does not ship (Homebrew or a source build; GPL-3.0 source if ever redistributed) |
| `busybox` | Not applicable (the BSD tools of macOS; `fetch_lib.sh` already falls back to `shasum`) |
| `wgpu-native` | The macOS arm64 build is already pinned in the fork's script; a pin here needs its size and a vendor cross-check |
| `sdl2` | The pinned archive is the mingw development package. macOS needs SDL2 built from the vendor's source archive or installed by the user |
| `dxc` | Not applicable (Direct3D 12 only) |

### 7.4 What it would cost

A separate epic, size M to L. Work: a `[pins.toolchain.macos]` table and a `macos` stage model in the pin; a macOS preparation path that verifies pinned downloads (cmake, ninja, wgpu-native, SDL2 source) and checks the system prerequisites that cannot be pinned (Command Line Tools, a bash 4 or newer) with clear messages; fork changes on a branch (a portable shell script in place of `portable.ps1`, SDL2 fetch for macOS), new drift fixtures, new tests with a fake engine, a redistribution review row for each new component, and an owner session on the M1 with the synthetic program of `docs/engine/smoke-without-disc.md`. Open risks: the arm64 paths of the vector code (7.1, last row) and the fact that the user must install Apple's developer tools. Games would still be unproven: no game build on macOS is promised by this epic or by that one until the owner records a pass.

### 7.5 What the code does today on macOS, and the missing test

`engine_for` takes the non-Windows branch: `NativeRecompEngine::new` with a launcher that runs `/bin/bash` (`trusted_program` looks in `/usr/bin`, `/bin`, `/usr/local/bin`). `prepare_locked` then chooses the toolchain table with `std::env::consts::OS`, which is `macos`; the built-in pin has no such table, so the slice is empty, the snapshot alone is downloaded and unpacked, and the record is written with zero toolchain archives and zero tools: `engine status` reports `prepared` with `tools_ok false`. A later `build` runs `scripts/port.sh` under macOS's bash 3.2, which the script refuses, and the user sees a build failure (`RF-ENGINE-004`) instead of a clear "not available on this platform". No Windows archive or script is tried (the scripts are only attached on Windows), which is good; but the behaviour is accidental. **Missing test:** no test builds a pin that has toolchain tables only for other operating systems and checks that `prepare` refuses before downloading. The patch is in section 8.1.

## 8. Tasks

Task rules: one objective, one commit, `Refs: EPIC-024, TASK-4NN`. "Delivered" means done on this branch.

| Task | Objective | Files | Verify | State |
| --- | --- | --- | --- | --- |
| `TASK-450` | This plan, the roadmap rows, the note in EPIC-017 | `docs/plans/024-macos-support.md`, `docs/plans/00-roadmap.md`, `docs/plans/017-distribution-and-installer.md` | markdownlint | delivered |
| `TASK-451` | Assessment of the engine on macOS (section 7) | this file | review | delivered |
| `TASK-452` | The deployment target file and its one reader | `tools/release/macos-deployment-target.txt` | tests of `TASK-453` | delivered |
| `TASK-453` | Mach-O reader and `check_macho.py` (architecture, minimum version, signature kind) with tests | `tools/release/macho.py`, `tools/release/check_macho.py`, `tools/release/tests/test_macho.py` | unit tests on Python 3.12 and 3.14 | delivered |
| `TASK-454` | The `macos` job in `ci.yml` | `.github/workflows/ci.yml` | the job on the runner | delivered, runner result pending |
| `TASK-455` | Templates and the `.icns` writer | `tools/release/macos/Info.plist.template`, `tools/release/macos/README-MACOS.txt.template`, in `package_macos.py` | tests of `TASK-458` | delivered |
| `TASK-456` | `package_macos.py` | `tools/release/package_macos.py` | tests of `TASK-458` | delivered |
| `TASK-457` | `check_content_macos.py` and its allow-list | `tools/release/check_content_macos.py`, `tools/release/allowlist_macos.toml` | tests of `TASK-458` | delivered |
| `TASK-458` | Tests of the packager and the content check (determinism, every negative case) | `tools/release/tests/test_package_macos.py`, `tools/release/tests/test_check_content_macos.py` | `python -I -m unittest discover -s tools/release/tests` on 3.12 and 3.14 | delivered |
| `TASK-459` | User document and the M1 checklist | `docs/release/macos.md`, `docs/release/macos-test-checklist.md` | markdownlint | delivered |
| `TASK-460` | Phase 2: macOS job in `release.yml` (build on `macos-15`, `package_macos.py --adhoc-sign`, content check, checksums, attestation of the new subject, draft assets) | `.github/workflows/release.yml` | `check_workflows.py`; a rehearsal tag | waits for `senior-b` |
| `TASK-461` | Phase 2: `release-check.yml` runs the macOS packaging on a macOS runner; `check_content.py`, `notes.py`, `verify_draft.py`, `write_checksums.py` learn the second archive; the two content checks are folded together or called side by side | `tools/release/*`, `.github/workflows/release-check.yml` | the existing suite plus new cases | waits for `senior-b` |
| `TASK-462` | Phase 2, crate patch: `prepare` refuses a pin without a toolchain table for the host operating system, before any download, with `RF-ENGINE-001`; the test of section 7.5 | `crates/reforge-engine/src/prepare_engine.rs`, a new test file | `cargo test -p reforge-engine` | `senior-c` |
| `TASK-463` | Phase 2: fixes for whatever the runner shows in the crates (section 10.2 lists the likely ones) | the crates named by the failures | the `macos` job green | `senior-c`, `senior-d` |
| `TASK-464` | Phase 2: the launcher on macOS as a Finder app (no console, data directory from `HOME`, quit behaviour, window icon) | `crates/reforge-app` | the M1 session | `senior-d` |
| `TASK-465` | Phase 2: README, website and release notes say "experimental, untested on real hardware", never "supported"; after the owner's pass, the wording changes by an owner decision | `README.md`, `site/`, `tools/release/notes.py` | `check_statements.py` and review | after `TASK-466` |
| `TASK-466` | MANUAL (owner): the M1 session of `docs/release/macos-test-checklist.md` | none | the checklist | owner |
| `TASK-467` | BLOCKED (owner decision Q-1): Developer ID signing and notarisation | `release.yml`, secrets | `spctl --assess`, `stapler validate` | blocked |
| `TASK-468` | Reserved: Intel Macs (Q-2) | none | none | reserved |
| `TASK-469` | Reserved: the engine on macOS as its own epic (Q-7) | none | none | reserved |

### 8.1 The patch for `TASK-462` (for `senior-c`; not applied here)

In `crates/reforge-engine/src/prepare_engine.rs`, in `prepare_locked`, right after `let toolchain` is computed and before the first `obtain`:

```rust
if self.scripts.is_none() && toolchain.is_empty() && !self.pin.toolchain.is_empty() {
    return Err(EngineError::NotPrepared(format!(
        "the engine toolchain is pinned for other operating systems only, not for {os}; \
         the engine can be prepared on Windows x86-64 only"
    )));
}
```

`NotPrepared` maps to the registered `RF-ENGINE-001` (exit 20). A pin with no toolchain tables at all keeps working, and every fake-engine test keeps its host-operating-system table. Test (new file `tests/prepare_platform.rs`, using the `script_world`-style helpers or a minimal pin): a pin whose only table is for an operating system other than the host makes `prepare` return `RF-ENGINE-001`, the source is never asked for any file (use a counting source), and the engine directory does not exist afterwards. The same test run on Windows uses `linux` as the foreign table.

## 9. Phase 2 (after the other agents' work lands)

1. `release.yml` (`senior-b`): a `build-macos` job on `macos-15` with `contents: read`, no cache, `MACOSX_DEPLOYMENT_TARGET` from the file, `cargo build --release --locked`, `check_version.py --tag --bin target/release/reforge --app target/release/reforge-app`, the statement and notice checks, `gen_sbom.py`, `gen_licenses.py`, `package_macos.py --adhoc-sign`, `check_content_macos.py`, `write_checksums.py`, then upload of the archive as an artefact; `attest` and `publish` extended to the second subject and to the draft asset list; `check_workflows.py` rules extended if they name the Windows archive.
2. `release-check.yml` (`senior-b`): the same packaging dry run on a macOS runner on pull requests that touch `tools/release/**`.
3. `check_content.py` and `allowlist.toml` (`senior-b`): either call `check_content_macos.py` for an archive named `*-macos-*`, or add a `[macos]` section and the Mach-O and plist rules into the one tool. Recommendation: call side by side first, fold later.
4. `notes.py`, `verify_draft.py`: list the macOS archive with the words "experimental, untested on real hardware, ad-hoc signed, not notarised".
5. Crates: `TASK-462` to `TASK-464`.
6. The version of the app bundle must keep following the workspace version; `check_version.py` should also read `Info.plist` from the archive (a new option).

## 10. Test strategy, risks and what only a real machine proves

### 10.1 Test strategy

Python tests run on any platform with the standard library only: the Mach-O reader against synthetic headers (valid arm64, wrong CPU, fat binary, wrong minimum, no signature, a signature with a certificate), the packager (determinism by building twice, the exact entry list, modes, the plist, the icon, the manifest hashes, refusal of each bad input), and the content check (one negative test for every rule of section 6.3). The existing suite must stay green. Rust is not changed.

### 10.2 What fails first on a runner (to read in the first results)

The temporary-directory link (`/var` to `/private/var`), case-insensitive file names in tests, the OpenGL context of the Slint tests if any opens a window, and `kill` usage in the engine supervisor tests. Each is a crate fix routed by the orchestrator.

### 10.3 What only the runner proves, and what only the M1 proves

| Only the runner | Only the M1 |
| --- | --- |
| The workspace compiles, links and its tests pass on macOS 15 arm64 | The window opens, draws and responds; the theme, keyboard shortcuts and scaling look right |
| The linker's ad-hoc signature, `codesign --verify`, `minos`, `file` output, the dry-run bundle | The first start with Gatekeeper, "Open Anyway", the exact words macOS shows |
| `--version` of both binaries | `reforge doctor` and a library with the owner's own disc image; the data directory; uninstall |

### 10.4 Risks

| Risk | Mitigation |
| --- | --- |
| `macos-15` is retired when macOS 27 arrives | The README of the images announces it; re-check at each release (D-1) |
| `codesign -dv` wording differs from what the job greps for | The job also runs the project's reader; the first run shows the real text and the pattern is fixed |
| The femtovg (OpenGL) renderer shows nothing on a Mac | M1 session; switching the renderer is a `Cargo.toml` change and an owner question |
| Someone reads "ad hoc" as "safe" | Every document says "not notarised, Gatekeeper blocks the first start" and "experimental, untested on real hardware" |
| The 11.0 floor is wrong for a dependency | `otool` shows the binary's floor; a dependency that needs more raises the file and the plist together |

## 11. Security

The archive never contains game data, BIOS, keys, credentials or the engine. No secret is used: ad-hoc signing needs no identity. The job and the packager read only repository files and the build directory. Documents never advise disabling Gatekeeper. A downloaded archive is checked by SHA-256 against the release's `SHA256SUMS` before it is opened (checklist step 2). Provenance attestation (phase 2) is not a signature and is not described as one.

## 12. Acceptance criteria (delivery 1)

| Id | Criterion | Command | Expected |
| --- | --- | --- | --- |
| AC-1 | Documents lint | `bunx markdownlint-cli2@0.24.2 --config .markdownlint.jsonc <changed files>` | 0 issues |
| AC-2 | New Python tests pass on 3.12 and 3.14 | `py -3.12 -I -m unittest discover -s tools/release/tests` and the same with 3.14 | pass |
| AC-3 | Existing release tools unchanged and green | same command, the existing modules | pass; `git diff` shows only new files in `tools/release/` |
| AC-4 | Tree check | `python -I tools/release/check_content.py . --kind tree` | pass |
| AC-5 | Formatting | `cargo fmt --all --check` | pass |
| AC-6 | No crate or manifest change | `git diff --exit-code ad5dc25 HEAD -- crates Cargo.toml Cargo.lock deny.toml` | exit 0 |
| AC-7 | The workflow keeps the other jobs | `git diff ad5dc25 HEAD -- .github/workflows/ci.yml` | additions only, in one new job |
| AC-8 | The macOS job | the first run on the runner | green, or a precise failure to fix |
| AC-9 | M1 session | `TASK-466` | the owner's pass or fail record |

## 13. Stop conditions

Stop and report when: a new dependency or a `Cargo.toml` change seems necessary; an Apple SDK would have to be installed; a claim of support, notarisation or signing by identity would be needed to make something pass; a crate or an existing release tool must change (route it); a test would have to be disabled or weakened; a secret or credential would be needed.

## 14. Rollback

The branch is discarded before integration, or the commits are reverted in reverse order. The new CI job is one block in `ci.yml`; removing it restores the previous workflow. All other deliverables are new files.

## Owner questions

| Id | Question | Recommendation |
| --- | --- | --- |
| Q-1 | Join the Apple Developer Program (paid, yearly) for Developer ID signing and notarisation? | Not yet. Ship ad hoc and "experimental" for `v0.6.0`, let the M1 session decide whether macOS is worth a public build, then join and notarise (hardened runtime, `notarytool`, stapling) in one piece of work (`TASK-467`) with the credentials kept as repository secrets in a dedicated job. |
| Q-2 | Support Intel Macs (`x86_64-apple-darwin`, a universal binary)? | No. The owner's machine is an M1, Rust lists Intel as Tier 2, and a universal build doubles the runner time and the checks. Revisit on demand. |
| Q-3 | Approve the bundle identifier `io.github.alexgalhardo.ps2-reforge`? | Yes, before the first archive is published: it cannot change later without macOS treating the app as a new one. |
| Q-4 | Supply a 1024 by 1024 pixel icon source for a sharp Retina icon? | Optional, later. The 512 pixel icon works today. |
| Q-5 | Archive format: zip now, `.dmg` later with notarisation? | Yes. |
| Q-6 | Floor of macOS 11.0? | Yes. Raise it only if a dependency or the M1 session demands it. |
| Q-7 | Start the engine-on-macOS epic (section 7)? | Not before the launcher passes on the M1 and the Windows engine path has had its real-disc smoke check. Then start with the refusal (`TASK-462`), the synthetic smoke check on the M1 and a written decision on bash 4 and the Command Line Tools. |
