// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `clips.shapeSpeed` and `clips.boomerang`: a clip's speed graph set by
//! its shape alone, and a clip played there and back in the time it had.

use std::path::Path;
use std::sync::Arc;

use concat_doc::commands::{self, Command, ItemPatch, fit_curve};
use concat_doc::model as dm;
use concat_doc::{Document, Origin, Tick, TickDur};

use crate::beats::points_of;
use crate::message::{CurvePoint, Event, Started};
use crate::{Api, ApiError, ClipKind, EditorView, ErrorCode, facts, halt_error, media};

/// Effects that play out from a clip's start: they belong to its cut, and
/// would go off again at the turn.
const ONCE: [&str; 13] = [
    "overflow.cut-hit",
    "overflow.edit-shake",
    "overflow.colour-hit",
    "overflow.block-glitch",
    "overflow.slice-shift",
    "overflow.swing",
    "overflow.negative-flash",
    "overflow.twitch",
    "overflow.shake-in",
    "overflow.spin-in",
    "overflow.blink",
    "overflow.grid",
    "overflow.stretch-frame",
];

impl Api {
    /// [`crate::Request::ClipsShapeSpeed`].
    pub(crate) fn shape_speed(
        &mut self,
        path: &str,
        clip_ids: &[String],
        curve: &[CurvePoint],
    ) -> Result<EditorView, ApiError> {
        let command = shaped(&self.session(path)?.document(), clip_ids, curve)?;
        self.apply_doc(path, command)
    }

    /// [`crate::Request::ClipsSmooth`].
    pub(crate) fn smooth(&mut self, path: &str, clip_id: &str) -> Result<Started, ApiError> {
        if self.smoothers.is_busy() {
            return Err(ApiError::failed("a clip is already being smoothed"));
        }
        let (request, project) = {
            let session = self.session(path)?;
            let request = smoothing(&session.document(), Path::new(session.path()), clip_id)?;
            (request, session.path().to_owned())
        };
        let started = Started {
            job: self.jobs.mint(),
            path: project.clone(),
            output: String::new(),
        };
        let job = started.job.clone();
        let clip_id = clip_id.to_owned();
        let events = Arc::clone(&self.events);
        let smoothers = Arc::clone(&self.smoothers);
        self.background(started, "smooth", move || {
            let mut last = -1.0_f32;
            let mut progress = |fraction: f32| {
                if fraction - last >= 0.01 {
                    last = fraction;
                    events(Event::SmoothProgress {
                        job: job.clone(),
                        path: project.clone(),
                        clip_id: clip_id.clone(),
                        fraction,
                    });
                }
            };
            match smoothers.smooth(&request, &mut progress) {
                Ok(file) => Event::SmoothDone {
                    job,
                    path: project,
                    clip_id,
                    file: file.to_string_lossy().into_owned(),
                    source_start: request.start,
                    covered: request.duration,
                },
                Err(halt) => Event::SmoothFailed {
                    job,
                    path: project,
                    error: halt_error(halt, "The smoothing was cancelled"),
                },
            }
        })
    }

    /// [`crate::Request::ClipsUseSmooth`].
    pub(crate) fn use_smooth(
        &mut self,
        path: &str,
        clip_id: &str,
        file: &str,
        source_start: f64,
        covered: f64,
    ) -> Result<EditorView, ApiError> {
        let document = self.session(path)?.document();
        let command = smoothed(&document, clip_id, file, source_start, covered)?;
        self.apply_doc(path, command)
    }

    /// [`crate::Request::SmoothCancel`].
    pub(crate) fn cancel_smooth(&mut self, job: &str) -> Result<(), ApiError> {
        self.jobs.reap(&self.book);
        if !self.jobs.running.iter().any(|(name, _)| name == job) {
            return Err(ApiError::new(
                ErrorCode::NotFound,
                format!("no job {job} is running"),
            ));
        }
        self.smoothers.cancel();
        Ok(())
    }

    /// [`crate::Request::ClipsBoomerang`]: the clip in half its time at
    /// twice its pace, then its reversed copy the same.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn boomerang(
        &mut self,
        path: &str,
        clip_id: &str,
        file: &str,
        source_start: f64,
        covered: f64,
        out: &[CurvePoint],
        back: &[CurvePoint],
    ) -> Result<EditorView, ApiError> {
        let document = self.session(path)?.document();
        let command = there_and_back(&document, clip_id, file, source_start, covered, out, back)?;
        self.apply_doc(path, command)
    }
}

/// The clips' speed graphs set to `curve`'s shape, as one command.
pub(crate) fn shaped(
    document: &Document<dm::Model>,
    clip_ids: &[String],
    curve: &[CurvePoint],
) -> Result<Command, ApiError> {
    let points = points_of(curve);
    if points.is_empty() {
        return Err(ApiError::invalid("the curve has no points"));
    }
    let mut all = Vec::new();
    for clip_id in clip_ids {
        let clip = facts(document, clip_id)?;
        if !matches!(clip.kind, Some(ClipKind::Video | ClipKind::Audio)) {
            continue;
        }
        if let Some(curve) = fit_curve(&points, clip.speed) {
            all.push(Command::SetClipSpeedCurve {
                item: clip.id,
                curve: Some(curve),
                ripple: false,
            });
        }
    }
    if all.is_empty() {
        return Err(ApiError::invalid("only a video or a sound has a speed"));
    }
    Ok(Command::Batch { commands: all })
}

/// What smoothing the clip takes: the stretch of its file it shows.
pub(crate) fn smoothing(
    document: &Document<dm::Model>,
    project: &Path,
    clip_id: &str,
) -> Result<concat_host::SmoothRequest, ApiError> {
    let clip = facts(document, clip_id)?;
    let media = clip
        .media
        .as_ref()
        .filter(|_| clip.kind == Some(ClipKind::Video))
        .ok_or_else(|| ApiError::invalid("only a video can be smoothed"))?;
    let covered = clip.duration * clip.speed;
    let target = concat_host::smooth::target_for(project, &media.path, clip.source_start, covered)
        .ok_or_else(|| ApiError::failed(format!("could not read {}", media.path)))?;
    Ok(concat_host::SmoothRequest {
        media_path: media.path.clone(),
        start: clip.source_start,
        duration: covered,
        target,
    })
}

/// The clip shown through the copy with more frames at `file`.
pub(crate) fn smoothed(
    document: &Document<dm::Model>,
    clip_id: &str,
    file: &str,
    source_start: f64,
    covered: f64,
) -> Result<Command, ApiError> {
    let clip = facts(document, clip_id)?;
    // A clip cut shorter since still shows a part of what the copy
    // covers.
    let shows = clip.duration * clip.speed;
    if clip.source_start < source_start - 1e-3
        || clip.source_start + shows > source_start + covered + 1e-3
    {
        return Err(ApiError::invalid(format!(
            "clip {clip_id} changed while it was being smoothed: smooth it again"
        )));
    }
    let mut copy = media::probe(file).map_err(ApiError::failed)?.to_new_media();
    if let Some(original) = &clip.media {
        copy.name = format!("{} (smooth)", original.name);
    }
    copy.origin = Some(dm::MediaOrigin::Processed);
    Ok(Command::ReplaceClipMedia {
        item: clip.id,
        file: copy,
        enhanced: true,
        copy_start: crate::beats::tick(source_start) - Tick::ZERO,
        source_start: None,
    })
}

/// See [`crate::Request::ClipsBoomerang`].
pub(crate) fn there_and_back(
    document: &Document<dm::Model>,
    clip_id: &str,
    file: &str,
    source_start: f64,
    covered: f64,
    out: &[CurvePoint],
    back: &[CurvePoint],
) -> Result<Command, ApiError> {
    let clip = facts(document, clip_id)?;
    if (clip.source_start - source_start).abs() > 1e-6
        || (clip.duration * clip.speed - covered).abs() > 1e-6
    {
        return Err(ApiError::invalid(format!(
            "clip {clip_id} changed while it was being reversed: reverse it again"
        )));
    }
    let mut copy = media::probe(file).map_err(ApiError::failed)?.to_new_media();
    if let Some(original) = &clip.media {
        copy.name = format!("{} (reversed)", original.name);
    }
    copy.origin = Some(dm::MediaOrigin::Processed);
    let pace = clip.speed * 2.0;
    let shaped = |drawn: &[CurvePoint]| {
        let mut points = points_of(drawn);
        if points.is_empty() {
            points.push(dm::SpeedPoint {
                at: 0.0,
                speed: 1.0,
                slope: Some(0.0),
            });
        }
        fit_curve(&points, pace)
    };
    let there = vec![
        Command::SetClipSpeedCurve {
            item: clip.id,
            curve: shaped(out),
            ripple: false,
        },
        // The half it gave up is the first gap after it.
        Command::DuplicateClips {
            items: vec![clip.id],
        },
    ];
    let there = Command::Batch { commands: there };
    let trial = commands::run(document, &there, Origin::default())
        .map_err(|error| ApiError::invalid(error.to_string()))?;
    let copied = trial
        .applied
        .selection
        .and_then(|made| made.first().copied())
        .ok_or_else(|| ApiError::failed("the clip could not be copied"))?;
    let after = trial
        .commit
        .map(|commit| commit.document().clone())
        .ok_or_else(|| ApiError::failed("nothing would change"))?;
    let held = after
        .items
        .get(copied)
        .ok_or_else(|| ApiError::failed("the clip could not be copied"))?;
    let effects: Vec<dm::Effect> = held
        .effects
        .iter()
        .filter_map(dm::Entry::known)
        .filter(|effect| !ONCE.contains(&effect.package.as_str()))
        .cloned()
        .collect();
    Ok(Command::Batch {
        commands: vec![
            there,
            Command::ReplaceClipMedia {
                item: copied,
                file: copy,
                enhanced: false,
                copy_start: TickDur::ZERO,
                source_start: Some(Tick::ZERO),
            },
            Command::SetClipSpeedCurve {
                item: copied,
                curve: shaped(back),
                ripple: false,
            },
            Command::UpdateClip {
                item: copied,
                patch: ItemPatch {
                    effects: Some(effects),
                    ..ItemPatch::default()
                },
            },
        ],
    })
}
