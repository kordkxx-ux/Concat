// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `clips.separate`, `cutout.prepare`: a character set apart from what is
//! behind it, and the masks for it found while there is still something to
//! look at, not only as an export begins.

use std::path::Path;
use std::sync::Arc;

use concat_core::Halt;
use concat_doc::commands::{self, ClipMove, Command, ItemPatch};
use concat_doc::model as dm;
use concat_doc::{Document, Origin};
use concat_host::cutout::{AnalyseRequest, Cutouts, Progress};
use concat_host::{Brushes, RegionRequest};

use crate::beats::made_of;
use crate::message::{Event, PlanEffect, Started};
use crate::{Api, ApiError, ClipKind, EditorView, ErrorCode, facts, halt_error, wire};

/// How soft a cutout's edge is.
pub(crate) const FEATHER: f64 = 0.006;

impl Api {
    /// [`crate::Request::ClipsSeparate`].
    pub(crate) fn separate(
        &mut self,
        path: &str,
        clip_ids: &[String],
        subject: wire::Subject,
        front: &[PlanEffect],
        back: &[PlanEffect],
    ) -> Result<EditorView, ApiError> {
        let document = self.session(path)?.document();
        let command = apart(&document, clip_ids, subject, front, back)?;
        self.apply_doc(path, command)
    }

    /// [`crate::Request::CutoutPrepare`].
    pub(crate) fn prepare_cutouts(&mut self, path: &str) -> Result<Started, ApiError> {
        if self.cutouts.is_busy() || self.brushes.is_busy() {
            return Err(ApiError::new(
                ErrorCode::Busy,
                "something is already being cut out",
            ));
        }
        let (pieces, project) = {
            let session = self.session(path)?;
            let project = session.path().to_owned();
            let document = session.document();
            let masks = Cutouts::requests(&document, Path::new(&project))
                .into_iter()
                .filter(|(_, request)| Cutouts::outstanding(request) != 0)
                .map(|(media, request)| (media, Piece::Mask(request)));
            // What the smart brushes lie on, after what they are painted over.
            let regions = RegionRequest::all(&document, Path::new(&project))
                .into_iter()
                .filter(|(_, request)| request.outstanding())
                .map(|(media, request)| (media, Piece::Region(request)));
            let pieces: Vec<(String, Piece)> = masks.chain(regions).collect();
            (pieces, project)
        };
        let started = Started {
            job: self.jobs.mint(),
            path: project.clone(),
            output: String::new(),
        };
        let job = started.job.clone();
        let events = Arc::clone(&self.events);
        let cutouts = Arc::clone(&self.cutouts);
        let brushes = Arc::clone(&self.brushes);
        self.background(started, "cutout", move || {
            let count = pieces.len().max(1) as f32;
            for (index, (media_id, request)) in pieces.iter().enumerate() {
                let mut last = -1.0_f32;
                let done = request.find(&cutouts, &brushes, &mut |progress| {
                    let (fetching, fraction) = match progress {
                        Progress::Fetching { received, total } => {
                            (true, received as f32 / total.max(1) as f32)
                        }
                        Progress::Analysing(part) => (false, (index as f32 + part) / count),
                    };
                    if (fraction - last).abs() >= 0.01 {
                        last = fraction;
                        events(Event::CutoutProgress {
                            job: job.clone(),
                            path: project.clone(),
                            media_id: media_id.clone(),
                            fetching,
                            fraction,
                        });
                    }
                });
                if let Err(halt) = done {
                    return Event::CutoutFailed {
                        job,
                        path: project,
                        error: halt_error(halt, "The cutout was cancelled"),
                    };
                }
            }
            Event::CutoutDone { job, path: project }
        })
    }

    /// [`crate::Request::CutoutCancel`].
    pub(crate) fn cancel_cutouts(&mut self, job: &str) -> Result<(), ApiError> {
        self.jobs.reap(&self.book);
        if !self.jobs.running.iter().any(|(name, _)| name == job) {
            return Err(ApiError::new(
                ErrorCode::NotFound,
                format!("no job {job} is running"),
            ));
        }
        self.cutouts.cancel();
        self.brushes.cancel();
        Ok(())
    }
}

/// One thing a cutout is waiting for.
enum Piece {
    Mask(AnalyseRequest),
    Region(RegionRequest),
}

impl Piece {
    fn find(
        &self,
        cutouts: &Cutouts,
        brushes: &Brushes,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), Halt> {
        match self {
            Piece::Mask(request) => cutouts.analyse(request, progress).map(drop),
            Piece::Region(request) => brushes.read(request, progress),
        }
    }
}

/// The whole of it as one command.
pub(crate) fn apart(
    document: &Document<dm::Model>,
    clip_ids: &[String],
    subject: wire::Subject,
    front: &[PlanEffect],
    back: &[PlanEffect],
) -> Result<Command, ApiError> {
    let mut clips = Vec::new();
    for clip_id in clip_ids {
        let clip = facts(document, clip_id)?;
        if matches!(clip.kind, Some(ClipKind::Video | ClipKind::Image)) {
            clips.push(clip);
        }
    }
    if clips.is_empty() {
        return Err(ApiError::invalid("only a video or a picture is cut out"));
    }
    clips.sort_by(|a, b| a.start.total_cmp(&b.start));
    let copied = Command::DuplicateClips {
        items: clips.iter().map(|clip| clip.id).collect(),
    };
    // The copies' ids, from laying them on a copy of the document.
    let trial = commands::run(document, &copied, Origin::default())
        .map_err(|error| ApiError::invalid(error.to_string()))?;
    let made = trial.applied.selection.unwrap_or_default();
    if made.len() != clips.len() {
        return Err(ApiError::failed("the clips could not be copied"));
    }
    let starts: Vec<_> = clips
        .iter()
        .filter_map(|clip| document.items.get(clip.id))
        .map(|item| (item.start, item.lane))
        .collect();
    let mut all = vec![
        copied,
        Command::MoveClipsToNewTrack {
            moves: made
                .iter()
                .zip(&starts)
                .map(|(item, (start, _))| ClipMove {
                    item: *item,
                    start: *start,
                    lane: None,
                })
                .collect(),
            bottom: false,
        },
    ];
    let cutout = dm::Cutout {
        mode: dm::CutoutMode::Auto,
        subject: match subject {
            wire::Subject::Auto => dm::Subject::Auto,
            wire::Subject::Person => dm::Subject::Person,
            wire::Subject::Object => dm::Subject::Object,
        },
        feather: FEATHER,
        strokes: Vec::new(),
    };
    for (clip, copy) in clips.iter().zip(&made) {
        let had: Vec<dm::Effect> = document
            .items
            .get(clip.id)
            .map(|item| {
                item.effects
                    .iter()
                    .filter_map(dm::Entry::known)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let with = |put: &[PlanEffect]| -> Vec<dm::Effect> {
            had.iter()
                .cloned()
                .chain(put.iter().map(|put| made_of(put, None)))
                .collect()
        };
        all.push(Command::SetClipCutout {
            item: *copy,
            cutout: Some(cutout.clone()),
        });
        all.push(Command::UpdateClip {
            item: *copy,
            patch: ItemPatch {
                effects: Some(with(front)),
                muted: Some(true),
                ..ItemPatch::default()
            },
        });
        if !back.is_empty() {
            all.push(Command::UpdateClip {
                item: clip.id,
                patch: ItemPatch {
                    effects: Some(with(back)),
                    ..ItemPatch::default()
                },
            });
        }
    }
    Ok(Command::Batch { commands: all })
}
