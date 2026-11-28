---
title: Install
description: How to get the program today, as a portable Windows archive or built from source.
updated: 2026-11-28
---

You can use the portable Windows archive or build from source. **No game is playable yet.**

## Portable archive (Windows x64)

1. Open the [releases page](https://github.com/AlexGalhardo/reforgeon/releases) and download the `windows-x64-portable.zip` file of the newest release that has one, together with its `SHA256SUMS`.
2. Compare the checksum. In PowerShell: `Get-FileHash <file>.zip -Algorithm SHA256`.
3. Extract the archive to a new folder. It holds `reforge-app.exe` (the launcher), `reforge.exe` (the command line) and the licence texts.

The files are **not signed**, so Windows may show a SmartScreen warning. The archive has not been tested on a clean Windows profile yet. No game, BIOS or engine is inside it: the engine is a separate, verified download that you start ([Getting started](../getting-started/), step 4).

An installer is planned, but it is not available to download. So far it has been built and tested only by the project's automated checks.

## Build from source

You need [rustup](https://rustup.rs/) and Git. The pinned toolchain is installed on first use.

```bash
git clone https://github.com/AlexGalhardo/reforgeon.git
cd reforgeon
cargo build --release -p reforge-cli
cargo build --release -p reforge-app
```

The first command builds the command line, `target/release/reforge`. The second builds the launcher, `target/release/reforge-app` (on Windows both end in `.exe`). Check that the command line works:

```bash
target/release/reforge --version
target/release/reforge doctor
```

`doctor` checks your data directory and reports problems with a clear message.

## Where your data lives

The data directory holds your library, builds, reports and logs. The default depends on your system:

| System | Default data directory |
| --- | --- |
| Windows | `%LOCALAPPDATA%\ps2-reforge` |
| Linux | `$XDG_DATA_HOME/ps2-reforge` |
| macOS | `~/Library/Application Support/ps2-reforge` |

Change it with `--data-dir <path>` or the `REFORGE_DATA_DIR` environment variable. To remove everything the program stored, delete that folder. Your disc images are never inside it.

## Platforms

No platform is declared supported yet. A platform is supported only when a real test on it has passed.

## Next step

Follow [Getting started](../getting-started/).
