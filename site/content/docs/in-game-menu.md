---
title: In-game menu
description: The planned F1 menu for changing graphics, audio and controls while a rebuilt game runs.
updated: 2026-11-28
---

> **Planned.** The F1 menu does not open in games yet, and no screenshot exists. Only the part inside REFORGEON is ready: it stores the menu's settings, and the launcher and `reforgeon config list` show them as not applied yet. The part inside the game does not exist. The image section below is a placeholder.

While a rebuilt game runs, you will be able to press F1 (or hold Select and Start on a gamepad) to open a menu over the game.

## Sections

| Section | What you can change |
| --- | --- |
| Performance | An FPS counter and frame-time graph, a frame cap, vsync, frame pacing |
| Graphics | Window mode, resolution, internal resolution scale, aspect ratio, upscaling filter |
| Audio | Volumes, mute when the window loses focus, latency, output device |
| Controls | Active device, key remapping, the key and gamepad chord that open the menu, vibration |
| System | Resume, restart, quit to the launcher |

## How it behaves

- Opening the menu pauses the game when the engine allows it, and the menu says so. If the game cannot pause, the menu says "Not paused".
- While the menu is open it takes all keyboard, mouse and gamepad input.
- Escape, B or F1 close the innermost layer first, then the menu.
- A setting that needs a reload says so and asks once.
- Options the engine cannot support are shown as unavailable with the reason, never hidden.
- Changes you make are saved as settings for that game.

## Honest limits

Spatial upscaling and resolution scaling are realistic. Technologies that need motion vectors and depth from the game, such as DLSS or FSR 2 and 3, are not possible on a PlayStation 2 renderer. A minimum frame rate cannot be forced; the menu offers a dynamic resolution target and a warning instead.

## Image placeholder

*Placeholder: a screenshot of the F1 menu will be added here when the feature exists.*

## Next step

Read the [FAQ](../faq/).
