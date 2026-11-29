# Runner options

How the pinned runner (`ps2run`) accepts the graphics back end, full screen and the internal scale. Read from the engine source at the pinned commit `955a125621343c5dfbb08d3e9724fea4d6bfb299` (`docs/engine/pin-record.md`); nothing was copied. Line numbers are those of that commit.

| Option | Mechanism | Accepted values | Default | A bad value | Source |
| --- | --- | --- | --- | --- | --- |
| Back end | Environment variable `PS2_GPU_BACKEND`. No command-line flag and no settings-file line | `vulkan`, `dx12`, `d3d12` (any letter case). Nothing else: there is no `metal`, no `auto` | Unset: Direct3D 12 first, then Vulkan if it cannot start (Windows; Vulkan first when `PS2_GPU_HW=1`); the best API elsewhere | Printed (`[gpu] PS2_GPU_BACKEND=... is not vulkan, dx12 or d3d12: ignored`) and ignored; the default order is used | `runtime/src/gs/gpu/gpu.cpp:4774-4782`, `4822-4823` |
| Back end (second way) | A line `PS2_GPU_BACKEND=<value>` in `switches.txt` in the game's folder, applied only when the variable is not already set | as above | none | as above; unknown names are listed as ignored in the log head | `host/main.cpp:600-637` |
| Full screen | Command-line flag `--fullscreen` (a runner built with `PS2_WINDOW`; `--window` has the same condition). It also means `--window`, so it replaces `--window`; giving both is harmless. In a window, F11 toggles it | flag present or absent | absent (a window) | not applicable | `host/main.cpp:752`, `847`, `946`; `host/window.cpp:1877`, `1209` |
| Internal scale | Environment variable `PS2_SCALE`; when unset, the `scale` line of `keys.ini` (in the memory card's folder); else 1 | whole numbers 1 to 4 | 1 | A number outside 1 to 4 is clamped (the window code clamps as signed, `gpu.cpp` as unsigned: from reading, a negative number ends as 4 there); text that is not a number counts as 0 and so becomes 1; a bad `keys.ini` line is reported and ignored. No error | `host/window.cpp:1857-1869`; `runtime/src/gs/gpu/gpu.cpp:4847`; `host/keymap.cpp:280-283` |

Notes:

- The launcher's process starts the runner with a cleared environment and a short list of allowed variables; `PS2_SCALE` and `PS2_GPU_BACKEND` are on it. The launcher sets `PS2_GPU_BACKEND` only from its typed back end (`dx12` or `vulkan`); the automatic choice sets nothing, and a value in the user's own environment is removed. `dx12` and `vulkan` are the two values that the runner reads (`runtime/src/gs/gpu/gpu.cpp:4777-4780` at the pin: read from source). The launcher's process checks that value again before the start and refuses any other. That the variable reaches a child process, and only for a run, was tested with a fake runner. That a real runner starts with either back end was never observed. A `switches.txt` that you write in the saves folder can still name a back end when the choice is automatic (`host/main.cpp:632-635`: it applies only when the variable is not set).
- A back end the runner does not know (`metal`) is not an error in the runner; the launcher must refuse it before the start.
- The log line `[gpu] NVIDIA ... on Direct3D 12` names the API actually used, and `(asked for by PS2_GPU_BACKEND)` appears only when a value was accepted.

## Method

Read only: the source files named in the table were read at the pinned commit. Nothing was run for this record. The scale limit is 1 to 4 in the runner, while the launcher's `run.scale` setting allows up to 8; a value above 4 therefore runs as 4 without any message. Deciding what to do about that belongs to the settings code of `reforgeon-core`.
