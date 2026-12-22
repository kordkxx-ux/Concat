---
name: overflow-render-validation
description: Check that an OverFlow change renders right and the same in preview and export, with the local tests, frame sheets and CI screenshots. Use before calling any visual change done.
---

# Checking what is drawn

## In order
1. `cargo test -p concat-core -p concat-effects --lib`, `cargo test -p concat-render --lib` (software GPU and the reference compositor), `cargo test -p concat-export --lib`.
2. Stills: `preview.frame` through the API at times that matter, laid out in one sheet, and looked at. For timing, a test clip with frame numbers drawn on it.
3. Preview against export: both plan from `build_timeline`. A change outside it has to be shown to reach both.
4. CI: `mobile.yml` starts the app on Android 11 and 15, exports, and leaves pictures of every panel on the branch `screens`; Windows on `screens-windows`, macOS on `screens-macos`. Open them.

## Running it here
- Work in `src/`. The whole desktop crate needs about 13 GB of memory to build; the engine crates do not.
- With no hardware encoder, `h264_qsv` tests fail with "Error creating a MFX session": that is the machine. Name them; do not count them as passed.

## Rules
- A number out of a rendered picture beats "it compiles". Say which of the two was done.
- Compare a suspicious screenshot with the one of the build before, before calling it new.
- Do not widen a tolerance or skip a case to get a pass: find out which package or line it is.
