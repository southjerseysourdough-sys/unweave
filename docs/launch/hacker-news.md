# Show HN draft

**Title:** Show HN: Unweave – split songs into stems locally, and hear the result in seconds

**Link:** the GitHub repository

**First comment:**

I wanted clean stems in my DAW without Python, an account or uploading anything, so I made Unweave. It's a desktop app (Tauri, Rust, React) that
runs HTDemucs through ONNX Runtime.

What I think is interesting about it:

- It separates about 20 seconds around the playhead first and plays that while the rest runs.
- Stems stream to disk as they become final, so a ten minute song doesn't need much more memory than a short one.
- "Exact Sum" puts what the model missed into the last stem, so the stems add back up to the original, bit for bit in 24-bit files.
- DirectML's graph fusion silently turned this model's output into noise on my GPU. The app switches that off, and checks that stems add up to the
  song before it trusts them.

A lot of the engine began as code from Prisjam, which is a lovely project if you want to practise along with songs.

Honest limits: I've only tested Windows 11 with one NVIDIA card. Piano is the model's weakest stem. And the author of the Demucs weights has said they're for
personal and research use, so read MODEL_LICENSES.md before doing anything commercial with it. A model with clearer terms is the first thing on the roadmap.

The library and the command line tool are MIT/Apache-2.0. The app's thread animation is adapted from React Bits, which is MIT with the Commons Clause.
