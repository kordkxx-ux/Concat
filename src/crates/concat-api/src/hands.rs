// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The app's own edits for a window that holds its project itself, rather
//! than through an [`crate::Api`]: each works a command out from the
//! document as it stands, and the window applies it as it does its own.

use std::path::Path;

use concat_doc::Document;
use concat_doc::commands::Command;
use concat_doc::model::{Frame, Item, Model};
use concat_host::AppDirs;
use serde_json::Value;

use crate::ApiError;
pub use concat_footage::hits::{Band, Hit, Hits};

pub use crate::beats::{HeardSong, Listening};
pub use crate::duck::Hearkening;
pub use crate::heads::Looking;
pub use crate::insight::Shots;
use crate::message::{
    BeatInfo, BeatPlan, BridgeResult, CurvePoint, ExportPlan, ExportSpec, PlanEffect, Suggestion,
};
pub use crate::track::Following;
use crate::wire::{self, Subject};

/// See [`crate::Request::ExportPlan`]: what is said of it, and what the
/// renderer is handed for exactly that, for a timeline `length` seconds long.
pub fn plan_export(
    spec: &ExportSpec,
    frame: &Frame,
    length: f64,
) -> Result<(concat_host::export::ExportSpec, ExportPlan), ApiError> {
    crate::exports::plan(spec, frame, length).map(|planned| (planned.host, planned.said))
}

/// See [`crate::Request::ClipsSeparate`].
pub fn separate(
    document: &Document<Model>,
    clip_ids: &[String],
    subject: Subject,
    front: &[PlanEffect],
    back: &[PlanEffect],
) -> Result<Command, ApiError> {
    crate::apart::apart(document, clip_ids, subject, front, back)
}

/// See [`Listening`].
pub fn listen(
    document: &Document<Model>,
    clip_id: &str,
    watch: bool,
) -> Result<Listening, ApiError> {
    Listening::of(document, clip_id, watch)
}

/// See [`crate::Request::BeatsLay`].
pub fn lay_beats(
    dirs: &AppDirs,
    document: &Document<Model>,
    clip_id: &str,
    beats: &[BeatInfo],
    plan: &BeatPlan,
) -> Result<Command, ApiError> {
    crate::beats::laid(dirs, document, clip_id, beats, plan)
}

/// See [`crate::Request::ClipsShapeSpeed`].
pub fn shape_speed(
    document: &Document<Model>,
    clip_ids: &[String],
    curve: &[CurvePoint],
) -> Result<Command, ApiError> {
    crate::ramps::shaped(document, clip_ids, curve)
}

/// What [`crate::Request::ClipsSmooth`] would write, and where.
pub fn smoothing(
    document: &Document<Model>,
    project: &Path,
    clip_id: &str,
) -> Result<concat_host::SmoothRequest, ApiError> {
    crate::ramps::smoothing(document, project, clip_id)
}

/// See [`crate::Request::ClipsUseSmooth`].
pub fn use_smooth(
    document: &Document<Model>,
    clip_id: &str,
    file: &str,
    source_start: f64,
    covered: f64,
) -> Result<Command, ApiError> {
    crate::ramps::smoothed(document, clip_id, file, source_start, covered)
}

/// See [`crate::Request::ClipsBoomerang`].
pub fn boomerang(
    document: &Document<Model>,
    clip_id: &str,
    file: &str,
    source_start: f64,
    covered: f64,
    out: &[CurvePoint],
    back: &[CurvePoint],
) -> Result<Command, ApiError> {
    crate::ramps::there_and_back(document, clip_id, file, source_start, covered, out, back)
}

/// What has to be looked through before a head in the clip can be nodded.
pub fn look_for_heads(document: &Document<Model>, clip_id: &str) -> Result<Looking, ApiError> {
    let no = || ApiError::invalid(format!("no clip {clip_id} on the timeline"));
    let id = clip_id.parse().map_err(|_| no())?;
    Looking::of(document, document.items.get(id).ok_or_else(no)?)
}

/// See [`crate::Request::BridgeRun`]: one command for all that worked, so
/// one undo step, and how each went.
pub fn run(
    dirs: &AppDirs,
    project: &Path,
    document: &Document<Model>,
    actions: &[Value],
) -> Result<(Option<Command>, Vec<BridgeResult>), ApiError> {
    crate::bridge::ran(dirs, project.to_owned(), document, actions, false)
}

/// What [`crate::Request::BridgePrepare`] would write for the actions.
pub fn ways_back(
    dirs: &AppDirs,
    project: &Path,
    document: &Document<Model>,
    actions: &[Value],
) -> Result<Vec<concat_host::ReverseRequest>, ApiError> {
    crate::bridge::ways_back(dirs, project.to_owned(), document, actions)
}

/// A song's drums and bands, to be listened for before an effect follows
/// them. See [`crate::Request::HitsFind`].
pub struct Drums {
    file: std::path::PathBuf,
    stream: Option<u32>,
}

impl Drums {
    /// Those in the clip's own file.
    pub fn of(document: &Document<Model>, clip_id: &str) -> Result<Drums, ApiError> {
        let clip = crate::facts(document, clip_id)?;
        let media = clip
            .media
            .ok_or_else(|| ApiError::invalid(format!("clip {clip_id} has no file to hear")))?;
        Ok(Drums {
            file: media.path.into(),
            stream: clip.stream,
        })
    }

    /// What was heard there before, if anybody listened: read, never
    /// worked out.
    pub fn known(&self, dirs: &AppDirs) -> Option<Hits> {
        Hits::known(dirs, &self.file, self.stream)
    }

    /// Listens, unless somebody has: what is heard is kept with the file.
    pub fn run(
        &self,
        dirs: &AppDirs,
        cancel: &std::sync::atomic::AtomicBool,
        said: &mut dyn FnMut(f32),
    ) -> Result<(), concat_core::Halt> {
        Hits::of(dirs, &self.file, self.stream, cancel, said).map(|_| ())
    }
}

/// The moments of a clip's file it plays, on the timeline: each given in
/// seconds of the file, in the order given, those it does not play left
/// out. True through its trim, its speed and its speed graph.
pub fn heard_at(clip: &Item, moments: &[f64]) -> Vec<Option<f64>> {
    let start = clip.start.display_seconds();
    let piece = crate::react::Piece::of(clip, clip);
    moments
        .iter()
        .map(|moment| Some(start + piece.as_ref()?.heard(*moment)?))
        .collect()
}

/// See [`crate::Request::DuckLay`]: the music `clip_ids` turned down to
/// `level` of itself while anybody speaks over it, within `fade` seconds.
pub fn duck(
    dirs: &AppDirs,
    document: &Document<Model>,
    clip_ids: &[String],
    level: f64,
    fade: f64,
) -> Result<Command, ApiError> {
    crate::duck::lay(dirs, document, clip_ids, &[], Some(level), Some(fade))
}

/// See [`crate::Request::ProjectCheck`].
pub fn check(dirs: &AppDirs, document: &Document<Model>) -> Vec<Suggestion> {
    crate::insight::judged(dirs, document)
}

/// The edit in a [`Suggestion::fix`].
pub fn fix(document: &Document<Model>, fix: &Value) -> Result<Command, ApiError> {
    let command = serde_json::from_value::<wire::Command>(fix.clone())
        .map_err(|error| ApiError::invalid(error.to_string()))?;
    wire::to_doc(document, &command).map_err(ApiError::invalid)
}
