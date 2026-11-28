---
title: Command line
description: Every command of the reforge program, its common flags, output modes and exit codes.
updated: 2026-11-28
---

The program is called `reforge`. Every command prints plain text by default and a stable JSON document with `--json`.

## Common flags

| Flag | Meaning |
| --- | --- |
| `--json` | Machine-readable output |
| `--data-dir <path>` | Use another data directory (also `REFORGE_DATA_DIR`) |
| `--offline` | Forbid all network use (also `REFORGE_OFFLINE`) |
| `--verbose` | Show log lines and stage details |
| `--quiet` | Print only results and errors |
| `--yes` | Confirm a destructive action without a prompt |
| `--help`, `--version` | Show help or the version |

`--verbose` with `--quiet` is an error. Set `NO_COLOR` to turn colour off.

## Commands

| Command | What it does |
| --- | --- |
| `reforge identify <image>` | Reads a disc image and prints serial, region, version and boot file. Changes nothing |
| `reforge analyze <image or serial>` | Analyses the main executable and stores a metadata report |
| `reforge library add <path>...` | Adds images, or the images found in folders |
| `reforge library list` | Lists games with state, level and region |
| `reforge library show <serial>` | Shows one game in detail |
| `reforge library remove <serial>` | Removes the entry and derived data; add `--everything --yes` to remove saves and settings too |
| `reforge library scan` | Adds the images found in your configured folders |
| `reforge engine status` | Shows whether the engine is prepared |
| `reforge engine prepare` | Downloads and verifies the engine and its tools |
| `reforge engine verify` | Checks the prepared files again |
| `reforge build <serial>` | Rebuilds the game as a native program |
| `reforge run <serial>` | Starts the rebuilt game |
| `reforge report <serial>` | Writes the compatibility report |
| `reforge saves list <serial>` | Lists the save files and backups of a game |
| `reforge saves backup <serial>` | Makes a backup of the saves |
| `reforge saves export <serial> <name> <file>` | Copies a save file out; add `--overwrite` to replace an existing file |
| `reforge saves import <serial> <file>` | Adds a save file |
| `reforge saves restore <serial> <backup> --yes` | Restores a backup; the current files are backed up first |
| `reforge saves delete <serial> <name or backup> --yes` | Deletes a save file or a backup; a save file is backed up first |
| `reforge config get`, `set`, `unset`, `list` | Reads and changes settings, globally or per game with `--game <serial>` |
| `reforge doctor` | Checks the environment |

## Exit codes

A script can rely on these codes.

| Code | Meaning |
| --- | --- |
| 0 | Success |
| 1 | Another failure (for example an unknown game) |
| 2 | Wrong usage (bad arguments, unknown setting) |
| 10 | The image is invalid or unreadable |
| 11 | The image format is not supported |
| 12 | The image is not a PlayStation 2 disc |
| 20 | The engine is not prepared, or failed verification |
| 21 | The build failed |
| 22 | The game could not be started |
| 30 | A file or disk error |
| 40 | Cancelled |
| 50 | The network was needed but is disabled |

## Example

```text
$ reforge library list
GAME ID     TITLE       STATE      LEVEL  REGION
SCUS-97481  SCUS-97481  built      C3     NTSC-U
```

Serials and values are examples only.

## Next step

Read [Compatibility levels](../compatibility/) to understand the LEVEL column.
