---
name: overflow-bridge
description: OverFlow's AI bridge (bridge.run), the head bump and the Mixtape and Football styles. Use when adding or changing a named action an assistant can call, a head bump preset, how heads are found or timed, or how the Mixtape or Football edit is laid out.
---

# The bridge

`bridge.run` takes `actions`, each `{ "do": name, ... }`, in the timeline's seconds. One engine, several callers: the phone's AI (`EditTools.HANDS`, `run_actions`), the phone's panels (`Bridge.kt`), MCP (`bridge_run`). None of it knows a provider.

- `concat-api/src/bridge.rs`: `Action` (its doc comments are the published schema), `Run` (the edit on a copy), checks. One action that fails is rolled back and says why; the rest become one `Batch`, one undo step.
- New action: a variant with doc comments, a branch in `Run::act`, its name in `EditTools.BRIDGE` and in the `bridge_run` text of `concat-mcp/src/tools.rs`, a case in the test `an_assistant_edits_by_name_and_makes_a_mixtape`.
- Check knobs with `check()`, never by hand. Never return a clip half changed.

# Head bump

- `overflow.head-bump` bends the picture around the neck. Nothing is cut out, so there is no hole to fill; what is close behind the head bends with it.
- Places are shares of the picture *after* crop and mirroring, because that is what effects see. `heads.rs::placed` converts from the file's own.
- Heads come from `People` in `concat-footage` (faces first, outline second), kept by file. A still is looked at on the spot, a video needs `clips.heads` first. Do not look a video through on the API's thread.
- `beat` is a ride with a key on every beat: whole numbers are beats, 0 the song's first bar. Negative means "no song" and the effect counts from `bpm`.
- Honest limits: drawn and covered heads are found by outline or not at all; the place by hand always wins.

# Mixtape

- `mixtape.rs`. Its numbers are measured from thirteen reference edits: candidates 2 beats each, the answer 4, one shot a beat after the drop, white every 4 beats, the lead-in cuts landing at 80% of their length (`landing()`), white half gone in about 0.13 s.
- One transition at a time, never the same twice running. A new transition that shows the next shot before its cut needs its share in `landing()`.
- `pace` (default `song`): a shot a beat, two beats in a bar under 0.7 of the usual force, one beat a bar cut in two where a kick or snare hits in its middle (`beats.find` with `watch` hears the drums). `cuts()` lays the places; flashes are counted in beats from the drop, not in shots.
- The cuts come from a `Deck`: all are seen before one comes again. `face-zoom` only where both faces are known; with `cutouts` on, `dark-rise` is always the exact cutout (`cutout_in`) and never its soft oval, and every other white cut has one before it.
- `fill()` puts known heads in the frame instead of the middle of a wide picture; only a picture nobody has placed is moved.
- `second_wave` is measured from two of them: a black screen with the words for 2 beats, the silhouette for 2, whose it is for 8 (4 when there is no room), the second drop on a bar where the song grows. `second()` finds the place; no place is a note, not an error.
- `mirror` cuts a picture before a drop into a piece a beat, every other one flipped. The pieces after the first are called `Mixtape mirror`, and `clear()` joins them up again, so a mixtape made over a mixtape starts from whole pictures. Anything new that is laid needs a name `clear()` knows.
- The references themselves stay out of the repository.

# Football

- `football.rs`. Measured from six references, two of them lessons: the goal as filmed (or a photo a beat, the last four out of red into grey), the drop, one shot a beat for four bars, a cut to black with the tag while the song fades for 1.4 s.
- The signature is `overflow.bouncy-zoom`: fast at both cuts, almost still between, in and out in turn so the camera goes on over the cut. It is an effect and not keys, because a clip's own keys are not seen by motion blur. It is told the shot's `length`, and by `start` how much of it has played, so two pieces move as one.
- A video's shot is its first half and the same half backwards. The way back is a file (`concat_host::reverse`), so there are two steps: `bridge.prepare` with the same actions lays the edit out on a copy, collects what it lacks in `Run::wants` and writes it; `bridge.run` then finds the files by name. Without them the shots play forward and the note says so.
- Prepare and run have to start from the same timeline. To make it again in place of the last one, undo first, then prepare, then run (`Bridge.kt::makeFootball`).
- The second pieces are called `Football back`, the flashes and words `Football`. `mixtape::clear` knows the names of both styles, so either can be made over the other.
- A file's length is rounded to millionths and can come out a hair under its frames; the bin's entry is given the piece's length then, or the model refuses the window.

## Motion blur and outlines

- `motion_blur` puts `overflow.live-blur` last in a clip's chain, and `end_of` keeps it last when effects come after. It reads the frame before (`kept = true` on a package's pass): the engine keeps that picture per effect, frames played or exported in order need nothing, a frame drawn alone gets the one before drawn first (`PreviewSources::after`).
- It finds one move for the whole picture first (shift, turn, zoom), then what differs from it. A cut inside a file is told by how much is left unexplained and is not blurred. Known weak spot: repeating patterns under a hard shake.
- Characters come in without an outline. `outline: true` only when the person asked.

## Reframe

- `reframe` gives the timeline a frame and keeps the people of its videos in it, over `concat_footage::reframe::command`. It needs `clips.heads` on each video first, which keeps the shots too. Turned clips are left alone; a clip whose shape is the frame's is put back whole.
- The phone's panel is `ReframePanel.kt`; which clips it is for is `api/Reframe.kt`.

## Ideas from other editors

- `repeat_edit` (`twin.rs`): the shots of the clip `pattern`, from `clips.scenes`, are the slots; the other clips fill them, their wild moments where the pattern is wild. The pattern's sound is taken off and kept, the pattern goes.
- `live_photo`, `clones`, `collage` (`lively.rs`): made of cutout copies on lanes above, scale and place keys, masks. Each works best with the heads known (`clips.heads`): the character is not cut at its edges, a cell is cropped round the face.
- `doodle` (`doodle.rs`, drawn by `concat-text/src/doodle.rs`, written by `concat-host/src/doodles.rs`): a transparent ProRes 4444 `.mov` in the project's `doodles` folder, 15 frames a second, named by what is drawn, so the same drawing is the same file. It is written as the action runs, and not when only tried (`Run::dry`).
- Versions are no action but requests (`versions.keep`, `.list`, `.restore`, `.remove`; `concat-host/src/versions.rs`): `versions/<milliseconds>.json` in the project's folder. Going back is one undo step, and what it replaces is kept by itself, the last five of those.
