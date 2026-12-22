---
name: overflow-project-compatibility
description: Change what an OverFlow project file holds without breaking old projects, other versions or upstream Concat. Use when adding a document field, a command, an API method, an effect knob or a preset.
---

# Old projects stay whole

## Where it is
- `concat-doc/src/model/`: the document. `file/form.rs` how it is written, `model/check.rs` what is allowed, `commands/` every change to it.
- `concat-api/src/wire.rs`: the same commands as the phone, desktop and MCP send them. `contract.rs`, `message.rs`: methods.
- `concat-effects`: `[[replaces]]` carries an old package or an old set of knobs over.

## Adding a document field
1. A default that means "as before", left out of the file when it is the default.
2. `form.rs`, `check.rs` (a range), the command and its patch, `wire.rs`, `concat-mobile/src/view.rs`, `Model.kt`.
3. Flattening for the renderer: `concat-export/src/{flatten,resolve}.rs`.
4. Copying a clip lists every field: `crates/concat/src/studio/menus.rs`. The compiler finds it only when the desktop crate is built.

## Rules
- Unknown fields are kept, not dropped: `residual`. A project from a newer version opens in an older one without losing anything.
- Never change what an existing knob means. A new knob at the end, with a default that draws the old picture.
- Preset ids are kept as favourites: rename the name, not the id.
- The application id never changes: a new one is a new app without the old one's projects.
- Concat's credit stays in About, and its name and logo stay out of our builds.

## Tests
Round trip through save and open (`a_placement_with_an_anchor_and_eased_keys_is_kept` in `concat-api` is the pattern), undo after each new command, and `cargo test -p concat-doc`.
