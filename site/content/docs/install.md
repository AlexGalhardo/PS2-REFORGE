---
title: Install
description: How to get the program today, what you need, and what is planned for installers.
updated: 2026-11-28
---

There is no release yet. For now the program is built from source.

## What is planned

An installer with the program, the engine setup and automatic checks is planned. Until it exists, there is nothing to download from this site, and no download link will appear here before a real release does.

## Build from source

You need [rustup](https://rustup.rs/) and Git. The pinned toolchain is installed on first use.

```bash
git clone https://github.com/AlexGalhardo/PS2-REFORGE.git
cd PS2-REFORGE
cargo build --release -p reforge-cli
```

The program is `target/release/reforge` (`reforge.exe` on Windows). Check that it works:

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
