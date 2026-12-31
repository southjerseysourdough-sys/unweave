# Contributing

Thank you for looking. Small changes are welcome, and so are first ones.

## Set up

```sh
npm run setup
```

That checks your tools and fetches everything. You need [Node 22 or newer](https://nodejs.org), and for the real app
[Rust](https://rustup.rs) and [what Tauri needs](https://tauri.app/start/prerequisites/) on your system.

| | |
| --- | --- |
| `npm run dev:mock` | The whole interface in a browser. **No Rust, no model, no GPU.** |
| `npm run app` | The real app |
| `npm run check` | Everything CI checks |
| `npm run bundle` | The installer for your system |
| `npm run bundle -- --with-model` | The same with the stem model inside, for your own computers. [Not for sharing](MODEL_LICENSES.md#an-installer-with-the-model-inside) |

## Mock mode

`npm run dev:mock` runs every screen with made-up songs. Add `?state=` to go straight to one: `empty`, `model`,
`downloading`, `reading`, `quick`, `working`, `done`, `failed` or `cancelled`. `&fallback` pretends the graphics card
failed, `&clip` makes saving ask about clipping, and `&builtin` pretends the model came with the app. It's all in [`src/lib/mock.ts`](src/lib/mock.ts).

## Where things are

| | |
| --- | --- |
| `crates/unweave-core` | Decoding, the model, saving and the player. Knows nothing about Tauri. |
| `crates/unweave-core/src/export/format/` | One file for each format |
| `crates/unweave-core/src/models.json` | The models, as data |
| `crates/unweave-cli` | The command line |
| `src-tauri` | The commands the interface calls |
| `src/lib` | State and logic |
| `src/app` | What you see |
| `src/locales` | Words |
| `src/vendor/react-bits` | [Differently licensed](THIRD_PARTY_LICENSES.md#the-react-bits-exception). Nothing else goes there. |

### Add a language

Copy `src/locales/en.json` to its code, such as `es.json`, and translate the values. Keep the `{names}` in braces. The app finds
the file by itself, and `npm test` tells you if something doesn't match. Anything you leave out shows in English.

### Add a theme

Copy a block in `src/themes.css` and change its colors. Then add its name to `THEMES` in `src/lib/settings.ts` and to
`src/locales/en.json`, and to `LIGHT` in `src/lib/themes.ts` if it's a light one. It shows up in Settings by itself, and `npm test`
tells you if a color is missing or too faint to read.

### Add an export format

Copy `crates/unweave-core/src/export/format/flac.rs`, then add it to the list in `export/format.rs`. The tests in
`tests/pipeline.rs` run every format there is.

### Add a model

Read [MODEL_LICENSES.md](MODEL_LICENSES.md#adding-a-model) first. Then it's one entry in `models.json`.

## Tests that need the model

They're off by default, because it's a 115 MB download.

```sh
cargo run --release -p unweave-cli -- --download-model
cargo test --release -p unweave-core --features fault-injection --test separation -- --ignored
```

## A few rules

- No `unwrap` or `expect` outside tests. Clippy enforces it.
- Never change a source file, overwrite something silently, or change levels without saying so.
- Nothing goes over the network except a download someone agreed to.
- Code copied from elsewhere keeps its notice and gets a line in [COMPONENTS.md](COMPONENTS.md). No GPL or AGPL code.
- Don't attach commercial songs to issues. `cargo run --release -p unweave-core --example make_song -- folder` makes one.

Your contribution is licensed as MIT OR Apache-2.0, like the rest, without extra terms.
