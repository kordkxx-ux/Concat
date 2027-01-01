// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! What crosses the API boundary: a [`Request`] in, a [`Response`] out,
//! and [`Event`]s along the way.
//!
//! All three are serde types with a fixed JSON shape, and that shape is the
//! contract: a transport is free to carry it over stdin, a socket or a
//! function call, but never to reinterpret it. Requests are tagged by
//! `method`, events by `event`, and a response is `{"result": ...}` or
//! `{"error": {"code": ..., "message": ...}}`. Fields are camelCase,
//! matching the document and the command layer, so a caller learns one
//! spelling. On a line or a socket the three travel inside the JSON-RPC 2.0
//! envelope [`crate::rpc`] describes, which adds an id to tie a response to
//! its request and nothing else.
//!
//! A method that takes longer than a caller should wait - an export - is a
//! job: the response names it at once, and everything that happens to it
//! comes back as [`Event`]s carrying that name, ending in `export.done` or
//! `export.failed`. A refusal is an [`ApiError`]: a [`ErrorCode`] a program
//! can branch on and the sentence a person would be shown.
//!
//! The edit vocabulary is the document's. [`Request::EditApply`] carries a
//! [`Command`] as the contract spells it, which `crate::wire` turns into
//! the document's own command, so every operation the window can perform
//! is one an API caller can perform, with the same clamps and the same
//! refusals.

use crate::wire::{Command, ShapeStyle, TextStyle, VideoSettings};
use concat_host::export::Progress;
use concat_host::media::MediaSummary;
use concat_host::templates::TemplateInfo;
use concat_host::{AppDirs, ProjectInfo};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The version of this contract. Bumped when a method's shape changes in a
/// way a caller written against the previous one would misread; adding a
/// method or an optional field does not bump it.
pub const API_VERSION: &str = "0.2";

/// What a caller asks for. One variant per method, named `area.verb`.
///
/// Every method that touches a project names it by its folder, the same
/// path [`Request::ProjectOpen`] took; the API keeps one session per folder
/// and a method on a folder that is not open is an error, not a silent
/// open, so a caller always knows what it is editing.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "method", rename_all_fields = "camelCase")]
pub enum Request {
    /// The API's version, the build behind it, and what that build
    /// serves. The one method to call first: its reply's `capabilities`
    /// names the transports and optional features this server has, so a
    /// caller knows what to ask for before it asks.
    #[serde(rename = "version")]
    Version,

    /// Creates a project folder under `location`, named `name`, and opens
    /// it. Refuses a folder that already holds a project.
    #[serde(rename = "project.create")]
    ProjectCreate {
        /// The directory the project folder is made in.
        location: String,
        /// The project's name; the folder is named after it.
        name: String,
        /// Frame and rate; 1080p at 30 when absent.
        #[serde(default)]
        video: Option<VideoSettings>,
    },
    /// Opens a project folder. Opening one already open returns its state
    /// as it stands, edits and all.
    #[serde(rename = "project.open")]
    ProjectOpen {
        /// The project folder.
        path: String,
    },
    /// Closes an open project, saving first when asked. Unsaved edits are
    /// dropped otherwise.
    #[serde(rename = "project.close")]
    ProjectClose {
        /// The project folder.
        path: String,
        /// Whether to write the document before closing.
        #[serde(default)]
        save: bool,
    },
    /// The projects this machine opened most recently, newest first.
    #[serde(rename = "project.list")]
    ProjectList,
    /// The state of an open project.
    #[serde(rename = "project.get")]
    ProjectGet {
        /// The project folder.
        path: String,
    },
    /// The document exactly as a save would write it.
    #[serde(rename = "project.document")]
    ProjectDocument {
        /// The project folder.
        path: String,
    },
    /// Writes the document to the project folder.
    #[serde(rename = "project.save")]
    ProjectSave {
        /// The project folder.
        path: String,
        /// A new name for the project, when renaming.
        #[serde(default)]
        name: Option<String>,
    },
    /// Keeps the edit as it stands as a version, to go back to later.
    #[serde(rename = "versions.keep")]
    VersionsKeep {
        /// The project folder.
        path: String,
        /// What to call it.
        #[serde(default)]
        name: String,
    },
    /// The versions kept, newest first.
    #[serde(rename = "versions.list")]
    VersionsList {
        /// The project folder.
        path: String,
    },
    /// Goes back to a version, as one undoable step. The edit it replaces
    /// is kept as a version by itself.
    #[serde(rename = "versions.restore")]
    VersionsRestore {
        /// The project folder.
        path: String,
        /// The version.
        id: String,
    },
    /// Removes a version for good and answers with those left.
    #[serde(rename = "versions.remove")]
    VersionsRemove {
        /// The project folder.
        path: String,
        /// The version.
        id: String,
    },
    /// Sets the active timeline's frame and rate, as an undoable edit.
    #[serde(rename = "project.setVideo")]
    ProjectSetVideo {
        /// The project folder.
        path: String,
        /// The frame and rate.
        video: VideoSettings,
    },

    /// Applies one edit command. The command's own notes say what each
    /// does; a refusal comes back as the sentence the window would show.
    #[serde(rename = "edit.apply")]
    EditApply {
        /// The project folder.
        path: String,
        /// The edit. Boxed because a command is the largest thing a
        /// request carries; the JSON is the command as it is.
        command: Box<Command>,
        /// What this edit is a move of, when it is one: a name made up for
        /// one drag. Edits in a row that carry the same name are one undo
        /// step, each made on the project as it was before the first, so a
        /// control can show its work while it moves. Another drag needs
        /// another name. Left out, the edit is a step of its own.
        #[serde(default)]
        gesture: Option<String>,
    },
    /// Steps the history back one edit.
    #[serde(rename = "edit.undo")]
    EditUndo {
        /// The project folder.
        path: String,
    },
    /// Steps the history forward one edit.
    #[serde(rename = "edit.redo")]
    EditRedo {
        /// The project folder.
        path: String,
    },

    /// Reports what is inside a media file without touching any project.
    #[serde(rename = "media.probe")]
    MediaProbe {
        /// The file.
        path: String,
    },
    /// Probes a file and adds it to a project's bin: what dropping a file
    /// on the window does. A path already in the bin is a no-op.
    #[serde(rename = "media.import")]
    MediaImport {
        /// The project folder.
        path: String,
        /// The file to import.
        file: String,
    },

    /// Every effect package the build knows, with its parameters, so a
    /// caller can build a valid chain without reading a manifest.
    #[serde(rename = "catalogue.list")]
    CatalogueList {
        /// Restrict to one kind: "effect", "filter", "audio", "transition"
        /// or "generator".
        #[serde(default)]
        kind: Option<String>,
    },

    /// The template library.
    #[serde(rename = "template.list")]
    TemplateList,
    /// Makes a project from a template with every slot filled, and opens
    /// it. Every slot must be filled; a set that leaves one empty makes
    /// nothing.
    #[serde(rename = "template.instantiate")]
    TemplateInstantiate {
        /// The template bundle folder.
        template: String,
        /// The directory the project folder is made in.
        location: String,
        /// The project's name.
        name: String,
        /// The file for each slot.
        fills: Vec<Fill>,
    },
    /// Packs an open project into a new template bundle.
    #[serde(rename = "template.save")]
    TemplateSave {
        /// The project folder.
        path: String,
        /// The template's name.
        name: String,
    },

    /// Renders an open project's active timeline to a file, exactly as
    /// the window's Export does: cutouts analysed, stabilized clips'
    /// camera shake measured, titles painted, then the
    /// frame loop and the mix. Returns at once with the job's name; the
    /// render runs on its own thread and reports through [`Event`]s, ending
    /// in [`Event::ExportDone`] or [`Event::ExportFailed`]. One export runs
    /// at a time; a second is refused as [`ErrorCode::Busy`], or with
    /// `queue` waits for its turn. Either way it renders the edit as it is
    /// now, whatever is changed while it waits.
    #[serde(rename = "export.run")]
    ExportRun {
        /// The project folder.
        path: String,
        /// How to render it.
        #[serde(flatten)]
        spec: ExportSpec,
    },
    /// What [`Request::ExportRun`] would write for the same fields: the size,
    /// the rate, the codec, the bitrate, how large the file comes to, and
    /// what stands in the way of the target named. Nothing is written, and
    /// `output` may be empty.
    #[serde(rename = "export.plan")]
    ExportPlan {
        /// The project folder.
        path: String,
        /// How it would be rendered.
        #[serde(flatten)]
        spec: ExportSpec,
    },
    /// The places an export can be made for, and what each takes: the names
    /// [`ExportSpec::target`] knows.
    #[serde(rename = "export.targets")]
    ExportTargets,
    /// Which formats this machine writes at a size and rate, 1080x1920 at 30
    /// when not said. Answers at once with what is known: where a chip has to
    /// be asked first, which takes seconds on some phones, it is asked in the
    /// background and `ready` is false until it has answered. Ask again then.
    #[serde(rename = "export.codecs")]
    ExportCodecs {
        /// The file's width.
        #[serde(default)]
        width: Option<u32>,
        /// The file's height.
        #[serde(default)]
        height: Option<u32>,
        /// Frame rate numerator.
        #[serde(default)]
        rate_num: Option<i64>,
        /// Frame rate denominator; 1 when absent.
        #[serde(default)]
        rate_den: Option<i64>,
    },
    /// Every export asked for in this session, oldest first: the ones that
    /// ended lately, the one running and the ones waiting, in their order.
    #[serde(rename = "export.list")]
    ExportList,
    /// Stops a running export at its next frame, or takes one that waits out
    /// of the queue. The job then ends with
    /// [`Event::ExportFailed`] carrying [`ErrorCode::Cancelled`].
    #[serde(rename = "export.cancel")]
    ExportCancel {
        /// The job [`Started`] named.
        job: String,
    },
    /// How a job stands: running and how far along, or how it ended. The
    /// same news the events carry, for a caller that was not listening
    /// when it came; the last few finished jobs are remembered.
    #[serde(rename = "export.status")]
    ExportStatus {
        /// The job [`Started`] named.
        job: String,
    },
    /// Hears what is said in one clip, with a speech model that is
    /// installed, as a job: [`Event::CaptionsProgress`] as it goes, ending
    /// in [`Event::CaptionsDone`] with what was heard or
    /// [`Event::CaptionsFailed`]. Nothing is placed yet:
    /// [`Request::CaptionsPlace`] does that, so the words can be read and
    /// corrected first. One transcription runs at a time.
    #[serde(rename = "captions.transcribe")]
    CaptionsTranscribe {
        /// The project folder.
        path: String,
        /// The clip whose sound is heard: a video or a sound clip.
        clip_id: String,
        /// The speech model's id, as the models list names it.
        model: String,
        /// The language spoken, as a code ("en", "pt"); found by ear when
        /// absent. An English-only model ignores it.
        #[serde(default)]
        language: Option<String>,
    },
    /// Puts heard words on the timeline as captions over their clip, each
    /// a title where it was said, its words timed: one undo step. Where
    /// the segments carry their words, the words are laid into captions
    /// afresh as the style's layout says - or `layout`, over it - whatever
    /// segments they came in; segments without words are placed as they
    /// are.
    #[serde(rename = "captions.place")]
    CaptionsPlace {
        /// The project folder.
        path: String,
        /// The clip the words were heard in.
        clip_id: String,
        /// What was heard, as [`Event::CaptionsDone`] gave it or corrected.
        segments: Vec<CaptionSegment>,
        /// "top", "middle" or "bottom"; bottom when absent.
        #[serde(default)]
        placement: Option<String>,
        /// "small", "medium" or "large"; medium when absent.
        #[serde(default)]
        size: Option<String>,
        /// The style, as [`Request::CaptionsStyles`] names one
        /// ("concat.classic", "concat.pop", ...); classic when absent.
        #[serde(default)]
        style: Option<String>,
        /// How the words are laid on screen, over the style's own layout;
        /// the style's when absent.
        #[serde(default)]
        layout: Option<CaptionLayoutChange>,
    },
    /// Every caption style, the built-in ones first and then those
    /// installed, each with its layout, its look - its words' looks
    /// included - and a card picturing it, for `captions.place`'s `style`.
    #[serde(rename = "captions.styles")]
    CaptionsStyles {
        /// The language the names and the cards' lines are in, by code
        /// ("fr", "pt-BR"); English when absent or when a style has none
        /// in it.
        #[serde(default)]
        language: Option<String>,
    },
    /// Puts a SubRip (`.srt`) file's subtitles on the timeline as captions
    /// where the file times them, as the window's Import subtitles does:
    /// one undo step. A file that is not UTF-8 is read as best it can be.
    #[serde(rename = "captions.import")]
    CaptionsImport {
        /// The project folder.
        path: String,
        /// The `.srt` file to read.
        file: String,
        /// "top", "middle" or "bottom"; bottom when absent.
        #[serde(default)]
        placement: Option<String>,
        /// "small", "medium" or "large"; medium when absent.
        #[serde(default)]
        size: Option<String>,
    },
    /// Every caption on the caption lanes of the timeline showing, or of
    /// one of them, in time order: each with its words, their times on the
    /// timeline and which are keywords, and the clip it was heard in.
    #[serde(rename = "captions.list")]
    CaptionsList {
        /// The project folder.
        path: String,
        /// One caption lane; every one when absent.
        #[serde(default)]
        lane_id: Option<String>,
    },
    /// A caption list's edits, in order, as one undo step: new text, a
    /// split before a word, a join with the next, a move, a keyword, a
    /// find and replace, a delete. Answers with the project and how many
    /// places a replace replaced.
    #[serde(rename = "captions.edit")]
    CaptionsEdit {
        /// The project folder.
        path: String,
        /// The edits.
        edits: Vec<CaptionEditOp>,
    },
    /// Stops the running transcription. Its job then ends with
    /// [`Event::CaptionsFailed`] carrying [`ErrorCode::Cancelled`].
    #[serde(rename = "captions.cancel")]
    CaptionsCancel {
        /// The job [`Started`] named.
        job: String,
    },
    /// Listens to everything on the timeline showing, as a job:
    /// [`Event::TranscriptProgress`] as it goes, ending in
    /// [`Event::TranscriptDone`] or [`Event::TranscriptFailed`]. With no
    /// `model` it finds where somebody speaks, which takes seconds and is
    /// all that pauses need; with one it hears the words too. Nothing is
    /// changed. What was heard is kept with each file, so only what is new
    /// on the timeline is listened to the next time.
    #[serde(rename = "transcript.find")]
    TranscriptFind {
        /// The project folder.
        path: String,
        /// Who listens for the words.
        #[serde(flatten)]
        hearing: Hearing,
    },
    /// Stops the listening; what was heard by then is kept.
    #[serde(rename = "transcript.cancel")]
    TranscriptCancel {
        /// The job [`Started`] named.
        job: String,
    },
    /// What is said on the timeline showing, as text, from what
    /// [`Request::TranscriptFind`] has heard: every word where the edit
    /// plays it, the pauses between them, and which words are fillers.
    #[serde(rename = "transcript.get")]
    TranscriptGet {
        /// The project folder.
        path: String,
        /// Whose words, as `transcript.find` was asked.
        #[serde(flatten)]
        hearing: Hearing,
        /// What counts as a pause.
        #[serde(default)]
        pause: PauseLength,
    },
    /// Cuts words, pauses and fillers out of the video, and closes the
    /// timeline over them, all in one undo step. Captions lose the words
    /// that go. Refused when an id is of a text that has changed since, and
    /// when there is nothing to cut.
    #[serde(rename = "transcript.cut")]
    TranscriptCut {
        /// The project folder.
        path: String,
        /// Whose words, as `transcript.get` was asked.
        #[serde(flatten)]
        hearing: Hearing,
        /// What counts as a pause, as `transcript.get` was asked.
        #[serde(default)]
        pause: PauseLength,
        /// What goes.
        cut: TranscriptAsk,
    },
    /// Hears the beats of a clip's sound as a job, ending in
    /// [`Event::BeatsDone`] or [`Event::BeatsFailed`]. Nothing is changed:
    /// [`Request::BeatsLay`] edits to them.
    #[serde(rename = "beats.find")]
    BeatsFind {
        /// The project folder.
        path: String,
        /// The clip whose sound is heard: a song, or a video with one.
        clip_id: String,
        /// Also looks through the videos to be edited for where something
        /// happens in them, for a plan that is `smart`; each file is
        /// looked through once.
        #[serde(default)]
        watch: bool,
    },
    /// Hears where the kick and the snare are in a clip's sound and how loud
    /// its low end, middle and top are, as a job, ending in
    /// [`Event::HitsDone`] or [`Event::HitsFailed`]. Nothing is changed, and
    /// what was heard is kept with the file: [`Request::EffectsReact`] ties
    /// an effect to it.
    #[serde(rename = "hits.find")]
    HitsFind {
        /// The project folder.
        path: String,
        /// The clip whose sound is heard: a song, or a video with one.
        clip_id: String,
    },
    /// Stops a [`Request::HitsFind`].
    #[serde(rename = "hits.cancel")]
    HitsCancel {
        /// The job.
        job: String,
    },
    /// Makes one knob of a clip's effect follow the sound over it, by keys
    /// that can then be moved by hand; those there before go. The sound has
    /// to have been heard with [`Request::HitsFind`]. `edit.apply` with
    /// `clearEffectKeys` takes them off.
    #[serde(rename = "effects.react")]
    EffectsReact {
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
        /// The effect's place in the clip's chain, 0 the first.
        entry: usize,
        /// The knob.
        key: String,
        /// To what, and how.
        react: ReactAsk,
    },
    /// The fonts a title can be set in: those the app carries, the
    /// person's own, and this device's.
    #[serde(rename = "fonts.list")]
    FontsList {
        /// Says of each whether it has every letter of this.
        #[serde(default)]
        text: Option<String>,
    },
    /// Keeps a font file with the person's own, for every project from now
    /// on; its families come back.
    #[serde(rename = "fonts.import")]
    FontsImport {
        /// The font's file.
        file: String,
    },
    /// The ready looks a title can be given.
    #[serde(rename = "titles.presets")]
    TitlesPresets {
        /// Says of each whether its font has every letter of this.
        #[serde(default)]
        text: Option<String>,
    },
    /// Draws a title's look on a small card, as large as fits.
    #[serde(rename = "titles.card")]
    TitlesCard {
        /// The look, with the words to draw.
        style: Box<crate::wire::TextStyle>,
        /// On nothing, rather than on a dark ground.
        #[serde(default)]
        clear: bool,
    },
    /// Works out a title's letters or words landing one by one on the beats
    /// of the sound over it, for `updateClip` to give it. The sound has to
    /// have been heard with [`Request::BeatsFind`]; nothing is changed.
    #[serde(rename = "titles.beats")]
    TitlesBeats {
        /// The project folder.
        path: String,
        /// The title.
        clip_id: String,
        /// What lands on a beat.
        by: LandingUnit,
    },
    /// Makes a filter of a grading tool's `.cube` table, kept with the
    /// person's own and there from now on; one of the same name is
    /// replaced. The filters come back, the new one among them.
    #[serde(rename = "looks.import")]
    LooksImport {
        /// The table's file.
        file: String,
    },
    /// Looks through a video clip for where its footage changes shot, as a
    /// job: [`Event::ScenesProgress`] as it goes, ending in
    /// [`Event::ScenesDone`] or [`Event::ScenesFailed`]. Nothing is changed;
    /// `splitClips` at the times it found cuts the clip up.
    #[serde(rename = "clips.scenes")]
    ClipsScenes {
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
    },
    /// Looks through a clip for whose head is where, as a job:
    /// [`Event::HeadsProgress`] as it goes, ending in [`Event::HeadsDone`]
    /// or [`Event::HeadsFailed`]. Nothing is changed, and what was found is
    /// kept with the file; the bridge's `head_bump` uses it.
    #[serde(rename = "clips.heads")]
    ClipsHeads {
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
    },
    /// Stops a look for heads.
    #[serde(rename = "heads.cancel")]
    HeadsCancel {
        /// The job.
        job: String,
    },
    /// Follows a point or a head through a clip's picture, both ways from
    /// `at`, as a job: [`Event::TrackProgress`] as it goes, ending in
    /// [`Event::TrackDone`] with the track's name or [`Event::TrackFailed`].
    /// Nothing is changed, and the track is kept with the file; the
    /// bridge's `attach` and `attach_effect` use it.
    #[serde(rename = "clips.track")]
    ClipsTrack {
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
        /// What to follow.
        target: TrackTarget,
        /// The timeline's second it is pointed at; the clip's first moment
        /// when left out.
        #[serde(default)]
        at: Option<f64>,
        /// Where it is at other moments, by hand.
        #[serde(default)]
        fixes: Vec<TrackFix>,
        /// What places are shares of, those given and those that come back.
        #[serde(default)]
        space: TrackSpace,
    },
    /// Stops a following.
    #[serde(rename = "track.cancel")]
    TrackCancel {
        /// The job.
        job: String,
    },
    /// Edits made by name, in the timeline's seconds: what an assistant
    /// asks for. Each action is checked and tried on its own, those that
    /// can be done are done together as one step to undo, and each says how
    /// it went.
    #[serde(rename = "bridge.run")]
    BridgeRun {
        /// The project folder.
        path: String,
        /// The actions, in order. One sees what those before it did.
        #[cfg_attr(feature = "schema", schemars(with = "Vec<crate::bridge::Action>"))]
        actions: Vec<Value>,
        /// Only says how each would go.
        #[serde(default)]
        dry_run: bool,
    },
    /// Writes the files that actions of [`Request::BridgeRun`] would use if
    /// they were there, such as a `football` edit's shots played backwards,
    /// as a job: [`Event::BridgeProgress`] as it goes, ending in
    /// [`Event::BridgeDone`] or [`Event::BridgeFailed`]. Nothing is changed;
    /// run the same actions after it.
    #[serde(rename = "bridge.prepare")]
    BridgePrepare {
        /// The project folder.
        path: String,
        /// The actions, as `bridge.run` is to have them.
        actions: Vec<Value>,
    },
    /// Stops a [`Request::BridgePrepare`].
    #[serde(rename = "bridge.cancel")]
    BridgeCancel {
        /// The job.
        job: String,
    },
    /// Paints on a clip's cutout as the preview shows it, one step to undo;
    /// a clip without one is cut out first. What a smart brush names is
    /// found by [`Request::CutoutPrepare`], asked for after.
    #[serde(rename = "cutout.paint")]
    CutoutPaint {
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
        /// The brush.
        tool: crate::wire::BrushTool,
        /// How wide it is, a share of the frame's width.
        size: f64,
        /// Where it went, in shares of the frame.
        points: Vec<[f64; 2]>,
        /// The timeline's second it was painted at.
        at: f64,
        /// What a cutout made for it keeps by itself.
        #[serde(default)]
        subject: crate::wire::Subject,
    },
    /// Changes part of a clip's cutout and leaves the rest of it.
    #[serde(rename = "cutout.tune")]
    CutoutTune {
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
        /// How many of its strokes stay, the first ones.
        #[serde(default)]
        strokes: Option<usize>,
        /// How far the edge is softened, a share of the picture's width.
        #[serde(default)]
        feather: Option<f64>,
        /// What it keeps by itself.
        #[serde(default)]
        subject: Option<crate::wire::Subject>,
    },
    /// Finds the masks the active timeline's cutouts are missing, and what
    /// their smart brushes lie on, as a job, so the preview cuts them out now and not only the export:
    /// [`Event::CutoutProgress`] as it goes, ending in
    /// [`Event::CutoutDone`] or [`Event::CutoutFailed`]. Nothing is changed.
    #[serde(rename = "cutout.prepare")]
    CutoutPrepare {
        /// The project folder.
        path: String,
    },
    /// Stops the cutout job after the frame in hand.
    #[serde(rename = "cutout.cancel")]
    CutoutCancel {
        /// The job [`Started`] named.
        job: String,
    },
    /// Measures the shake `setClipStabilize` is to take out, as a job, so
    /// the preview shows the clips steadied and not only the export; draw
    /// it again once done. [`Event::StabilizeProgress`] as it goes, ending
    /// in [`Event::StabilizeDone`] or [`Event::StabilizeFailed`]. Busy while
    /// something is being measured: ask again after, if
    /// [`Request::StabilizeStatus`] has a clip not measured.
    #[serde(rename = "stabilize.prepare")]
    StabilizePrepare {
        /// The project folder.
        path: String,
        /// Measures a file the app died measuring too, which is otherwise
        /// left alone: for when the person asks, not an app by itself.
        #[serde(default)]
        retry: bool,
    },
    /// Stops that job; what it measured is kept.
    #[serde(rename = "stabilize.cancel")]
    StabilizeCancel {
        /// The job [`Started`] named.
        job: String,
    },
    /// How the showing timeline's stabilized clips stand.
    #[serde(rename = "stabilize.status")]
    StabilizeStatus {
        /// The project folder.
        path: String,
    },
    /// Sets apart the voices the showing timeline's clips ask for and do
    /// not have yet, as a job: `setClipVoice` says what a clip asks for -
    /// its vocals apart from the music, or its speech from the noise, each
    /// at a gain of its own - and until this has run the clip plays whole.
    /// [`Event::VoiceProgress`] as it goes, ending in [`Event::VoiceDone`]
    /// or [`Event::VoiceFailed`]; done at once when nothing is missing. The
    /// document is not changed: draw and play it again once done. An export
    /// does the same first. Vocals download 39 MB the first time.
    #[serde(rename = "voice.prepare")]
    VoicePrepare {
        /// The project folder.
        path: String,
    },
    /// Stops the job setting voices apart; a file half done is done again
    /// next time.
    #[serde(rename = "voice.cancel")]
    VoiceCancel {
        /// The job [`Started`] named.
        job: String,
    },
    /// The sounds on offer: Concat's own, as last listed, and the person's.
    /// Nothing is downloaded: [`Request::SoundsRefresh`] lists Concat's.
    #[serde(rename = "sounds.list")]
    SoundsList,
    /// Fetches the list of Concat's sounds, as a job ending in
    /// [`Event::SoundsListed`] or [`Event::SoundsFailed`]. It is kept, so
    /// [`Request::SoundsList`] has it from then on, offline too.
    #[serde(rename = "sounds.refresh")]
    SoundsRefresh,
    /// Copies a sound file into the person's own shelf, there in every
    /// project. The reply is the list, as [`Request::SoundsList`] has it,
    /// the new one the first of the person's.
    #[serde(rename = "sounds.keep")]
    SoundsKeep {
        /// The file.
        file: String,
        /// What to call it; the file's own name when absent.
        #[serde(default)]
        name: Option<String>,
    },
    /// Takes one of the person's own sounds off their shelf. Projects it
    /// was laid in have their own copy. The reply is the list.
    #[serde(rename = "sounds.drop")]
    SoundsDrop {
        /// The sound, as [`Request::SoundsList`] names it.
        id: String,
    },
    /// Downloads one of Concat's sounds, to be played or placed, as a job:
    /// [`Event::SoundsProgress`] as it comes, ending in
    /// [`Event::SoundsDone`] with the file or [`Event::SoundsFailed`]. One
    /// already here is done at once.
    #[serde(rename = "sounds.fetch")]
    SoundsFetch {
        /// The sound, as [`Request::SoundsList`] names it.
        id: String,
    },
    /// Stops a sound's download.
    #[serde(rename = "sounds.cancel")]
    SoundsCancel {
        /// The job [`Started`] named.
        job: String,
    },
    /// Lays a sound that is on this device on the timeline, in one undo
    /// step: copied into the project's own `audio` folder, put in the bin,
    /// and cut in at `start`. `created` is the clip.
    #[serde(rename = "sounds.place")]
    SoundsPlace {
        /// The project folder.
        path: String,
        /// The sound, as [`Request::SoundsList`] names it.
        id: String,
        /// Where, in the timeline's seconds.
        start: f64,
        /// The lane, which makes room for it; the first free one when
        /// absent.
        #[serde(default)]
        track_id: Option<String>,
    },
    /// Listens for speech in what plays over music, as a job:
    /// [`Event::DuckProgress`] as it goes, ending in [`Event::DuckDone`] or
    /// [`Event::DuckFailed`]. Nothing is changed, and what was heard is
    /// kept with each file: [`Request::DuckLay`] turns the music down.
    #[serde(rename = "duck.find")]
    DuckFind {
        /// The project folder.
        path: String,
        /// The music: every clip of it, since singing is speech too to
        /// whoever listens to a song.
        clip_ids: Vec<String>,
        /// The clips that speak; every other one that is heard, when none
        /// are named.
        #[serde(default)]
        voice_ids: Vec<String>,
    },
    /// Stops listening for speech.
    #[serde(rename = "duck.cancel")]
    DuckCancel {
        /// The job [`Started`] named.
        job: String,
    },
    /// Turns music down while somebody speaks over it, by volume keys, in
    /// one undo step. The keys the music's volume had are replaced, and the
    /// volume it has without keys is what it comes back to, so another
    /// level can be laid over the last. `clearClipKeys` takes it off.
    /// Refused until [`Request::DuckFind`] has listened, and when nobody
    /// speaks over the music.
    #[serde(rename = "duck.lay")]
    DuckLay {
        /// The project folder.
        path: String,
        /// The music, as `duck.find` was asked.
        clip_ids: Vec<String>,
        /// The clips that speak, as `duck.find` was asked.
        #[serde(default)]
        voice_ids: Vec<String>,
        /// What is left of the music's volume under speech, 0 to 1; a
        /// quarter when absent.
        #[serde(default)]
        level: Option<f64>,
        /// Seconds it takes to go down and to come back, 0.02 to 3; 0.3
        /// when absent.
        #[serde(default)]
        fade: Option<f64>,
    },
    /// Sets the subjects of clips apart from what is behind them, in one
    /// undo step: a silent copy of each, cut out, on a track above, with
    /// effects of its own, and others for the clip under it.
    #[serde(rename = "clips.separate")]
    ClipsSeparate {
        /// The project folder.
        path: String,
        /// The clips.
        clip_ids: Vec<String>,
        /// What is cut out.
        #[serde(default)]
        subject: crate::wire::Subject,
        /// What goes on the copy.
        #[serde(default)]
        front: Vec<PlanEffect>,
        /// What goes on the clip under it.
        #[serde(default)]
        back: Vec<PlanEffect>,
    },
    /// Writes the span a clip shows once more with the frames between its
    /// frames, for slow motion that moves instead of stepping, as a job:
    /// [`Event::SmoothProgress`] as it goes, ending in
    /// [`Event::SmoothDone`] or [`Event::SmoothFailed`]. The clip is not
    /// touched yet: [`Request::ClipsUseSmooth`] shows the copy on it. One
    /// runs at a time.
    #[serde(rename = "clips.smooth")]
    ClipsSmooth {
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
    },
    /// Shows the copy [`Event::SmoothDone`] named on its clip; its speed,
    /// curve and length stay. The original is kept beside it, as with an
    /// enhanced copy.
    #[serde(rename = "clips.useSmooth")]
    ClipsUseSmooth {
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
        /// The copy.
        file: String,
        /// `sourceStart` as the event gave it.
        source_start: f64,
        /// `covered` as the event gave it.
        covered: f64,
    },
    /// Stops the smoothing `job` after the frame in hand; it ends in
    /// [`Event::SmoothFailed`].
    #[serde(rename = "smooth.cancel")]
    SmoothCancel {
        /// The job [`Started`] named.
        job: String,
    },
    /// Plays a clip there and back in the time it had: the way forward,
    /// then the reversed copy [`Event::ReverseDone`] named, each on a speed
    /// curve of its own. One undo step.
    #[serde(rename = "clips.boomerang")]
    ClipsBoomerang {
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
        /// The reversed copy.
        file: String,
        /// `sourceStart` as the event gave it.
        source_start: f64,
        /// `covered` as the event gave it.
        covered: f64,
        /// The way forward's curve, in any scale: only its shape counts.
        #[serde(default)]
        out: Vec<CurvePoint>,
        /// The way back's.
        #[serde(default)]
        back: Vec<CurvePoint>,
    },
    /// Sets a clip's speed graph by its shape: the clip keeps its length
    /// and the stretch of its file it shows.
    #[serde(rename = "clips.shapeSpeed")]
    ClipsShapeSpeed {
        /// The project folder.
        path: String,
        /// The clips, each given the same shape.
        clip_ids: Vec<String>,
        /// The curve, in any scale.
        curve: Vec<CurvePoint>,
    },
    /// Edits the pictures over a song to its beats, in one undo step.
    #[serde(rename = "beats.lay")]
    BeatsLay {
        /// The project folder.
        path: String,
        /// The song, as it was heard.
        clip_id: String,
        /// What [`Event::BeatsDone`] gave.
        beats: Vec<BeatInfo>,
        /// How to edit.
        #[serde(default)]
        plan: Box<BeatPlan>,
    },
    /// A strip of `count` pictures from a video file, side by side at
    /// `height` pixels, evenly across `from`..`to` seconds of it (the whole
    /// file when absent): what a clip's body on a timeline is tiled with.
    /// A tile that will not decode takes its nearest neighbour's picture.
    #[serde(rename = "media.filmstrip")]
    MediaFilmstrip {
        /// The video file.
        file: String,
        /// Seconds into it where the strip starts; 0 when absent.
        #[serde(default)]
        from: Option<f64>,
        /// Seconds into it where the strip ends; its end when absent.
        #[serde(default)]
        to: Option<f64>,
        /// How many pictures, 1 to 60.
        count: u32,
        /// Their height in pixels, 16 to 240.
        height: u32,
    },
    /// The loudness outline of a file's sound: the lowest and highest
    /// sample in each slice of it, `per_second` slices a second, what a
    /// waveform is drawn from. Cached in the project's folder when `path`
    /// names an open project.
    #[serde(rename = "media.peaks")]
    MediaPeaks {
        /// The open project whose cache keeps the outline, if any.
        #[serde(default)]
        path: Option<String>,
        /// The file.
        file: String,
        /// Which of its sound streams, by index; the first when absent.
        #[serde(default)]
        stream: Option<u32>,
        /// Slices a second, 1 to the file's own resolution; 20 when absent.
        #[serde(default)]
        per_second: Option<f32>,
    },
    /// How loud each of these clips is as it is heard in the edit, by the
    /// measure platforms turn videos up and down by: its volume, fades and
    /// sound effects count, whatever else plays does not. Nothing is
    /// changed: a clip's volume times `10^((wanted - lufs) / 20)` brings it
    /// to the loudness wanted.
    #[serde(rename = "clips.loudness")]
    ClipsLoudness {
        /// The project folder.
        path: String,
        /// The clips, each one that has sound.
        clip_ids: Vec<String>,
    },
    /// The project's cover as a PNG: the picture `edit.apply` `setCover`
    /// chose, the frame it names, or with none a frame early in the edit.
    /// What a projects screen's card and a phone's cover square show.
    #[serde(rename = "project.cover")]
    ProjectCover {
        /// The project folder.
        path: String,
        /// The file to write.
        output: String,
        /// Picture width; the timeline's when absent.
        #[serde(default)]
        width: Option<u32>,
        /// Picture height; the timeline's when absent.
        #[serde(default)]
        height: Option<u32>,
    },
    /// One look at an open project, for whoever has to understand the edit
    /// before suggesting anything about it: nothing is changed, and nothing
    /// is found that was not found before - what a song's beats or a clip's
    /// action are is known once `beats.find` has listened and watched.
    #[serde(rename = "project.look")]
    ProjectLook {
        /// The project folder.
        path: String,
        /// What to look at.
        tool: LookTool,
        /// The lane, clip or song it is about; not needed for the timeline.
        #[serde(default)]
        id: Option<String>,
    },
    /// What could be better in an open project: places where the edit is
    /// off its beat, black, blurred by being slowed or enlarged, or has a
    /// flash of another shot in it, each with how sure that is and, where
    /// there is a plain one, the edit that puts it right. Nothing is
    /// changed: an edit is made only by sending its command.
    #[serde(rename = "project.check")]
    ProjectCheck {
        /// The project folder.
        path: String,
    },
    /// Where each title and shape is drawn, as the painter measured it:
    /// what a transform box is drawn from, so it sits on the words rather
    /// than on a guess at them. Sizes are before the clip's own scale.
    #[serde(rename = "clips.bounds")]
    ClipsBounds {
        /// The project folder.
        path: String,
    },
    /// The Stickers page: every figure card, in order, each with the look
    /// it places. A caller lays one with `edit.apply` `addShapeClip`, the
    /// card's `style` as the command's, so it lands as the window's would.
    #[serde(rename = "shapes.list")]
    ShapesList,
    /// Every speech model on offer, for hearing (captions) and for reading
    /// aloud (speech), whether each is downloaded, and the voices.
    #[serde(rename = "models.list")]
    ModelsList,
    /// Downloads one model, as a job: [`Event::ModelsProgress`] as the
    /// bytes come, ending in [`Event::ModelsDone`] or
    /// [`Event::ModelsFailed`]. One download of each kind runs at a time.
    #[serde(rename = "models.download")]
    ModelsDownload {
        /// "transcriber" (captions) or "speech".
        kind: String,
        /// The model's id, as [`Request::ModelsList`] names it.
        id: String,
    },
    /// Removes a downloaded model, unless it is in use.
    #[serde(rename = "models.delete")]
    ModelsDelete {
        /// "transcriber" or "speech".
        kind: String,
        /// The model's id.
        id: String,
    },
    /// Reads text aloud into a sound file in the project's folder, as a
    /// job: [`Event::SpeechProgress`] as it goes, ending in
    /// [`Event::SpeechDone`] with the file, or [`Event::SpeechFailed`].
    /// Nothing is placed: import the file and put it on the timeline.
    #[serde(rename = "speech.speak")]
    SpeechSpeak {
        /// The project folder, where the file lands.
        path: String,
        /// What to say.
        text: String,
        /// The speech model's id.
        model: String,
        /// The voice's id, one the model's family reads with.
        voice: i32,
        /// Speaking rate, 1.0 the voice's own; 1.0 when absent.
        #[serde(default)]
        speed: Option<f32>,
    },
    /// Stops the running reading. Its job then ends with
    /// [`Event::SpeechFailed`] carrying [`ErrorCode::Cancelled`].
    #[serde(rename = "speech.cancel")]
    SpeechCancel {
        /// The job [`Started`] named.
        job: String,
    },

    /// Holds the picture a video or image clip shows at `time`: the clip
    /// is split there and the still laid between its halves, the rest of
    /// its lane moved on by the hold - one undo step. A video's frame is
    /// written into the project's cache first. In the reply's view, the
    /// hold is the clip on that lane that starts at `time`.
    #[serde(rename = "clips.freeze")]
    ClipsFreeze {
        /// The project folder.
        path: String,
        /// The video or image clip.
        clip_id: String,
        /// The timeline instant to hold, in seconds; strictly inside the
        /// clip.
        time: f64,
        /// How long the hold lasts, in seconds; 1 when absent.
        #[serde(default)]
        duration: Option<f64>,
    },
    /// Points a clip at another file, probed the way an import is: the
    /// clip keeps its place, length, effects and look, and shows the new
    /// file from the same in-point (or from its start, when the new file is
    /// shorter than that) - one undo step.
    #[serde(rename = "clips.replace")]
    ClipsReplace {
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
        /// The new file.
        file: String,
    },
    /// Writes the span a video or sound clip shows of its file backwards,
    /// into the project's cache, as a job: [`Event::ReverseProgress`] as it
    /// goes, ending in [`Event::ReverseDone`] or [`Event::ReverseFailed`].
    /// The clip is not touched yet: [`Request::ClipsUseReversed`] points it
    /// at the copy. The file imported is never changed, and a span written
    /// before is found again rather than written twice. One reverse runs
    /// at a time.
    #[serde(rename = "clips.reverse")]
    ClipsReverse {
        /// The project folder.
        path: String,
        /// The video or sound clip.
        clip_id: String,
    },
    /// Points a clip at the reversed copy [`Event::ReverseDone`] named, its
    /// in-point at the copy's start: one undo step. Refused when the clip
    /// has moved on its file since the reverse began - the copy then covers
    /// a span the clip no longer shows, and the reverse is asked again.
    #[serde(rename = "clips.useReversed")]
    ClipsUseReversed {
        /// The project folder.
        path: String,
        /// The clip the reverse was asked for.
        clip_id: String,
        /// The copy, as [`Event::ReverseDone`] gave it.
        file: String,
        /// The in-point the copy was written from, as the event gave it.
        source_start: f64,
        /// The seconds of file the copy covers, as the event gave it.
        covered: f64,
    },
    /// Stops the running reverse. Its job then ends with
    /// [`Event::ReverseFailed`] carrying [`ErrorCode::Cancelled`].
    #[serde(rename = "reverse.cancel")]
    ReverseCancel {
        /// The job [`Started`] named.
        job: String,
    },

    /// Composites the true frame at one instant. Written as a PNG to
    /// `output` when there is one, and handed back inline as a
    /// [`Picture`] otherwise, for a caller on the far side of a socket.
    #[serde(rename = "preview.frame")]
    PreviewFrame {
        /// The project folder.
        path: String,
        /// The timeline instant, in seconds.
        time: f64,
        /// The file to write; absent means the picture comes back inline.
        #[serde(default)]
        output: Option<String>,
        /// Frame width; the timeline's when absent.
        #[serde(default)]
        width: Option<u32>,
        /// Frame height; the timeline's when absent.
        #[serde(default)]
        height: Option<u32>,
    },
}

/// One template slot and the file that takes it.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fill {
    /// The placeholder's media id in the template.
    pub media_id: String,
    /// The file to put there; probed on the way in.
    pub file: String,
}

/// How an export is rendered. Everything but the output is optional and
/// defaults to what the window's sheet defaults to.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSpec {
    /// The file to write.
    pub output: String,
    /// Constant rate factor; lower is better and bigger. 20 when absent.
    #[serde(default)]
    pub crf: Option<u8>,
    /// The x264 preset name. "medium" when absent.
    #[serde(default)]
    pub preset: Option<String>,
    /// Output width; the timeline's when absent.
    #[serde(default)]
    pub width: Option<u32>,
    /// Output height; the timeline's when absent.
    #[serde(default)]
    pub height: Option<u32>,
    /// Frame rate numerator; the timeline's when absent.
    #[serde(default)]
    pub rate_num: Option<i64>,
    /// Frame rate denominator; the timeline's when absent.
    #[serde(default)]
    pub rate_den: Option<i64>,
    /// "h264", "hevc" or "av1"; "prores-4444" (a .mov) or "vp9-alpha" (a
    /// .webm) to keep a clear canvas clear; "gif" for a looping picture with
    /// no sound, 480 on its short side at 15 frames a second unless told
    /// otherwise; "png" for the one frame at `from`, its alpha kept. The
    /// last four are written only to a file with that extension. H.264 when
    /// absent - HEVC for an HDR file, which H.264 does not carry.
    #[serde(default)]
    pub codec: Option<String>,
    /// Ten bits a channel. Eight when absent.
    #[serde(default)]
    pub ten_bit: Option<bool>,
    /// "limited" (16-235, what every player and YouTube expect) or "full"
    /// (0-255, for screen content bound for a PC player that reads the
    /// tag). Limited when absent.
    /// https://github.com/jub0t/Concat/issues/103
    #[serde(default)]
    pub color_range: Option<String>,
    /// For an HDR timeline: written as HDR, its own HLG or PQ in ten bits
    /// (true), or tone-mapped to SDR (false). HDR when absent, where this
    /// machine writes ten bits. Nothing for an SDR timeline.
    #[serde(default)]
    pub hdr: Option<bool>,
    /// The average bitrate to aim for, in kbps, 100 to 200000, in place of a
    /// quality: the file's size is then known before it is written. Not with
    /// `crf`.
    #[serde(default)]
    pub bitrate_kbps: Option<u32>,
    /// What the file is for: "tiktok", "reels" or "shorts". Settles the size
    /// (1080 on the short side, the timeline's shape kept), the rate and the
    /// bitrate, and standard range; a field given beside it wins. The
    /// timeline is not cut or cropped to fit: [`Request::ExportPlan`] says
    /// where it does not.
    #[serde(default)]
    pub target: Option<String>,
    /// Where on the timeline the file starts, in seconds; its beginning when
    /// absent. For a PNG, the moment it shows.
    #[serde(default)]
    pub from: Option<f64>,
    /// Where on the timeline the file ends, in seconds; its end when absent.
    #[serde(default)]
    pub to: Option<f64>,
    /// Write H.264 where this machine cannot write the codec asked for at
    /// this size and rate, rather than fail; [`Event::ExportDone`] says which
    /// it was. False when absent.
    #[serde(default)]
    pub fallback: Option<bool>,
    /// Wait for the exports before it rather than be refused as busy. False
    /// when absent.
    #[serde(default)]
    pub queue: Option<bool>,
}

/// What an export would write: [`Request::ExportPlan`]'s reply.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPlan {
    /// The picture's width.
    pub width: u32,
    /// The picture's height.
    pub height: u32,
    /// Frame rate numerator.
    pub rate_num: i64,
    /// Frame rate denominator.
    pub rate_den: i64,
    /// The codec, by the name [`ExportSpec::codec`] takes.
    pub codec: String,
    /// The extension the file should have, without its dot.
    pub container: String,
    /// The picture's bitrate in kbps: the average asked for, or about what
    /// the quality comes to. Absent for a GIF and a PNG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_kbps: Option<u32>,
    /// How many frames.
    pub frames: i64,
    /// How long it plays, in seconds; 0 for a PNG.
    pub duration: f64,
    /// About how large the file comes to. Absent for a PNG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    /// Whether it is HDR.
    pub hdr: bool,
    /// What the caller should know before it is written. None of it stops
    /// the export.
    pub notes: Vec<ExportNote>,
}

/// One thing to know about a planned export.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportNote {
    /// Which it is, for a program to say in its own words.
    pub code: NoteCode,
    /// The same in English.
    pub message: String,
}

/// What an [`ExportNote`] is about.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoteCode {
    /// The codec asked for cannot be written here: the file is H.264.
    CodecFallback,
    /// The timeline is HDR and the file is not.
    ToneMapped,
    /// Longer than the target takes.
    TooLong,
    /// Shorter than the target takes.
    TooShort,
    /// The target takes it, but not from every account, or shows it to
    /// fewer people.
    LongForReach,
    /// Larger than the target takes.
    TooLarge,
    /// Not the shape the target shows: it comes out with bars, or as an
    /// ordinary video.
    Shape,
}

/// A place to post: one of [`Request::ExportTargets`]' reply.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetInfo {
    /// What [`ExportSpec::target`] calls it.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The size it shows best.
    pub width: u32,
    /// The size it shows best.
    pub height: u32,
    /// The shortest video it takes, in seconds.
    pub min_seconds: f64,
    /// The longest video it takes, in seconds.
    pub max_seconds: f64,
    /// The longest every account may post and it shows widely, in seconds.
    pub reach_seconds: f64,
    /// The largest file it takes, where it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bytes: Option<u64>,
}

/// [`Request::ExportCodecs`]' reply.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodecsInfo {
    /// The size asked about.
    pub width: u32,
    /// The size asked about.
    pub height: u32,
    /// Whether everything below is known. Where it is not, it is being found
    /// out, or will be once no export runs: ask again.
    pub ready: bool,
    /// Every format, video first.
    pub codecs: Vec<CodecInfo>,
}

/// One format an export can be written in.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodecInfo {
    /// What [`ExportSpec::codec`] calls it.
    pub codec: String,
    /// Its name on a label.
    pub label: String,
    /// The extension of a file in it, without its dot.
    pub container: String,
    /// Whether this machine writes it at that size and rate; absent until
    /// known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supported: Option<bool>,
    /// Whether a chip writes it rather than the processor; absent until
    /// known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware: Option<bool>,
    /// Whether it keeps a clear canvas clear.
    pub alpha: bool,
    /// Whether it has sound.
    pub sound: bool,
}

/// The project as it stands after a change: the document in its file's
/// form, whether there is something to undo or redo, the settings, and
/// the id a creating command made.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct EditorView {
    /// The whole document, as its file writes it.
    pub project: Value,
    /// Whether there is something to undo.
    pub can_undo: bool,
    /// Whether there is something to redo.
    pub can_redo: bool,
    /// How many steps there are to undo.
    pub undo_depth: usize,
    /// The project's name and the frame of the timeline showing.
    pub settings: SettingsView,
    /// The id a creating command minted, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_id: Option<String>,
}

impl EditorView {
    /// The document the view carries, read as its file is read.
    pub fn document(&self) -> Result<concat_doc::Document<concat_doc::model::Model>, String> {
        concat_doc::file::read(self.project.to_string().as_bytes())
            .map(|opened| opened.document)
            .map_err(|error| error.to_string())
    }
}

/// The session's settings, as a caller reads them.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    /// Project name.
    pub name: String,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Frame rate numerator.
    pub rate_num: i64,
    /// Frame rate denominator.
    pub rate_den: i64,
}

/// One caption, as [`Request::CaptionsList`] lists it.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionInfo {
    /// The caption: a text clip.
    pub id: String,
    /// Its caption lane.
    pub lane_id: String,
    /// Seconds on the timeline.
    pub start: f64,
    /// Seconds on the timeline.
    pub end: f64,
    /// What it says.
    pub text: String,
    /// Its words as whitespace parts them, counted from zero as
    /// `captions.edit` counts them.
    pub words: Vec<CaptionWordInfo>,
    /// The colour its keywords are drawn in, `#rrggbb[aa]`; absent when
    /// they are drawn as its other words are.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub keyword_color: Option<String>,
    /// The clip it was heard in, which it moves, trims and splits with;
    /// absent for one placed by hand, from a script or from a file.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub heard_in: Option<String>,
}

/// One word of a caption.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionWordInfo {
    /// The word, with the punctuation that touches it.
    pub text: String,
    /// Seconds on the timeline where it starts being said, where known.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub start: Option<f64>,
    /// Seconds on the timeline where it has been said, where known.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub end: Option<f64>,
    /// Drawn in its caption's keyword look.
    pub keyword: bool,
}

/// One edit of [`Request::CaptionsEdit`]. Words are counted from zero as
/// [`CaptionInfo::words`] lists them.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum CaptionEditOp {
    /// New words for a caption, each word keeping its time where the
    /// words are as many as before, and each word still there otherwise.
    SetText {
        /// The caption.
        id: String,
        /// Its words; not blank.
        text: String,
    },
    /// The caption cut in two before a word: the second part starts where
    /// that word is said.
    Split {
        /// The caption.
        id: String,
        /// The word the second part starts with; not the first.
        at_word: usize,
    },
    /// The caption joined with the next on its lane.
    Merge {
        /// The first caption.
        id: String,
    },
    /// Captions moved along their lanes; a caption moved is placed by
    /// hand, and no longer moves with the clip it was heard in.
    Shift {
        /// The captions.
        ids: Vec<String>,
        /// Seconds; later above zero.
        seconds: f64,
    },
    /// A word marked as a keyword, or not.
    SetKeyword {
        /// The caption.
        id: String,
        /// The word.
        word: usize,
        /// A keyword.
        on: bool,
    },
    /// The colour keywords are drawn in, on every caption, what is placed
    /// later included. A word marked with `setKeyword` shows no difference
    /// until its captions have one, from their style or from this.
    SetKeywordColor {
        /// `#rrggbb[aa]`; the caption's own when absent.
        #[serde(default)]
        color: Option<String>,
        /// One caption lane; every one when absent.
        #[serde(default)]
        lane_id: Option<String>,
    },
    /// `find` replaced by `with` in every caption, or those of one lane.
    Replace {
        /// What to find; not empty.
        find: String,
        /// What to put in its place.
        with: String,
        /// Upper and lower case told apart.
        #[serde(default)]
        match_case: bool,
        /// Only where it is a whole word.
        #[serde(default)]
        whole_word: bool,
        /// One caption lane; every one when absent.
        #[serde(default)]
        lane_id: Option<String>,
    },
    /// Captions taken away.
    Delete {
        /// The captions.
        ids: Vec<String>,
    },
}

/// [`Request::CaptionsEdit`]'s answer: the project, and how many places
/// its replaces replaced.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CaptionsEdited {
    /// The project after the edits.
    #[serde(flatten)]
    pub view: EditorView,
    /// How many places the edits' replaces replaced; zero without one.
    pub replaced: usize,
}

/// Who listens for the words of the transcript requests.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hearing {
    /// A downloaded transcriber, by its id in `models.list`; no words, only
    /// pauses, when absent.
    #[serde(default)]
    pub model: Option<String>,
    /// The language spoken, by its code ("ru"); told by ear when absent.
    #[serde(default)]
    pub language: Option<String>,
}

/// What counts as a pause in the transcript requests.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PauseLength {
    /// The shortest that is cut, 0.1 to 10 seconds; 0.6 when absent.
    #[serde(default)]
    pub shortest: Option<f64>,
    /// Seconds left of it beside the speech on each side, 0 to 2; 0.12 when
    /// absent.
    #[serde(default)]
    pub keep: Option<f64>,
}

/// What [`Request::TranscriptCut`] takes out: any of these together.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptAsk {
    /// Pieces of the text, by [`TranscriptPiece::id`]. A phrase is every
    /// piece of it: the quiet between its words then goes with them.
    #[serde(default)]
    pub ids: Vec<String>,
    /// Every pause.
    #[serde(default)]
    pub pauses: bool,
    /// Every filler of these kinds.
    #[serde(default)]
    pub fillers: Vec<FillerKind>,
}

/// Why a word is thought a filler.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FillerKind {
    /// "um", or a sound no word was written for: never meant.
    Hesitation,
    /// Said again at once; the first saying is the filler.
    Repeat,
    /// "you know": a habit, but a meaning too, so better shown than cut
    /// unasked.
    Phrase,
}

/// What is said on a timeline: [`Request::TranscriptGet`]'s reply.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptInfo {
    /// The text, in order; empty until words were heard.
    pub lines: Vec<TranscriptLine>,
    /// The pauses, all of them.
    pub pauses: TranscriptTotal,
    /// Where each pause is cut, from and to in the timeline's seconds: to
    /// show before any words were heard.
    pub pause_spans: Vec<(f64, f64)>,
    /// The fillers of each kind.
    pub fillers: BTreeMap<FillerKind, TranscriptTotal>,
    /// Whether every file's sound was heard: false asks for
    /// `transcript.find`.
    pub sound_known: bool,
    /// Seconds with speech in them that this model has not listened to:
    /// above zero asks for `transcript.find` with it.
    pub unheard: f64,
    /// Whether the words' times are good to a few hundredths of a second.
    /// Whisper's are rougher, so a cut by them is worth listening to. False
    /// until words were heard.
    pub exact: bool,
}

/// A few words said on from one another by one voice.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptLine {
    /// Seconds on the timeline.
    pub start: f64,
    /// The words, and the pauses among them, in order.
    pub pieces: Vec<TranscriptPiece>,
}

/// One word, sound or pause of the text.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptPiece {
    /// What `transcript.cut` names it by, until the timeline changes.
    pub id: String,
    /// What it is.
    pub kind: TranscriptPieceKind,
    /// The word, with the punctuation that touches it; empty for the rest.
    pub text: String,
    /// Seconds on the timeline.
    pub start: f64,
    /// Seconds on the timeline.
    pub end: f64,
    /// Why it might go; absent for what was meant.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub filler: Option<FillerKind>,
}

/// What a [`TranscriptPiece`] is.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TranscriptPieceKind {
    /// A word.
    Word,
    /// Somebody's sound no word was written for.
    Sound,
    /// Nobody speaks.
    Pause,
}

/// How many stretches, and how much shorter the video is without them.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptTotal {
    /// How many.
    pub count: usize,
    /// Seconds.
    pub seconds: f64,
}

/// [`Request::TranscriptCut`]'s answer: the project, and what went.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptCut {
    /// The project after the cut.
    #[serde(flatten)]
    pub view: EditorView,
    /// The stretches taken out, those that touched counted as one.
    pub removed: TranscriptTotal,
}

/// What a request hands back. Serialised as the payload alone: the variant
/// is implied by the method, so a caller that sent `project.get` reads an
/// editor view and nothing wraps it.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Serialize)]
#[serde(untagged)]
pub enum Reply {
    /// [`Request::Version`].
    Version(VersionInfo),
    /// The project after a change, or as it stands.
    View(Box<EditorView>),
    /// [`Request::ProjectList`].
    Projects(Vec<ProjectInfo>),
    /// [`Request::VersionsList`], and what keeps or removes one.
    Versions(Vec<concat_host::versions::Version>),
    /// [`Request::ProjectDocument`].
    Document(Value),
    /// [`Request::MediaProbe`].
    Media(MediaSummary),
    /// [`Request::CatalogueList`].
    Packages(Vec<PackageInfo>),
    /// [`Request::TemplateList`].
    Templates(Vec<TemplateInfo>),
    /// [`Request::TemplateSave`].
    Template(TemplateInfo),
    /// [`Request::ExportRun`]: the job that is now running.
    Started(Started),
    /// [`Request::ExportStatus`].
    Job(JobStatus),
    /// [`Request::ExportPlan`].
    Plan(ExportPlan),
    /// [`Request::ExportTargets`].
    Targets(Vec<TargetInfo>),
    /// [`Request::ExportCodecs`].
    Codecs(CodecsInfo),
    /// [`Request::ExportList`].
    Jobs(Vec<JobStatus>),
    /// [`Request::PreviewFrame`] with an output: the file written.
    Written(Written),
    /// [`Request::PreviewFrame`] without one: the picture itself.
    Picture(Picture),
    /// Methods with nothing to say beyond having worked.
    Done(Done),
    /// [`Request::ModelsList`].
    Models(ModelsInfo),
    /// [`Request::StabilizeStatus`].
    Steadies(SteadyInfo),
    /// [`Request::SoundsList`], [`Request::SoundsKeep`] and
    /// [`Request::SoundsDrop`].
    Sounds(SoundsInfo),
    /// [`Request::FontsList`] and [`Request::FontsImport`].
    Fonts(Vec<FontInfo>),
    /// [`Request::TitlesPresets`].
    TitlePresets(Vec<TitlePreset>),
    /// [`Request::TitlesBeats`].
    Landing(Box<Landing>),
    /// [`Request::ShapesList`].
    Shapes(Vec<ShapeCard>),
    /// [`Request::CaptionsStyles`].
    CaptionStyles(Vec<CaptionStyleInfo>),
    /// [`Request::ClipsBounds`].
    Bounds(Vec<ClipBounds>),
    /// [`Request::ProjectLook`].
    Look(Value),
    /// [`Request::ProjectCheck`].
    Suggestions(Vec<Suggestion>),
    /// [`Request::BridgeRun`].
    Bridge(BridgeReport),
    /// [`Request::MediaPeaks`].
    Peaks(PeaksInfo),
    /// [`Request::ClipsLoudness`].
    Loudness(Vec<ClipLoudness>),
    /// [`Request::CaptionsList`].
    Captions(Vec<CaptionInfo>),
    /// [`Request::CaptionsEdit`].
    CaptionsEdited(Box<CaptionsEdited>),
    /// [`Request::TranscriptGet`].
    Transcript(Box<TranscriptInfo>),
    /// [`Request::TranscriptCut`].
    TranscriptCut(Box<TranscriptCut>),
}

/// How the stabilized clips stand: [`Request::StabilizeStatus`]'s reply.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteadyInfo {
    /// Whether something is being measured now, for
    /// `stabilize.prepare` or for an export.
    pub measuring: bool,
    /// Every stabilized clip of the timeline, lane by lane.
    pub clips: Vec<SteadyClip>,
}

/// One clip of [`SteadyInfo`].
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteadyClip {
    /// The clip.
    pub clip_id: String,
    /// Whether all it shows is measured. While it is not,
    /// `stabilize.prepare` has work to do.
    pub measured: bool,
    /// Whether it is left unmeasured because the app died measuring its
    /// file; `stabilize.prepare` with `retry` tries again.
    pub skipped: bool,
    /// The zoom it is drawn at to hide its edges, 1 for none. Absent until
    /// measured, and for footage too short to have moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<f64>,
    /// The zoom that would steady all of it. More than `zoom` where its
    /// `maxZoom` held it back: some of the shake is then left in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needed: Option<f64>,
    /// How shaky it is as shot, as a share of the frame's height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shake: Option<f64>,
}

/// How loud one clip is: [`Request::ClipsLoudness`]'s reply.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipLoudness {
    /// The clip.
    pub clip_id: String,
    /// Integrated loudness in LUFS; absent for silence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lufs: Option<f64>,
    /// The largest sample, 1 full scale: what there is left to turn up by.
    pub peak: f64,
}

/// The sounds on offer: [`Request::SoundsList`]'s reply.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundsInfo {
    /// Whether Concat's sounds were ever listed here; false asks for
    /// `sounds.refresh`.
    pub listed: bool,
    /// Concat's in the order they are shown, then the person's own, newest
    /// first.
    pub sounds: Vec<SoundInfo>,
}

/// One sound of [`SoundsInfo`].
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundInfo {
    /// What the other requests name it by.
    pub id: String,
    /// What it is called.
    pub name: String,
    /// "Whoosh", "Impact", "Riser", "Ambience" or "Music" for Concat's; the
    /// person's own shelf, or empty.
    pub category: String,
    /// Seconds.
    pub duration: f64,
    /// Bytes to download; 0 when not known, or nothing to.
    pub bytes: u64,
    /// The person's own, rather than Concat's.
    pub own: bool,
    /// The file, once it is on this device: what to play.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// What [`Request::ProjectLook`] looks at. The names are those an agent is
/// given them by.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LookTool {
    /// The timeline showing: its frame, lanes and clips in time order.
    GetProjectTimeline,
    /// One lane and what is on it.
    GetTrackDetails,
    /// One clip whole: its place, footage, speed and look.
    GetClipProperties,
    /// One clip's keyframes, by property, in the timeline's seconds.
    GetClipKeyframes,
    /// A song clip's beats, tempo and drop, in the timeline's seconds; and
    /// its kicks and snares, once `hits.find` has heard them.
    GetAudioBeatMap,
    /// Where the footage of a clip already changes shot.
    GetSceneAnalysis,
    /// How much moves in a clip, and when it moves most.
    GetMotionAnalysis,
    /// A clip's effects in order, each knob with its value.
    GetEffectStack,
}

/// One thing [`Request::ProjectCheck`] found.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// What it is, in a word: `gap`, `offBeat`, `otherShot`, `tooShort`,
    /// `songOver`, `noSound`, `bars`, `enlarged`, `choppy`, `emptyDrop`,
    /// `quiet`, `repeated`, `crowded`, `missing`, `readFast`,
    /// `sameCut`, `allLoud`.
    pub kind: String,
    /// Where, in the timeline's seconds.
    pub time: f64,
    /// Where it ends; `time` for a moment.
    pub end: f64,
    /// The clips it is about.
    pub clip_ids: Vec<String>,
    /// The problem, in a sentence.
    pub problem: String,
    /// Why it matters.
    pub explanation: String,
    /// What to do about it.
    pub suggestion: String,
    /// How sure it is, 0 to 1.
    pub confidence: f64,
    /// What was measured, by name, for a caller with words of its own.
    pub numbers: std::collections::BTreeMap<String, f64>,
    /// The edit that puts it right, for `edit.apply`; none when a person
    /// has to choose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<Value>,
}

/// A head and the neck it turns on, in shares of the picture's width and
/// height from its top left.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadAt {
    /// Its middle, across.
    pub x: f64,
    /// Its middle, down.
    pub y: f64,
    /// Crown to chin, a share of the picture's height.
    pub size: f64,
    /// The neck, across.
    pub neck_x: f64,
    /// The neck, down.
    pub neck_y: f64,
}

/// A head's place given by hand, in the same shares; a neck left out is
/// under the chin.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HeadPlace {
    /// Its middle, across.
    pub x: f64,
    /// Its middle, down.
    pub y: f64,
    /// Crown to chin, a share of the picture's height.
    pub size: f64,
    /// The neck, across.
    #[serde(default, alias = "neck_x")]
    pub neck_x: Option<f64>,
    /// The neck, down.
    #[serde(default, alias = "neck_y")]
    pub neck_y: Option<f64>,
}

/// Somebody's head in a clip.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadFound {
    /// Which: 0 is the largest.
    pub index: usize,
    /// Where it is, half way through.
    pub head: HeadAt,
    /// How sure the finder is, 0 to 1. Under a half it went by an outline
    /// and not by a face.
    pub sure: f64,
    /// Seconds into the clip it is first seen.
    pub from: f64,
    /// And last.
    pub to: f64,
    /// The share of the clip it is seen in.
    pub seen: f64,
}

/// What [`Request::ClipsTrack`] follows.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum TrackTarget {
    /// Whatever is at a place.
    Point {
        /// Its middle, across.
        x: f64,
        /// Its middle, down.
        y: f64,
        /// How large it is, a share of the shorter side; 0.12 when left
        /// out.
        #[serde(default)]
        size: Option<f64>,
    },
    /// Somebody's head: the one at a place, or by number.
    Head {
        /// Which, as `clips.heads` counts them; 0, the largest, when left
        /// out.
        #[serde(default)]
        index: Option<usize>,
        /// A place on it, across.
        #[serde(default)]
        x: Option<f64>,
        /// A place on it, down.
        #[serde(default)]
        y: Option<f64>,
    },
}

/// What a place is a share of, from the top left.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrackSpace {
    /// The clip's picture as it shows it: after its crop and mirroring,
    /// wherever on the frame it is.
    #[default]
    Picture,
    /// The timeline's frame: a place on the preview.
    Frame,
}

/// Where the thing is at a moment, by hand.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrackFix {
    /// The timeline's seconds.
    pub time: f64,
    /// Its middle, across.
    pub x: f64,
    /// Its middle, down.
    pub y: f64,
}

/// What a following found.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackFound {
    /// The track's name, for the bridge's `attach` and `attach_effect`.
    pub id: String,
    /// The share of the clip it is seen in.
    pub seen: f64,
    /// Where on the timeline it is not.
    pub lost: Vec<TrackGap>,
    /// Where it is while it is seen, a place a frame, or fewer in a long
    /// clip.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<TrackPoint>,
}

/// A stretch of the timeline, in its seconds.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackGap {
    /// From.
    pub from: f64,
    /// To.
    pub to: f64,
}

/// Where a thing followed is at a frame, in shares of what was asked for.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackPoint {
    /// The timeline's seconds.
    pub time: f64,
    /// Its middle, across.
    pub x: f64,
    /// Its middle, down.
    pub y: f64,
    /// How wide it is.
    pub width: f64,
    /// How tall it is.
    pub height: f64,
    /// Clockwise degrees since following began.
    pub rotation: f64,
    /// How sure, 0 to 1.
    pub sure: f64,
}

/// How a head bump is asked for.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BumpAsk {
    /// The preset; side to side when left out.
    pub preset: Option<crate::heads::BumpPreset>,
    /// Which head, 0 for the largest.
    pub head: Option<usize>,
    /// Every head in the picture, neighbours the opposite way.
    pub everyone: bool,
    /// The head's place by hand instead of a found one.
    pub place: Option<HeadPlace>,
    /// How much the song's force tells, 0 to 100; the preset's own when
    /// left out.
    pub bass: Option<f64>,
    /// Not to the song: at the tempo in `params`.
    pub free: bool,
    /// The effect's knobs over the preset's.
    pub params: std::collections::BTreeMap<String, f64>,
}

/// What in a sound a knob follows.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundPart {
    /// Every kick, a jump each.
    #[default]
    Kick,
    /// Every snare or clap, a jump each.
    Snare,
    /// How loud the low end is: the bass and the kick.
    Low,
    /// How loud the middle is: voices and most instruments.
    Mid,
    /// How loud the top is: cymbals and hiss.
    High,
}

/// How a knob follows a sound.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReactAsk {
    /// What it follows; the kick when left out.
    pub part: SoundPart,
    /// How far it goes from `from` to `to`, 0 to 100; 70 when left out.
    pub strength: Option<f64>,
    /// Hits and loudness under this do nothing, 0 to 100 of the sound's own
    /// hardest; 15 when left out.
    pub threshold: Option<f64>,
    /// Seconds it takes to get there, 0 to 5; 0, when left out, is there as
    /// the hit is heard.
    pub attack: Option<f64>,
    /// Seconds it takes to come back, 0 to 10; 0.3 when left out.
    pub release: Option<f64>,
    /// The knob's value while nothing sounds; its own when left out.
    pub from: Option<f64>,
    /// The knob's value at full strength; the further end of its range when
    /// left out.
    pub to: Option<f64>,
    /// The clip whose sound is followed; the one heard over this clip when
    /// left out, a song before a video.
    pub song: Option<String>,
}

/// One hit of a drum in a file.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HitInfo {
    /// Seconds into the file.
    pub time: f64,
    /// How hard, 0 to 1 against the sound's own hardest.
    pub force: f64,
}

/// How loud the parts of a sound are, to draw.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundLevels {
    /// Levels a second.
    pub rate: f64,
    /// The low end, 0 to 255 against its own loudest, from the file's start.
    pub low: Vec<u8>,
    /// The middle, the same.
    pub mid: Vec<u8>,
    /// The top, the same.
    pub high: Vec<u8>,
}

/// How [`Request::BridgeRun`] went.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeReport {
    /// Whether the project was changed.
    pub changed: bool,
    /// Every action, in the order they were given.
    pub actions: Vec<BridgeResult>,
}

/// How one action went.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeResult {
    /// Its name.
    pub action: String,
    /// Done.
    pub ok: bool,
    /// Why not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The clips it made, cut anew or reframed, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<String>,
    /// What is worth knowing about how it was done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One title's or shape's painted block, in fractions of the frame, before
/// the clip's scale, stretch and turn - the caller applies its placement,
/// keyed or live, as the compositor does.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipBounds {
    /// The text or shape clip.
    pub clip_id: String,
    /// The block's width, a fraction of the frame's width.
    pub width: f64,
    /// The block's height, a fraction of the frame's height.
    pub height: f64,
    /// Where the block's centre sits from the clip's position, a fraction
    /// of the frame's width: zero for a centred title, half a block for
    /// one aligned left. It scales and turns with the clip.
    pub offset_x: f64,
    /// The same down the frame, a fraction of its height.
    pub offset_y: f64,
}

/// Where a font comes from.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FontSource {
    /// The app carries it, so it draws alike everywhere.
    Bundled,
    /// The person brought it.
    Own,
    /// This device has it; another may not.
    System,
}

/// A family a title can be set in.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FontInfo {
    /// What a title's `fontFamily` names it by.
    pub family: String,
    /// Where it comes from.
    pub source: FontSource,
    /// The weights it has, lightest first.
    pub weights: Vec<u16>,
    /// Whether it has a slanted face.
    pub italic: bool,
    /// Whether it has every letter asked about; true when none was.
    pub covers: bool,
    /// The person's own font's file: `addFont` gives it to a project
    /// before a title there is set in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// A ready look for a title.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TitlePreset {
    /// Its id, stable.
    pub id: String,
    /// What it is called.
    pub name: String,
    /// The writing it is made for: "Latin", "Cyrillic", "Japanese".
    pub language: String,
    /// Whether its font has every letter asked about; true when none was.
    pub covers: bool,
    /// The look, with words of its own.
    pub style: crate::wire::TextStyle,
    /// How far below the middle it sits, in frame heights, where it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_y: Option<f64>,
    /// The file of the font it brings, for `addFont`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_file: Option<String>,
}

/// What lands on a beat.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LandingUnit {
    /// A letter.
    Letter,
    /// A word.
    Word,
}

/// A title's letters or words timed to the beats over it: the two fields
/// of its style that make them land.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Landing {
    /// What lands, and when.
    pub words: Vec<crate::wire::TimedWord>,
    /// How it lands.
    pub word_looks: crate::wire::WordLooks,
}

/// One card on the Stickers page.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeCard {
    /// The card's id, stable: what `ShapeStyle` names as a preset.
    pub id: String,
    /// The look the card places, for `addShapeClip`'s `style`.
    pub style: ShapeStyle,
}

/// A sound's loudness outline: one slice each `1 / per_second` seconds.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeaksInfo {
    /// The lowest sample in each slice, in -1..0.
    pub min: Vec<f32>,
    /// The highest sample in each slice, in 0..1.
    pub max: Vec<f32>,
    /// Slices a second.
    pub per_second: f32,
}

/// The speech models and voices on offer.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsInfo {
    /// Models that hear speech, for captions.
    pub transcribers: Vec<ModelInfo>,
    /// Models that read text aloud.
    pub speech: Vec<ModelInfo>,
    /// The voices the speech models read with.
    pub voices: Vec<VoiceItem>,
}

/// One speech model.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    /// The id to download, delete and run it by.
    pub id: String,
    /// Its name, for a person.
    pub label: String,
    /// One line on what it trades away.
    pub blurb: String,
    /// The family of voices it reads with: "chatterbox" or "system"; empty
    /// for a transcriber.
    pub family: String,
    /// Whether it understands English alone (transcribers).
    pub english_only: bool,
    /// About how much it downloads, in bytes.
    pub size_bytes: u64,
    /// Whether it is on this machine and ready.
    pub downloaded: bool,
}

/// One voice a speech model reads with.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceItem {
    /// The id [`Request::SpeechSpeak`] takes.
    pub id: i32,
    /// Its name.
    pub name: String,
    /// The family of models that read with it.
    pub family: String,
}

/// The build and the contract it speaks.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    /// [`API_VERSION`].
    pub api_version: String,
    /// The Concat build.
    pub concat: String,
    /// Where this machine keeps recents, templates and models.
    pub dirs: Dirs,
    /// What this build serves, as names a caller tests for membership:
    /// what the API itself provides in every build, `events`, and what
    /// only some builds do, `gpu` when frames composite on one; then what
    /// the transport around it adds, `json-rpc` and `unix-socket` for
    /// each of the socket transports listening. A name absent from
    /// the list is not served, whatever the build; a name added later is
    /// not a version bump, so a caller ignores names it does not know.
    pub capabilities: Vec<String>,
}

/// The app's directories, as paths.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dirs {
    /// Small state: recents, settings, the template library.
    pub config: String,
    /// Large state: downloaded models, painted titles.
    pub data: String,
}

impl From<&AppDirs> for Dirs {
    fn from(dirs: &AppDirs) -> Self {
        Dirs {
            config: dirs.config.to_string_lossy().into_owned(),
            data: dirs.data.to_string_lossy().into_owned(),
        }
    }
}

/// A file the API wrote.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Written {
    /// The file's path.
    pub path: String,
    /// Its picture size.
    pub width: u32,
    /// Its picture size.
    pub height: u32,
}

/// A job the API has begun. Every event about it carries `job`.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Started {
    /// The job's name, unique for the life of the API: "j1", "j2", ...
    pub job: String,
    /// The project it works on.
    pub path: String,
    /// The file it will write.
    pub output: String,
}

/// One stretch of speech heard in a clip: seconds into the clip's own
/// sound, and the words.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionSegment {
    /// Seconds into the clip's sound where it starts.
    pub start: f64,
    /// Seconds into the clip's sound where it ends.
    pub end: f64,
    /// What was said.
    pub text: String,
    /// Its words, each timed, where they were heard; absent where not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<CaptionWord>>,
}

/// One word heard: seconds into the clip's own sound, and the word with
/// the punctuation after it.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionWord {
    /// Seconds into the clip's sound where it starts.
    pub start: f64,
    /// Seconds into the clip's sound where it ends.
    pub end: f64,
    /// The word.
    pub text: String,
    /// A word that matters more than the rest, drawn in its style's
    /// keyword look.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keyword: bool,
}

/// How captions are laid on screen, over a style's own layout: each field
/// left out is the style's.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CaptionLayoutChange {
    /// Characters a line holds, about.
    #[serde(default)]
    pub chars_per_line: Option<u32>,
    /// Lines a screen holds.
    #[serde(default)]
    pub lines_per_screen: Option<u32>,
    /// Words a line holds; zero for as many as fit.
    #[serde(default)]
    pub words_per_line: Option<u32>,
}

/// A caption style's layout: how its words are laid on screen.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionLayoutInfo {
    /// Characters a line holds, about.
    pub chars_per_line: u32,
    /// Lines a screen holds.
    pub lines_per_screen: u32,
    /// Words a line holds; absent for as many as fit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words_per_line: Option<u32>,
    /// Seconds a screen stays up at the most.
    pub max_seconds: f64,
}

/// One caption style: [`Request::CaptionsStyles`]'s reply.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionStyleInfo {
    /// What `captions.place` asks for it by, as "concat.classic".
    pub id: String,
    /// Its name in the language asked for.
    pub name: String,
    /// The key its name is translated under, for a style that ships with
    /// the app, as "captionStyle.classic".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_key: Option<String>,
    /// How it lays words on screen.
    pub layout: CaptionLayoutInfo,
    /// The look at the medium size: font, size, weight, colour, outline,
    /// shadow, plate and its words' looks. It has no words.
    pub look: TextStyle,
    /// The line its card shows, saying what the style does, in the
    /// language asked for.
    pub sample: String,
    /// A card picturing it - its line, one word said, on a dark ground -
    /// as the path of a PNG; absent where it could not be painted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    /// The card playing the line word by word, a frame per word said, for
    /// a card that moves while it is pointed at or pressed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<CaptionCardFrame>,
    /// How a word comes in as it is said, for a style whose words move:
    /// "pop", "bounce", "rise" or "fade".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<String>,
    /// How long that move takes, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_seconds: Option<f64>,
}

/// One word said on a caption style's card.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionCardFrame {
    /// The caption as the word is said, as the path of a PNG: all of it,
    /// or for a style whose words move, all of it but that word.
    pub base: String,
    /// For a style whose words move, the word alone on a clear card, as
    /// the path of a PNG, to move over `base` as the style's motion does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<String>,
    /// The word's box on the card as fractions of it: x, y, width, height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<[f64; 4]>,
}

/// Where a job is in its life.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobState {
    /// Waiting for the exports before it.
    Queued,
    /// Still working.
    Running,
    /// Wrote its file.
    Done,
    /// Stopped by [`Request::ExportCancel`].
    Cancelled,
    /// Ended without its file; `error` says why.
    Failed,
}

/// How one job stands: [`Request::ExportStatus`]'s reply.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobStatus {
    /// The job's name.
    pub job: String,
    /// The project it works on.
    pub path: String,
    /// The file it writes.
    pub output: String,
    /// Waiting, running, or how it ended.
    pub state: JobState,
    /// What it is doing: "cutout" while masks are found, "stabilize" while
    /// shake is measured, "voice" while voices are set apart, then "rendering", "mixing audio" and "muxing";
    /// "rendering in software" when the hardware encoder stopped part way
    /// and the video is rendered again from its first frame on the CPU.
    /// "rendering in h264" when the codec asked for cannot be written here
    /// and the file is H.264 instead. Absent until it has said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Frames rendered, in the video stage.
    pub frame: i64,
    /// Frames in all, in the video stage; 0 until known.
    pub total: i64,
    /// How far along the current stage is, `0..=1`; 1 once done.
    pub fraction: f64,
    /// The written file's picture size, once done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// The written file's picture size, once done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// The codec the file is written in, once done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    /// What a [`Request::ClipsTrack`] job found, without the places.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<TrackFound>,
    /// Why it failed, or that it was cancelled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ApiError>,
}

impl JobStatus {
    /// A job that has just begun.
    pub fn running(job: &str, path: &str, output: &str) -> JobStatus {
        JobStatus {
            job: job.to_owned(),
            path: path.to_owned(),
            output: output.to_owned(),
            state: JobState::Running,
            stage: None,
            frame: 0,
            total: 0,
            fraction: 0.0,
            width: None,
            height: None,
            codec: None,
            track: None,
            error: None,
        }
    }

    /// A job that waits for its turn.
    pub fn queued(job: &str, path: &str, output: &str) -> JobStatus {
        JobStatus {
            state: JobState::Queued,
            ..JobStatus::running(job, path, output)
        }
    }
}

/// A frame handed back without touching the disk.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Picture {
    /// Its picture size.
    pub width: u32,
    /// Its picture size.
    pub height: u32,
    /// The PNG, base64 in the standard alphabet with padding.
    pub png: String,
}

/// The empty reply, an object so every reply is one.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Done {}

/// One effect package, as a caller building a chain needs it.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageInfo {
    /// The id a clip's chain stores, `author.name`.
    pub id: String,
    /// What the catalogue card says.
    pub name: String,
    /// "effect", "filter", "audio", "transition" or "generator".
    pub kind: String,
    /// The shelf the card sits on.
    pub category: String,
    /// A sentence about it.
    pub description: String,
    /// The parameter the simple view shows as the one slider, if any.
    pub intensity: Option<String>,
    /// The knobs, in the order the inspector shows them.
    pub params: Vec<ParamInfo>,
}

/// One parameter of a package.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamInfo {
    /// The key a chain entry's `params` stores it under.
    pub key: String,
    /// What the control is labelled.
    pub label: String,
    /// "float", "int", "bool", "enum", "color" or "point".
    #[serde(rename = "type")]
    pub kind: String,
    /// Lowest value.
    pub min: f64,
    /// Highest value.
    pub max: f64,
    /// The value an untouched control means.
    pub default: f64,
    /// Slider increment; 0 means continuous.
    pub step: f64,
    /// Displayed after the number.
    pub unit: String,
    /// Whether the control can carry keyframes.
    pub animate: bool,
    /// For "enum": the values the document may hold.
    pub values: Vec<f64>,
    /// For "enum": what each value is called, in `values` order.
    pub labels: Vec<String>,
}

/// Why a request has no reply, as a program reads it. The JSON-RPC number
/// each maps to is [`ErrorCode::number`].
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// The line was not JSON.
    Parse,
    /// The JSON was not a request: an unknown method, a missing or
    /// ill-typed field, a value out of range.
    Invalid,
    /// The project named is not open; open it first.
    NotOpen,
    /// A job, template or package named does not exist.
    NotFound,
    /// The edit layer said no. The message is the sentence the window
    /// would show, and the state is as it was.
    Refused,
    /// A one-at-a-time job is already running.
    Busy,
    /// The job was stopped by [`Request::ExportCancel`].
    Cancelled,
    /// The transport wanted a token and did not get the right one. Never
    /// raised by the API itself.
    Unauthorized,
    /// Everything else: a file that could not be read or written, a decode
    /// that failed, a model that did not download.
    Failed,
}

impl ErrorCode {
    /// The code's JSON-RPC 2.0 number: the standard ones for the standard
    /// meanings, and server-defined ones (-32000 downwards) for the rest.
    pub fn number(self) -> i64 {
        match self {
            ErrorCode::Parse => -32700,
            ErrorCode::Invalid => -32600,
            ErrorCode::Failed => -32000,
            ErrorCode::NotOpen => -32001,
            ErrorCode::NotFound => -32002,
            ErrorCode::Refused => -32003,
            ErrorCode::Busy => -32004,
            ErrorCode::Cancelled => -32005,
            ErrorCode::Unauthorized => -32006,
        }
    }
}

/// A refusal: what kind, and the sentence a person would be shown.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiError {
    /// What kind of refusal.
    pub code: ErrorCode,
    /// The sentence.
    pub message: String,
}

impl ApiError {
    /// An error of `code` saying `message`.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> ApiError {
        ApiError {
            code,
            message: message.into(),
        }
    }

    /// [`ErrorCode::Invalid`].
    pub fn invalid(message: impl Into<String>) -> ApiError {
        ApiError::new(ErrorCode::Invalid, message)
    }

    /// [`ErrorCode::Failed`].
    pub fn failed(message: impl Into<String>) -> ApiError {
        ApiError::new(ErrorCode::Failed, message)
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ApiError {}

/// A request's outcome. `{"result": ...}` when it worked, `{"error":
/// {"code": ..., "message": ...}}` when it did not.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::large_enum_variant)]
pub enum Response {
    /// The reply.
    Result(Reply),
    /// Why there is none.
    Error(ApiError),
}

impl From<Result<Reply, ApiError>> for Response {
    fn from(result: Result<Reply, ApiError>) -> Self {
        match result {
            Ok(reply) => Response::Result(reply),
            Err(error) => Response::Error(error),
        }
    }
}

/// Something that happened to a job. A transport forwards these to every
/// caller as they come; each names its job and its project, so a caller
/// keeps the ones it asked for and ignores the rest.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "event", rename_all_fields = "camelCase")]
pub enum Event {
    /// A cutout's masks are being found ahead of an export.
    #[serde(rename = "cutout.progress")]
    CutoutProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The media being analysed.
        media_id: String,
        /// True while a model downloads, false while it runs.
        fetching: bool,
        /// How far along, `0..=1`.
        fraction: f32,
    },
    /// A stabilized clip's media is being measured, for
    /// `stabilize.prepare` or ahead of an export.
    #[serde(rename = "stabilize.progress")]
    StabilizeProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The media being measured.
        media_id: String,
        /// How far along, `0..=1`: all of it for `stabilize.prepare`, this
        /// media's for an export.
        fraction: f32,
    },
    /// The shake of every stabilized clip is measured. The job is over.
    #[serde(rename = "stabilize.done")]
    StabilizeDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The media left alone because the app died measuring them last
        /// time; `retry` measures them all the same.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        skipped: Vec<String>,
    },
    /// The shake could not be measured. The job is over.
    #[serde(rename = "stabilize.failed")]
    StabilizeFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// The export moved on.
    #[serde(rename = "export.progress")]
    ExportProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Frames done.
        frame: i64,
        /// Frames in total.
        total: i64,
        /// "rendering", "mixing audio" or "muxing"; "rendering in software"
        /// when the hardware encoder stopped part way and the video is
        /// rendered again from its first frame on the CPU, "rendering in
        /// h264" when the file is H.264 in place of a codec that cannot be
        /// written here.
        stage: String,
    },
    /// The export wrote its file. The job is over.
    #[serde(rename = "export.done")]
    ExportDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The file written.
        output: String,
        /// Its picture size.
        width: u32,
        /// Its picture size.
        height: u32,
        /// The codec it is in, by the name [`ExportSpec::codec`] takes:
        /// "h264" where the one asked for could not be written.
        codec: String,
    },
    /// The export did not write its file. The job is over.
    #[serde(rename = "export.failed")]
    ExportFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why: [`ErrorCode::Cancelled`] when asked to stop, otherwise what
        /// went wrong.
        error: ApiError,
    },
    /// A transcription moved on.
    #[serde(rename = "captions.progress")]
    CaptionsProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// "reading" the sound, "loading" the model, or "hearing".
        stage: String,
        /// How far the hearing is, `0..=1`; 0 in the stages before it.
        fraction: f32,
    },
    /// A transcription finished: what was heard, ready for
    /// [`Request::CaptionsPlace`]. The job is over.
    #[serde(rename = "captions.done")]
    CaptionsDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The clip that was heard.
        clip_id: String,
        /// What was heard, in order; empty when nothing was said.
        segments: Vec<CaptionSegment>,
    },
    /// A transcription did not finish. The job is over.
    #[serde(rename = "captions.failed")]
    CaptionsFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why: [`ErrorCode::Cancelled`] when asked to stop, otherwise what
        /// went wrong.
        error: ApiError,
    },
    /// A sound's beats were heard. The job is over.
    #[serde(rename = "beats.done")]
    BeatsDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The clip that was heard.
        clip_id: String,
        /// Every beat of its file, in order; empty when it has none.
        beats: Vec<BeatInfo>,
        /// Beats a minute, when there is a steady one.
        tempo: Option<f64>,
        /// Seconds into the file where the song drops, when a place
        /// stands out.
        #[serde(skip_serializing_if = "Option::is_none")]
        drop: Option<f64>,
    },
    /// A sound's drums and bands were heard. The job is over.
    #[serde(rename = "hits.done")]
    HitsDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The clip that was heard.
        clip_id: String,
        /// Every kick of its file, in order.
        kicks: Vec<HitInfo>,
        /// Every snare or clap, in order.
        snares: Vec<HitInfo>,
        /// How loud each part is, moment by moment.
        levels: SoundLevels,
    },
    /// A voice is being set apart, for `voice.prepare` or ahead of an
    /// export.
    #[serde(rename = "voice.progress")]
    VoiceProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The media file being split.
        file: String,
        /// True while the networks download, false while they run.
        fetching: bool,
        /// How far along all of the files are, `0..=1`; while fetching,
        /// how far the download is.
        fraction: f32,
    },
    /// Every voice asked for is set apart. The job is over.
    #[serde(rename = "voice.done")]
    VoiceDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
    },
    /// A voice could not be set apart. The job is over.
    #[serde(rename = "voice.failed")]
    VoiceFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// Concat's sounds are listed. The job is over.
    #[serde(rename = "sounds.listed")]
    SoundsListed {
        /// The job.
        job: String,
        /// How many there are.
        count: usize,
        /// False when there is no list to be had yet: none is published.
        published: bool,
    },
    /// A sound's download moved on.
    #[serde(rename = "sounds.progress")]
    SoundsProgress {
        /// The job.
        job: String,
        /// The sound.
        id: String,
        /// Bytes received.
        received: u64,
        /// Bytes in all; 0 when not known.
        total: u64,
    },
    /// A sound is on this device. The job is over.
    #[serde(rename = "sounds.done")]
    SoundsDone {
        /// The job.
        job: String,
        /// The sound.
        id: String,
        /// Its file.
        file: String,
    },
    /// The list, or a sound, did not arrive. The job is over.
    #[serde(rename = "sounds.failed")]
    SoundsFailed {
        /// The job.
        job: String,
        /// The sound; absent for the list.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        /// Why.
        error: ApiError,
    },
    /// Listening to the timeline moved on.
    #[serde(rename = "transcript.progress")]
    TranscriptProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// "listening" for speech, "loading" the model or "hearing" words.
        stage: String,
        /// How far along, `0..=1`: the listening by itself, then the words.
        fraction: f32,
    },
    /// Everything on the timeline was listened to. The job is over.
    #[serde(rename = "transcript.done")]
    TranscriptDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
    },
    /// The timeline was not listened to the end. The job is over.
    #[serde(rename = "transcript.failed")]
    TranscriptFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// Listening for speech moved on.
    #[serde(rename = "duck.progress")]
    DuckProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// How far along, `0..=1`.
        fraction: f32,
    },
    /// The clips were listened to. The job is over.
    #[serde(rename = "duck.done")]
    DuckDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Where somebody speaks over the music: from and to in the
        /// timeline's seconds, in order. Empty when nobody does.
        speech: Vec<(f64, f64)>,
    },
    /// The clips could not be listened to. The job is over.
    #[serde(rename = "duck.failed")]
    DuckFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// Every mask the timeline's cutouts need is found. The job is over.
    #[serde(rename = "cutout.done")]
    CutoutDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
    },
    /// The masks could not be found. The job is over.
    #[serde(rename = "cutout.failed")]
    CutoutFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// The writing of an edit's files moved on.
    #[serde(rename = "bridge.progress")]
    BridgeProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// How far along, `0..=1`.
        fraction: f32,
    },
    /// An edit's files are written. The job is over.
    #[serde(rename = "bridge.done")]
    BridgeDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// How many there were to write.
        files: u32,
    },
    /// An edit's files could not be written. The job is over.
    #[serde(rename = "bridge.failed")]
    BridgeFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// A look for heads moved on.
    #[serde(rename = "heads.progress")]
    HeadsProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// How far along, `0..=1`.
        fraction: f32,
    },
    /// The clip was looked through. The job is over.
    #[serde(rename = "heads.done")]
    HeadsDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
        /// Whose head was found, the largest first; none is an answer too.
        heads: Vec<HeadFound>,
    },
    /// The clip could not be looked through. The job is over.
    #[serde(rename = "heads.failed")]
    HeadsFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// A following moved on.
    #[serde(rename = "track.progress")]
    TrackProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// How far along, `0..=1`.
        fraction: f32,
    },
    /// It was followed. The job is over.
    #[serde(rename = "track.done")]
    TrackDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
        /// Where it went.
        found: TrackFound,
    },
    /// It could not be followed. The job is over.
    #[serde(rename = "track.failed")]
    TrackFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// A look for changes of shot moved on.
    #[serde(rename = "scenes.progress")]
    ScenesProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// How far along, `0..=1`.
        fraction: f32,
    },
    /// The footage was looked through. The job is over.
    #[serde(rename = "scenes.done")]
    ScenesDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The clip that was looked at.
        clip_id: String,
        /// Where its footage changes shot, in the timeline's seconds and in
        /// order, none closer to another or to the clip's ends than a
        /// person could see.
        cuts: Vec<f64>,
    },
    /// The footage could not be looked through. The job is over.
    #[serde(rename = "scenes.failed")]
    ScenesFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// A smoothing moved on.
    #[serde(rename = "smooth.progress")]
    SmoothProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
        /// How far, 0 to 1.
        fraction: f32,
    },
    /// The copy with more frames is written. The job is over.
    #[serde(rename = "smooth.done")]
    SmoothDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The clip.
        clip_id: String,
        /// The copy.
        file: String,
        /// Seconds into the original where it starts.
        source_start: f64,
        /// Seconds of the original it covers.
        covered: f64,
    },
    /// The copy could not be written. The job is over.
    #[serde(rename = "smooth.failed")]
    SmoothFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// The listening, or the looking after it, moved on.
    #[serde(rename = "beats.progress")]
    BeatsProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// "listening", then "watching".
        stage: String,
        /// How far that stage is, 0 to 1.
        fraction: f32,
    },
    /// A sound's beats could not be heard. The job is over.
    #[serde(rename = "beats.failed")]
    BeatsFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// The listening for drums moved on.
    #[serde(rename = "hits.progress")]
    HitsProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// How far along, `0..=1`.
        fraction: f32,
    },
    /// A sound's drums could not be heard. The job is over.
    #[serde(rename = "hits.failed")]
    HitsFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// A model's download moved on.
    #[serde(rename = "models.progress")]
    ModelsProgress {
        /// The job.
        job: String,
        /// The model.
        id: String,
        /// Bytes received.
        received: u64,
        /// Bytes in all, as the server said or the table estimates.
        total: u64,
        /// True while an archive is unpacked after its bytes are in.
        unpacking: bool,
    },
    /// A model is downloaded and ready. The job is over.
    #[serde(rename = "models.done")]
    ModelsDone {
        /// The job.
        job: String,
        /// The model.
        id: String,
    },
    /// A model did not download. The job is over.
    #[serde(rename = "models.failed")]
    ModelsFailed {
        /// The job.
        job: String,
        /// The model.
        id: String,
        /// Why.
        error: ApiError,
    },
    /// A reading aloud moved on.
    #[serde(rename = "speech.progress")]
    SpeechProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// "loading" the model or "reading".
        stage: String,
        /// How far the reading is, `0..=1`.
        fraction: f32,
    },
    /// The text was read into a file. The job is over.
    #[serde(rename = "speech.done")]
    SpeechDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The sound file written, ready for `media.import`.
        file: String,
        /// Its length in seconds.
        duration: f64,
    },
    /// The reading did not finish. The job is over.
    #[serde(rename = "speech.failed")]
    SpeechFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
    /// A reverse moved on.
    #[serde(rename = "reverse.progress")]
    ReverseProgress {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The clip being reversed.
        clip_id: String,
        /// How far the copy is, `0..=1`.
        fraction: f32,
    },
    /// The reversed copy is written. The job is over; pass these fields to
    /// `clips.useReversed` to show it.
    #[serde(rename = "reverse.done")]
    ReverseDone {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// The clip it was asked for.
        clip_id: String,
        /// The copy.
        file: String,
        /// The in-point it was written from.
        source_start: f64,
        /// The seconds of file it covers.
        covered: f64,
    },
    /// The reverse did not finish. The job is over.
    #[serde(rename = "reverse.failed")]
    ReverseFailed {
        /// The job.
        job: String,
        /// The project folder.
        path: String,
        /// Why.
        error: ApiError,
    },
}

impl Event {
    /// [`Event::ExportProgress`] for one report from the renderer.
    pub fn progress(job: &str, path: &str, progress: Progress) -> Event {
        Event::ExportProgress {
            job: job.to_owned(),
            path: path.to_owned(),
            frame: progress.frame,
            total: progress.total,
            stage: progress.stage.to_owned(),
        }
    }

    /// The job this event is about.
    pub fn job(&self) -> &str {
        match self {
            Event::CutoutProgress { job, .. }
            | Event::CutoutDone { job, .. }
            | Event::CutoutFailed { job, .. }
            | Event::VoiceProgress { job, .. }
            | Event::VoiceDone { job, .. }
            | Event::VoiceFailed { job, .. }
            | Event::SoundsListed { job, .. }
            | Event::SoundsProgress { job, .. }
            | Event::SoundsDone { job, .. }
            | Event::SoundsFailed { job, .. }
            | Event::TranscriptProgress { job, .. }
            | Event::TranscriptDone { job, .. }
            | Event::TranscriptFailed { job, .. }
            | Event::DuckProgress { job, .. }
            | Event::DuckDone { job, .. }
            | Event::DuckFailed { job, .. }
            | Event::StabilizeProgress { job, .. }
            | Event::StabilizeDone { job, .. }
            | Event::StabilizeFailed { job, .. }
            | Event::BridgeProgress { job, .. }
            | Event::BridgeDone { job, .. }
            | Event::BridgeFailed { job, .. }
            | Event::HeadsProgress { job, .. }
            | Event::HeadsDone { job, .. }
            | Event::HeadsFailed { job, .. }
            | Event::TrackProgress { job, .. }
            | Event::TrackDone { job, .. }
            | Event::TrackFailed { job, .. }
            | Event::ScenesProgress { job, .. }
            | Event::ScenesDone { job, .. }
            | Event::ScenesFailed { job, .. }
            | Event::ExportProgress { job, .. }
            | Event::ExportDone { job, .. }
            | Event::ExportFailed { job, .. }
            | Event::CaptionsProgress { job, .. }
            | Event::CaptionsDone { job, .. }
            | Event::CaptionsFailed { job, .. }
            | Event::BeatsDone { job, .. }
            | Event::BeatsProgress { job, .. }
            | Event::HitsDone { job, .. }
            | Event::HitsProgress { job, .. }
            | Event::HitsFailed { job, .. }
            | Event::SmoothProgress { job, .. }
            | Event::SmoothDone { job, .. }
            | Event::SmoothFailed { job, .. }
            | Event::BeatsFailed { job, .. }
            | Event::ModelsProgress { job, .. }
            | Event::ModelsDone { job, .. }
            | Event::ModelsFailed { job, .. }
            | Event::SpeechProgress { job, .. }
            | Event::SpeechDone { job, .. }
            | Event::SpeechFailed { job, .. }
            | Event::ReverseProgress { job, .. }
            | Event::ReverseDone { job, .. }
            | Event::ReverseFailed { job, .. } => job,
        }
    }
}

/// One beat of a file's sound.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BeatInfo {
    /// Seconds into the file.
    pub time: f64,
    /// Whether it starts a bar.
    pub bar: bool,
    /// How hard the low end hits from it to the next, 0 to 1.
    #[serde(default)]
    pub force: f64,
}

/// A point of a speed curve.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurvePoint {
    /// Where, as a share of the clip.
    pub at: f64,
    /// The speed there.
    pub speed: f64,
    /// How steeply it changes there; none for straight lines.
    #[serde(default)]
    pub slope: Option<f64>,
}

/// An effect or transition a plan puts on pieces.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlanEffect {
    /// Its package, as "overflow.cut-hit".
    pub package: String,
    /// The knobs that are not at their defaults.
    pub params: std::collections::BTreeMap<String, f64>,
}

/// How [`Request::BeatsLay`] edits.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BeatPlan {
    /// How often the picture changes: "auto" (the default) follows the
    /// song and how many clips there are; "bar", "second", "beat", and
    /// "half" for twice a beat.
    pub pace: Option<String>,
    /// Another number, another order of the same moments; 0 keeps the
    /// clips in theirs.
    pub shuffle: u32,
    /// How hard each piece runs fast at its cuts and slow between, 0 to
    /// 100. Its length and the moment it shows stay as they are.
    pub velocity: f64,
    /// An effect package for every piece, as "overflow.cut-hit".
    pub hit: Option<String>,
    /// That effect's `amount`.
    pub hit_amount: Option<f64>,
    /// The velocity's own curve instead of fast-slow-fast; its shape only.
    /// `velocity` is how much of it.
    pub curve: Vec<CurvePoint>,
    /// Shows of each clip the moments where most happens, never across a
    /// cut that is in the footage; needs `beats.find` with `watch`.
    pub smart: bool,
    /// Hits for the ordinary beats, taken in turn so no two alike follow.
    pub hits: Vec<PlanEffect>,
    /// How many of the ordinary beats get one, 0 to 100, the hardest
    /// first; all when absent.
    pub density: Option<f64>,
    /// Hits for the strong beats: bars, and where the song hits hardest.
    pub strong: Vec<PlanEffect>,
    /// Transitions for some of the strong beats' cuts.
    pub transitions: Vec<PlanEffect>,
    /// On every piece, under the hits.
    pub look: Vec<PlanEffect>,
    /// The one hit kept for the drop.
    pub drop_hit: Option<PlanEffect>,
    /// Seconds into the song's file where it drops.
    pub drop: Option<f64>,
    /// Calm before the drop - fewer cuts, light hits - and all of it from
    /// there on.
    pub build_up: bool,
    /// How long the whole edit is to be, in seconds: the song is cut to it
    /// and nothing is left after. None keeps the song as it is.
    pub length: Option<f64>,
    /// With `length`, starts the song so that the drop is in it, about a
    /// third of the way through.
    pub lead_to_drop: bool,
    /// Pictures of another shape than the frame cover it, where nobody has
    /// placed them by hand.
    pub fill: bool,
    /// Packages taken off the pieces first: what an earlier plan put on.
    pub clear: Vec<String>,
}
