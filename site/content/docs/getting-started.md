---
title: Getting started
description: The path from a disc image you own to a rebuilt program, step by step, with the commands to use.
updated: 2026-11-29
---

This page shows the full flow with the command line. You need a disc image of a game you own and a copy of the program ([Install](../install/) explains how to get one today).

> **Not playable yet.** The commands below exist, but no game has reached gameplay through the project so far. Use this page to learn the flow, not to expect a finished game.

## Before you start

- A disc image you made yourself from a disc you own (an ISO or a CHD file).
- About the size of the disc image in free space for the data directory.
- A terminal. The program is called `reforgeon`.

## Step 1: identify the disc

```bash
reforgeon identify path/to/game.iso
```

The command prints the serial, region, version and boot file. It only reads the image. It does not add the game to your library.

## Step 2: add the game to the library

```bash
reforgeon library add path/to/game.iso
reforgeon library list
```

The library keeps a record of the game and where its image is. Your image is never changed or moved.

## Step 3: analyse the executable

```bash
reforgeon analyze SCUS-97481
```

Use the game's serial as printed by `library list`. The result is a metadata file stored in your data directory. It never holds instructions or game content.

## Step 4: prepare the engine

```bash
reforgeon engine prepare
reforgeon engine status
```

You do not need to choose an engine: the program already knows which one to use. Preparing it works on Windows x64 for now; expect about 2 GB on disk and several minutes. The engine and its tools are downloaded once, checked against pinned checksums, and kept in your data directory. This is the only step that needs the network. Add `--offline` to any command to forbid network use.

## Step 5: build and run

```bash
reforgeon build SCUS-97481
reforgeon run SCUS-97481
```

A build can take several minutes. If it fails, the command prints the stage that failed and where the log is.

## Step 6: write a report

```bash
reforgeon report SCUS-97481
```

The report records the compatibility level reached and the evidence for it. Read [Compatibility levels](../compatibility/) to learn what each level means.

## Updating from version 0.6.0 or older

> **Make a backup first.** The move of the data folder has automated tests, but it has not been tested with a real user's data yet. Before you start version 0.7.0 for the first time, close every game and every version of the program. Then copy the whole data folder to another place.

### What changes

- **The programs have new names.** `reforge` is now `reforgeon`, and `reforge-app` is now `reforgeon-app`. The old names no longer work, so update your shortcuts and scripts.
- **The data folder has a new name.** The first start renames the default folder. It does not copy it or delete your data. It updates stored paths that point into the folder.

| System | Old folder | New folder |
| --- | --- | --- |
| Windows | `%LOCALAPPDATA%\ps2-reforge` | `%LOCALAPPDATA%\reforgeon` |
| Linux | `$XDG_DATA_HOME/ps2-reforge` (usually `~/.local/share/ps2-reforge`) | `$XDG_DATA_HOME/reforgeon` |
| macOS | `~/Library/Application Support/ps2-reforge` | `~/Library/Application Support/reforgeon` |

- A folder that you chose yourself (with `--data-dir` or an environment variable) is not renamed.
- **If the folder cannot be renamed safely, the program keeps using the old one and tells you why.** This happens, for example, when something in the engine folder is a link or cannot be read. If both folders exist, the program uses the new one and leaves the old one alone.
- **Environment variables now start with `REFORGEON_`.** Version 0.7.0 still reads the old `REFORGE_` names, with a warning. From version 0.8.0 on, the old names are not read: if `REFORGE_DATA_DIR` or `REFORGE_OFFLINE` is set, the program stops with an error before it opens any folder, and asks you to remove it and use the new name. `REFORGE_LOG` and `REFORGE_REDUCED_MOTION` are then ignored.

### Prepare the engine again

Run `reforgeon engine prepare` once after the update. The launcher has no button for this yet. Games that you built before may have to be built again.

You do not have to set `engine.commit` any more. If you set it before, the program keeps your choice. To use the engine that comes with each version, run `reforgeon config unset engine.commit`.

### If the program cannot read its files

If the library list is damaged and a file needed to repair it cannot be read, the program stops with an `RF-IO` error and keeps the list. If the settings cannot be read, no save backup is deleted to stay within the backup limit.

### Going back to version 0.6.0

Do not start version 0.6.0 before you rename the folder back: it would create a new, empty `ps2-reforge` folder.

1. Close every game and every version of the program.
2. Check that there is no `ps2-reforge` folder next to `reforgeon`. If there is one, stop: do not replace or merge it.
3. Rename the `reforgeon` folder to `ps2-reforge`. What the new version saved stays in it.
4. If a disc image or a library folder was inside the data folder, its stored path still has the new name. Add it again with the old version.
5. Prepare the engine again with the old version. Games that you built with version 0.7.0 may have to be built again.

Going back has not been tested with a real user's data either, so keep your backup.

## Next step

Read the [command line reference](../cli/) for every command and flag.
