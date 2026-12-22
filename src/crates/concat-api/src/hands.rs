// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The app's own edits for a window that holds its project itself, rather
//! than through an [`crate::Api`]: each works a command out from the
//! document as it stands, and the window applies it as it does its own.

use std::path::Path;

use concat_doc::Document;
use concat_doc::commands::Command;
use concat_doc::model::Model;
use concat_host::AppDirs;

use crate::ApiError;
pub use crate::beats::{HeardSong, Listening};
use crate::message::{BeatInfo, BeatPlan, CurvePoint, PlanEffect};
use crate::wire::Subject;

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
