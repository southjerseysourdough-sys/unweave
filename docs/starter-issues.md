# Starter issues

Drafts, ready to paste into GitHub. Nothing has been posted.

## 1. Translate Unweave into Spanish

**Labels:** good first issue, translation

**Context.** The interface is only in English. Words live in one JSON file, and the app finds new languages by itself.

**Files**

- `src/locales/en.json` to copy
- `src/locales/es.json`, new

**Done when**

- [ ] Every key is translated, with the `{names}` kept
- [ ] `npm test` passes
- [ ] Checked in `npm run dev:mock` at 960 by 640: nothing is cut off

## 2. Translate Unweave into Japanese

**Labels:** good first issue, translation

**Context.** Like the Spanish one, plus a font question: Hanken Grotesk has no Japanese letters, so the system font shows. Say whether that looks right.

**Files**

- `src/locales/ja.json`, new
- `src/index.css`, only if the fallback font needs naming

**Done when**

- [ ] Every key is translated
- [ ] A screenshot of the empty screen and a finished song

## 3. Test and fix the macOS build

**Labels:** help wanted, macos

**Context.** The code is written with macOS in mind, but the app doesn't build there yet, and CI doesn't check it. Linking stops at `___isPlatformVersionAtLeast`, which ONNX Runtime's CoreML code needs. The tests did pass on a Mac. CoreML has never been tried.

**Files**

- `crates/unweave-core/src/device.rs`
- `src-tauri/tauri.conf.json`
- `README.md`, the status table

**Done when**

- [ ] A song separates on Apple silicon, and the app names the device it used
- [ ] Stems match the CPU's: run the tests that need the model
- [ ] Drag out works into Logic or GarageBand
- [ ] macOS is back in `.github/workflows/ci.yml`
- [ ] The status table says what was tested, and on which Mac

## 4. Package for Linux: test the AppImage and .deb

**Labels:** help wanted, linux

**Context.** Release builds make both, and neither has been installed by a person. Separation is CPU only there.

**Files**

- `src-tauri/tauri.conf.json`
- `.github/workflows/release.yml`

**Done when**

- [ ] Both install and open on a current Ubuntu and one other distribution
- [ ] Missing packages are in the `.deb`'s dependencies
- [ ] Drag out works into Bitwig or Ardour, or what fails is written down

## 5. Make a Flatpak

**Labels:** help wanted, linux

**Context.** Many Linux users look on Flathub first. The sandbox needs music folders, sound and the model folder.

**Files**

- `packaging/flatpak/`, new

**Done when**

- [ ] A manifest that builds locally
- [ ] The narrowest permissions that work, each with a reason
- [ ] Not submitted to Flathub until a maintainer agrees

## 6. Export native .stem.mp4 files

**Labels:** help wanted, export format

**Context.** DJ software such as Traktor reads Native Instruments' Stems: one MP4 with the mix and four AAC or ALAC tracks. Our four stem layout fits.

**Files**

- `crates/unweave-core/src/export/format/`
- `crates/unweave-core/src/export/mod.rs`
- `src/app/Header.tsx`

**Done when**

- [ ] The file opens in Traktor with four named, colored parts, or in another program that reads Stems
- [ ] No GPL or AGPL code, and the encoder's license is in COMPONENTS.md
- [ ] A test reads the tracks back and checks their length

## 7. Add AIFF export

**Labels:** good first issue, export format

**Context.** Some Logic and Ableton users prefer AIFF. It's a simple format and a good way to learn how formats plug in.

**Files**

- `crates/unweave-core/src/export/format/aiff.rs`, new
- `crates/unweave-core/src/export/format.rs`
- `src/locales/en.json`, `src/app/Header.tsx`

**Done when**

- [ ] 24-bit AIFF opens in a DAW
- [ ] `tests/pipeline.rs` covers it, Exact Sum included

## 8. Read Opus files

**Labels:** help wanted, audio

**Context.** symphonia has no Opus decoder, so `.opus` and Opus inside `.ogg` end in a clear message instead of stems.

**Files**

- `crates/unweave-core/src/audio.rs`
- `crates/unweave-core/Cargo.toml`

**Done when**

- [ ] An Opus file decodes to the right length, with its pre-skip removed
- [ ] It still builds on Windows without extra tools
- [ ] The error for unsupported audio stays for what's left

## 9. Trim AAC encoder padding in M4A files

**Labels:** audio

**Context.** AAC files start with silence the encoder added. We keep it, so M4A stems line up with each other but start slightly late against the original.

**Files**

- `crates/unweave-core/src/audio.rs`

**Done when**

- [ ] An M4A made by ffmpeg decodes to the original's length and lines up to the sample
- [ ] Files without the edit list or iTunSMPB tag are unchanged

## 10. Remember zoom and mix for each song

**Labels:** good first issue, interface

**Context.** Going to another song and back resets solo, mute, volume and zoom.

**Files**

- `src/lib/player.ts`
- `src/lib/timeline.ts`

**Done when**

- [ ] Both come back when you return to a song in the same session
- [ ] Removing a song forgets them
- [ ] A test covers it

## 11. Rename a song before saving

**Labels:** good first issue, interface

**Context.** Suno and others export files with awkward names, and stems take the file's name.

**Files**

- `src/app/Header.tsx`
- `src/lib/songs.ts`
- `src-tauri/src/commands.rs`

**Done when**

- [ ] Click the title to rename, Enter to keep, Escape to undo
- [ ] The source file keeps its name
- [ ] Names Windows doesn't allow are made safe, as now

## 12. Reorder the waiting list

**Labels:** interface

**Context.** Songs are separated in the order they were added.

**Files**

- `src/app/Sidebar.tsx`
- `src/lib/songs.ts`

**Done when**

- [ ] Waiting songs can be moved by dragging and with the keyboard
- [ ] A song that's running or done stays put
- [ ] A screen reader says where it went

## 13. Check the app with a screen reader

**Labels:** accessibility, help wanted

**Context.** Controls have names and progress is announced, but nobody has used it with NVDA, Narrator or VoiceOver from start to finish.

**Files**

- `src/app/`

**Done when**

- [ ] Written notes: add a song, wait, solo a stem, save
- [ ] Fixes for what got in the way, or an issue for each

## 14. Find a stem model with a clear license

**Labels:** model, help wanted

**Context.** The author of the Demucs weights says they're for personal and research use. We'd like one that's plainly free to use. See MODEL_LICENSES.md.

**Files**

- `MODEL_LICENSES.md`
- `crates/unweave-core/src/models.json`

**Done when**

- [ ] A model whose license covers its weights, with a link to where it says so
- [ ] What it was trained on, as far as anyone has said
- [ ] A comparison with htdemucs_6s on music that may be shared

## 15. Benchmark more computers

**Labels:** good first issue, docs

**Context.** The README has numbers from one computer. People want to know about theirs.

**Files**

- `docs/benchmarks.md`

**Done when**

- [ ] Processor, graphics card, memory and system
- [ ] Quick Listen and total time for the same made-up 3 minute song, using the commands on that page
- [ ] Results as they came out, slow ones too
