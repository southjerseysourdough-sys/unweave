# Unweave

**Pull any song apart.**

A desktop app that separates a song into stems on your own computer: vocals, drums, bass, guitar, piano and the rest.
No account, no Python, no uploads.

![A song coming apart into six stems in Unweave](docs/unweave.gif)

Built on [Prisjam](https://github.com/beyond009/prisjam)'s audio engine and Meta's [Demucs](https://github.com/facebookresearch/demucs) model. [More credits](#credits).

## Download

[**Get Unweave for Windows**](https://github.com/southjerseysourdough-sys/unweave/releases/latest) (Windows 10 or 11, 64-bit)

The installer isn't code signed, so Windows SmartScreen may warn about it. The first song needs a one-time 115 MB download, which Unweave
asks about first. After that it works offline.

> **Before you use stems commercially:** the author of the Demucs model has said its trained weights are for personal and research use.
> [MODEL_LICENSES.md](MODEL_LICENSES.md) has what we found, and where sources disagree.

## What it does

- **Quick Listen.** About 20 seconds around the playhead come first, so you hear stems within seconds while the rest is still being found.
- **Six stems, or four, or two.** Switch at any time. It's instant, because they're all sums of the same six.
- **Drag into your DAW.** One stem or all of them. Every file starts at the same sample and has the same length.
- **Pick what to save.** All the stems or just the ones you tick, in a folder or as one zip file.
- **MIDI.** The notes of each stem, with the sound or without it. Drums and bass come out best: see [how accurate it is](docs/midi.md).
- **Tempo and key** of every song, and loops that snap to its beats.
- **Slow down, speed up or change key** to play along, from 25% to 150% and up to an octave either way.
- **Solo, mute, volume and loop,** and one key to compare with the original.
- **Save your mix** as one song, just as you hear it, or save only the part that loops.
- **WAV in 16, 24 or 32-bit float, or FLAC,** at the song's own sample rate.
- **Exact Sum** puts whatever the model missed into Other, so the stems add back up to the original.
- **Karaoke,** as one file with everything but the vocals.
- **Six themes,** four dark and two light, in Settings.
- **A list of songs,** with progress, cancel and retry.
- Runs on the graphics card when it can and on the processor when it can't, and says which.
- Reads MP3, WAV, FLAC, M4A and OGG.
- Never changes your song, never overwrites a file, and never changes a level without asking.

Piano is the weakest stem, and guitar comes next. That's the model, and the app says so too.

### Keyboard

| Keys | Action |
| --- | --- |
| Space | Play or pause |
| C | Compare with the original |
| 1 to 6, Shift+1 to 6 | Solo or mute a stem |
| Left, Right | Skip 5 seconds |
| L, I, O | Turn the loop on or off, start it or end it here |
| [ and ], Shift+[ and ] | Slower or faster, lower or higher |
| \\ | Back to normal speed and key |
| +, −, 0 | Zoom, or show the whole song |
| Ctrl+O, Ctrl+S, Ctrl+Shift+S | Add songs, save stems, save your mix |

### Command line

```sh
unweave song.mp3 --stems 6 --out folder
unweave song.mp3 --only vocals,bass --midi --zip
```

Add `--json` for scripts. The engine is also a Rust library, `unweave-core`: see [Building on Unweave](docs/library.md) and
[what's in `unweave.json`](docs/unweave-json.md). Neither is on crates.io yet, where the name `unweave` belongs to
[an unrelated text tool](https://crates.io/crates/unweave).

## Benchmarks

One computer: Core i7-14700F, RTX 4070 Ti SUPER, Windows 11. A 3 minute song.

| | Graphics card | Processor |
| --- | --- | --- |
| Quick Listen plays | 2.0 s | 5.6 s |
| Six stems saved (command line) | 6.0 s | 40 s |
| Peak memory (command line) | 0.8 GB | 2.5 GB |

That's a fast computer, so expect longer on most. [How it was measured](docs/benchmarks.md), with memory for a 10 minute song.

## How it compares

| | Unweave | [Prisjam](https://github.com/beyond009/prisjam) | [Demucs](https://github.com/facebookresearch/demucs) | Online splitters |
| --- | --- | --- | --- | --- |
| Made for | Stems into a DAW | Practising along | Research, scripts | Quick jobs |
| Runs on your computer | Yes | Yes | Yes | No, you upload the song |
| Needs Python | No | No | Yes | No |
| Slow down, change key | Yes | Yes | No | Some |
| MIDI | Yes, best for drums and bass | Yes | No | Some |
| Tabs, chords, metronome, amps | No | **Yes** | No | Some |
| Choice of models | One | One, with extras for bass and guitar | **Several** | Varies |

Demucs' larger models can sound better than the one here, and some paid services do too. If you want to
learn a song, Prisjam does far more for that.

## Status

| System | State |
| --- | --- |
| Windows 11, x64, NVIDIA graphics card | Built and tested |
| Windows with an AMD or Intel graphics card | **Not tested.** It should work, and falls back to the processor if it doesn't. |
| macOS | **Doesn't build yet** |
| Linux, x64 (processor only) | **Not tested by a person** |

### Known limits

- Opus files aren't supported yet.
- Stems from M4A files line up with each other, but can start slightly later than the original in a DAW, because of padding that AAC adds.
- Dragging out was tested into another Windows program, and not yet in FL Studio or any other DAW.
- Tempo and key were tested on made up songs, and can be wrong on real ones. Half and double tempo are easy to mix up, so there's a button for that.
- MIDI is a starting point, not a finished part. Drums only come out as kick, snare and hi-hat.
- There's one model, and it's English only for now. [Translations are welcome](CONTRIBUTING.md#add-a-language).

[The roadmap](ROADMAP.md) has what's next.

## Build it

You need [Node 22+](https://nodejs.org), [Rust](https://rustup.rs) and [what Tauri needs](https://tauri.app/start/prerequisites/).

```sh
npm run setup
npm run app
```

`npm run dev:mock` runs the whole interface in a browser without Rust or a model, and `npm run bundle` makes the installer.
[CONTRIBUTING.md](CONTRIBUTING.md) has the rest.

## Credits

- [Prisjam](https://github.com/beyond009/prisjam) (MIT OR Apache-2.0). Much of `unweave-core` began as its decoding, separation and playback code.
- [Demucs](https://github.com/facebookresearch/demucs), by Simon Rouard, Francisco Massa and Alexandre Défossez at Meta AI (code MIT).
- [Basic Pitch](https://github.com/spotify/basic-pitch), by Spotify (Apache-2.0), hears the notes for MIDI. It's 230 KB and comes with the app.
- [Signalsmith Stretch](https://github.com/Signalsmith-Audio/signalsmith-stretch) (MIT), for playing slower, faster, higher or lower.
- [React Bits](https://reactbits.dev), for the threads. [Unreel](https://github.com/southjerseysourdough-sys/unreel), for the window around them.
- [COMPONENTS.md](COMPONENTS.md) lists everything, with what we changed.

The song in the demo is made up by [an example program](crates/unweave-core/examples/make_song.rs) in this repository.

## License

Unweave's own code is under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), whichever you prefer.

**One exception:** the files in [`src/vendor/react-bits`](src/vendor/react-bits) are under MIT **with the Commons Clause**, which doesn't let you sell software
whose value comes substantially from them. They're part of the desktop app's interface only. `unweave-core` and the command line tool contain none of it.
[THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) explains.

You're responsible for having the right to use the music you separate. See the [disclaimer](DISCLAIMER.md).
