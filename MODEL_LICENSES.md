# Model licenses

Unweave's code doesn't contain a model, and this repository doesn't host one. The app
downloads one file, after you agree, from the Prisjam project's page on Hugging Face. An installer
built with `--with-model` has that same file inside instead, in its `built-in-model` folder.

## htdemucs_6s

| | |
| --- | --- |
| What it is | Hybrid Transformer Demucs with six outputs: vocals, drums, bass, guitar, piano, other |
| Made by | Simon Rouard, Francisco Massa and Alexandre Défossez, Meta AI |
| Original | <https://github.com/facebookresearch/demucs> |
| File | `htdemucs_6s.onnx`, 114,560,280 bytes, converted by [Prisjam](https://github.com/beyond009/prisjam) with the weights unchanged |
| From | <https://huggingface.co/d0d0d9/prisjam-models>, revision `14b8f423144594e62d1a6c422321a8775f1b3db1` |
| SHA-256 | `b13dad380d00f8c86de7ea48eb8e97cf1b37b3d5096c1ad2a61dcb4a876722b5` |
| Code license | MIT |
| **License of the trained weights** | **Unclear. Don't assume MIT.** |

### What the sources say

They disagree, so here is each one. All were read on 29 December 2026.

| Source | What it says |
| --- | --- |
| [Demucs README and LICENSE](https://github.com/facebookresearch/demucs) | "Demucs is released under the MIT license." It says nothing separate about the weights. |
| [Alexandre Défossez, May 2022](https://github.com/facebookresearch/demucs/issues/327) | The weights are **not covered by the MIT license** and are provided for scientific purposes. The issue is still open. |
| [Alexandre Défossez, September 2022](https://github.com/facebookresearch/demucs/issues/384) | The code is free for commercial use. The weights are a research artefact for **personal and research use**. He calls models trained on such data a grey area, and leaves the risk to each person. |
| [His Hugging Face page for the four stem model, 2026](https://huggingface.co/adefossez/HTDemucs/discussions/1) | People there report that it was tagged `mit` in July 2026. The page shows no license now. Several developers have asked which is meant, and nobody has been answered. |
| [Prisjam's model page](https://huggingface.co/d0d0d9/prisjam-models) | Tagged MIT, described as the Demucs license with no separate terms for the weights. |
| [MUSDB18-HQ](https://zenodo.org/records/3338373), which Demucs was trained on, with 800 more songs | For educational purposes only, and not for commercial use without the rights holders' permission. |

### What that means here

- The most direct statement from the model's own author is that the weights are for personal and
  research use. We treat that as the current position and say so in the app before the download.
- Whether a dataset's terms carry over to a model trained on it, or to stems made with that model,
  is not settled. We don't know, and we don't claim to.
- **If you want to use stems commercially, that is your decision to make.** Ask the author or a lawyer.
- If the author clarifies the terms, please open an issue so this page can be corrected.

### An installer with the model inside

`npm run bundle -- --with-model` makes one. Giving it to other people is passing on the weights, which
nothing above clearly allows. So it's for your own computers, and public releases are made without it.

## Basic Pitch

A second, small model finds the notes for MIDI: [Basic Pitch](https://github.com/spotify/basic-pitch) by Spotify, 230 KB, inside the app.
The repository, weights included, is under [Apache-2.0](licenses/basic-pitch.txt), so it has none of the questions above.

## Adding a model

Models are listed in [`crates/unweave-core/src/models.json`](crates/unweave-core/src/models.json), so adding
another HTDemucs export needs no code. Each entry gives its source, author, license and SHA-256.

A new model needs a license that clearly covers the weights and allows ordinary use. We don't add models
marked non-commercial, or models with no stated terms. The one above was there from the start, and it's the
only exception. Replacing it with a clearly licensed model of the same quality is [on the roadmap](ROADMAP.md).

Looked at and left out, because of their terms: `guitar_becruily` (non-commercial) and ADTOF (CC BY-NC-SA 4.0).
