---
name: overflow-audio-analysis
description: Beats, tempo, drop, force, kicks, snares and bands of a song in OverFlow, and edits and effects timed to them. Use when working on beats.find, beats.lay, hits.find, effects.react, beat pulses, drop detection or anything that reacts to sound.
---

# Listening

## Where it is
- `concat-speech/src/beats*`: tempo, beats, downbeats, and the force of each beat and the drop (`analyse_force`).
- `concat-api/src/beats.rs`: `beats.find` (a job; `watch` also looks through the videos), `beats.lay` (the edit), `known_song` (what was heard before).
- `concat-footage/src/action.rs`: what moves in a video, per tenth of a second, and its own cuts. `beat_edit.rs` decides where pieces go.
- `concat-footage/src/hits.rs`: kicks, snares and how loud the low end, middle and top are (`Hits`). `hits/lines.rs` is written by `src/scripts/hits.py`, which fits it to drum samples laid under music and says how it does on kits it has not seen; `--check` only says.
- `concat-footage/src/react.rs`: hits or loudness into keys (threshold, attack, release). `concat-api/src/react.rs`: `hits.find` (a job), `effects.react` and the bridge's `react`, which put them on a knob as plain keys, or with `property` on the clip's own scale, position, rotation, opacity or volume. `hits.cancel` stops the listening.
- Phone: `ui/editor/Beats.kt`; `BeatsViewModel.hear` before anything that needs beats. `ui/editor/ReactPanel.kt` ties any knob to the hits, `api/React.kt` holds what it needs to know of the document (the ready tricks are `TRICKS`), and `drawDrums` in `Timeline.kt` shows the hits.

## Rules
- Times of a `BeatInfo` are the file's seconds. To the timeline: through the clip's start, source start and speed; in Rust `seen_at`.
- Facts are kept in the `Store` by file and stream and never found twice. Changing what is measured means raising `Fact::VERSION`.
- No language model for any of this.

- A change to what `hits.rs` tells of a candidate (`told`) needs `hits.py` run again and `Hits::VERSION` raised.

## Tests
`cargo test -p concat-footage --lib -- hits react`, and `an_effect_follows` in `concat-api`: from the sound to the preview and the export.
`cargo test -p concat-speech --features beats`, and `velocity_and_hits` in `concat-api`, which edits to a click track of 120 a minute.

## Goes wrong
- A song with no steady beat gives fewer than two beats: the phone says so and stops.
- Force is relative to the song, so 0.75 is "strong for this song", not loud.
- A clap counts as a snare. A voice's hiss can pass for a snare and a plucked bass for a kick: the threshold and moving a key are the answers.
- A clip that starts between two frames shows its keys up to half a frame late.
