---
name: overflow-ai-editing
description: OverFlow's AI panel: online providers with the person's key, the Gemma model on the phone, the tools they may call and what they are allowed to do. Use when changing prompts, tools, actions, providers or the local model.
---

# AI editing

## Where it is
- `android-native/.../ai/EditTools.kt`: the tools, with no Android in it. `LOOKS` only read; `EDIT` ends the turn. `shortWords` is what the phone's own model is told.
- `ai/Providers.kt`: Claude, ChatGPT, Gemini, any OpenAI-like address; keys in the phone's keystore. `ask()` loops until `edit` is called, ten turns at most.
- `ai/Local.kt`: `LocalModels` (download, hash, memory and room checks, delete), `LocalEngine` (LiteRT-LM, one question at a time, closed after three idle minutes).
- `ui/editor/Ai.kt`: `perform()` does the actions it knows and skips the rest. Desktop: `crates/concat/src/flow/ai.rs`.

## Rules
- A model never edits the document: it names actions, and the app does them through `EditorViewModel`, one undo step each.
- Every number from a model is held to its range in `perform()`; an id it made up is skipped.
- The critic's fixes run only by `apply_fix` when the person asked for fixing.
- Footage never leaves the phone; no key, request or answer is logged.
- Models are downloaded, never packed. No model for what arithmetic or an existing detector does.

## Adding an action
Add it to `INPUT` in `EditTools.kt` (enum and fields), to `perform()`, and to the desktop's list. Build chains inside the edit (`rechain`), or the second of two in a row undoes the first.

## Tests
- Actions `Local AI` workflow: downloads the real model and asks it ten plain requests with these tools. Look at which are wrong before changing words.
- Wrong key and no network: the panel shows the service's own words, nothing else happens.

## Goes wrong
- A graphics driver that cannot take the model kills the app: `tryingGraphics` notes the try first, and the next start uses the processor.
- Kotlin metadata: LiteRT-LM newer than 0.16 needs a newer Kotlin and Java than this project has.
