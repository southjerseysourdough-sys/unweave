# unweave.json

Every folder of stems has an `unweave.json` beside the audio, so another program can load the stems without guessing from
file names. It's in a zip of stems too. Karaoke and a saved mix are one file, and don't get one.

```json
{
  "format": "unweave",
  "version": 1,
  "song": "Paper Lanterns",
  "source": "Paper Lanterns.wav",
  "sampleRate": 44100,
  "frames": 6615000,
  "duration": 150.0,
  "channels": 2,
  "encoding": "wav24",
  "exactSum": false,
  "gainDb": 0.0,
  "model": "htdemucs_6s",
  "bpm": 104.0,
  "key": "A minor",
  "stems": [
    { "id": "vocals", "name": "Vocals", "file": "Paper Lanterns - Vocals.wav", "peak": 0.61 }
  ]
}
```

| Field | Meaning |
| --- | --- |
| `format`, `version` | Always `"unweave"`, and the version of this description. A reader should refuse a higher version. |
| `song`, `source` | The song's name, and its file name without the folder |
| `sampleRate`, `frames`, `duration`, `channels` | The same for every file. `frames` is exact. `duration` is in seconds. |
| `encoding` | `wav16`, `wav24`, `wav32` (float) or `flac` |
| `exactSum` | Whether the stems add back up to the original. Always `false` when some were left out. |
| `gainDb` | How much every stem was turned down when it was saved. `0` is untouched. |
| `model` | Which model made them |
| `start` | Where in the song the files begin, in seconds. Only there when a part of the song was saved. |
| `bpm`, `key` | The tempo and key Unweave heard, which can be wrong. Not there when it wasn't sure. |
| `stems` | Those that were saved, which may not be all of them |
| `stems[].id` | `vocals`, `drums`, `bass`, `guitar`, `piano`, `other` or `instrumental`. Use this, not the name. |
| `stems[].file` | Always beside this file |
| `stems[].peak` | The highest level, where 1 is full scale. Over 1 is possible in `wav32`. |
| `stems[].midi` | The stem's notes, beside this file. Only there when MIDI was asked for. |

Every file starts at the song's first sample, or at `start`, and has the same length. Fields may be added without a new version, so ignore ones you don't know.
In Rust, `unweave_core::Sheet` reads and writes it.
