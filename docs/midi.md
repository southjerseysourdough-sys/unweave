# MIDI

Unweave can write the notes of each stem as a MIDI file, beside the sound or in place of it. Choose it in the menu next to **Save stems**,
or use `--midi` on the command line. Treat it as a head start, not as a finished part.

## Using it

Put the MIDI and the stems at the start of a project set to the song's tempo, which the app shows above the song, and they line up. Notes keep the
times they were really played at, so nothing is moved to a grid. A file has one tempo from start to end: if the drummer drifts, the notes are still in the right
place against the stems, but the bar lines aren't.

Drums use the General MIDI notes for kick (36), snare (38) and closed hi-hat (42). Toms and cymbals come out as whichever of those they're most like.
The models that tell them apart don't allow commercial use, so we don't use one.

## How accurate it is

Measured on 30 seconds of a made up song whose notes are known. A note counts when it has the right pitch and starts within 50 ms.
"Found" is how many of the song's notes are there, and "right" is how many of the notes in the file are real.

| Stem | From a clean recording of the part | | From the stem Unweave separated | |
| --- | --- | --- | --- | --- |
| | Found | Right | Found | Right |
| Drums | 100% | 100% | 98% | 100% |
| Bass | 95% | 98% | 90% | 99% |
| Vocals | 100% | 98% | 15% | 33% |
| Piano | 100% | 98% | 0% | 0% |
| Guitar | 83% | 77% | 68% | 31% |

The song's voice, piano and guitar are plain synths, which the stem model was never taught. It puts much of them in the wrong stems, so on the right
those three are close to a worst case. Real singing and real pianos should separate better, but we haven't measured them, because that takes recordings whose
notes are known. If you have some that you're allowed to share results from, [please do](../CONTRIBUTING.md).

Measure it yourself, with the model installed:

```sh
cargo test --release -p unweave-core --test midi -- --include-ignored --nocapture
```
