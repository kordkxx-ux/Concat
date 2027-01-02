// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! The tools: which API method or edit command each one is, and what an
//! agent is told about it.
//!
//! Every tool is a [`concat_api::Request`] in the end. Most are one method
//! or one edit command as it is, their arguments that request's fields and
//! their schema cut from the API's ([`crate::schema`]); a handful compose,
//! as captions are a batch of titles and waiting on an export is asking its
//! status until it ends, and say so. None decides what an edit means.
//!
//! Names are stable: an agent's instructions and a user's allow-list name
//! them. A tool is added, never renamed; a removed one would be a version
//! bump of this server.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use concat_api::{ApiError, ErrorCode, Request};
use serde_json::{Map, Value, json};

use crate::backend::Backend;
use crate::schema::Schemas;
use crate::summary;

/// The longest preview side handed back when the agent names no size: a
/// frame an agent can look at without a 4K PNG in its context.
const PREVIEW_SIDE: f64 = 1280.0;
/// How often a wait asks how an export stands.
const POLL: Duration = Duration::from_millis(250);
/// How long `export_wait` waits when told nothing, and at most.
const WAIT_DEFAULT: f64 = 60.0;
const WAIT_LONGEST: f64 = 600.0;
/// How many places `export_wait` counts an export's stages in, each an
/// equal share of the one figure it reports for the whole job.
const STAGE_PLACES: f64 = 6.0;

/// Where `stage` falls among [`STAGE_PLACES`], from 0: the analyses an
/// export may start with - "cutout" while masks are found, "stabilize"
/// while shake is measured, "voice" while voices are set apart - then each
/// stage the exporter reports - "rendering" (or "rendering in software",
/// going again after the hardware encoder stopped, or "rendering in h264",
/// where the codec asked for cannot be written), "mixing audio",
/// "muxing" - in the words the API reports them in. A stage this build
/// has no word for, or none yet, is counted as the first.
fn stage_place(stage: &str) -> f64 {
    match stage {
        "cutout" => 0.0,
        "stabilize" => 1.0,
        "voice" => 2.0,
        "rendering" | "rendering in software" | "rendering in h264" => 3.0,
        "mixing audio" => 4.0,
        "muxing" => 5.0,
        _ => 0.0,
    }
}

/// What a tool does with its arguments.
#[derive(Clone, Copy, Debug)]
pub enum Action {
    /// An API method, its arguments the method's params.
    Method {
        /// The method's name, `area.verb`.
        method: &'static str,
        /// What the reply is shown as.
        reply: Reply,
    },
    /// One edit command on a project: `edit.apply` with the command's
    /// fields as arguments, beside the project's `path`.
    Command {
        /// The command's `op`.
        op: &'static str,
    },
    /// `version`, with how this server reaches Concat added.
    Version,
    /// `project.get`, summarised.
    TimelineRead,
    /// Titles at the given times, as one batch.
    Captions,
    /// `export.status` until the job ends or the time is up.
    ExportWait,
    /// `updateClip` with only a mask.
    Mask,
    /// `preview.frame`, as an image.
    PreviewFrame,
}

/// How a reply is shown to the agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// As the API sent it.
    Raw,
    /// An editor view, as [`summary::view`].
    Summary,
}

/// One tool.
#[derive(Clone, Debug)]
pub struct Tool {
    /// The name an agent calls it by.
    pub name: &'static str,
    /// The name a person is shown.
    pub title: &'static str,
    /// What the agent is told: what it does, its units, its ranges.
    pub description: &'static str,
    /// Changes nothing.
    pub read_only: bool,
    /// May remove or overwrite something.
    pub destructive: bool,
    /// Calling it twice is calling it once.
    pub idempotent: bool,
    /// What it does.
    pub action: Action,
}

const fn method(
    name: &'static str,
    title: &'static str,
    description: &'static str,
    method: &'static str,
    reply: Reply,
) -> Tool {
    Tool {
        name,
        title,
        description,
        read_only: false,
        destructive: false,
        idempotent: false,
        action: Action::Method { method, reply },
    }
}

const fn command(
    name: &'static str,
    title: &'static str,
    description: &'static str,
    op: &'static str,
) -> Tool {
    Tool {
        name,
        title,
        description,
        read_only: false,
        destructive: false,
        idempotent: false,
        action: Action::Command { op },
    }
}

impl Tool {
    const fn reading(mut self) -> Tool {
        self.read_only = true;
        self.idempotent = true;
        self
    }

    const fn destroying(mut self) -> Tool {
        self.destructive = true;
        self
    }

    const fn idempotent(mut self) -> Tool {
        self.idempotent = true;
        self
    }
}

/// Every tool, in the order `tools/list` gives them.
pub fn catalogue() -> Vec<Tool> {
    use Reply::{Raw, Summary};
    vec![
        Tool {
            name: "concat_version",
            title: "Concat version",
            description: "What this Concat speaks: the API version, the build, its capabilities, and how this MCP server reaches it (`mcp.mode`: \"window\" when it goes through the open Concat window's server, \"headless\" when it runs the editor engine itself). Call it first if unsure what is available.",
            read_only: true,
            destructive: false,
            idempotent: true,
            action: Action::Version,
        },
        method(
            "project_list",
            "Recent projects",
            "The projects this machine opened most recently, newest first: each one's folder `path`, name, frame size and rate. A project is a folder; every other project tool names it by that `path`.",
            "project.list",
            Raw,
        )
        .reading(),
        method(
            "project_create",
            "Create a project",
            "Creates a project folder named `name` inside the existing directory `location`, and opens it. `video` sets the frame and rate (1920×1080 at 30 fps when absent). Returns the project summary; its folder is `location/name`, which is the `path` later tools take. Refuses a folder that already holds a project.",
            "project.create",
            Summary,
        ),
        method(
            "project_open",
            "Open a project",
            "Opens a project folder so it can be read and edited. Opening one already open returns it as it stands, unsaved edits included. Refused when the Concat window has that project open. Returns the project summary.",
            "project.open",
            Summary,
        )
        .idempotent(),
        method(
            "project_save",
            "Save a project",
            "Writes an open project's document to its folder; edits are only in memory until this is called. `name` renames the project as it saves.",
            "project.save",
            Raw,
        )
        .idempotent(),
        method(
            "project_close",
            "Close a project",
            "Closes an open project. With `save: true` it is saved first; otherwise unsaved edits are dropped.",
            "project.close",
            Raw,
        )
        .destroying(),
        Tool {
            name: "timeline_read",
            title: "Read the timeline",
            description: "An open project's active timeline as a compact summary: frame size and fps, the lanes (`tracks`, top to bottom, with their ids), every clip in time order with its id, kind, track, start, duration and end in seconds and whatever is not at its default (speed, volume, opacity, transform, effects, keyframed properties, text), and the media bin with each item's id. Read this to learn the ids other tools need.",
            read_only: true,
            destructive: false,
            idempotent: true,
            action: Action::TimelineRead,
        },
        method(
            "project_get",
            "Get the whole project",
            "An open project's full state: every timeline, clip field, media item and setting, as the editor holds it. Large; `timeline_read` is usually enough.",
            "project.get",
            Raw,
        )
        .reading(),
        method(
            "project_set_video",
            "Set frame size and rate",
            "Sets the active timeline's frame (width, height in pixels) and rate (rateNum/rateDen frames a second, e.g. 30000/1001 for 29.97) as one undoable edit.",
            "project.setVideo",
            Summary,
        ),
        method(
            "media_probe",
            "Probe a media file",
            "Reports what is inside a video, audio or image file - duration in seconds, streams, frame size and rate, codecs - without changing any project.",
            "media.probe",
            Raw,
        )
        .reading(),
        method(
            "media_import",
            "Import media",
            "Adds a file (an absolute path) to an open project's media bin, as dropping it on the window does. The new item's id is the summary's `createdId`; place it on the timeline with `clip_add`. Importing a path already in the bin changes nothing.",
            "media.import",
            Summary,
        )
        .idempotent(),
        method(
            "edit_apply",
            "Apply an edit",
            "Applies any one edit command to an open project, as one undoable step. `command` is an object tagged by `op` - every edit the window can make is one, with the same limits and refusals; the typed tools below are the common ones. `{\"op\": \"batch\", \"commands\": [...]}` applies several commands as one atomic, undoable step: all land or none does, and `createdId` is the last id minted inside. A refusal comes back as the sentence the window would show, with nothing changed. Returns the project summary; a command that creates something puts its id in `createdId`.",
            "edit.apply",
            Summary,
        ),
        method(
            "version_keep",
            "Keep a version",
            "Keeps the edit as it stands under a `name`, to go back to on any day; undo goes only as far as this session. Answers with every version kept.",
            "versions.keep",
            Raw,
        ),
        method(
            "versions_list",
            "List versions",
            "The versions kept of a project, newest first: `id`, `name`, when (`at`, milliseconds since 1970), `clips` and `seconds`.",
            "versions.list",
            Raw,
        )
        .reading(),
        method(
            "version_restore",
            "Go back to a version",
            "Makes the edit what it was in a version, as one undoable step. What it replaces is kept as a version too.",
            "versions.restore",
            Summary,
        ),
        method(
            "edit_undo",
            "Undo",
            "Steps an open project's history back one edit (a batch is one edit).",
            "edit.undo",
            Summary,
        ),
        method(
            "edit_redo",
            "Redo",
            "Steps an open project's history forward one edit.",
            "edit.redo",
            Summary,
        ),
        command(
            "clip_add",
            "Place a clip",
            "Places a clip of a media item (`mediaId`, from the bin) on a lane (`trackId`, from `timeline_read`) starting at `start` seconds. Its length is the media's (5 s for a still). `ripple: true` pushes later clips on that lane right instead of overlapping them. The new clip's id is `createdId`.",
            "addClip",
        ),
        command(
            "clips_add_sequence",
            "Place clips end to end",
            "Lays several media items (`mediaIds`, from the bin, in order) end to end starting at `start` seconds, each its media's length (5 s for a still), in one undoable step. With no `trackId` they go on the lowest lane free for the whole run; on a named lane, `ripple: true` makes room as a drop does. `createdId` is the last clip's id; `timeline_read` lists the rest.",
            "addClipsInSequence",
        ),
        command(
            "clip_trim",
            "Trim a clip",
            "Moves one edge of a clip by `delta` seconds of timeline: `edge` \"start\" with a positive delta shortens it from the head (the picture does not slide), \"end\" with a positive delta lengthens it. A clip is never shorter than 1/60 s or longer than its media allows. `ripple: true` closes or opens the gap behind it on that lane, and on the main lane the other lanes follow while the timeline's linkage is on (`timeline_linkage`).",
            "trimClip",
        ),
        command(
            "clips_split",
            "Split clips",
            "Cuts each named clip in two at `time` seconds on the timeline. The first part keeps the id; the second gets a new one. Clips the time does not fall inside are left alone.",
            "splitClips",
        ),
        command(
            "clips_move",
            "Move clips",
            "Moves clips in one undoable step: each to a new `start` (seconds, at least 0) and `trackId`. Unknown ids are skipped.",
            "moveClips",
        ),
        command(
            "clips_move_to_new_lane",
            "Move clips onto a new lane",
            "Moves clips onto a lane made for them, in one undoable step: each to a new `start` (seconds), the lane on top or with `bottom: true` under every other. Its id is `createdId`. A move that lands no clip makes no lane.",
            "moveClipsToNewTrack",
        ),
        command(
            "clips_remove",
            "Delete clips",
            "Deletes clips from the active timeline. `ripple: true` closes the gaps they leave on their lanes, and on the main lane the other lanes follow while the timeline's linkage is on (`timeline_linkage`); false leaves the gaps.",
            "removeClips",
        )
        .destroying(),
        command(
            "clip_update",
            "Change a clip",
            "Changes only the fields given in `patch`: volume (gain, 1 is unchanged, may exceed 1), fadeIn/fadeOut (seconds), opacity (0-1), muted, flipH/flipV, blend (normal, multiply, screen, add, lighten, darken, overlay, soft_light, hard_light, color_dodge, color_burn, difference, exclusion, subtract, color or luminosity), crop (fractions off each edge, null to remove), videoEffects and filters (the whole chain: a list of {id, params}; ids from `effects_list`), transitionIn ({id, duration} on the cut into the clip, null to remove), text (a title's style, null to remove), masks (see `clip_masks`), background (the clip's own background, null to follow the timeline's) and audioStream.",
            "updateClip",
        ),
        Tool {
            name: "clip_masks",
            title: "Mask a clip",
            description: "Sets a clip's masks, top first; an empty list takes them all off. Each is {source: {kind: \"shape\", shape, width, height, roundness}, mode, x, y, rotation, scale, feather, expand, opacity, invert}. `shape` is linear, mirror, circle, rectangle, heart or star; `mode` (add, subtract, intersect, none) is how it joins the masks above it; `x`/`y` move its centre as fractions of the picture's width/height (positive right/down); `width`/`height` and `expand` are fractions of the picture's shorter side; `rotation` in degrees; `feather`, `opacity` and `roundness` 0-1; `invert` keeps the outside. Fields left out take a new circle's. Give an `id` to key it later with `mask_key_set`.",
            read_only: false,
            destructive: false,
            idempotent: true,
            action: Action::Mask,
        },
        command(
            "mask_key_set",
            "Key a mask",
            "Animates one of a clip's masks: puts a key on `number` (x, y, rotation, scale, feather, expand, opacity, width, height, roundness) of the mask `maskId` at `at`, a fraction of the clip's length from 0 to 1, holding `value`. A key already within a hair of `at` is replaced. `ease` as `keyframe_set`'s.",
            "setMaskKey",
        ),
        command(
            "clip_stabilize",
            "Stabilize a clip",
            "Takes the camera's shake out of a video clip, or with `stabilize: null` stops. `smoothness` 0-1 (low keeps pans and removes jitter, high leaves only the slowest moves), `maxZoom` (at least 1) is how far the picture may be enlarged to hide the moving edges, `tripod: true` locks the frame entirely. `stabilize_prepare` then measures the shake, so a preview shows the clip steadied; an export measures it first by itself.",
            "setClipStabilize",
        ),
        command(
            "clip_frame",
            "Fit or fill the frame",
            "Sizes a picture to the frame in one step: `framing` \"fit\" shows all of it (bars where the shapes differ), \"fill\" covers the frame and crops the overhang. Where the clip's scale is keyframed, the key goes at `at` (a fraction of the clip, 0-1).",
            "frameClip",
        ),
        command(
            "timeline_background",
            "Set the background",
            "Sets what shows behind pictures that do not cover the frame, on a whole timeline (`timelineId` from `timeline_read`): `{\"kind\": \"none\"}` (black), `{\"kind\": \"blur\", \"amount\": 0-1}` (the clip itself, enlarged and blurred), `{\"kind\": \"color\", \"color\": \"#rrggbb\"}` or `{\"kind\": \"image\", \"mediaId\": ...}`. One clip's own background is `clip_update`'s `background`.",
            "setTimelineBackground",
        ),
        command(
            "timeline_linkage",
            "Link the lanes to the main one",
            "Turns linkage on or off for a timeline (`timelineId` from `timeline_read`, `on`). On - the default - a ripple on the main lane (the lowest one with a picture) moves the other lanes with it: clips after the edit follow, a clip running across it stays, and a title wholly over footage a ripple delete removed goes with it. Off, a ripple moves only its own lane.",
            "setTimelineLinkage",
        ),
        command(
            "clip_transform",
            "Place, scale or rotate a clip",
            "Sets a picture's placement; only the fields given change. scale 0.05-8 (1 fits the frame), offsetX/offsetY as fractions of the frame's width/height from the centre (positive is right/down, within ±3), rotation in degrees, stretchX/stretchY 0.1-10.",
            "setClipTransform",
        ),
        command(
            "clip_speed",
            "Change a clip's speed",
            "Plays a clip faster or slower: `speed` from 0.0625 to 16 (2 is double speed). The same stretch of source is kept, so the clip's length on the timeline changes.",
            "setClipSpeed",
        ),
        command(
            "title_add",
            "Add a title",
            "Places a title (text over the picture) at `start` seconds for `duration` seconds (4 s when absent). `style` sets the words and look - `content`, `fontFamily`, `fontSize` (fraction of frame height, 0.09 by default), `fontWeight` (100-900), `color` (\"#rrggbb\"), `align`, `background`, `strokeWidth`... - and needs only the fields that differ from the default. `offsetY` places it vertically as a fraction of frame height from the centre (positive is down). With no `trackId` and `above: true` it lands on a lane above the picture. The new clip's id is `createdId`. To give some of its words a look of their own afterwards, use `title_style_words`.",
            "addTextClip",
        ),
        command(
            "title_style_words",
            "Style some of a title's words",
            "Gives some of a title's words a look of their own, as dragging over them in the window's Text tab does: the characters `start` to `end` (counted in characters of the title's text, not bytes; `end` is one past the last) wear each field of `patch` - `color` (\"#rrggbb\"), `fontWeight` (100-900), `italic`, `underline`, `strikethrough`, `fontScale` (a multiple of the title's size, 0.1-10) and `strokeColor` - over the title's own look. Fields left out stay as they were on those characters; the rest of the title is untouched and keeps following its style. Typed words carry these looks along. `timeline_read` lists them as the clip's `textRuns`.",
            "styleTextRange",
        ),
        command(
            "title_clear_word_styles",
            "Clear words' own looks",
            "Gives a title's words back to its own look: every look of their own between the characters `start` and `end`, or on all of its words when they are left out.",
            "clearTextStyles",
        ),
        Tool {
            name: "captions_add",
            title: "Add captions",
            description: "Places a run of captions in one undoable step: one title per entry, from `start` to `end` seconds, on a caption lane of their own above the picture (its id is `createdId`; restyle them all at once with `edit_apply` and a `setCaptionLook` command). `style` applies to all of them (its `content` is ignored); without one they look like the window's captions - Hanken Grotesk, weight 600, 0.04 of the frame high. `offsetY` is where they sit, as a fraction of frame height from the centre: 0.35 (the default) is near the bottom, 0 the middle, -0.35 the top.",
            read_only: false,
            destructive: false,
            idempotent: false,
            action: Action::Captions,
        },
        command(
            "keyframe_set",
            "Set a keyframe",
            "Animates a clip: puts a key on `property` (scale, offsetX, offsetY, rotation, stretchX, stretchY, opacity, volume; a mask's numbers are `mask_key_set`'s) at `at`, a fraction of the clip's length from 0 (its start) to 1 (its end), holding `value` in the property's own units - the number the inspector shows. A key already within a hair of `at` is replaced. `ease` is how the value is approached: [x1, y1, x2, y2] like a CSS cubic-bezier, linear when absent.",
            "setClipKey",
        ),
        command(
            "keyframe_clear",
            "Remove a keyframe",
            "Removes the key on `property` at `at` (a fraction of the clip's length), if there is one.",
            "clearClipKey",
        )
        .destroying(),
        command(
            "effect_layer_add",
            "Add an effect layer",
            "Places an effect or look as a layer over the timeline: from `start` for `duration` seconds (5 s when absent), it treats everything beneath it. `effectId` is a package id from `effects_list`; the layer's opacity (via `clip_update`) is how strongly it applies. To put an effect on one clip instead, set that clip's `videoEffects` with `clip_update`. With `sound: true` and an \"audio\" package it is a sound layer (kind \"soundLayer\"): its chain, in the clip's `filters`, treats the mix of everything audible for its span, its opacity the wet/dry and its fades the ramps.",
            "addLayerClip",
        ),
        command(
            "effect_key_set",
            "Animate an effect parameter",
            "Puts a key on one parameter (`key`, from `effects_list`) of one effect in a clip's chain (`entry`, its index in the clip's videoEffects, from 0) at `at` (a fraction of the clip's length, 0-1), holding `value` in the parameter's own units. Keep the value within the range `effects_list` gives.",
            "setEffectKey",
        ),
        command(
            "track_add",
            "Add a lane",
            "Adds a lane to the active timeline: on top, or with `bottom: true` under every other. Its id is `createdId`.",
            "addTrack",
        ),
        method(
            "effects_list",
            "List effects",
            "Every effect package this build has - id, name, kind (\"effect\", \"filter\", \"audio\", \"transition\" or \"generator\"), category and each parameter's key, range, default and unit - so an effect chain, a layer or a transition can be built correctly. `kind` narrows the list.",
            "catalogue.list",
            Raw,
        )
        .reading(),
        method(
            "project_cover",
            "Write the project's cover",
            "Writes the project's cover to `output` as a PNG: the picture or frame set with `edit_apply` and a `setCover` command ({\"kind\":\"frame\",\"time\":s} or {\"kind\":\"picture\",\"path\":file}), or with none a frame early in the edit. `width` and `height` default to the timeline's.",
            "project.cover",
            Raw,
        ),
        method(
            "clips_bounds",
            "Where titles and shapes are drawn",
            "Each title's and shape's painted block in the active timeline, as the renderer measured it: `width` and `height` as fractions of the frame, and `offsetX`/`offsetY`, where the block's centre sits from the clip's position. Sizes are before the clip's scale.",
            "clips.bounds",
            Raw,
        )
        .reading(),
        method(
            "project_look",
            "Look at one thing in the edit",
            "One read-only look at an open project. `tool` is one of: `get_project_timeline`, `get_track_details`, `get_clip_properties`, `get_clip_keyframes`, `get_audio_beat_map` (a song's beats, tempo and drop in the timeline's seconds), `get_scene_analysis` (where the footage of a clip changes shot by itself), `get_motion_analysis` (how much moves in a clip, and when most), `get_effect_stack`. All but the first take the lane's or clip's `id`. Beats, scenes and motion say `known: false` until the song has been listened to and the footage watched.",
            "project.look",
            Raw,
        )
        .reading(),
        method(
            "project_check",
            "Find what could be better",
            "What the app's own check finds wrong with an open project: cuts that miss the beat, black gaps, flashes of another shot, choppy slow motion, bars, a drop with nothing on it, text gone too soon. Each has its time, problem, explanation, suggestion and confidence and, where there is a plain one, `fix`: a command for `edit_apply`. It changes nothing; apply a fix only when the person agreed to it.",
            "project.check",
            Raw,
        )
        .reading(),
        method(
            "beats_find",
            "Listen to a song",
            "Listens to a clip's sound for its beats, tempo and drop, as a job: returns at once with a `job` id; follow it with `export_status` until its state is `done`. With `watch: true` the videos are looked through too, for where something happens in them. It is kept, so it is done once. `project_look` with `get_audio_beat_map` then reads the beats, and `bridge_run` times head bumps and mixtapes to them.",
            "beats.find",
            Raw,
        ),
        method(
            "stabilize_prepare",
            "Measure stabilized clips' shake",
            "Measures the shake of every clip `clip_stabilize` was used on, as a job: returns a `job` id; follow it with `export_status`. Until then a clip shows as shot; an export does this first by itself. New settings need no new measurement, a longer clip does.",
            "stabilize.prepare",
            Raw,
        ),
        method(
            "stabilize_cancel",
            "Stop measuring shake",
            "Stops a `stabilize_prepare` job; what was measured is kept.",
            "stabilize.cancel",
            Raw,
        ),
        method(
            "stabilize_status",
            "See how stabilized clips stand",
            "Every stabilized clip: whether it is `measured`, the `zoom` it is drawn at, the zoom `needed` to steady all of it (more than `zoom` where `maxZoom` held it back) and its `shake` as shot.",
            "stabilize.status",
            Raw,
        )
        .reading(),
        method(
            "voice_prepare",
            "Set voices apart",
            "Splits the sound of every clip that asks for it and is not split yet, as a job: returns a `job` id; follow it with `export_status`. A clip asks with `edit_apply` and `setClipVoice`: `voice` is `{kind, voice, background}`, `kind` \"vocals\" (singing from music) or \"speech\" (talking from noise), the other two their gains - voice 0 and background 1 takes the singer out of a song. Until this has run the clip plays whole; an export runs it first by itself. Vocals download 39 MB the first time.",
            "voice.prepare",
            Raw,
        ),
        method(
            "voice_cancel",
            "Stop setting voices apart",
            "Stops a `voice_prepare` job; files already split stay split, the one in hand is begun again next time.",
            "voice.cancel",
            Raw,
        ),
        method(
            "sounds_list",
            "List sounds",
            "The sound library: whooshes, impacts, risers, ambience and music of Concat's (`own` false) and the person's own, each with its `id`, name, category, seconds and, once it is on this device, its `file`. `listed` false means Concat's list was never fetched here: `sounds_refresh` fetches it.",
            "sounds.list",
            Raw,
        )
        .reading(),
        method(
            "sounds_refresh",
            "Fetch the list of sounds",
            "Fetches the list of Concat's sounds from the network, as a job: returns a `job` id; follow it with `export_status`, then read `sounds_list`.",
            "sounds.refresh",
            Raw,
        ),
        method(
            "sounds_fetch",
            "Download a sound",
            "Downloads one sound of `sounds_list` by its `id`, as a job: returns a `job` id; follow it with `export_status`. `sounds_place` then lays it.",
            "sounds.fetch",
            Raw,
        ),
        method(
            "sounds_cancel",
            "Stop a sound's download",
            "Stops a `sounds_fetch` job; the sound comes the next time it is asked for.",
            "sounds.cancel",
            Raw,
        ),
        method(
            "sounds_place",
            "Lay a sound",
            "Lays a downloaded sound (`id`) on the timeline at `start` seconds, on the lane `trackId` or the first free one; the project gets its own copy. One step to undo; `created` is the clip.",
            "sounds.place",
            Summary,
        ),
        method(
            "duck_find",
            "Listen for speech over music",
            "Listens for speech in the clips that play over music, as a job: returns a `job` id; follow it with `export_status`. `clipIds` is every clip of the music; `voiceIds` the clips that speak, or none for every other clip heard. It is kept with each file. `duck_lay` then turns the music down.",
            "duck.find",
            Raw,
        ),
        method(
            "duck_cancel",
            "Stop listening for speech",
            "Stops a `duck_find` job; files already listened to are not listened to again.",
            "duck.cancel",
            Raw,
        ),
        method(
            "duck_lay",
            "Turn music down under speech",
            "Turns the music (`clipIds`) down while somebody speaks over it, by volume keys in one step to undo, after `duck_find` with the same clips. `level` is what is left of its volume, 0 to 1 (0.25 by default); `fade` the seconds down and back (0.3). It replaces the volume keys the music had, so it can be laid again at another level.",
            "duck.lay",
            Summary,
        ),
        method(
            "hits_find",
            "Find a song's kicks and snares",
            "Listens to a clip's sound for its kicks and snares and for how loud its low end, middle and top are, as a job: returns a `job` id; follow it with `export_status`. It is kept, so it is done once. Then `effect_react`, or `bridge_run`'s `react` (clip, index, param and the same settings), ties a knob of an effect to them; with `property` in place of index and param, a number of the clip itself, such as its `scale`.",
            "hits.find",
            Raw,
        ),
        method(
            "hits_cancel",
            "Stop listening for drums",
            "Stops a `hits_find` job; nothing of what it heard is kept.",
            "hits.cancel",
            Raw,
        ),
        method(
            "effect_react",
            "Tie an effect to the sound",
            "Makes one knob (`key`) of the effect at `entry` on a clip follow the sound over it: `react.part` is `kick`, `snare`, `low`, `mid` or `high`, with `strength` and `threshold` 0 to 100, and `attack` and `release` in seconds. Needs `hits_find` on the song first. It lays ordinary keys in place of those there, so they can be changed one by one, and takes one undo.",
            "effects.react",
            Raw,
        ),
        method(
            "clips_heads",
            "Find the heads in a clip",
            "Looks through a video or a picture (`clipId`) for whose head is where, as a job: returns a `job` id; follow it with `export_status`. It is kept with the file. A video needs it before `bridge_run`'s `head_bump`; a picture does not. Real faces are found surely; drawn and covered ones only by their outline, or not at all - then give `head_bump` a `place`.",
            "clips.heads",
            Raw,
        ),
        method(
            "heads_cancel",
            "Stop looking for heads",
            "Stops a `clips_heads` job; what it had found by then is not kept.",
            "heads.cancel",
            Raw,
        ),
        method(
            "clips_track",
            "Follow something in a clip",
            "Follows one thing through a clip's picture, before and after `at`, as a job: returns a `job` id; follow it with `export_status`, whose `track` then has its `id`, the share of the clip it is `seen` in and where it is `lost`. It changes nothing: `bridge_run`'s `attach` and `attach_effect` take the `id`. Where it went wrong, ask again with `fixes`.",
            "clips.track",
            Raw,
        ),
        method(
            "track_cancel",
            "Stop following",
            "Stops a `clips_track` job; nothing of it is kept.",
            "track.cancel",
            Raw,
        ),
        method(
            "bridge_run",
            "Edit by name",
            "Edits an open project with plain actions in the timeline's seconds: `actions` is a list, each with `do` and that action's own fields. Clips: `move_clip`, `trim_clip`, `split_clip`, `remove_clips`, `set_speed`. Place: `set_transform` (x, y, scale, scale_x, scale_y, rotation, opacity, anchor_x, anchor_y, mirror, fill). Keys: `set_keys`, `move_key`, `remove_keys` with a `curve` of `linear`, `smooth`, `ease_in`, `ease_out`, `overshoot` or `snap`. Effects: `add_effect`, `set_effect`, `remove_effect`, `move_effect`, `set_effect_keys`; `catalogue_list` has every id and knob. `shake` by name. `head_bump` makes a head nod to the song while the body stays (presets `soft_head_bob`, `hard_head_bump`, `side_to_side`, `bass_impact`, `aggressive_mixtape`, `smooth_bounce`, `anime_head_bump`). `attach` makes a title, sticker or video go along with what `clips_track` followed in another clip; `attach_effect` works an effect only where that is, such as a blur over a face. `add_transition` over a cut, `add_text`. `duplicate_over` lays a copy on a lane over the clip, with `cutout` the character alone; `cutout_in` brings a clip's character in cut out over the clip before, their background with the cut; `face_zoom` flies from face to face. `motion_blur` follows what moved in the picture and smears that, on `clips` or on every one. `reframe` keeps the people of videos in the frame when the footage is another shape, on `clips` or on every one, with `width` and `height` giving the timeline that frame in the same step; run `clips_heads` on each video first. `mixtape` makes the whole edit out of the clips and the song: a question under pictures whose heads nod, the drop, then a new shot about every beat (`pace`: `song`, `beat`, `two_beats`); `second_wave` adds a screen, a silhouette, one more nodding picture and another drop, `mirror` turns the pictures before a drop round on every beat. `football` makes one too: the goal, or a photo a beat, then from the drop a shot a beat that zooms and plays there and back; run `bridge_prepare` with the same actions first. `repeat_edit` cuts the clips as the video `pattern` is cut and keeps its sound; run `clips_scenes` on it first. `live_photo` moves photos as if the camera did, the character nearer than what is behind. `clones` puts copies of a character beside them or as a trail, each a moment later. `collage` shows 2 to 9 clips at once, popping in one by one or on the beats. `doodle` draws lines by hand over the picture that draw themselves: circle a face, point an arrow. Each action is checked and says how it went; those that can be done are done together, as one step to undo. `dryRun: true` changes nothing.",
            "bridge.run",
            Raw,
        ),
        method(
            "bridge_prepare",
            "Write what an edit needs",
            "Writes the videos' ways back that `bridge_run` with the same `actions` would show, as a job: returns a `job` id; follow it with `export_status`. The edit does not change.",
            "bridge.prepare",
            Raw,
        ),
        method(
            "bridge_cancel",
            "Stop preparing",
            "Stops a `bridge_prepare` job; the files written by then are kept.",
            "bridge.cancel",
            Raw,
        ),
        method(
            "shapes_list",
            "List stickers",
            "Every card on the Stickers page, in order: its `id` and the `style` it places. Lay one with `edit_apply` and an `addShapeClip` command carrying the card's style, so it lands as the editor's own card would.",
            "shapes.list",
            Raw,
        )
        .reading(),
        method(
            "template_list",
            "List templates",
            "The template library: each template's folder, name and the slots (placeholder media ids) a project made from it must fill.",
            "template.list",
            Raw,
        )
        .reading(),
        method(
            "template_instantiate",
            "Make a project from a template",
            "Makes a project from a template - `template` (its folder), `location` and `name` as for `project_create` - with every slot filled by a file (`fills`: [{mediaId, file}]). Opens it and returns its summary.",
            "template.instantiate",
            Summary,
        ),
        method(
            "export_start",
            "Start an export",
            "Starts rendering an open project's active timeline to `output` (an .mp4 path), as the window's Export does. Returns at once with a `job` id; follow it with `export_wait` or `export_status`. Optional: crf (quality, lower is better, 20 by default), preset (x264 speed, \"medium\"), width/height, rateNum/rateDen, codec (\"h264\", \"hevc\" or \"av1\"; \"gif\" to a .gif; \"png\" to a .png of the one frame at `from`), bitrateKbps in place of crf, target (\"tiktok\", \"reels\" or \"shorts\": sets size, rate and bitrate), from/to (seconds, to write only that stretch), fallback (H.264 where the codec cannot be written here), tenBit, colorRange, hdr. One export runs at a time; another is refused as busy, or with `queue: true` waits its turn. `export_plan` says beforehand what the same arguments come to.",
            "export.run",
            Raw,
        ),
        method(
            "export_plan",
            "Plan an export",
            "What `export_start` would write for the same arguments, without writing it: size, frame rate, codec, bitrate, frames, `duration`, about how many `bytes`, and `notes` on what stands in the way of the `target` (too long, too large, the wrong shape). `output` may be empty; `container` is the extension it should have.",
            "export.plan",
            Raw,
        )
        .reading(),
        method(
            "export_targets",
            "List export targets",
            "The places an export can be made for (`target` of `export_start`): TikTok, Instagram Reels and YouTube Shorts, each with the size, length and file size it takes.",
            "export.targets",
            Raw,
        )
        .reading(),
        method(
            "export_codecs",
            "List export formats",
            "Which formats this machine writes at a size and rate (width, height, rateNum, rateDen; 1080x1920 at 30 by default), and which of them on a chip. While `ready` is false some are still being found out: call it again in a few seconds.",
            "export.codecs",
            Raw,
        )
        .reading(),
        method(
            "export_list",
            "List exports",
            "Every export of this session, oldest first, each as `export_status` gives it: ended, running and \"queued\".",
            "export.list",
            Raw,
        )
        .reading(),
        method(
            "export_status",
            "Export status",
            "How an export job stands, at once: `state` (\"queued\", \"running\", \"done\", \"cancelled\" or \"failed\"), `stage` (\"cutout\", \"stabilize\", \"voice\", \"rendering\", \"rendering in software\" when the video is drawn again on the CPU, \"mixing audio\" or \"muxing\"), frames done of total, `fraction` of the stage (0-1), and once done the file and its picture size (`width`, `height`) and `codec`, or the error.",
            "export.status",
            Raw,
        )
        .reading(),
        Tool {
            name: "export_wait",
            title: "Wait for an export",
            description: "Waits for an export job to end, up to `timeoutSeconds` (60 by default, 600 at most), reporting progress as it goes, and returns its status as `export_status` does. If it is still running when the time is up, call it again.",
            read_only: true,
            destructive: false,
            idempotent: true,
            action: Action::ExportWait,
        },
        method(
            "export_cancel",
            "Cancel an export",
            "Stops a running export job at its next frame, or takes a queued one out of the queue; it then ends as \"cancelled\".",
            "export.cancel",
            Raw,
        )
        .destroying(),
        Tool {
            name: "preview_frame",
            title: "Preview a frame",
            description: "Renders the true composited frame at `time` seconds on an open project's timeline and returns it as an image to look at - titles, effects and transforms included. Without `width` and `height` it fits within 1280 pixels; give both for another size (8192 at most). With `output` (a .png path) it is written there instead, replacing any file already at that path.",
            // Not read-only: with `output` it writes a file, over one that
            // is there. A client that trusts the hint to skip asking would
            // let an agent overwrite anything under home.
            read_only: false,
            destructive: true,
            idempotent: true,
            action: Action::PreviewFrame,
        },
    ]
}

/// What a tool call came to: MCP content, and whether it is an error the
/// agent should read and correct.
pub struct Outcome {
    /// The content blocks.
    pub content: Vec<Value>,
    /// The same result as JSON, for a client that reads it structured.
    pub structured: Option<Value>,
    /// A tool execution error.
    pub is_error: bool,
}

impl Outcome {
    fn json(value: Value) -> Outcome {
        let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
        Outcome {
            content: vec![json!({ "type": "text", "text": text })],
            structured: value.is_object().then_some(value),
            is_error: false,
        }
    }

    fn error(error: &ApiError) -> Outcome {
        let code = serde_json::to_value(error.code)
            .ok()
            .and_then(|code| code.as_str().map(str::to_owned))
            .unwrap_or_default();
        Outcome {
            content: vec![
                json!({ "type": "text", "text": format!("{} (code: {code})", error.message) }),
            ],
            structured: Some(json!({ "error": { "code": code, "message": error.message } })),
            is_error: true,
        }
    }
}

/// What a call may use besides its arguments.
pub struct Context<'a> {
    /// Where requests go.
    pub backend: &'a mut dyn Backend,
    /// Set when the client cancels the call.
    pub cancelled: &'a AtomicBool,
    /// Reports progress, when the client asked for it: done so far, out
    /// of a total, and a sentence.
    pub progress: Option<&'a dyn Fn(f64, f64, String)>,
}

/// The tools with their schemas, made once.
pub struct Toolbox {
    tools: Vec<(Tool, Value)>,
    schemas: Schemas,
}

impl Toolbox {
    /// Every tool in [`catalogue`], with the schema the API gives it.
    /// Panics on a tool whose method or command the API does not have: a
    /// test builds this, so the panic is a failed build, not a user's.
    pub fn new() -> Toolbox {
        let schemas = Schemas::generate();
        let tools = catalogue()
            .into_iter()
            .map(|tool| {
                let schema = input_schema(&schemas, &tool)
                    .unwrap_or_else(|| panic!("the API has nothing for the {} tool", tool.name));
                (tool, schema)
            })
            .collect();
        Toolbox { tools, schemas }
    }

    /// `tools/list`'s list.
    pub fn list(&self) -> Vec<Value> {
        self.tools
            .iter()
            .map(|(tool, schema)| {
                json!({
                    "name": tool.name,
                    "title": tool.title,
                    "description": tool.description,
                    "inputSchema": schema,
                    "annotations": {
                        "title": tool.title,
                        "readOnlyHint": tool.read_only,
                        "destructiveHint": tool.destructive,
                        "idempotentHint": tool.idempotent,
                        "openWorldHint": false,
                    },
                })
            })
            .collect()
    }

    /// The tool called `name`, with its schema.
    pub fn find(&self, name: &str) -> Option<&(Tool, Value)> {
        self.tools.iter().find(|(tool, _)| tool.name == name)
    }

    /// The schemas tools are cut from.
    pub fn schemas(&self) -> &Schemas {
        &self.schemas
    }

    /// Runs the tool `name`; `None` when there is no such tool.
    pub fn call(&self, name: &str, arguments: Value, context: Context<'_>) -> Option<Outcome> {
        let (tool, _) = self.find(name)?;
        let arguments = match arguments {
            Value::Null => Value::Object(Map::new()),
            other => other,
        };
        Some(match run(tool, arguments, context) {
            Ok(outcome) => outcome,
            Err(error) => Outcome::error(&error),
        })
    }
}

impl Default for Toolbox {
    fn default() -> Self {
        Toolbox::new()
    }
}

/// The schema a tool's arguments follow.
fn input_schema(schemas: &Schemas, tool: &Tool) -> Option<Value> {
    match tool.action {
        Action::Method { method, .. } => schemas.method(method),
        Action::Command { op } => schemas.command(op),
        Action::Version => schemas.method("version"),
        Action::TimelineRead => schemas.method("project.get"),
        Action::ExportWait => {
            let mut schema = schemas.method("export.status")?;
            schema["properties"]["timeoutSeconds"] = json!({
                "type": "number",
                "minimum": 0,
                "maximum": WAIT_LONGEST,
                "default": WAIT_DEFAULT,
                "description": "How long to wait, in seconds.",
            });
            Some(schema)
        }
        Action::PreviewFrame => schemas.method("preview.frame"),
        Action::Mask => {
            let update = schemas.command("updateClip")?;
            let mut masks = update
                .pointer("/properties/patch/properties/masks")?
                .clone();
            masks["description"] = json!("The masks, top first; empty takes them all off.");
            Some(json!({
                "type": "object",
                "properties": {
                    "path": update.pointer("/properties/path")?.clone(),
                    "clipId": update.pointer("/properties/clipId")?.clone(),
                    "masks": masks,
                },
                "required": ["path", "clipId", "masks"],
            }))
        }
        Action::Captions => {
            let path = schemas
                .method("project.get")?
                .pointer("/properties/path")?
                .clone();
            let mut style = schemas.def("TextStyle")?;
            style["description"] = json!(
                "The look every caption shares, as a title's style; only the fields that differ from the default are needed. Its content is replaced by each caption's text."
            );
            Some(json!({
                "type": "object",
                "properties": {
                    "path": path,
                    "captions": {
                        "type": "array",
                        "minItems": 1,
                        "description": "The captions, each shown from start to end.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "start": { "type": "number", "minimum": 0, "description": "When it appears, in seconds on the timeline." },
                                "end": { "type": "number", "minimum": 0, "description": "When it goes, in seconds on the timeline; after start." },
                                "text": { "type": "string", "description": "The words. A newline breaks the line." },
                            },
                            "required": ["start", "end", "text"],
                        },
                    },
                    "style": style,
                    "offsetY": {
                        "type": "number",
                        "default": 0.35,
                        "minimum": -3,
                        "maximum": 3,
                        "description": "Vertical placement as a fraction of frame height from the centre, positive down.",
                    },
                },
                "required": ["path", "captions"],
            }))
        }
    }
}

/// A request from a method's arguments.
fn request(method: &str, mut arguments: Value) -> Result<Request, ApiError> {
    let Some(fields) = arguments.as_object_mut() else {
        return Err(ApiError::invalid("the arguments are an object"));
    };
    fields.insert("method".to_owned(), json!(method));
    serde_json::from_value(arguments)
        .map_err(|error| ApiError::invalid(format!("invalid arguments: {error}")))
}

/// `edit.apply` of one command, from the command's arguments and the
/// project's `path` beside them.
fn edit(op: &str, mut arguments: Value) -> Result<Request, ApiError> {
    let Some(fields) = arguments.as_object_mut() else {
        return Err(ApiError::invalid("the arguments are an object"));
    };
    let path = fields
        .remove("path")
        .ok_or_else(|| ApiError::invalid("invalid arguments: missing field `path`"))?;
    fields.insert("op".to_owned(), json!(op));
    request("edit.apply", json!({ "path": path, "command": arguments }))
}

fn run(tool: &Tool, arguments: Value, context: Context<'_>) -> Result<Outcome, ApiError> {
    let backend = context.backend;
    match tool.action {
        Action::Method { method, reply } => {
            let result = backend.call(request(method, arguments)?)?;
            Ok(Outcome::json(match reply {
                Reply::Raw => result,
                Reply::Summary => summary::view(&result),
            }))
        }
        Action::Command { op } => {
            let result = backend.call(edit(op, arguments)?)?;
            Ok(Outcome::json(summary::view(&result)))
        }
        Action::Version => {
            let mut result = backend.call(request("version", arguments)?)?;
            result["mcp"] = backend.describe();
            Ok(Outcome::json(result))
        }
        Action::TimelineRead => {
            let result = backend.call(request("project.get", arguments)?)?;
            Ok(Outcome::json(summary::view(&result)))
        }
        Action::Captions => {
            let result = backend.call(captions(arguments)?)?;
            Ok(Outcome::json(summary::view(&result)))
        }
        Action::ExportWait => export_wait(arguments, backend, context.cancelled, context.progress),
        Action::PreviewFrame => preview(arguments, backend),
        Action::Mask => {
            let result = backend.call(mask(arguments)?)?;
            Ok(Outcome::json(summary::view(&result)))
        }
    }
}

/// `clip_masks`: a clip patch with only its masks.
fn mask(mut arguments: Value) -> Result<Request, ApiError> {
    let invalid = |why: &str| ApiError::invalid(format!("invalid arguments: {why}"));
    let fields = arguments
        .as_object_mut()
        .ok_or_else(|| invalid("the arguments are an object"))?;
    let path = fields
        .remove("path")
        .ok_or_else(|| invalid("missing field `path`"))?;
    let clip = fields
        .remove("clipId")
        .ok_or_else(|| invalid("missing field `clipId`"))?;
    let masks = fields
        .remove("masks")
        .ok_or_else(|| invalid("missing field `masks`"))?;
    if let Some(unknown) = fields.keys().next() {
        return Err(invalid(&format!("unknown field `{unknown}`")));
    }
    edit(
        "updateClip",
        json!({ "path": path, "clipId": clip, "patch": { "masks": masks } }),
    )
}

/// `captions_add`: one `placeCaptions`, on a caption lane of their own.
fn captions(mut arguments: Value) -> Result<Request, ApiError> {
    let invalid = |why: &str| ApiError::invalid(format!("invalid arguments: {why}"));
    let fields = arguments
        .as_object_mut()
        .ok_or_else(|| invalid("the arguments are an object"))?;
    let path = fields
        .remove("path")
        .ok_or_else(|| invalid("missing field `path`"))?;
    let captions = match fields.remove("captions") {
        Some(Value::Array(captions)) if !captions.is_empty() => captions,
        _ => return Err(invalid("`captions` is a list of {start, end, text}")),
    };
    let offset = match fields.remove("offsetY") {
        None | Some(Value::Null) => 0.35,
        Some(value) => value
            .as_f64()
            .ok_or_else(|| invalid("`offsetY` is a number"))?,
    };
    let style = match fields.remove("style") {
        None | Some(Value::Null) => json!({
            "fontFamily": "Hanken Grotesk",
            "fontSize": 0.04,
            "fontWeight": 600,
        }),
        // Some words' looks are about one title's words, not every
        // caption's, so a style's runs do not carry over.
        Some(Value::Object(mut style)) => {
            style.remove("runs");
            Value::Object(style)
        }
        Some(_) => return Err(invalid("`style` is an object")),
    };
    if let Some(unknown) = fields.keys().next() {
        return Err(invalid(&format!("unknown field `{unknown}`")));
    }
    let mut cues = Vec::with_capacity(captions.len());
    for (index, caption) in captions.iter().enumerate() {
        let number = |key: &str| caption.get(key).and_then(Value::as_f64);
        let (Some(start), Some(end), Some(text)) = (
            number("start"),
            number("end"),
            caption.get("text").and_then(Value::as_str),
        ) else {
            return Err(invalid(&format!(
                "caption {index} needs a start, an end and a text"
            )));
        };
        if !(start >= 0.0 && end > start) {
            return Err(invalid(&format!(
                "caption {index} ends at {end} s, not after its start at {start} s"
            )));
        }
        cues.push(json!({ "start": start, "duration": end - start, "text": text }));
    }
    let mut style = style;
    style["content"] = json!("");
    request(
        "edit.apply",
        json!({
            "path": path,
            "command": {
                "op": "placeCaptions",
                "trackId": null,
                "look": { "style": style, "offsetY": offset },
                "cues": cues,
            },
        }),
    )
}

/// `export_wait`: the job's status once it has ended, or when the time is
/// up, with progress reported on the way.
fn export_wait(
    mut arguments: Value,
    backend: &mut dyn Backend,
    cancelled: &AtomicBool,
    progress: Option<&dyn Fn(f64, f64, String)>,
) -> Result<Outcome, ApiError> {
    let timeout = match arguments
        .as_object_mut()
        .and_then(|fields| fields.remove("timeoutSeconds"))
    {
        None | Some(Value::Null) => WAIT_DEFAULT,
        Some(value) => value
            .as_f64()
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            .ok_or_else(|| {
                ApiError::invalid("invalid arguments: `timeoutSeconds` is a number of seconds")
            })?
            .min(WAIT_LONGEST),
    };
    let status = request("export.status", arguments)?;
    let until = Instant::now() + Duration::from_secs_f64(timeout);
    let mut reported = -1.0_f64;
    loop {
        let mut current = backend.call(status.clone())?;
        let running = current["state"] == "running" || current["state"] == "queued";
        if let Some(progress) = progress {
            let stage = current["stage"].as_str().unwrap_or_default();
            let fraction = current["fraction"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
            let overall = if running {
                // Short of 100 until the job has ended: a last stage done
                // is not yet a file written.
                ((stage_place(stage) + fraction) / STAGE_PLACES * 100.0).min(99.9)
            } else {
                100.0
            };
            // A progress value must rise; a stage that starts over at 0
            // says nothing new until it passes where the last one was.
            if overall > reported {
                reported = overall;
                let frames = match (current["frame"].as_i64(), current["total"].as_i64()) {
                    (Some(frame), Some(total)) if total > 0 => format!(" {frame}/{total}"),
                    _ => String::new(),
                };
                let state = current["state"].as_str().unwrap_or_default();
                progress(
                    (overall * 10.0).round() / 10.0,
                    100.0,
                    format!("{state} {stage}{frames}").trim().to_owned(),
                );
            }
        }
        if !running {
            return Ok(Outcome::json(current));
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(ApiError::new(
                ErrorCode::Cancelled,
                "stopped waiting; the export goes on",
            ));
        }
        if Instant::now() >= until {
            current["note"] = json!("still running: call export_wait again, or export_status");
            return Ok(Outcome::json(current));
        }
        std::thread::sleep(POLL);
    }
}

/// `preview_frame`: the picture as an image, or the file written.
fn preview(mut arguments: Value, backend: &mut dyn Backend) -> Result<Outcome, ApiError> {
    let wants_file = arguments
        .get("output")
        .is_some_and(|output| !output.is_null());
    let sized = ["width", "height"]
        .iter()
        .all(|key| arguments.get(*key).is_some_and(|value| !value.is_null()));
    if !wants_file && !sized {
        // The timeline's own frame, fitted within PREVIEW_SIDE.
        let path = arguments.get("path").cloned().unwrap_or(Value::Null);
        let view = backend.call(request("project.get", json!({ "path": path }))?)?;
        let width = view
            .pointer("/settings/width")
            .and_then(Value::as_f64)
            .unwrap_or(1920.0);
        let height = view
            .pointer("/settings/height")
            .and_then(Value::as_f64)
            .unwrap_or(1080.0);
        let scale = (PREVIEW_SIDE / width.max(height)).min(1.0);
        if let Some(fields) = arguments.as_object_mut() {
            fields.insert(
                "width".to_owned(),
                json!(((width * scale).round() as u32).max(1)),
            );
            fields.insert(
                "height".to_owned(),
                json!(((height * scale).round() as u32).max(1)),
            );
        }
    }
    let time = arguments.get("time").cloned().unwrap_or(Value::Null);
    let result = backend.call(request("preview.frame", arguments)?)?;
    let Some(png) = result.get("png").and_then(Value::as_str) else {
        return Ok(Outcome::json(result));
    };
    Ok(Outcome {
        content: vec![
            json!({ "type": "image", "data": png, "mimeType": "image/png" }),
            json!({
                "type": "text",
                "text": format!("The frame at {time} s, {}×{}.", result["width"], result["height"]),
            }),
        ],
        structured: Some(
            json!({ "width": result["width"], "height": result["height"], "time": time }),
        ),
        is_error: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::check;

    /// One call each tool may take, as an agent would write it.
    fn samples() -> Vec<(&'static str, Value)> {
        vec![
            ("concat_version", json!({})),
            ("project_list", json!({})),
            (
                "project_create",
                json!({ "location": "/tmp", "name": "Cut", "video": { "width": 1080, "height": 1920, "rateNum": 30, "rateDen": 1 } }),
            ),
            ("project_open", json!({ "path": "/tmp/Cut" })),
            ("project_save", json!({ "path": "/tmp/Cut" })),
            ("project_close", json!({ "path": "/tmp/Cut", "save": true })),
            ("timeline_read", json!({ "path": "/tmp/Cut" })),
            ("project_get", json!({ "path": "/tmp/Cut" })),
            (
                "project_set_video",
                json!({ "path": "/tmp/Cut", "video": { "width": 1920, "height": 1080, "rateNum": 30000, "rateDen": 1001 } }),
            ),
            ("media_probe", json!({ "path": "/tmp/a.mp4" })),
            (
                "media_import",
                json!({ "path": "/tmp/Cut", "file": "/tmp/a.mp4" }),
            ),
            (
                "edit_apply",
                json!({ "path": "/tmp/Cut", "command": { "op": "addTrack" } }),
            ),
            (
                "version_keep",
                json!({ "path": "/tmp/Cut", "name": "Before the drop" }),
            ),
            ("versions_list", json!({ "path": "/tmp/Cut" })),
            (
                "version_restore",
                json!({ "path": "/tmp/Cut", "id": "1767225600000" }),
            ),
            ("edit_undo", json!({ "path": "/tmp/Cut" })),
            ("edit_redo", json!({ "path": "/tmp/Cut" })),
            (
                "clip_add",
                json!({ "path": "/tmp/Cut", "mediaId": "m1", "trackId": "t1", "start": 2.5 }),
            ),
            (
                "clip_trim",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "edge": "end", "delta": -1.0, "ripple": true }),
            ),
            (
                "clips_split",
                json!({ "path": "/tmp/Cut", "clipIds": ["c1"], "time": 3.0 }),
            ),
            (
                "clips_move",
                json!({ "path": "/tmp/Cut", "moves": [{ "clipId": "c1", "start": 0.0, "trackId": "t2" }] }),
            ),
            (
                "clips_move_to_new_lane",
                json!({ "path": "/tmp/Cut", "moves": [{ "clipId": "c1", "start": 2.0 }], "bottom": true }),
            ),
            (
                "clips_remove",
                json!({ "path": "/tmp/Cut", "clipIds": ["c1"], "ripple": false }),
            ),
            (
                "clip_update",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "patch": { "volume": 0.5, "crop": null, "transitionIn": { "id": "cross-fade", "duration": 0.5 }, "videoEffects": [{ "id": "concat.warm", "params": { "amount": 0.4 } }] } }),
            ),
            (
                "clip_transform",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "scale": 1.2, "rotation": 15.0 }),
            ),
            (
                "clip_speed",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "speed": 0.5 }),
            ),
            (
                "title_add",
                json!({ "path": "/tmp/Cut", "start": 1.0, "duration": 3.0, "above": true, "style": { "content": "Hello", "fontSize": 0.08, "align": "left" }, "offsetY": -0.3 }),
            ),
            (
                "title_style_words",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "start": 0, "end": 4, "patch": { "color": "#ffd400", "fontWeight": 800 } }),
            ),
            (
                "title_clear_word_styles",
                json!({ "path": "/tmp/Cut", "clipId": "c1" }),
            ),
            (
                "captions_add",
                json!({ "path": "/tmp/Cut", "captions": [{ "start": 0.0, "end": 1.5, "text": "Hi" }], "style": { "color": "#ffff00" }, "offsetY": 0.3 }),
            ),
            (
                "keyframe_set",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "property": "scale", "at": 0.0, "value": 1.0, "ease": [0.42, 0.0, 0.58, 1.0] }),
            ),
            (
                "keyframe_clear",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "property": "opacity", "at": 1.0 }),
            ),
            (
                "effect_layer_add",
                json!({ "path": "/tmp/Cut", "start": 0.0, "duration": 2.0, "effectId": "concat.warm", "name": "Warm", "trackId": null }),
            ),
            (
                "effect_key_set",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "entry": 0, "key": "amount", "at": 0.5, "value": 0.8 }),
            ),
            ("track_add", json!({ "path": "/tmp/Cut", "bottom": false })),
            (
                "clips_add_sequence",
                json!({ "path": "/tmp/Cut", "mediaIds": ["m1", "m2"], "start": 0.0 }),
            ),
            (
                "clip_masks",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "masks": [{ "id": "heart", "source": { "kind": "shape", "shape": "heart", "width": 0.5, "height": 0.5 }, "mode": "add", "feather": 0.1, "invert": true }] }),
            ),
            (
                "mask_key_set",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "maskId": "heart", "number": "feather", "at": 0.5, "value": 0.3 }),
            ),
            (
                "clip_stabilize",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "stabilize": { "smoothness": 0.7, "maxZoom": 1.2, "tripod": false } }),
            ),
            (
                "clip_frame",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "framing": "fill" }),
            ),
            (
                "timeline_background",
                json!({ "path": "/tmp/Cut", "timelineId": "tl1", "background": { "kind": "blur", "amount": 0.5 } }),
            ),
            (
                "timeline_linkage",
                json!({ "path": "/tmp/Cut", "timelineId": "tl1", "on": false }),
            ),
            ("effects_list", json!({ "kind": "transition" })),
            ("template_list", json!({})),
            ("shapes_list", json!({})),
            (
                "project_look",
                json!({ "path": "/tmp/Cut", "tool": "get_clip_properties", "id": "c1" }),
            ),
            ("project_check", json!({ "path": "/tmp/Cut" })),
            (
                "beats_find",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "watch": true }),
            ),
            (
                "stabilize_prepare",
                json!({ "path": "/tmp/Cut", "retry": true }),
            ),
            ("stabilize_cancel", json!({ "job": "j1" })),
            ("stabilize_status", json!({ "path": "/tmp/Cut" })),
            ("voice_prepare", json!({ "path": "/tmp/Cut" })),
            ("voice_cancel", json!({ "job": "j1" })),
            ("sounds_list", json!({})),
            ("sounds_refresh", json!({})),
            ("sounds_fetch", json!({ "id": "concat-whoosh" })),
            ("sounds_cancel", json!({ "job": "j1" })),
            (
                "sounds_place",
                json!({ "path": "/tmp/Cut", "id": "concat-whoosh", "start": 1.5, "trackId": null }),
            ),
            (
                "duck_find",
                json!({ "path": "/tmp/Cut", "clipIds": ["c1"], "voiceIds": ["c2"] }),
            ),
            ("duck_cancel", json!({ "job": "j1" })),
            (
                "duck_lay",
                json!({ "path": "/tmp/Cut", "clipIds": ["c1"], "level": 0.2, "fade": 0.4 }),
            ),
            ("hits_find", json!({ "path": "/tmp/Cut", "clipId": "c1" })),
            (
                "effect_react",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "entry": 0, "key": "amount", "react": { "part": "snare", "strength": 80.0, "release": 0.25 } }),
            ),
            ("clips_heads", json!({ "path": "/tmp/Cut", "clipId": "c1" })),
            ("heads_cancel", json!({ "job": "j1" })),
            (
                "clips_track",
                json!({ "path": "/tmp/Cut", "clipId": "c1", "at": 1.0, "target": { "kind": "point", "x": 0.5, "y": 0.4 }, "fixes": [{ "time": 2.0, "x": 0.6, "y": 0.4 }] }),
            ),
            ("track_cancel", json!({ "job": "j1" })),
            (
                "bridge_run",
                json!({ "path": "/tmp/Cut", "actions": [{ "do": "head_bump", "clip": "c1", "preset": "aggressive_mixtape" }] }),
            ),
            (
                "bridge_prepare",
                json!({ "path": "/tmp/Cut", "actions": [{ "do": "football", "length": 15.0 }] }),
            ),
            ("bridge_cancel", json!({ "job": "j1" })),
            ("hits_cancel", json!({ "job": "j1" })),
            ("clips_bounds", json!({ "path": "/tmp/Cut" })),
            (
                "project_cover",
                json!({ "path": "/tmp/Cut", "output": "/tmp/cover.png", "width": 270, "height": 480 }),
            ),
            (
                "template_instantiate",
                json!({ "template": "/t", "location": "/tmp", "name": "From", "fills": [{ "mediaId": "m1", "file": "/tmp/a.mp4" }] }),
            ),
            (
                "export_start",
                json!({ "path": "/tmp/Cut", "output": "/tmp/cut.mp4", "crf": 23, "codec": "h264" }),
            ),
            (
                "export_plan",
                json!({ "path": "/tmp/Cut", "output": "", "target": "reels", "from": 1.0, "to": 4.0 }),
            ),
            ("export_targets", json!({})),
            ("export_codecs", json!({ "width": 1080, "height": 1920 })),
            ("export_list", json!({})),
            ("export_status", json!({ "job": "j1" })),
            ("export_wait", json!({ "job": "j1", "timeoutSeconds": 5 })),
            ("export_cancel", json!({ "job": "j1" })),
            (
                "preview_frame",
                json!({ "path": "/tmp/Cut", "time": 1.5, "width": 320, "height": 180 }),
            ),
        ]
    }

    #[test]
    fn every_tool_has_a_schema_and_a_sample_and_names_are_unique() {
        let toolbox = Toolbox::new();
        let listed = toolbox.list();
        let samples = samples();
        assert_eq!(listed.len(), samples.len(), "a sample for every tool");
        let mut names: Vec<&str> = listed
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), listed.len(), "unique names");
        for tool in &listed {
            let name = tool["name"].as_str().expect("named");
            assert!(
                name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
                "{name}"
            );
            assert_eq!(tool["inputSchema"]["type"], "object", "{name}");
            assert!(
                tool["description"]
                    .as_str()
                    .is_some_and(|text| text.len() > 40),
                "{name}"
            );
        }
    }

    /// The round trip: what each tool's schema accepts is what its Rust
    /// type reads, and what the Rust type writes the schema accepts.
    #[test]
    fn every_sample_fits_its_schema_and_reads_as_its_request() {
        let toolbox = Toolbox::new();
        for (name, sample) in samples() {
            let (tool, schema) = toolbox.find(name).unwrap_or_else(|| panic!("no {name}"));
            check(schema, &sample, schema, name).unwrap_or_else(|why| panic!("{why}"));
            let built = match tool.action {
                Action::Method { method, .. } => request(method, sample.clone()),
                Action::Command { op } => edit(op, sample.clone()),
                Action::Version => request("version", sample.clone()),
                Action::TimelineRead => request("project.get", sample.clone()),
                Action::Captions => captions(sample.clone()),
                Action::ExportWait => {
                    let mut sample = sample.clone();
                    sample
                        .as_object_mut()
                        .map(|fields| fields.remove("timeoutSeconds"));
                    request("export.status", sample)
                }
                Action::PreviewFrame => request("preview.frame", sample.clone()),
                Action::Mask => mask(sample.clone()),
            };
            let built = built.unwrap_or_else(|error| panic!("{name}: {error}"));
            // Back again: the request as the API writes it fits the API's
            // own schema for requests.
            let written = serde_json::to_value(&built).expect("writes");
            let root = concat_api::request_schema();
            check(&root, &written, &root, name).unwrap_or_else(|why| panic!("{why}"));
        }
    }

    #[test]
    fn a_wrong_argument_is_refused_by_the_schema_and_by_the_type_alike() {
        let toolbox = Toolbox::new();
        let (_, schema) = toolbox.find("clip_speed").expect("a tool");
        let wrong = json!({ "path": "/p", "clipId": "c1", "speed": "fast" });
        assert!(check(schema, &wrong, schema, "clip_speed").is_err());
        let error = edit("setClipSpeed", wrong).expect_err("refused");
        assert_eq!(error.code, ErrorCode::Invalid);
        let missing = request("project.open", json!({}));
        assert!(missing.expect_err("refused").message.contains("path"));
        assert!(
            captions(json!({ "path": "/p", "captions": [{ "start": 2, "end": 1, "text": "x" }] }))
                .is_err()
        );
    }

    /// A backend that answers each `export.status` with the next of
    /// `statuses`, and with the last of them for ever after.
    struct Replay {
        statuses: Vec<Value>,
        next: usize,
    }

    impl Backend for Replay {
        fn call(&mut self, _: Request) -> Result<Value, ApiError> {
            let at = self.next.min(self.statuses.len() - 1);
            self.next += 1;
            Ok(self.statuses[at].clone())
        }

        fn describe(&self) -> Value {
            json!({ "mode": "test" })
        }
    }

    /// A job's status as `export.status` replies with it.
    fn status(state: &str, stage: Option<&str>, frame: i64, total: i64, fraction: f64) -> Value {
        let mut status = json!({
            "job": "j1",
            "path": "/tmp/Cut",
            "output": "/tmp/cut.mp4",
            "state": state,
            "frame": frame,
            "total": total,
            "fraction": fraction,
        });
        if let Some(stage) = stage {
            status["stage"] = json!(stage);
        }
        status
    }

    /// What `export_wait` reports over `statuses`: each figure, what it is
    /// out of, and the sentence beside it.
    fn reported(statuses: Vec<Value>) -> Vec<(f64, f64, String)> {
        let mut backend = Replay { statuses, next: 0 };
        let heard = std::sync::Mutex::new(Vec::new());
        let report = |progress: f64, total: f64, message: String| {
            heard
                .lock()
                .expect("unpoisoned")
                .push((progress, total, message));
        };
        let cancelled = AtomicBool::new(false);
        export_wait(
            json!({ "job": "j1", "timeoutSeconds": 30 }),
            &mut backend,
            &cancelled,
            Some(&report),
        )
        .expect("waits");
        heard.into_inner().expect("unpoisoned")
    }

    fn figures(heard: &[(f64, f64, String)]) -> Vec<f64> {
        heard.iter().map(|(progress, _, _)| *progress).collect()
    }

    #[test]
    fn the_figure_climbs_through_the_stages_the_api_reports() {
        let heard = reported(vec![
            status("running", Some("rendering"), 50, 100, 0.5),
            status("running", Some("mixing audio"), 0, 100, 0.0),
            status("running", Some("muxing"), 100, 100, 1.0),
            status("done", Some("muxing"), 100, 100, 1.0),
        ]);
        assert_eq!(figures(&heard), [58.3, 66.7, 99.9, 100.0]);
        assert!(heard.iter().all(|(_, total, _)| *total == 100.0));
        assert_eq!(heard[0].2, "running rendering 50/100");
    }

    #[test]
    fn each_stage_has_its_place_and_one_without_a_known_word_is_the_first() {
        assert_eq!(stage_place("cutout"), 0.0);
        assert_eq!(stage_place("stabilize"), 1.0);
        assert_eq!(stage_place("voice"), 2.0);
        assert_eq!(stage_place("rendering"), 3.0);
        assert_eq!(stage_place("rendering in software"), 3.0);
        assert_eq!(stage_place("mixing audio"), 4.0);
        assert_eq!(stage_place("muxing"), 5.0);
        assert_eq!(stage_place("pondering"), 0.0);
        assert_eq!(stage_place(""), 0.0);
        let heard = reported(vec![
            status("running", None, 5, 10, 0.5),
            status("running", Some("stabilize"), 0, 0, 0.5),
            status("done", None, 10, 10, 1.0),
        ]);
        assert_eq!(figures(&heard), [8.3, 25.0, 100.0]);
    }

    #[test]
    fn the_figure_never_falls() {
        let heard = reported(vec![
            status("running", Some("rendering"), 50, 100, 0.5),
            // Drawn again from its first frame: lower, so nothing is said.
            status("running", Some("rendering in software"), 10, 100, 0.1),
            status("running", Some("rendering in software"), 80, 100, 0.8),
            status("done", Some("muxing"), 100, 100, 1.0),
        ]);
        assert_eq!(figures(&heard), [58.3, 63.3, 100.0]);
    }

    #[test]
    fn a_running_job_stays_short_of_the_whole_and_an_ended_one_is_all_of_it() {
        for ended in ["done", "failed", "cancelled"] {
            let heard = reported(vec![
                status("running", Some("muxing"), 100, 100, 7.0),
                status(ended, Some("muxing"), 100, 100, 1.0),
            ]);
            assert_eq!(figures(&heard), [99.9, 100.0], "{ended}");
        }
    }
}
