---
title: Getting started
description: The path from a disc image you own to a rebuilt program, step by step, with the commands to use.
updated: 2026-11-28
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
reforgeon config set engine.commit 955a125621343c5dfbb08d3e9724fea4d6bfb299
reforgeon engine prepare
reforgeon engine status
```

The first command selects the pinned engine and is needed only once. Preparing the engine works on Windows x64 for now; expect about 2 GB on disk and several minutes. The engine and its tools are downloaded once, checked against pinned checksums, and kept in your data directory. This is the only step that needs the network. Add `--offline` to any command to forbid network use.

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

## Next step

Read the [command line reference](../cli/) for every command and flag.
