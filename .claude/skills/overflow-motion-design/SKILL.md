---
name: overflow-motion-design
description: Work on a clip's Transform in OverFlow: position, scale, stretch, rotation, opacity, anchor point, keyframes, easing and auto keys, in the engine and on the phone. Use for anything that moves or animates a clip by its own properties, not by an effect.
---

# Transform and keyframes

## Where it is
- Engine: `concat-core/src/timeline.rs` (`Transform`, `pivot_shift`, `transform_at`), `animate.rs` (easing). `concat-render/src/plan.rs` turns it into geometry for both the GPU and the reference compositor.
- Document: `concat-doc` `Picture`: `Animated<f64>` for each property; `anchor_x/anchor_y` are plain numbers, not keyed.
- Wire: `setClipTransform`, `setClipKey` (`property`, `at` 0..1 of the clip, `value`, `ease`), `clearClipKey(s)`, `updateClip` with `anchor`.
- Phone: `api/Keys.kt` (`KeyEase`, `ClipKey`, `Placed`, `Placement`), `ui/editor/Transform.kt` (panel), `PreviewOverlay.kt` (box, handles, anchor), `EditorViewModel.place()`.

## Rules
- A keyed property ignores its base value. Never write `setClipTransform` for one that has keys: go through `EditorViewModel.place()`, which writes a key at the playhead instead.
- An easing belongs to the later key: how that key is reached from the one before. CSS cubic-bezier, four numbers.
- Offsets are shares of the frame, the anchor a share of the fitted picture from its centre.
- Moving the anchor must not move the picture: `Placement.anchoredAt` corrects the offset.

## Tests
- `cargo test -p concat-core anchor`, `cargo test -p concat-render reference`.
- `KeysTest.kt` checks the Kotlin sums against the engine's rules: `./gradlew testReleaseUnitTest -Psmoke=true`.

## Goes wrong
- The box and the picture part company: the Kotlin in `Keys.kt` no longer does what `pivot_shift` does. Change both.
- A new field in `Picture` also needs `file/form.rs`, `model/check.rs`, `concat-mobile/src/view.rs` and every full `ItemPatch` in the desktop crate (`studio/menus.rs` copies a clip field by field).
