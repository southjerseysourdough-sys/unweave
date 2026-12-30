# Benchmarks

Measured on 29 December 2026 on one computer, with nothing else going on. Yours will differ, so [please add it](starter-issues.md).

**Computer:** Core i7-14700F, RTX 4070 Ti SUPER (16 GB), 32 GB of memory, Windows 11 Pro, Unweave 1.0.0.

## In the app

From opening a song to hearing its stems. The song is 3 minutes long and 44.1 kHz, and the model wasn't loaded yet.

| | Graphics card | Processor |
| --- | --- | --- |
| Quick Listen plays | **2.0 s** | **5.6 s** |
| Next song in the same session (2:30) | 1.0 s | not measured |

## Start to finish

The command line, from starting it to six 24-bit WAV files on disk. The graphics card was timed three times and came out the same each time. The processor was timed once.

| Song | On | Time | Speed | Peak memory (working set) |
| --- | --- | --- | --- | --- |
| 3 minutes | Graphics card | **6.0 s** | 30 times real time | 0.8 GB, and 2.3 GB on the card |
| 3 minutes | Processor | **40 s** | 4.5 times real time | 2.5 GB |
| 10 minutes | Graphics card | 17.6 s | 34 times real time | 1.0 GB, and 2.3 GB on the card |

The desktop app needs more, because it keeps the song you're playing in memory, packed as 16-bit. With the 10 minute song it stayed at 1.1 GB while separating,
and rose to 2.3 GB at the end, once all six stems were loaded to play. On the processor it reached 2.5 GB with the 3 minute song.

## Accuracy

Made-up songs are kinder than real ones, so this only shows that nothing is broken. It isn't a claim about quality on real music.

| Check | Result |
| --- | --- |
| Same stems as [Prisjam](https://github.com/beyond009/prisjam)'s separation code, on the processor (30 s song) | Identical |
| Graphics card against processor | They differ by 80 dB or more below the music |
| Known stems, against ours | Drums 14.2 dB and bass 19.2 dB SDR, 0 samples of offset at 44.1 and 48 kHz |
| Exact Sum against the original | Identical in 16 and 24-bit files, within 0.000001 in 32-bit float |

Prisjam's whole command line tool needs libclang, which this computer doesn't have. So the comparison uses its separation crate by itself, at commit `997636c`.

## Try it on yours

```sh
cargo run --release -p unweave-core --example make_song -- song 180
cargo build --release -p unweave-cli
```

Then time this, once with `--device gpu` and once with `--device cpu`:

```sh
unweave song/mix.wav --out stems --device gpu --download-model
```

It's in `target/release`. For Quick Listen, open `song/mix.wav` in the app and use a stopwatch.
