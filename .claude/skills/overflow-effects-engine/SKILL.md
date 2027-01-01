---
name: overflow-effects-engine
description: Add or fix an OverFlow effect, transition or filter package: effect.toml plus WGSL, presets, frame repetition and shelves. Use for any new visual effect or when one renders wrong.
---

# Effect packages

## Where it is
- `src/crates/concat-effects/packages/<id>/`: `effect.toml` and `effect.wgsl`. Ours are `overflow.*`, Concat's `concat.*`. They are built in at compile time.
- `manifest.rs` reads the manifest, `shader.rs` wraps the shader, `catalogue.rs` holds them all.
- Presets, several packages with their knobs: `android-native/app/src/main/assets/presets.json`.

## Writing one
1. Search first: some 300 packages are there. A knob or a preset is often enough.
2. `struct Params` has the manifest's keys in the manifest's order.
3. `sample(uv)` reads the picture, `frame.size`, `frame.time`, `frame.clip_time`, `hash`, `luma` are given. `space = "display"` for looks drawn by eye, the default is linear light.
4. A shader sees one frame. Showing frames again is done where the frame is chosen: a `[repeat]` table naming the knobs, `Clip::repeat` in `concat-core`. A layer has no frames to repeat.
5. `intensity` names the knob a beat pulse and the strength slider move.

## Rules
- Write it yourself. No code from other people's plug-ins.
- Light past white has to survive, unless the look redraws the picture in inks of its own; those are listed by name in `every_look_carries_a_highlight_past_white`.
- One way out of anything with a loop, and out of any function called in one: set a value and return it at the end. An early `return` there has taken the device down on Windows' software renderer (Edit Shake, Live Motion Blur, Halation), and Linux never shows it.
- Never clamp a result below zero into view: `max(1.0 - c, 0.0)`.

## Tests
`cargo test -p concat-effects --lib` loads and compiles all of them; `cargo test -p concat-render --lib` runs each on the software GPU at its least, default and most. Then look at stills.
