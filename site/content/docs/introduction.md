---
title: Introduction
description: What PS2-REFORGE is, what it is not, and where the project stands today.
updated: 2026-11-28
---

PS2-REFORGE turns a PlayStation 2 disc image that you own into a native program that runs on your own PC. It does this by static recompilation: the game's machine code is translated ahead of time, instead of being emulated while you play.

> **Status.** The project is experimental. The launcher and the command line can identify a disc, analyse its main executable and drive the build steps. The engine can be prepared on Windows, but **no game is playable yet**. Everything on this site that is not yet built is marked as planned.

## What it does

- Reads a disc image you provide and identifies the game from the disc itself.
- Analyses the main executable and records metadata only (counts, sizes, names).
- Rebuilds the game as a program for your PC through an external engine.
- Keeps a library of your games with settings, saves and compatibility reports (partly planned).

## What it is not

- It is not a game store and it does not download games.
- It does not include, and will never include, disc images, BIOS files, firmware, keys or game assets.
- It is not an emulator. A run that falls back to an emulator is not counted as a successful recompilation.
- It is not affiliated with Sony Interactive Entertainment or any game publisher. See [Legal](../legal/).

## How it works

1. **Identify.** The disc image is read and the game serial, region and boot file are shown.
2. **Analyse.** The main executable is examined and a metadata report is written.
3. **Rebuild.** The engine translates the game into native code for your machine.
4. **Run.** You start the rebuilt program like any other application.

Each step maps to a command. The [command line page](../cli/) lists them.

## Next step

Read [Getting started](../getting-started/) to see the whole flow on one page.
