# Components

What came from somewhere else, where it is, its license, and what we changed.
Full license texts are in [`licenses/`](licenses).

## The engine

From [Prisjam](https://github.com/beyond009/prisjam), commit
[`997636c`](https://github.com/beyond009/prisjam/tree/997636c181d699d01eea80e8e711b037633be4a6),
MIT OR Apache-2.0. Its crates are marked `publish = false`, so the parts we need are modules of `unweave-core`.

| Ours | Theirs | What changed |
| --- | --- | --- |
| `audio.rs`, `wav.rs` | `crates/audio-io` | Plain errors for damaged, empty and unsupported files. Reads headers alone, for the list. Resamples with even FFT sizes so nothing slips by half a sample. |
| `device.rs` | `crates/infer` | Kept the pinned `ort` version and `api-21`. Turned ONNX Runtime's telemetry off, and DirectML's graph fusion off ([why](#a-directml-bug-worth-knowing-about)). |
| `demucs.rs`, `stft.rs` | `crates/separate` | Streams: each stretch is handed over once it's final, so memory doesn't grow with the song. Can separate just a window. A chunk that fails on the GPU runs again on the CPU, and so does one whose stems don't add up to anything like the song. |
| `models.rs` | `crates/separate`, model store | Downloads resume and an imported file is checked too. |
| `player/` | `crates/playback` | Packs stems straight from disk, plays the original where stems aren't ready, and can swap stems while it plays. Left out: count-in and click. |
| `stretch.rs` | `crates/playback` | The same stretcher with a smaller C++ wrapper of our own, and it can also write a file. |
| `music.rs` | `crates/analyze`, `key.rs` | The key finder, which can now say it doesn't know. Tempo and beats are our own, from the stems, with no model. |
| `midi/notes.rs`, `midi/file.rs` | `crates/analyze`, `notes.rs` | Joins ringing notes and splits repeated ones. Left out: pitch bends and guitar tab steps. |
| `src/app/Wave.tsx`, `src/app/Lanes.tsx` | `app/src/Lanes.tsx` | Waveform bars, ruler dragging, wheel zoom and playhead. Rewritten for our stores and layout. |
| `src/lib/view.ts` | `app/src/view.ts` | Unchanged, but for a color helper that's left out. |
| `src/lib/player.ts` | `app/src/useTransport.ts` | The polling and gliding playhead, as a store. |

Not brought over: tabs, chords, notation, the guitar rig, tab search and the CUDA pack.

### For music

| Piece | File | Source | License | What changed |
| --- | --- | --- | --- | --- |
| Basic Pitch's model | `crates/unweave-core/assets/basic-pitch.onnx` | [Basic Pitch](https://github.com/spotify/basic-pitch) by Spotify | Apache-2.0 | Nothing. It hears notes for MIDI, and ships inside the app. |
| Turning its answers into notes | `crates/unweave-core/src/midi/notes.rs` | Basic Pitch's `note_creation.py`, through Prisjam | Apache-2.0 | In Rust. See above. |
| Signalsmith Stretch and Linear | `crates/unweave-core/vendor/signalsmith/` | [Signalsmith Audio](https://github.com/Signalsmith-Audio/signalsmith-stretch) | MIT | Nothing, but platform files we don't use are left out. |

Drum notes, in `midi/drums.rs`, are our own and use no model.

The model is [Demucs](https://github.com/facebookresearch/demucs) (code MIT). See [MODEL_LICENSES.md](MODEL_LICENSES.md).

## The interface

| Piece | File | Source | License | What changed |
| --- | --- | --- | --- | --- |
| Window, drag and drop, list, settings, picking, license screen and its script | `src/`, `src-tauri/`, `scripts/licenses.mjs` | [Unreel](https://github.com/southjerseysourdough-sys/unreel) | MIT | Rebuilt around songs and stems. |
| Button, Select, Switch, Slider, Tooltip, Dialog, Scroll Area, Skeleton, Sonner | `src/components/ui/` | [shadcn/ui](https://ui.shadcn.com), Base UI version | MIT | Through Unreel. Colors and materials from the theme, round controls, translated labels. |
| HaloDropzone, HaloProgress | `src/components/ui/` | [Cult UI](https://www.cult-ui.com) | MIT | Through Unreel. See-through, so the cord shows. |
| BorderBeam, NoiseTexture | `src/components/ui/` | [Magic UI](https://magicui.design) | MIT | Through Unreel. BorderBeam only on the song being separated, NoiseTexture only as brushed streaks. |
| **Unravel**, from Threads | `src/vendor/react-bits/Unravel.tsx` | [React Bits](https://reactbits.dev), commit `9dccc7e` | **MIT + Commons Clause** | Kept its instanced lines, noise, per-strand fray and pausing. Strands now twist into a cord where they're closed and run to a lane where they're open. Real progress moves the front. Six colors, one pass, shadows that suit the theme, and it gives its WebGL context back. |
| StatusMark | `src/vendor/react-bits/StatusMark.tsx` | React Bits | **MIT + Commons Clause** | Through Unreel. Colors and wording. |

The React Bits files are alone in [`src/vendor/react-bits`](src/vendor/react-bits). `unweave-core` and the CLI contain none of them.

## Used as they are

| Piece | License | For |
| --- | --- | --- |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) through [`ort`](https://github.com/pykeio/ort) | MIT; MIT OR Apache-2.0 | Running the model |
| [DirectML](https://github.com/microsoft/DirectML) | Microsoft's terms, which allow shipping it with an app | The GPU on Windows |
| [wavesurfer.js](https://wavesurfer.xyz) with Regions | BSD-3-Clause | The overview and its loop. Rust supplies the peaks. |
| [tauri-plugin-drag](https://github.com/crabnebula-dev/drag-rs) | MIT OR Apache-2.0 | Dragging stems out. Supports Windows, macOS and Linux. |
| [Tauri](https://tauri.app) and its dialog, opener, store, window state, single instance and log plugins | MIT OR Apache-2.0 | The app |
| [Motion](https://motion.dev), [Zustand](https://github.com/pmndrs/zustand), [Lucide](https://lucide.dev) | MIT, MIT, ISC | Movement, state, icons |
| [symphonia](https://github.com/pdeljanov/Symphonia), rubato, realfft, flacenc, hound, cpal | MPL-2.0 (symphonia); MIT and/or Apache-2.0 | Decoding, resampling, FFT, FLAC, WAV, sound output |
| Bricolage Grotesque, Hanken Grotesk, Commit Mono, through [Fontsource](https://fontsource.org) | OFL-1.1 | Type |

## Made for Unweave

The icon (`assets/icon.svg`), Exact Sum, Quick Listen, the export formats, the test song and the interface's layout.

## The themes

Colors and materials are in [`src/themes.css`](src/themes.css). Oxblood is the first version's red metal, and Steel is Unreel's.
The other four began with notes on [Refero Styles](https://styles.refero.design). We took ideas and a few colors from those notes, and no code, fonts, logos or names.
None of those companies has anything to do with Unweave.

| Theme | Began with |
| --- | --- |
| Oxblood | Unweave's own red metal |
| Steel | [Unreel](https://github.com/southjerseysourdough-sys/unreel)'s black and metal |
| Midnight | [Linear](https://styles.refero.design/style/90ce5883-bb24-4466-93f7-801cd617b0d1): one lime accent in the dark |
| Phosphor | [Oxide](https://styles.refero.design/style/b721fa94-72e6-49ad-a9bc-bab3d075f19c): green light on deep teal |
| Studio | [teenage engineering](https://styles.refero.design/style/aecf9dda-5cba-4dc7-9e73-59b65d895cdf): pale, even, almost no color |
| Crust | [Steep](https://styles.refero.design/style/75fdb89f-ca64-41b3-af36-7a78bd09448e): peach and sienna on warm paper |

## Swaps from the plan, and why

- **Lanes don't use wavesurfer.js.** It draws a finished file. Ours fill in while they're found, six at a time, so they use
  Prisjam's small canvas instead. wavesurfer.js draws the overview.
- **ElevenLabs UI** wasn't needed, so nothing of it is here.
- **stem-splitter-core**, the fallback engine, wasn't needed either.
- **Deep ink and linen** became red metal, at the owner's request.
- **Refero** wasn't available while the first version was built. The themes came later, and used it.
- **StemDeck**: no code from it, because it's under the AGPL.

## A DirectML bug worth knowing about

With ONNX Runtime 1.31 and DirectML 1.15 on an RTX 4070 Ti SUPER, `htdemucs_6s` ran without an error and gave loud noise
instead of stems. Turning off DirectML's graph fusion (`ep.dml.disable_graph_fusion`) fixed it: the GPU's result then
matches the CPU's to better than 80 dB, at the same speed. We found the same with Prisjam's own separation code at the
commit above. Unweave sets the option, and also checks that stems add up to about the song, so that a driver that goes
wrong in some other way ends in a fallback to the CPU, not in noise.
