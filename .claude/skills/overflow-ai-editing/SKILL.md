---
name: overflow-ai-editing
description: OverFlow's AI panel: online providers with the person's key, the Gemma model on the phone, the tools they may call and what they are allowed to do. Use when changing prompts, tools, actions, providers or the local model.
---

# AI editing

## Where it is
- `android-native/.../ai/EditTools.kt`: the tools, with no Android in it. `LOOKS` only read; `EDIT` ends the turn. `shortWords` is what the phone's own model is told.
- `ai/Providers.kt`: Claude, ChatGPT, Gemini, any OpenAI-like address; keys in the phone's keystore. `ask()` loops until `edit` is called, 14 turns at most. `Pictures.kt`: frames as each service takes them; a model that refuses pictures is asked again in words.
- `ai/Plan.kt`: what is proposed, which steps need which, and what the clips it makes are really called (`PlanNames`). `ai/Spoken.kt`: the speech by numbers, and the same words found again after an edit. `ai/Dictation.kt`: a request said aloud.
- `ai/Local.kt`: `LocalModels` (download, hash, memory and room checks, delete), `LocalEngine` (LiteRT-LM, one question at a time, closed after three idle minutes).
- `ui/editor/Ai.kt`: asking, the plan and doing it. `AiPlan.kt`: the card. `AiHands.kt`: `look()` answers a look, `fit()` checks an action for the plan, `perform()` does one and waits for it. Desktop: `crates/concat/src/flow/ai.rs`.

## Rules
- A model never edits the document: it names actions, and the app does them through `EditorViewModel`, one undo step each.
- With Show the plan first (the default) nothing changes before the person presses Apply: `run_actions` is a dry run, and the card's words are made from the actions, not from what the model says.
- Every number from a model is held to its range in `perform()`; an id it made up is skipped.
- The critic's fixes run only by `apply_fix` when the person asked for fixing.
- Frames (at most 12 a request, 640 px) and the words of the speech go to a service only while the person allows it for that service (`Accounts.sees`, off by default). Video and sound never leave the phone; no key, request or answer is logged.
- Models are downloaded, never packed. No model for what arithmetic or an existing detector does.

## Adding an action
Add it to `OWN` and `INPUT` in `EditTools.kt`, to `ask()` in `AiHands.kt` (and `fit()` when it names something), a title to `PlanTeller`, and to the desktop's list. It has to throw or change the project: a step that does neither is shown as failed. Build chains inside the edit (`rechain`), or the second of two in a row undoes the first.

## Tests
- Actions `Local AI` workflow: downloads the real model and asks it ten plain requests with these tools. Look at which are wrong before changing words.
- Wrong key and no network: the panel shows the service's own words, nothing else happens.

## Goes wrong
- A graphics driver that cannot take the model kills the app: `tryingGraphics` notes the try first, and the next start uses the processor.
- Kotlin metadata: LiteRT-LM newer than 0.16 needs a newer Kotlin and Java than this project has.
