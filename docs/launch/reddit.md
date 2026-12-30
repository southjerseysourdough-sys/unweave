# Reddit drafts

Read each community's rules on self-promotion first. Post to one, answer questions, and only then think about another.

## r/WeAreTheMusicMakers, r/FL_Studio, r/SunoAI

**Title:** I made a free, open source app that splits songs into stems on your own PC and lets you drag them into your DAW

Drop a song in, hear the first stems within seconds, then drag all six straight into FL Studio (or whatever you use). They all start at the same sample and have the same
length, so they line up. There's no account, no upload and no Python.

Vocals, drums, bass, guitar, piano and other, or two or four stems if you'd like fewer. WAV or FLAC.

Things to know: it's Windows for now, the installer isn't signed so Windows will warn you, and piano is the weakest stem. It's a one-time 115 MB download for the model. The model's
author says it's for personal and research use, so check that before you release something commercial.

It's free and there's nothing to buy. I'd really like to hear which songs it does badly on.

## r/rust

**Title:** Unweave: stem separation in Rust with ort, symphonia and Tauri

About the engine: streaming HTDemucs with bounded memory, falling back from GPU to CPU in the middle of a song, and a DirectML graph fusion bug that returned noise without any
error. The core is a crate with no Tauri in it. Feedback on the API is welcome before it goes to crates.io.
