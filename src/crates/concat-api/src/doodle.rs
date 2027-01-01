// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The bridge's `doodle`: lines drawn by hand over the picture, which draw
//! themselves, tremble as a hand-made cartoon does and go line by line.

use concat_doc::commands::Command as Doc;
use concat_doc::model::{Content, ItemId, LaneId};
use concat_host::doodles::{self, self as art};
use serde::{Deserialize, Serialize};

use crate::ApiError;
use crate::beats::tick;
use crate::bridge::{Run, finite};
use crate::wire;

/// What a line is drawn with.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ink {
    /// A flat line.
    #[default]
    Marker,
    /// White-hot, in a glow of its colour.
    Neon,
    /// With a white edge, like a sticker.
    Sticker,
}

/// One line.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct DoodleLine {
    /// Where it goes, `[x, y]` in shares of the frame from its top left; one
    /// point is a dot. Its corners are rounded.
    pub points: Vec<[f64; 2]>,
    /// Its colour, `#rrggbb`; yellow when left out.
    #[serde(default)]
    pub color: Option<String>,
    /// How thick, a share of the frame's shorter side, 0.002 to 0.2; 0.015
    /// when left out.
    #[serde(default)]
    pub width: Option<f64>,
    /// What with.
    #[serde(default)]
    pub ink: Ink,
}

/// A drawing over the picture.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Doodle {
    /// The lines, in the order they are drawn.
    pub lines: Vec<DoodleLine>,
    /// From.
    pub start: f64,
    /// How long it is there, 0.3 to 10; 3 when left out.
    #[serde(default)]
    pub seconds: Option<f64>,
    /// How long it takes to draw itself; 1 when left out, 0 is there at once.
    #[serde(default)]
    pub draw: Option<f64>,
    /// How long it takes to go at the end; 0, at once, when left out.
    #[serde(default)]
    pub wipe: Option<f64>,
    /// It does not tremble.
    #[serde(default)]
    pub still: bool,
}

/// The most lines, and the most points in all of them.
const MOST: (usize, usize) = (200, 20_000);

/// Lays the drawing over everything.
pub(crate) fn make(
    run: &mut Run<'_>,
    ask: &Doodle,
) -> Result<(Vec<ItemId>, Option<String>), ApiError> {
    let points: usize = ask.lines.iter().map(|line| line.points.len()).sum();
    if ask.lines.is_empty() || ask.lines.iter().any(|line| line.points.is_empty()) {
        return Err(ApiError::invalid("there is nothing drawn"));
    }
    if ask.lines.len() > MOST.0 || points > MOST.1 {
        return Err(ApiError::invalid(format!(
            "a drawing has up to {} lines and {} points",
            MOST.0, MOST.1
        )));
    }
    finite("start", ask.start, 0.0, 86_400.0)?;
    let seconds = ask.seconds.unwrap_or(3.0);
    finite("seconds", seconds, 0.3, 10.0)?;
    let draw = ask.draw.unwrap_or(seconds.min(2.0) / 2.0);
    finite("draw", draw, 0.0, seconds)?;
    let wipe = ask.wipe.unwrap_or(0.0);
    finite("wipe", wipe, 0.0, seconds - draw)?;
    let lines = ask
        .lines
        .iter()
        .map(|line| {
            let width = line.width.unwrap_or(0.015);
            finite("width", width, 0.002, 0.2)?;
            let color = wire::colour(line.color.as_deref().unwrap_or("#ffd60a"))
                .map_err(ApiError::invalid)?;
            let points = line
                .points
                .iter()
                .map(|[x, y]| {
                    finite("x", *x, -1.0, 2.0)?;
                    finite("y", *y, -1.0, 2.0)?;
                    Ok((*x as f32, *y as f32))
                })
                .collect::<Result<Vec<_>, ApiError>>()?;
            Ok(art::Line {
                points,
                color: [color.r, color.g, color.b, color.a],
                width: width as f32,
                ink: match line.ink {
                    Ink::Marker => art::Ink::Marker,
                    Ink::Neon => art::Ink::Neon,
                    Ink::Sticker => art::Ink::Sticker,
                },
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    let doodle = art::Doodle {
        lines,
        seconds: seconds as f32,
        draw: draw as f32,
        wipe: wipe as f32,
        alive: !ask.still,
    };
    let showing = run
        .document
        .view
        .showing
        .ok_or_else(|| ApiError::invalid("there is no timeline open"))?;
    let frame = run
        .document
        .sequences
        .get(showing)
        .map(|sequence| (sequence.frame.width.get(), sequence.frame.height.get()))
        .ok_or_else(|| ApiError::invalid("there is no timeline open"))?;
    if run.dry {
        return Ok((Vec::new(), Some("it is drawn when it is done".to_owned())));
    }

    let file = doodles::write(&run.project, &doodle, frame).map_err(ApiError::failed)?;
    let file = file.to_string_lossy().into_owned();
    let known = |run: &Run<'_>| {
        run.document
            .media
            .iter()
            .find(|(_, media)| media.path == file)
            .map(|(id, _)| id)
    };
    if known(run).is_none() {
        let media = concat_host::media::probe(&file)
            .map_err(ApiError::failed)?
            .to_new_media();
        run.put(Doc::AddMedia { media })?;
    }
    let media = known(run).ok_or_else(|| ApiError::failed("the drawing was not written"))?;
    let lane = top(run, showing)?;
    let made = run
        .put(Doc::AddClip {
            media,
            lane,
            start: tick(ask.start),
            ripple: false,
        })?
        .items;
    Ok((made, None))
}

/// The lane over every other, if only drawings are on it; a new one if not.
/// What does not fit on it goes to one above it by itself.
fn top(run: &mut Run<'_>, showing: concat_doc::model::SequenceId) -> Result<LaneId, ApiError> {
    let highest = |run: &Run<'_>| {
        run.document
            .lanes
            .index()
            .of(showing)
            .map(|(id, _)| id)
            .last()
            .ok_or_else(|| ApiError::failed("there is no lane"))
    };
    let lane = highest(run)?;
    let document = run.document.clone();
    let mut items = document
        .items
        .index()
        .on_lane(lane)
        .filter_map(|(id, _, _)| document.items.get(id))
        .peekable();
    let drawings = items.peek().is_some()
        && items.all(|item| match &item.content {
            Content::Media(cut) => document.media.get(cut.media).is_some_and(|media| {
                std::path::Path::new(&media.path)
                    .parent()
                    .is_some_and(|folder| folder.ends_with(doodles::FOLDER))
            }),
            _ => false,
        });
    if drawings {
        return Ok(lane);
    }
    run.put(Doc::AddTrack { bottom: false })?;
    highest(run)
}
