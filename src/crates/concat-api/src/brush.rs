// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `cutout.paint`, `cutout.tune`: a cutout put right by hand. A front end
//! says where a finger went on the preview; what of the file lay under it,
//! through the clip's place, keys, crop, flips and stabilization, is worked
//! out here.

use std::path::Path;

use concat_doc::Tick;
use concat_doc::commands::Command;
use concat_doc::model::{self as dm, ItemId};

use crate::apart::FEATHER;
use crate::{Api, ApiError, EditorView, track, wire};

/// The most places one stroke is kept with: a finger tells far more than
/// its line needs, and they are all written in the project.
const PLACES: usize = 200;

/// One stroke as the preview had it.
pub(crate) struct Dab {
    pub tool: wire::BrushTool,
    pub size: f64,
    pub points: Vec<[f64; 2]>,
    pub at: f64,
    pub subject: wire::Subject,
}

impl Api {
    fn painted_item(&self, path: &str, clip_id: &str) -> Result<(ItemId, dm::Item), ApiError> {
        let document = self.session(path)?.document();
        let no = || ApiError::invalid(format!("no clip {clip_id} on the timeline"));
        let id: ItemId = clip_id.parse().map_err(|_| no())?;
        let item = document.items.get(id).ok_or_else(no)?;
        Ok((id, dm::Item::clone(item)))
    }

    /// [`crate::Request::CutoutPaint`].
    pub(crate) fn paint_cutout(
        &mut self,
        path: &str,
        clip_id: &str,
        dab: &Dab,
    ) -> Result<EditorView, ApiError> {
        if dab.points.is_empty() || dab.points.iter().flatten().any(|v| !v.is_finite()) {
            return Err(ApiError::invalid(
                "a stroke goes through at least one place",
            ));
        }
        if !dab.size.is_finite() || !(0.001..=2.0).contains(&dab.size) {
            return Err(ApiError::invalid("`size` is from 0.001 to 2"));
        }
        let (id, item) = self.painted_item(path, clip_id)?;
        let session = self.session(path)?;
        let every = dab.points.len().div_ceil(PLACES);
        let last = dab.points.len() - 1;
        let points: Vec<[f64; 2]> = dab
            .points
            .iter()
            .enumerate()
            .filter(|(k, _)| k % every == 0 || *k == last)
            .map(|(_, point)| *point)
            .collect();
        let painted = track::painted(
            &session.document(),
            &item,
            Path::new(session.path()),
            dab.at,
            &points,
            dab.size,
        )?;
        let on = |[x, y]: &[f64; 2]| (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y);
        if !painted.points.iter().any(on) {
            return Err(ApiError::invalid("that place is not on the clip's picture"));
        }
        // A smart brush asks what is under each place, and there is
        // nothing beside the picture; a plain one may come in from there.
        let smart = matches!(
            dab.tool,
            wire::BrushTool::SmartBrush | wire::BrushTool::SmartEraser
        );
        let points = painted
            .points
            .into_iter()
            .filter(|point| !smart || on(point))
            .collect();
        let stroke = Command::AddCutoutStroke {
            item: id,
            stroke: dm::Stroke {
                tool: wire::brush(dab.tool),
                size: painted.size,
                points,
                at: Tick::from_display_seconds(painted.at),
            },
        };
        let command = if item.picture.cutout.is_some() {
            stroke
        } else {
            Command::Batch {
                commands: vec![
                    Command::SetClipCutout {
                        item: id,
                        cutout: Some(dm::Cutout {
                            mode: dm::CutoutMode::Custom,
                            subject: wire::subject(dab.subject),
                            feather: FEATHER,
                            strokes: Vec::new(),
                        }),
                    },
                    stroke,
                ],
            }
        };
        self.apply_doc(path, command)
    }

    /// [`crate::Request::CutoutTune`].
    pub(crate) fn tune_cutout(
        &mut self,
        path: &str,
        clip_id: &str,
        strokes: Option<usize>,
        feather: Option<f64>,
        subject: Option<wire::Subject>,
    ) -> Result<EditorView, ApiError> {
        let (id, item) = self.painted_item(path, clip_id)?;
        let mut cutout = item
            .picture
            .cutout
            .ok_or_else(|| ApiError::invalid("the clip is not cut out"))?;
        if let Some(count) = strokes {
            cutout.strokes.truncate(count);
            if cutout.strokes.is_empty() {
                cutout.mode = dm::CutoutMode::Auto;
            }
        }
        if let Some(feather) = feather {
            if !feather.is_finite() || !(0.0..=0.2).contains(&feather) {
                return Err(ApiError::invalid("`feather` is from 0 to 0.2"));
            }
            cutout.feather = feather;
        }
        if let Some(asked) = subject {
            cutout.subject = wire::subject(asked);
        }
        self.apply_doc(
            path,
            Command::SetClipCutout {
                item: id,
                cutout: Some(cutout),
            },
        )
    }
}
