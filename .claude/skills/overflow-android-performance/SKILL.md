---
name: overflow-android-performance
description: Keep the OverFlow Android app fast and alive: threads, memory, preview quality, background work and model use. Use when something stutters, freezes, is killed for memory, or when adding slow work to the phone app.
---

# Performance on the phone

## Who runs where
- Every engine call goes through `ConcatApi.request`, on `Dispatchers.IO`. Edits take turns in `EditorViewModel.change`.
- Slow things are engine jobs that send events: export, beats, cutout, reverse, smooth. Follow one with `JobTracker`.
- Preview quality is Full, Half, Third or Quarter; it never changes the export.
- A language model runs in `LocalEngine` on its own thread, holds up to 2 GB, and is closed after three minutes or on `onTrimMemory`.

## Rules
- Nothing that decodes, listens, looks or infers on the main thread, and no file reading in a composable's body.
- Before loading anything big, ask `ActivityManager.MemoryInfo`, and refuse with words the person can act on.
- Long work survives the app being left: `ExportService` for exports, the system's download service for models.
- Every long job can be stopped.
- A frame a clip repeats or a curve reaches is sought, not paced (`Clip::is_paced`): many such clips at once are the slow case.

## Measuring
- The emulators in CI draw in software: their speed says nothing. Measure on a phone, and say so when nobody has.
- `concat_log::span` lines in the engine's log give the time of each stage; Settings, About shares the log.

## Goes wrong
- The preview is black on the Android 11 emulator ("Fake map" in the log): its OpenGL, not the app.
