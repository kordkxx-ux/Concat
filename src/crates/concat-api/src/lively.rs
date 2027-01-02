// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The bridge's `live_photo`, `clones` and `collage`: pictures made of
//! layers. Each leaves ordinary clips with ordinary keys, crops and masks,
//! so a hand can go on from there.
//!
//! - A live photo is its character cut out over the photo itself. The two
//!   grow and go at different paces, as near and far things do past a
//!   camera. The one behind still has the character in it, so the one in
//!   front always covers at least as much.
//! - Clones are copies of the character that do what they do a moment
//!   later, in a row beside them or as a trail.
//! - A collage is up to nine clips at once, each cropped to a cell of its
//!   own.

use std::collections::BTreeMap;

use concat_doc::commands::{Command as Doc, Framing, ItemPatch};
use concat_doc::model::{self as dm, ItemId};
use serde::{Deserialize, Serialize};

use crate::ApiError;
use crate::beats;
use crate::bridge::{Curve, Property, Run, effect_of, finite};
use crate::twin::quiet;
use crate::wire::{self, Command as Wire};

const BLUR: &str = "concat.gaussian-blur";
/// The fewest and the most clips of a collage.
const CELLS: std::ops::RangeInclusive<usize> = 2..=9;

/// Which way the camera goes past a photo.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhotoWay {
    /// Another one for every photo: in, left, out, right.
    #[default]
    InTurn,
    /// Towards the character.
    In,
    /// Away from them.
    Out,
    /// To the left.
    Left,
    /// To the right.
    Right,
}

/// Photos that move as if the camera did, the character nearer than what is
/// behind them.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LivePhoto {
    /// The clips; every photo when left out.
    pub clips: Option<Vec<String>>,
    /// Which way.
    pub way: PhotoWay,
    /// How far, 0 to 100; 50 when left out.
    pub amount: Option<f64>,
    /// What is behind goes out of focus, 0 to 100; 0 when left out.
    pub blur: Option<f64>,
    /// Who is near: `person`, `object`, or `auto`; a person when left out.
    pub subject: Option<wire::Subject>,
}

/// On which side of the character the clones are.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloneSide {
    /// On both, in turn.
    #[default]
    Both,
    /// To the left.
    Left,
    /// To the right.
    Right,
    /// Where the character is: a trail of where they were.
    Behind,
}

/// Copies of a character that do what they do a moment later.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Clones {
    /// The clip.
    pub clip: String,
    /// How many, 1 to 6; 4 when left out.
    #[serde(default)]
    pub count: Option<u32>,
    /// Seconds each is later than the one before, 0 to 2; 0.12 when left
    /// out.
    #[serde(default)]
    pub delay: Option<f64>,
    /// Where they are.
    #[serde(default)]
    pub side: CloneSide,
    /// How far apart, a share of the frame's width, 0 to 1; 0.18 when left
    /// out.
    #[serde(default)]
    pub spread: Option<f64>,
    /// How much fainter each is than the one before, 0 to 90. When left
    /// out 25 for a trail and 0 beside them.
    #[serde(default)]
    pub fade: Option<f64>,
    /// Who: `person`, `object`, or `auto`; a person when left out.
    #[serde(default)]
    pub subject: Option<wire::Subject>,
}

/// How the cells of a collage are laid out.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// As many rows and columns as it takes.
    #[default]
    Grid,
    /// One over another.
    Rows,
    /// Side by side.
    Columns,
    /// The first large, the rest in a row under it.
    BigTop,
    /// The first large, the rest in a column beside it.
    BigLeft,
}

/// Clips at once on one screen.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Collage {
    /// The clips, 2 to 9, in the order of the cells.
    pub clips: Vec<String>,
    /// The cells.
    #[serde(default)]
    pub layout: Layout,
    /// Seconds in all; as long as the shortest clip when left out.
    #[serde(default)]
    pub seconds: Option<f64>,
    /// The gap between the cells, 0 to 10 percent of the frame's shorter
    /// side; 1.5 when left out.
    #[serde(default)]
    pub gap: Option<f64>,
    /// How round their corners are, 0 to 100; 0 when left out.
    #[serde(default)]
    pub round: Option<f64>,
    /// Seconds between one cell coming in and the next, 0 to 2; all at once
    /// when left out.
    #[serde(default)]
    pub stagger: Option<f64>,
    /// The cells come in on the song's beats instead, which `beats.find`
    /// has to have heard first.
    #[serde(default)]
    pub on_beats: bool,
}

fn start_of(item: &dm::Item) -> f64 {
    item.start.display_seconds()
}

fn long(item: &dm::Item) -> f64 {
    item.len.dur().display_seconds()
}

fn gone() -> ApiError {
    ApiError::failed("a clip is gone")
}

/// Keys on a number of a clip from its first moment to its last, in place
/// of those there.
fn glide(
    run: &mut Run<'_>,
    id: ItemId,
    property: Property,
    keys: &[(f64, f64, Curve)],
) -> Result<(), ApiError> {
    let name = id.to_string();
    run.wire(&Wire::ClearClipKeys {
        clip_id: name.clone(),
        property: property.wire(),
    })?;
    for (at, value, curve) in keys {
        run.wire(&Wire::SetClipKey {
            clip_id: name.clone(),
            property: property.wire(),
            at: *at,
            value: *value,
            ease: curve.wire(),
        })?;
    }
    Ok(())
}

/// Where a picture stands on the frame: across, down, and how large.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Stand {
    x: f64,
    y: f64,
    scale: f64,
}

/// Both layers of a live photo, each from where to where.
struct Pass {
    back: (Stand, Stand),
    front: (Stand, Stand),
}

/// How the layers go past: `power` is 0 to 1, and `middle` the character's,
/// from the frame's own.
fn pass(way: PhotoWay, power: f64, middle: (f64, f64)) -> Pass {
    // The front one grown about the character, so they stay over the ones
    // behind them rather than sliding off.
    let near = |back: Stand, more: f64| Stand {
        x: back.x - middle.0 * back.scale * (more - 1.0),
        y: back.y - middle.1 * back.scale * (more - 1.0),
        scale: back.scale * more,
    };
    let still = Stand {
        x: 0.0,
        y: 0.0,
        scale: 1.0,
    };
    match way {
        PhotoWay::Left | PhotoWay::Right => {
            let side = if way == PhotoWay::Left { -1.0 } else { 1.0 };
            let (far, over) = (0.05 * power, 0.02 * power);
            // Large enough that no edge of it is ever in the frame.
            let scale = 1.0 + 2.0 * far + 0.01;
            let at = |place: f64| {
                let back = Stand {
                    x: place * far,
                    y: 0.0,
                    scale,
                };
                let mut front = near(back, 1.0 + 0.16 * power);
                front.x += place * over;
                (back, front)
            };
            let (from, to) = (at(-side), at(side));
            Pass {
                back: (from.0, to.0),
                front: (from.1, to.1),
            }
        }
        _ => {
            let far = Stand {
                scale: 1.0 + 0.12 * power,
                ..still
            };
            let ends = (
                (still, near(still, 1.0 + 0.02 * power)),
                (far, near(far, 1.0 + 0.24 * power)),
            );
            let (from, to) = if way == PhotoWay::Out {
                (ends.1, ends.0)
            } else {
                ends
            };
            Pass {
                back: (from.0, to.0),
                front: (from.1, to.1),
            }
        }
    }
}

/// [`LivePhoto`]: the characters' clips, and how it went.
pub(crate) fn live_photo(run: &mut Run<'_>, ask: &LivePhoto) -> Result<Vec<ItemId>, ApiError> {
    let power = ask.amount.unwrap_or(50.0);
    let blur = ask.blur.unwrap_or(0.0);
    finite("amount", power, 0.0, 100.0)?;
    finite("blur", blur, 0.0, 100.0)?;
    let showing = run.document.view.showing;
    let mut ids: Vec<ItemId> = match &ask.clips {
        Some(clips) => {
            let mut ids = Vec::new();
            for clip in clips {
                let (id, item) = run.item(clip)?;
                if !beats::is_picture(&run.document, item) {
                    return Err(ApiError::invalid(format!("{clip} is not a picture")));
                }
                if item.picture.cutout.is_some() {
                    return Err(ApiError::invalid(format!("{clip} is cut out already")));
                }
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            ids
        }
        None => run
            .document
            .items
            .iter()
            .filter(|(_, item)| {
                let here = run.document.lanes.get(item.lane).map(|lane| lane.sequence);
                here == showing
                    && beats::is_picture(&run.document, item)
                    && !beats::is_video(&run.document, item)
                    && item.picture.cutout.is_none()
                    && item.picture.scale.keys.is_empty()
            })
            .map(|(id, _)| id)
            .collect(),
    };
    if ids.is_empty() {
        return Err(ApiError::invalid("there is no photo to bring to life"));
    }
    if ids.len() > 60 {
        return Err(ApiError::invalid("up to 60 photos at a time"));
    }
    ids.sort_by_key(|id| run.document.items.get(*id).map(|item| item.start));
    let mut made = Vec::new();
    for (index, id) in ids.into_iter().enumerate() {
        let item = run.document.items.get(id).cloned().ok_or_else(gone)?;
        if beats::untouched(&item) {
            run.put(Doc::FrameClip {
                item: id,
                framing: Framing::Fill,
                at: item.offset,
            })?;
        }
        let item = run.document.items.get(id).cloned().ok_or_else(gone)?;
        let picture = &item.picture;
        let base = Stand {
            x: picture.offset_x.value,
            y: picture.offset_y.value,
            scale: picture.scale.value,
        };
        // Most stand a little below the middle; a known head says better.
        let middle = crate::heads::on_frame(run.dirs, &run.document, &item, 0.0).map_or(
            (0.0, 0.12),
            |(x, y, size)| {
                (
                    (x - 0.5).clamp(-0.4, 0.4),
                    (y + size - 0.5).clamp(-0.3, 0.4),
                )
            },
        );
        let way = match ask.way {
            PhotoWay::InTurn => {
                [PhotoWay::In, PhotoWay::Left, PhotoWay::Out, PhotoWay::Right][index % 4]
            }
            way => way,
        };
        let pass = pass(way, power / 100.0, middle);
        let copy = run.copy_over(id, None, Some(ask.subject.unwrap_or(wire::Subject::Person)))?;
        for (layer, (from, to)) in [(id, pass.back), (copy, pass.front)] {
            // The frame's own centre grows with it, so what was off it goes
            // further off.
            let on = |stand: Stand| Stand {
                x: base.x * stand.scale + stand.x,
                y: base.y * stand.scale + stand.y,
                scale: base.scale * stand.scale,
            };
            let (from, to) = (on(from), on(to));
            for (property, a, b) in [
                (Property::X, from.x, to.x),
                (Property::Y, from.y, to.y),
                (Property::Scale, from.scale, to.scale),
            ] {
                glide(
                    run,
                    layer,
                    property,
                    &[(0.0, a, Curve::Linear), (1.0, b, Curve::Smooth)],
                )?;
            }
        }
        if blur > 0.0 {
            let radius = (blur * 0.25).clamp(1.0, 50.0);
            run.chain(id, |effects| {
                effects.retain(|effect| effect.package != BLUR);
                effects.push(effect_of(
                    BLUR,
                    &BTreeMap::from([("radius".to_owned(), radius)]),
                ));
                Ok(())
            })?;
        }
        made.push(copy);
    }
    Ok(made)
}

/// [`Clones`]: the clones and the character over them.
pub(crate) fn clones(run: &mut Run<'_>, ask: &Clones) -> Result<Vec<ItemId>, ApiError> {
    let count = ask.count.unwrap_or(4);
    let delay = ask.delay.unwrap_or(0.12);
    let spread = ask.spread.unwrap_or(0.18);
    let fade = ask.fade.unwrap_or(if ask.side == CloneSide::Behind {
        25.0
    } else {
        0.0
    });
    finite("count", f64::from(count), 1.0, 6.0)?;
    finite("delay", delay, 0.0, 2.0)?;
    finite("spread", spread, 0.0, 1.0)?;
    finite("fade", fade, 0.0, 90.0)?;
    let (id, item) = run.item(&ask.clip)?;
    if !beats::is_picture(&run.document, item) {
        return Err(ApiError::invalid("only a video or a picture is cut out"));
    }
    let whole = long(item);
    let item = item.clone();
    if delay * f64::from(count) > whole - 0.1 {
        return Err(ApiError::invalid(format!(
            "{count} clones {delay} s apart need more than the clip's {whole:.2} s"
        )));
    }
    if ask.side == CloneSide::Behind && delay < 0.01 {
        return Err(ApiError::invalid(
            "a trail needs a delay: with none the clones are all where the character is",
        ));
    }
    let subject = ask.subject.unwrap_or(wire::Subject::Person);
    let mut made = Vec::new();
    // The furthest first, so the nearer ones are over it and the character
    // over them all.
    for step in (1..=count).rev() {
        let copy = run.copy_over(id, None, Some(subject))?;
        let late = delay * f64::from(step);
        if late > 1e-6 {
            run.trim(copy, wire::TrimEdge::End, -late)?;
            let name = copy.to_string();
            let lane = run
                .document
                .items
                .get(copy)
                .map(|item| item.lane.to_string());
            run.wire(&Wire::MoveClips {
                moves: vec![wire::ClipMove {
                    clip_id: name,
                    start: start_of(&item) + late,
                    track_id: lane,
                }],
            })?;
        }
        let rank = f64::from(step);
        let across = match ask.side {
            CloneSide::Behind => 0.0,
            CloneSide::Left => -spread * rank,
            CloneSide::Right => spread * rank,
            CloneSide::Both => {
                let side = if step % 2 == 1 { -1.0 } else { 1.0 };
                side * spread * f64::from(step.div_ceil(2))
            }
        };
        if across != 0.0 {
            shifted(run, copy, across)?;
        }
        let rank = if ask.side == CloneSide::Both {
            f64::from(step.div_ceil(2))
        } else {
            rank
        };
        let faint = (1.0 - fade / 100.0).powf(rank);
        fainter(run, copy, faint)?;
        made.push(copy);
    }
    made.push(run.copy_over(id, None, Some(subject))?);
    Ok(made)
}

/// A clip moved across, its keys with it.
fn shifted(run: &mut Run<'_>, id: ItemId, by: f64) -> Result<(), ApiError> {
    rekeyed(run, id, Property::X, |value| value + by)
}

/// A clip fainter than it was, its keys with it.
fn fainter(run: &mut Run<'_>, id: ItemId, by: f64) -> Result<(), ApiError> {
    rekeyed(run, id, Property::Opacity, |value| {
        (value * by).clamp(0.0, 1.0)
    })
}

fn rekeyed(
    run: &mut Run<'_>,
    id: ItemId,
    property: Property,
    change: impl Fn(f64) -> f64,
) -> Result<(), ApiError> {
    let item = run.document.items.get(id).cloned().ok_or_else(gone)?;
    let track = property.track(&item);
    if track.keys.is_empty() {
        let value = change(track.value);
        return if property == Property::Opacity {
            run.put(Doc::UpdateClip {
                item: id,
                patch: ItemPatch {
                    opacity: Some(value),
                    ..ItemPatch::default()
                },
            })
            .map(drop)
        } else {
            run.put(Doc::SetClipTransform {
                item: id,
                offset_x: Some(value),
                offset_y: None,
                rotation: None,
                scale: None,
                stretch_x: None,
                stretch_y: None,
            })
            .map(drop)
        };
    }
    for key in &track.keys {
        run.put(Doc::SetClipKey {
            item: id,
            property: property.wire().doc(),
            at: key.at,
            value: change(key.value),
            ease: key.ease.clone(),
        })?;
    }
    Ok(())
}

/// A cell of a collage, in shares of the frame: left, top, width, height.
type Cell = (f64, f64, f64, f64);

/// The cells for `count` clips, in order, before the gaps.
fn cells(layout: Layout, count: usize, tall: bool) -> Vec<Cell> {
    let share = |at: usize, of: usize| at as f64 / of as f64;
    match layout {
        Layout::Rows => (0..count)
            .map(|at| (0.0, share(at, count), 1.0, share(1, count)))
            .collect(),
        Layout::Columns => (0..count)
            .map(|at| (share(at, count), 0.0, share(1, count), 1.0))
            .collect(),
        Layout::BigTop | Layout::BigLeft => {
            let rest = count - 1;
            let big = if rest == 1 { 0.5 } else { 0.62 };
            std::iter::once((0.0, 0.0, 1.0, big))
                .chain((0..rest).map(|at| (share(at, rest), big, share(1, rest), 1.0 - big)))
                .map(|(x, y, w, h)| {
                    if layout == Layout::BigTop {
                        (x, y, w, h)
                    } else {
                        (y, x, h, w)
                    }
                })
                .collect()
        }
        Layout::Grid => {
            // More rows than columns in an upright frame, and the other way
            // round in a wide one.
            let few = (count as f64).sqrt().floor() as usize;
            let many = count.div_ceil(few);
            let (rows, columns) = if tall { (many, few) } else { (few, many) };
            let mut out = Vec::new();
            for row in 0..rows {
                // A row that is not full is shared by those in it.
                let here = (count - out.len()).min(columns);
                for at in 0..here {
                    out.push((
                        share(at, here),
                        share(row, rows),
                        share(1, here),
                        share(1, rows),
                    ));
                }
            }
            out
        }
    }
}

/// The cell with its share of the gaps taken off: whole ones at the frame's
/// edges, halves between two.
fn inset((x, y, w, h): Cell, (across, down): (f64, f64)) -> Cell {
    let edge = |at: f64, gap: f64, end: f64| {
        if (at - end).abs() < 1e-6 {
            gap
        } else {
            gap / 2.0
        }
    };
    let (left, right) = (edge(x, across, 0.0), edge(x + w, across, 1.0));
    let (top, bottom) = (edge(y, down, 0.0), edge(y + h, down, 1.0));
    (x + left, y + top, w - left - right, h - top - bottom)
}

/// What is cut off a picture of `shape`, width over height, to be `wanted`,
/// about `face` where one is known; with none, less off the top than the
/// bottom, where the heads are.
fn cropped(shape: f64, wanted: f64, face: Option<(f64, f64)>) -> dm::Crop {
    // What is cut off first, for `kept` of it to be about `at`.
    let before = |kept: f64, at: f64| (at - kept / 2.0).clamp(0.0, 1.0 - kept);
    if shape > wanted {
        let kept = wanted / shape;
        let left = face.map_or((1.0 - kept) / 2.0, |face| before(kept, face.0));
        dm::Crop {
            left,
            right: 1.0 - kept - left,
            top: 0.0,
            bottom: 0.0,
        }
    } else {
        let kept = shape / wanted;
        let top = face.map_or((1.0 - kept) * 0.35, |face| before(kept, face.1));
        dm::Crop {
            left: 0.0,
            right: 0.0,
            top,
            bottom: 1.0 - kept - top,
        }
    }
}

/// Where the largest known head of a clip is in its own picture.
fn face_of(run: &Run<'_>, item: &dm::Item, shape: f64, frame: f64) -> Option<(f64, f64)> {
    let plain = dm::Item {
        picture: dm::Picture::default(),
        ..item.clone()
    };
    let (x, y, _) = crate::heads::on_frame(run.dirs, &run.document, &plain, 0.0)?;
    let (wide, high) = ((shape / frame).min(1.0), (frame / shape).min(1.0));
    Some((0.5 + (x - 0.5) / wide, 0.5 + (y - 0.5) / high))
}

/// [`Collage`]: its clips.
pub(crate) fn collage(run: &mut Run<'_>, ask: &Collage) -> Result<Vec<ItemId>, ApiError> {
    let gap = ask.gap.unwrap_or(1.5);
    let round = ask.round.unwrap_or(0.0);
    let stagger = ask.stagger.unwrap_or(0.0);
    finite("gap", gap, 0.0, 10.0)?;
    finite("round", round, 0.0, 100.0)?;
    finite("stagger", stagger, 0.0, 2.0)?;
    let mut ids: Vec<ItemId> = Vec::new();
    for clip in &ask.clips {
        let (id, item) = run.item(clip)?;
        if !beats::is_picture(&run.document, item) {
            return Err(ApiError::invalid(format!("{clip} is not a picture")));
        }
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if !CELLS.contains(&ids.len()) {
        return Err(ApiError::invalid("a collage is of 2 to 9 clips"));
    }
    let first = ids
        .iter()
        .filter_map(|id| run.document.items.get(*id))
        .min_by_key(|item| item.start)
        .cloned()
        .ok_or_else(gone)?;
    let start = start_of(&first);
    let shortest = ids
        .iter()
        .filter_map(|id| run.document.items.get(*id))
        .map(|item| long(item))
        .fold(f64::MAX, f64::min);
    let seconds = ask.seconds.unwrap_or(shortest);
    finite("seconds", seconds, 0.3, 600.0)?;
    let seconds = seconds.min(shortest);

    // When each of them comes in, from the collage's start.
    let count = ids.len();
    let comes: Vec<f64> = if ask.on_beats {
        let song = crate::mixtape::song(run, None)?;
        let from = run
            .document
            .items
            .get(song.id)
            .map_or(0.0, |item| start_of(item));
        let beats: Vec<f64> = song
            .beats
            .iter()
            .map(|beat| from + beat.0 - start)
            .filter(|at| *at > 0.08)
            .collect();
        (0..count)
            .map(|at| match at {
                0 => 0.0,
                at => beats.get(at - 1).copied().unwrap_or(f64::MAX),
            })
            .collect()
    } else {
        (0..count).map(|at| stagger * at as f64).collect()
    };
    if comes.iter().any(|at| *at > seconds - 0.2) {
        return Err(ApiError::invalid(format!(
            "{seconds:.1} s are too short for {count} clips to come in one after another"
        )));
    }

    let frame = run
        .document
        .lanes
        .get(first.lane)
        .and_then(|lane| run.document.sequences.get(lane.sequence))
        .map(|sequence| sequence.frame.clone())
        .ok_or_else(gone)?;
    let (wide, high) = (f64::from(frame.width.get()), f64::from(frame.height.get()));
    let pixels = wide.min(high) * gap / 100.0;
    let gaps = (pixels / wide, pixels / high);
    let cells = cells(ask.layout, count, high >= wide);

    // What comes after them on a lane moves up into the room they leave.
    let mut closed: Vec<(ItemId, f64, String)> = Vec::new();
    for (id, item) in run.document.items.iter() {
        if ids.contains(&id) {
            continue;
        }
        let from = start_of(item);
        let room: f64 = ids
            .iter()
            .filter_map(|one| run.document.items.get(*one))
            .filter(|one| one.lane == item.lane && start_of(one) < from)
            .map(|one| long(one))
            .sum();
        let kept = if item.lane == first.lane {
            seconds
        } else {
            0.0
        };
        if room > kept + 1e-6 {
            closed.push((id, from - room + kept, item.lane.to_string()));
        }
    }

    for (at, id) in ids.iter().enumerate() {
        let item = run.document.items.get(*id).cloned().ok_or_else(gone)?;
        let size = match &item.content {
            dm::Content::Media(cut) => run
                .document
                .media
                .get(cut.media)
                .and_then(|media| media.size),
            _ => None,
        }
        .ok_or_else(|| ApiError::invalid("a picture's size is not known"))?;
        let shape = f64::from(size.width.get()) / f64::from(size.height.get());
        let (x, y, w, h) = inset(cells[at], gaps);
        let wanted = (w * wide) / (h * high);
        let face = face_of(run, &item, shape, wide / high);
        run.trim(*id, wire::TrimEdge::End, seconds - comes[at] - long(&item))?;
        run.wire(&Wire::MoveClips {
            moves: vec![wire::ClipMove {
                clip_id: id.to_string(),
                start: start + comes[at],
                track_id: Some(first.lane.to_string()),
            }],
        })?;
        // As large as its cell: a picture is fitted into the frame by its
        // longer side.
        let scale = if wanted > wide / high { w } else { h };
        for property in [
            Property::X,
            Property::Y,
            Property::Scale,
            Property::ScaleX,
            Property::ScaleY,
            Property::Rotation,
        ] {
            run.wire(&Wire::ClearClipKeys {
                clip_id: id.to_string(),
                property: property.wire(),
            })?;
        }
        run.put(Doc::UpdateClip {
            item: *id,
            patch: ItemPatch {
                crop: Some(Some(cropped(shape, wanted, face))),
                anchor: Some((0.0, 0.0)),
                ..ItemPatch::default()
            },
        })?;
        run.put(Doc::SetClipTransform {
            item: *id,
            offset_x: Some(x + w / 2.0 - 0.5),
            offset_y: Some(y + h / 2.0 - 0.5),
            rotation: Some(0.0),
            scale: Some(scale),
            stretch_x: Some(1.0),
            stretch_y: Some(1.0),
        })?;
        if round > 0.0 {
            corners(run, *id, wanted, round / 100.0)?;
        }
        if comes[at] > 0.0 {
            let here = seconds - comes[at];
            let share = (0.28 / here).min(0.6);
            glide(
                run,
                *id,
                Property::Scale,
                &[
                    (0.0, scale * 0.55, Curve::Linear),
                    (share, scale, Curve::Overshoot),
                ],
            )?;
        }
        // One of them is heard.
        if at > 0 {
            quiet(run, *id)?;
        }
    }
    if !closed.is_empty() {
        run.wire(&Wire::MoveClips {
            moves: closed
                .into_iter()
                .map(|(id, start, lane)| wire::ClipMove {
                    clip_id: id.to_string(),
                    start,
                    track_id: Some(lane),
                })
                .collect(),
        })?;
    }
    Ok(ids)
}

/// Round corners: a mask as large as the picture is.
fn corners(run: &mut Run<'_>, id: ItemId, shape: f64, round: f64) -> Result<(), ApiError> {
    let short = shape.min(1.0);
    let mut mask = dm::Mask::circle(concat_doc::commands::placeholder());
    mask.source = dm::MaskSource::Shape {
        shape: dm::MaskShape::Rectangle,
        width: dm::Animated::fixed(shape / short),
        height: dm::Animated::fixed(1.0 / short),
        roundness: dm::Animated::fixed(round),
    };
    run.put(Doc::UpdateClip {
        item: id,
        patch: ItemPatch {
            masks: Some(vec![mask]),
            ..ItemPatch::default()
        },
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far the front layer covers what it was cut from, at either end.
    #[test]
    fn whoever_is_in_front_is_never_smaller_than_behind() {
        for way in [PhotoWay::In, PhotoWay::Out, PhotoWay::Left, PhotoWay::Right] {
            for power in [0.1, 0.5, 1.0] {
                let pass = pass(way, power, (0.1, 0.12));
                for (back, front) in [(pass.back.0, pass.front.0), (pass.back.1, pass.front.1)] {
                    assert!(front.scale >= back.scale, "{way:?} {power}");
                    // The photo itself covers the frame.
                    let edge = back.scale / 2.0 - back.x.abs();
                    assert!(edge >= 0.5 - 1e-9, "{way:?} {power}: {edge}");
                    // Somebody a fifth of the frame wide hides themselves.
                    for side in [0.0, 0.2] {
                        let behind = back.x + side * back.scale;
                        let (near, far) = (front.x, front.x + 0.2 * front.scale);
                        assert!(
                            behind >= near - 0.011 && behind <= far + 0.011,
                            "{way:?} {power}: {behind} of {near}..{far}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn cells_cover_the_frame() {
        for layout in [
            Layout::Grid,
            Layout::Rows,
            Layout::Columns,
            Layout::BigTop,
            Layout::BigLeft,
        ] {
            for count in CELLS {
                for tall in [false, true] {
                    let cells = cells(layout, count, tall);
                    assert_eq!(cells.len(), count, "{layout:?}");
                    let area: f64 = cells.iter().map(|cell| cell.2 * cell.3).sum();
                    assert!((area - 1.0).abs() < 1e-9, "{layout:?} {count}: {area}");
                }
            }
        }
    }

    #[test]
    fn a_crop_has_the_shape_asked_for() {
        for (shape, wanted, face) in [
            (16.0 / 9.0, 1.0, None),
            (9.0 / 16.0, 2.0, Some((0.5, 0.1))),
            (16.0 / 9.0, 0.5, Some((0.8, 0.5))),
            (1.0, 1.0, None),
        ] {
            let crop = cropped(shape, wanted, face);
            for off in [crop.left, crop.top, crop.right, crop.bottom] {
                assert!((-1e-9..1.0).contains(&off));
            }
            let left = (1.0 - crop.left - crop.right) * shape;
            let down = 1.0 - crop.top - crop.bottom;
            assert!((left / down - wanted).abs() < 1e-9);
        }
    }
}
