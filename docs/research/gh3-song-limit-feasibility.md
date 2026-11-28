# Song-limit feasibility record for the rhythm-title extension

Status: `not assessed`

Record for `EPIC-020` `TASK-425` and `FR-GH-010`, written on 2026-11-28. This document is a gate, not a result. It states what an assessment would need and under which rule a change could merge. It contains no measurement, no listing, no byte value and no description of how the game holds its song list.

## 1. Scope

The title is Guitar Hero III: Legends of Rock (`SLUS-21672`, named only descriptively; Guitar Hero is a third-party mark). Community tooling reports a limit on how many songs the game's own song list can hold. This record covers one question: could a recompiled build raise or remove that limit safely, and what evidence would show it.

No code path that removes or raises the limit exists in this repository, and none is in scope of `EPIC-020` (decision D-17). The extension's library cap of 2,000 songs is a cap of the extension's own list, unrelated to the game's limit.

## 2. Current state

| Field | Value |
| --- | --- |
| Status | `not assessed` |
| Evidence class | none |
| Assessed by | nobody |
| Owner sign-off | none |
| Code path in the repository | none |

## 3. What an assessment needs

An assessment can start only after the title reaches the level the gate requires (C6 or higher, `FR-GH-003`), because nothing can be observed on a title that does not run.

1. A behaviour description of how the song list is held, written from permitted sources only: the owner's own observations under ADR-0004 (metadata and behaviour, no listing, no dump, no byte pattern), or a public specification whose licence permits use. The description says what the limit is, where it applies (a count, a memory size, a table), and what happens at the limit, in words and numbers, not in game bytes.
2. A statement of every other place that depends on the song count (progress storage, unlock tables, menus), as behaviour.
3. A proposed change expressed as behaviour, for example "the list accepts N entries", not as a patch.
4. A save-compatibility test plan, section 4.
5. A licence review of every source used; copyleft toolkits and the matching decompilation of this title are not consulted (ADR-0001).

## 4. The save-compatibility test to run

The test is run by the owner on the owner's own machine, with the owner's own saves and content, and records aggregates only.

1. With the unchanged build, create saves that cover progress in songs of the original list (aggregate: how many saves, yes or no for each check below).
2. With the changed build, load each of those saves and check that the progress is intact and that the original songs are listed and playable (yes or no).
3. With the changed build, save again, then load the new saves in the unchanged build (yes or no, and what happens).
4. With the changed build, add songs beyond the original limit through the extension, save, reload, and check that the progress of the added songs and of the original songs persists (yes or no).
5. Record the engine reference, the date and the environment. A result that was not run is stated as not run.

A change that breaks loading a save made before the change is not safe, whatever else it achieves.

## 5. Merge rule

No change that removes or raises the song limit merges until all of these hold:

- this record reads `Status: assessed-safe`;
- the record names the evidence class (a local result, with engine reference, date and environment, or a stronger class) and the aggregates of section 4;
- the maintainer's sign-off is recorded in this document;
- the change description cites this record.

`assessed-unsafe` and `not assessed` both block the change. The merge rule has no override flag and no exception for experiments.

## 6. Evidence classes

| Class | Meaning |
| --- | --- |
| `none` | Nothing recorded |
| `description` | A behaviour description from permitted sources, not tested on a running title |
| `local result` | A section 4 run by the owner, with engine reference, date and environment |
| `reproduced` | A `local result` repeated on a second environment or by a second person |

`assessed-safe` needs at least `local result`.

## 7. What this record does not claim

It does not claim that the limit can be removed, that saves would survive, that the title runs, or that any song loads. Reaching a menu is not a playability claim.
