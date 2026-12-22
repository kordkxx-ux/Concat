---
name: overflow-timeline-intelligence
description: Read or judge an OverFlow project through project.look and project.check. Use when adding a read-only timeline tool, a new finding to the project critic, or when an AI provider, the phone or MCP has to understand the edit.
---

# Timeline intelligence

## Where it is
- `src/crates/concat-api/src/insight.rs`: both methods. `look()` answers one `LookTool`; `judged()` is the critic, plain arithmetic, no model.
- `src/crates/concat-api/src/summary.rs`: the timeline as an agent reads it. MCP uses the same (`concat_mcp::summary`).
- `message.rs`: `Request::ProjectLook`, `ProjectCheck`, `LookTool`, `Suggestion`. `contract.rs` names each method's reply.
- Phone: `ConcatApi.projectLook/projectCheck`, `ui/editor/Critic.kt`; what a service may call is in `ai/EditTools.kt`.
- MCP: `project_look`, `project_check` in `concat-mcp/src/tools.rs`.

## Rules
- Both only read. A suggestion carries its edit in `fix`, a wire `Command`; it runs only when a person presses the button or asked for it.
- Beats come from `beats::known_song`, action and scene cuts from `Action::known`. Both return nothing until `beats.find` with `watch` has run; say `known: false`, never guess.
- Times in replies are the timeline's seconds. Use `seen_at` and `source_at`: they follow speed curves.
- No file paths in `get_project_timeline`: it is sent to online services.

## Adding a finding
1. Measure it in `judged()` and call `found.add(kind, span, clips, [problem, explanation, suggestion], confidence, numbers, fix)`. Eight of a kind at most.
2. Give a `fix` only if it is one plain edit. `roll()` moves a cut and refuses without spare footage; a clip on a speed curve is not trimmed.
3. Add the kind to the doc comment of `Suggestion::kind`, three words `phoneCheck.<kind>`, `...Why`, `...Fix` to every locale, and a line to `WORDS` in `Critic.kt`.

## Tests
`cargo test -p concat-api --all-features --lib velocity_and_hits` lays a real edit out, breaks it, applies each fix and undoes all. Extend it with the new finding.

## Goes wrong
- A new method without a line in `contract.rs` fails `every_method_has_a_reply`; a new MCP tool needs a sample in `tools.rs`.
- `look: known false` on a song just added: nobody has listened yet, it is not an error.
