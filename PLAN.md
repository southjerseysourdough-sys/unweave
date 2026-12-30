# Plan

Unweave separates a song into stems on your own computer. This is the plan it was
built from. What changed along the way is at the end.

## Machine

Windows 11 Pro x64, i7-14700F, RTX 4070 Ti SUPER, 32 GB RAM. Rust 1.94.1, Node 24, ffmpeg (tests and the demo only).

## Shape

| Part | What it is | Starts from |
| --- | --- | --- |
| `crates/unweave-core` | Decode, separate, export, models, player. No Tauri. | Prisjam's `audio-io`, `infer`, `separate`, `playback` |
| `crates/unweave-cli` | `unweave song.mp3 --stems 6 --out folder` | Prisjam's CLI, as a guide |
| `src-tauri` | Commands, jobs, the work folder, drag out | Unreel's `src-tauri` |
| `src` | The interface | Unreel's shell, Prisjam's lanes, React Bits Threads |

## Decisions

1. **The model always makes six stems.** Two and four are sums of those six, so changing the count is instant.
2. **Separation streams.** The model works in 7.8 second chunks. Each stretch is written to disk as soon as it is
   final, so memory doesn't grow with the song and the lanes fill in with real progress.
3. **Quick Listen** runs the same model on about 20 seconds around the playhead first, with the whole song's
   levels, then the full song. Moving the playhead asks for a new one.
4. **A failed GPU doesn't restart the song.** The chunk that failed runs again on the CPU, and the app says so.
5. **Stems keep the song's own sample rate and length.** Resampling uses even FFT sizes, so its delay is a whole
   number of samples and nothing slips by half a sample.
6. **Exact Sum** makes Other the original minus the rest. In whole-number formats the other stems are rounded first,
   so the total is exact, not just close.
7. **Clipping is never hidden.** If a stem passes full scale, a 16 or 24-bit export stops and asks.
8. **Dragged files live in the export folder**, because a DAW keeps pointing at the file you dropped.
9. **One audio clock**, the Rust player. The page draws and never plays.

## Order

Core, CLI and tests, then the app's back end, the interface, failure and memory tests, benchmarks, screenshots, docs, installer.

## What changed along the way

- **Red metal** instead of deep ink and linen, because the owner asked for it. The thread for vocals moved from coral to orange so it stands out.
- **The lanes draw themselves** on Prisjam's small canvas. wavesurfer.js draws only the overview, because it wants a finished file and the lanes fill in live.
- **The threads use WebGL2 directly.** React Bits' version draws in two passes through a library. One pass and no library was simpler to stop and clean up.
- **DirectML's graph fusion is off.** It turned this model's stems into noise without an error. [Details](COMPONENTS.md#a-directml-bug-worth-knowing-about).
- **The player converts stems in small blocks.** Loading six at once took 4.7 GB at the end of a 10 minute song. It's 2.3 GB now.
- **The model's license is less clear than it looked.** Its author has said the weights aren't covered by MIT, so the app, the README and
  [MODEL_LICENSES.md](MODEL_LICENSES.md) say so.
- **The name `unweave` is taken on crates.io**, by an unrelated text tool. `unweave-core` and `unweave-cli` were free.
- The public repository was added at the owner's request. Releases, crates and model files still wait for a yes.
