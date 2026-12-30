# Third-party licenses

The app shows the license of everything it ships under **About and licenses**. `npm run licenses` collects
them again after a dependency changes. Texts for the parts copied into this repository, and for the
libraries that come as binaries, are in [`licenses/`](licenses).

| Project | License | Text |
| --- | --- | --- |
| Prisjam | MIT OR Apache-2.0 | [prisjam.txt](licenses/prisjam.txt) |
| Demucs (code) | MIT | [demucs.txt](licenses/demucs.txt), and [MODEL_LICENSES.md](MODEL_LICENSES.md) for the weights |
| Basic Pitch (its model, inside the app) | Apache-2.0 | [basic-pitch.txt](licenses/basic-pitch.txt) |
| Signalsmith Stretch and Linear | MIT | [signalsmith-stretch.txt](licenses/signalsmith-stretch.txt) |
| React Bits (Threads, StatusMark) | MIT + Commons Clause | [react-bits.txt](licenses/react-bits.txt) |
| shadcn/ui | MIT | [shadcn-ui.txt](licenses/shadcn-ui.txt) |
| Cult UI | MIT | [cult-ui.txt](licenses/cult-ui.txt) |
| Magic UI | MIT | [magicui.txt](licenses/magicui.txt) |
| ONNX Runtime | MIT | [onnxruntime.txt](licenses/onnxruntime.txt), [its own third parties](licenses/onnxruntime-third-party.txt) |
| DirectML (Windows builds) | Microsoft software license | [directml.txt](licenses/directml.txt) |
| Visual C++ runtime (Windows builds) | Microsoft software license | [Distributable Code for Visual Studio](https://learn.microsoft.com/en-us/visualstudio/releases/2022/redistribution) |

## The React Bits exception

Files in [`src/vendor/react-bits`](src/vendor/react-bits) are under MIT with the Commons Clause, which doesn't
allow selling software whose value comes substantially from them. That makes the **desktop app's interface**
not purely open source by the usual definition. `unweave-core` and `unweave-cli` contain none of it and are
plainly MIT OR Apache-2.0. If the clause is a problem for you, delete that folder: only the thread animation
and the small status mark go with it.

## Weak copyleft

symphonia (audio decoding) and a few smaller crates are under MPL-2.0. They're used unmodified, and their
source is on [crates.io](https://crates.io/crates/symphonia).

## Fonts

Bricolage Grotesque, Hanken Grotesk and Commit Mono are under the SIL Open Font License 1.1, from Fontsource.
