# unweave

Separate a song into stems from the command line.

```sh
unweave song.mp3 --stems 6 --out folder
unweave song.mp3 --only vocals,bass --midi --zip
```

It asks before it downloads its model, which is about 115 MB, once. Use `--json` in scripts, and `--help` for everything else.
There's more in [the guide](https://github.com/southjerseysourdough-sys/unweave/blob/main/docs/library.md).

Part of [Unweave](https://github.com/southjerseysourdough-sys/unweave). Licensed under MIT or Apache-2.0, at your option.
The model's weights have [terms of their own](https://github.com/southjerseysourdough-sys/unweave/blob/main/MODEL_LICENSES.md).
