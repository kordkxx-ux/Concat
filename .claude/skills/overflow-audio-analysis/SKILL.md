---
name: overflow-audio-analysis
description: Beats, tempo, drop and force of a song in OverFlow, and edits timed to them. Use when working on beats.find, beats.lay, beat pulses, drop detection or anything that reacts to sound.
---

# Listening

## Where it is
- `concat-speech/src/beats*`: tempo, beats, downbeats, and the force of each beat and the drop (`analyse_force`).
- `concat-api/src/beats.rs`: `beats.find` (a job; `watch` also looks through the videos), `beats.lay` (the edit), `known_song` (what was heard before).
- `concat-footage/src/action.rs`: what moves in a video, per tenth of a second, and its own cuts. `beat_edit.rs` decides where pieces go.
- Phone: `ui/editor/Beats.kt`; `BeatsViewModel.hear` before anything that needs beats.

## Rules
- Times of a `BeatInfo` are the file's seconds. To the timeline: through the clip's start, source start and speed; in Rust `seen_at`.
- Facts are kept in the `Store` by file and stream and never found twice. Changing what is measured means raising `Fact::VERSION`.
- No language model for any of this.

## Tests
`cargo test -p concat-speech --features beats`, and `velocity_and_hits` in `concat-api`, which edits to a click track of 120 a minute.

## Goes wrong
- A song with no steady beat gives fewer than two beats: the phone says so and stops.
- Force is relative to the song, so 0.75 is "strong for this song", not loud.
