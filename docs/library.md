# Building on Unweave

## From a script

```sh
unweave song.mp3 --stems 4 --format flac --out stems --json --download-model
```

With `--json`, every line on standard output is one JSON object with an `event`. Nothing else goes there. The exit code is `0` when every
song was done, `1` when any failed and `130` after Ctrl+C. Try `unweave --help` for the rest.

| Event | With |
| --- | --- |
| `download` | `bytes`, `total` |
| `model` | `path` |
| `started` | `song` |
| `device` | `device` (`direct-ml`, `core-ml` or `cpu`), and `fallback`: why the graphics card isn't in use, or `null` |
| `progress` | `fraction`, 0 to 1 |
| `done` | `song`, `result` with `folder`, `files`, `sampleRate`, `frames` and `format` |
| `failed` | `song`, `code` such as `corrupt` or `disk_full`, `message` |

Or read the [`unweave.json`](unweave-json.md) it leaves beside the stems.

## From Rust

`unweave-core` is the same engine as the app's, with no Tauri in it. It isn't on crates.io yet, so point at the repository:

```toml
unweave-core = { git = "https://github.com/southjerseysourdough-sys/unweave" }
```

[`examples/separate.rs`](../crates/unweave-core/examples/separate.rs) is the whole thing in one short program. Run it with:

```sh
cargo run --release -p unweave-core --example separate -- song.mp3 out
```

What happens, in order:

1. `Manifest::built_in()` lists the models. `Model::download` resumes and checks the hash. `Model::import` takes a file you already have.
2. `Loaded::new` decodes a song into a work folder. The song itself is only read.
3. `Separator::open` starts the model on the GPU or CPU. Keep it for the next song, because opening takes longer than a chunk does.
4. `separate` sends `Event`s: the device, Quick Listen, then each stretch as it's final. Stems grow on disk, so memory doesn't grow with the song.
5. `export` writes any `Layout` and `Format`, through a temporary folder that's moved into place at the end.

| Feature | Default | What it adds |
| --- | --- | --- |
| `download` | on | Fetching models. Without it nothing in the crate touches the network. |
| `playback` | off | `player::Player`, which plays stems in step with solo, mute, volume and loop |

ONNX Runtime comes with the build. On Windows, ship the `DirectML.dll` that lands beside your program: the one in Windows is often too old.

Read [MODEL_LICENSES.md](../MODEL_LICENSES.md) before you put this in a product.
