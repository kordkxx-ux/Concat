---
name: overflow-shake-engine
description: Tune, extend or debug OverFlow's shakes: the overflow.pro-shake rig, its impact envelope, beat repeat and the named shake presets. Use for any request about shake feel, a new shake preset or shake timing.
---

# Shakes

## Where it is
- The rig: `src/crates/concat-effects/packages/overflow.pro-shake/` (`effect.toml` knobs, `effect.wgsl`). Preview and export run the same shader.
- Presets: `android-native/app/src/main/assets/presets.json`, one per line, category `Shake`. The desktop includes the same file.
- Others with a move of their own: `shake-in` (lands and springs), `whip-shake`, `roll-shake`, `quake`, `handheld`, `bounce`, `concat.beat-shake`.

## The rig
- Reach: `across`, `down`, `push`, `tilt`, all under `amount`. Character: `wave` (steady) and `wild` (noise), `speed`, `smoothness` (low is jumps), `seed`, `phase`.
- Line: `aim` keeps it to `angle`; `crossing` mirrors the line every swing, an X.
- Hit: `attack`, `hold`, `settle` (0 never dies), `curve` (0 straight, 50 square, 100 fourth power), `length`, in thirtieths of a second. `bpm` starts a new hit on every beat, each thrown its own way.
- Time to a song's real beats is done with keys on `amount`: `EditorViewModel.pulse`, from `beats.find`.

## Rules
- Deterministic: everything comes from `frame.clip_time`, the knobs and `hash`. No state, no clock.
- A new knob goes at the end of both the manifest and `Params`, with a default that leaves old projects as they were.
- Prefer a preset over a new package. A new package must move in a way the rig cannot.

## Tests
- `cargo test -p concat-render --lib a_shake_builds` measures the envelope from rendered pictures.
- Look at it: render eight frames a twelfth of a second apart and lay them side by side; a shake that reads as nothing in stills is too weak.

## Goes wrong
- `probe()` runs a shader with its clip just begun, so `clip_time` is always 0 there: render a plan instead.
- Edges show: go through `through()`, which mirrors them.
