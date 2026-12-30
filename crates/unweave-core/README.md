# unweave-core

Separate a song into stems on your own computer: decode, HTDemucs, export. This is the engine inside
[Unweave](https://github.com/southjerseysourdough-sys/unweave), with no interface and no Tauri.

- Six stems, or two or four made by adding them up
- A quick first listen of about 20 seconds before the whole song
- GPU on Windows through DirectML, with a fallback to the CPU that says why
- WAV 16, 24 and 32-bit float, and FLAC. Every stem has the same start and length.
- Exact Sum, where the stems add back up to the original
- Memory that doesn't grow with the song

Start with [the guide](https://github.com/southjerseysourdough-sys/unweave/blob/main/docs/library.md) and `examples/separate.rs`.

Much of this began as code from [Prisjam](https://github.com/beyond009/prisjam). The model is
[Demucs](https://github.com/facebookresearch/demucs), and its weights have
[terms of their own](https://github.com/southjerseysourdough-sys/unweave/blob/main/MODEL_LICENSES.md).

Licensed under MIT or Apache-2.0, at your option.
