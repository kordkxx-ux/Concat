// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `clips.track` and what holds on to it: a point or a head followed
//! through a clip's picture, a clip over it that goes along (`attach`), and
//! an effect that works only where it is (`attach_effect`).
//!
//! What was followed is a fact of the file ([`Track`]), in the file's own
//! seconds and shares of its picture. What it becomes here is ordinary
//! keys: on the place, size and turn of the clip that goes along, or on
//! those of a mask the effect works inside. Nothing stays tied to the track
//! afterwards, so every key can be moved by hand and one undo takes them
//! all back.
//!
//! Between the two is where a clip's picture is on the frame: its crop, its
//! mirroring, the stabilizer's correction, and its own keys. All of them
//! are gone through for each frame of the timeline, the way the renderer
//! goes ([`Shown`]), and only then are the frames thinned to the keys that
//! are needed to say the same.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use concat_doc::commands::{Command as Doc, ItemPatch, KeyProperty, placeholder};
use concat_doc::model::{self as dm, ItemId, Model};
use concat_doc::{Document, Tick};
use concat_effects::manifest::Kind;
use concat_export::flatten::value_at;
use concat_footage::follow::{Aim, Fix, Spot, Track};
use concat_footage::people::{Area, People};
use concat_host::AppDirs;
use concat_vision::stabilize::{self, Correction};
use serde::{Deserialize, Serialize};

use crate::bridge::{Run, check, effect_of, end_of, finite};
use crate::message::{
    Event, Started, TrackFix, TrackFound, TrackGap, TrackPoint, TrackSpace, TrackTarget,
};
use crate::{Api, ApiError};

/// How large a thing pointed at is taken to be, a share of the picture's
/// shorter side.
const SIZE: f64 = 0.12;
/// Places said of a track at most: enough to draw it.
const SAID: usize = 600;
/// A head this near the moment asked for is there at the moment, seconds.
const NEAR: f64 = 0.3;
/// What thinning may be off by: shares of the frame, of a size, degrees.
const PLACE_OFF: f64 = 0.0007;
const SIZE_OFF: f64 = 0.004;
const TURN_OFF: f64 = 0.15;
/// Size and turn are evened out over at least this, in seconds: a wobble in
/// either shows on a word long before it does on the thing it follows.
const STEADY: f64 = 0.08;
/// Evening out at its most, in seconds.
const SMOOTHEST: f64 = 0.4;

/// What to do while the thing is not seen.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lost {
    /// On from where it was last seen to where it is seen again.
    #[default]
    Glide,
    /// Stays where it was last seen, and is there at once when it is back.
    Hold,
    /// Not shown until it is back.
    Hide,
}

/// The shape an effect that follows works in.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Region {
    /// Round.
    #[default]
    Circle,
    /// Square, for a sign or a number plate.
    Rectangle,
}

/// How a clip goes along with what was followed.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AttachAsk {
    /// The clip the thing was followed in.
    pub to: String,
    /// The track, as `track.done` named it.
    pub track: String,
    /// Grows as the thing does.
    pub scale: bool,
    /// Turns as it does.
    pub rotation: bool,
    /// The timeline's second at which the clip is where it should be; the
    /// moment following began at when left out.
    pub at: Option<f64>,
    /// Puts it on the thing, instead of keeping it as far off as it is.
    pub snap: bool,
    /// With `snap`, how far to the right of the thing's middle, in widths
    /// of it.
    pub dx: f64,
    /// The same down, in heights: -1 is over a head.
    pub dy: f64,
    /// While it is not seen.
    pub lost: Lost,
    /// How much shaking is evened out, 0 to 100.
    pub smooth: Option<f64>,
}

impl Default for AttachAsk {
    fn default() -> Self {
        AttachAsk {
            to: String::new(),
            track: String::new(),
            scale: true,
            rotation: true,
            at: None,
            snap: false,
            dx: 0.0,
            dy: 0.0,
            lost: Lost::Glide,
            smooth: None,
        }
    }
}

/// How an effect follows.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectAsk {
    /// The track, as `track.done` named it.
    pub track: String,
    /// The effect's package id.
    pub effect: String,
    /// The knobs that are not at their defaults.
    pub params: std::collections::BTreeMap<String, f64>,
    /// The shape it works in.
    pub shape: Region,
    /// How large that is against the thing: 1 is as large.
    pub grow: f64,
    /// How soft its edge is, 0 to 1.
    pub feather: f64,
    /// Works everywhere but there.
    pub outside: bool,
    /// While it is not seen.
    pub lost: Lost,
    /// How much shaking is evened out, 0 to 100.
    pub smooth: Option<f64>,
}

impl Default for EffectAsk {
    fn default() -> Self {
        EffectAsk {
            track: String::new(),
            effect: String::new(),
            params: std::collections::BTreeMap::new(),
            shape: Region::Circle,
            grow: 1.3,
            feather: 0.25,
            outside: false,
            lost: Lost::Glide,
            smooth: None,
        }
    }
}

/// Where the thing is at one frame, in pixels of whatever it is on, from
/// its top left: its middle, its size against when following began, and its
/// turn in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    x: f64,
    y: f64,
    scale: f64,
    angle: f64,
}

/// How a clip shows its file's picture on the frame.
struct Shown<'a> {
    item: &'a dm::Item,
    file: String,
    moves: bool,
    /// The file's picture, in pixels.
    size: (f64, f64),
    /// The frame, in pixels.
    frame: (f64, f64),
    crop: dm::Crop,
    /// What the crop leaves, fitted into the frame, in its pixels.
    fitted: (f64, f64),
    steady: Option<Correction>,
    /// It is to be stabilized and how the camera moved is not known yet.
    unsteady: bool,
    rate: concat_doc::Rate,
}

impl<'a> Shown<'a> {
    fn of(document: &Model, item: &'a dm::Item, project: &Path) -> Result<Shown<'a>, ApiError> {
        let no = || ApiError::invalid("only a video or a picture has something in it to follow");
        let dm::Content::Media(cut) = &item.content else {
            return Err(no());
        };
        let media = document.media.get(cut.media).ok_or_else(no)?;
        let moves = match media.kind {
            dm::MediaKind::Video if cut.take != dm::Take::Sound => true,
            dm::MediaKind::Image => false,
            _ => return Err(no()),
        };
        let size = media
            .size
            .map(|s| (f64::from(s.width.get()), f64::from(s.height.get())))
            .ok_or_else(|| ApiError::failed("the size of the clip's picture is not known"))?;
        let frame = &document
            .lanes
            .get(item.lane)
            .and_then(|lane| document.sequences.get(lane.sequence))
            .ok_or_else(|| ApiError::failed("the clip is on no timeline"))?
            .frame;
        let crop = item.picture.crop.unwrap_or(dm::Crop {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        });
        let kept = (
            size.0 * (1.0 - crop.left - crop.right).max(1e-3),
            size.1 * (1.0 - crop.top - crop.bottom).max(1e-3),
        );
        let on = (f64::from(frame.width.get()), f64::from(frame.height.get()));
        let fit = (on.0 / kept.0).min(on.1 / kept.1);
        let mut shown = Shown {
            item,
            file: media.path.clone(),
            moves,
            size,
            frame: on,
            crop,
            fitted: (kept.0 * fit, kept.1 * fit),
            steady: None,
            unsteady: false,
            rate: frame.rate,
        };
        if let Some(asked) = item.picture.stabilize.as_ref().filter(|_| moves) {
            match stabilize::Motion::read(&stabilize::motion_dir(project, &media.path)) {
                Some(motion) => {
                    let (a, b) = shown.span();
                    let speed = (b - a) / item.len.dur().display_seconds().max(1e-6);
                    let settings = stabilize::Settings {
                        smoothness: asked.smoothness,
                        max_zoom: asked.max_zoom,
                        tripod: asked.tripod,
                        keep_rotation: asked.keep_rotation,
                    };
                    let found = stabilize::path::correct(&motion, (a, b), speed, &settings);
                    shown.steady = (!found.is_empty()).then_some(found);
                }
                None => shown.unsteady = true,
            }
        }
        Ok(shown)
    }

    fn source_of(&self, content: Tick) -> Option<f64> {
        let dm::Content::Media(cut) = &self.item.content else {
            return None;
        };
        if !self.moves {
            return Some(0.0);
        }
        cut.time.source_of(content).map(Tick::display_seconds)
    }

    /// The seconds of the file the clip shows, the earlier first.
    fn span(&self) -> (f64, f64) {
        let item = self.item;
        let a = self.source_of(item.offset).unwrap_or(0.0);
        let b = self.source_of(item.offset + item.len).unwrap_or(a);
        (a.min(b), a.max(b))
    }

    /// The timeline's frames on which the clip is on screen, the first and
    /// the one past the last, counted as the renderer counts them.
    fn frames(&self) -> (i64, i64) {
        frames_of(self.item, self.rate)
    }

    /// The second of the file on screen at a frame of the timeline.
    fn source_at(&self, frame: i64) -> Option<f64> {
        let fps = self.rate.display_per_second();
        let content = content_at(self.item, self.rate, frame)?;
        let first = self.source_of(self.item.offset)?;
        // The renderer puts a clip's first moment on a frame of its own
        // count, and goes on from there.
        let begins = if self.moves {
            (first * fps).round() / fps
        } else {
            first
        };
        Some(begins + self.source_of(content)? - first)
    }

    /// A clip's number at a frame.
    fn number(&self, number: &dm::Animated<f64>, frame: i64) -> f64 {
        let content = content_at(self.item, self.rate, frame).unwrap_or(self.item.offset);
        let long = self.item.len.dur().display_seconds().max(1e-9);
        let into = (content - self.item.offset).display_seconds();
        value_at(self.item, number, (into / long).clamp(0.0, 1.0))
    }

    /// From a place in the file's picture to the picture as the clip shows
    /// it, in pixels of the frame before it is placed there.
    fn on_picture(&self, spot: &Spot, source: f64) -> Pose {
        let (w, h) = self.size;
        let mut at = (spot.x * w, spot.y * h);
        let (mut scale, mut angle) = (spot.scale, spot.angle);
        if let Some(steady) = &self.steady {
            // The correction says where a place shown is read from.
            let back = steady.at(source).inverse();
            let (x, y) = back.apply(((at.0 - w / 2.0) / h, (at.1 - h / 2.0) / h));
            at = (x * h + w / 2.0, y * h + h / 2.0);
            scale *= back.scale();
            angle += back.angle();
        }
        let fit = self.fitted.0 / (w * (1.0 - self.crop.left - self.crop.right)).max(1e-9);
        let mut x = (at.0 - self.crop.left * w) * fit;
        let mut y = (at.1 - self.crop.top * h) * fit;
        if self.item.picture.flip_h {
            x = self.fitted.0 - x;
            angle = -angle;
        }
        if self.item.picture.flip_v {
            y = self.fitted.1 - y;
            angle = -angle;
        }
        Pose { x, y, scale, angle }
    }

    /// The other way: a place on the picture shown, to shares of the file's.
    fn in_file(&self, (x, y): (f64, f64), source: f64) -> (f64, f64) {
        let (w, h) = self.size;
        let x = if self.item.picture.flip_h {
            self.fitted.0 - x
        } else {
            x
        };
        let y = if self.item.picture.flip_v {
            self.fitted.1 - y
        } else {
            y
        };
        let fit = self.fitted.0 / (w * (1.0 - self.crop.left - self.crop.right)).max(1e-9);
        let mut at = (x / fit + self.crop.left * w, y / fit + self.crop.top * h);
        if let Some(steady) = &self.steady {
            let map = steady.at(source);
            let (x, y) = map.apply(((at.0 - w / 2.0) / h, (at.1 - h / 2.0) / h));
            at = (x * h + w / 2.0, y * h + h / 2.0);
        }
        (at.0 / w, at.1 / h)
    }

    /// The clip's own place at a frame.
    fn placing(&self, frame: i64) -> Placing {
        let p = &self.item.picture;
        let transform = concat_core::timeline::Transform {
            scale: self.number(&p.scale, frame),
            offset_x: self.number(&p.offset_x, frame),
            offset_y: self.number(&p.offset_y, frame),
            rotation: self.number(&p.rotation, frame),
            stretch_x: self.number(&p.stretch_x, frame),
            stretch_y: self.number(&p.stretch_y, frame),
            anchor_x: p.anchor_x,
            anchor_y: p.anchor_y,
        };
        let shift = transform.pivot_shift(self.fitted.0, self.fitted.1);
        Placing {
            centre: (
                self.frame.0 * (0.5 + transform.offset_x) + shift.0,
                self.frame.1 * (0.5 + transform.offset_y) + shift.1,
            ),
            scale: (
                (transform.scale * transform.stretch_x).max(1e-6),
                (transform.scale * transform.stretch_y).max(1e-6),
            ),
            angle: transform.rotation.to_radians(),
            fitted: self.fitted,
        }
    }

    /// Where the thing is on the picture at a frame, if it is seen then.
    fn picture_pose(&self, track: &Track, frame: i64) -> Option<Pose> {
        let source = self.source_at(frame)?;
        let spot = track.at(source).filter(|spot| spot.sure > 0.0)?;
        Some(self.on_picture(spot, source))
    }

    /// And on the frame.
    fn frame_pose(&self, track: &Track, frame: i64) -> Option<Pose> {
        Some(self.placing(frame).place(&self.picture_pose(track, frame)?))
    }

    /// The thing's size when following began, in pixels of the picture as
    /// it is fitted into the frame.
    fn extent(&self, track: &Track) -> (f64, f64) {
        let fit =
            self.fitted.0 / (self.size.0 * (1.0 - self.crop.left - self.crop.right)).max(1e-9);
        (
            track.aim.width * self.size.0 * fit,
            track.aim.height * self.size.1 * fit,
        )
    }
}

/// A clip's place on the frame, in its pixels.
struct Placing {
    centre: (f64, f64),
    scale: (f64, f64),
    angle: f64,
    fitted: (f64, f64),
}

impl Placing {
    fn place(&self, on: &Pose) -> Pose {
        let (sin, cos) = self.angle.sin_cos();
        let x = (on.x - self.fitted.0 / 2.0) * self.scale.0;
        let y = (on.y - self.fitted.1 / 2.0) * self.scale.1;
        Pose {
            x: self.centre.0 + cos * x - sin * y,
            y: self.centre.1 + sin * x + cos * y,
            scale: on.scale * (self.scale.0 * self.scale.1).sqrt(),
            angle: on.angle + self.angle,
        }
    }

    fn back(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let (sin, cos) = self.angle.sin_cos();
        let (dx, dy) = (x - self.centre.0, y - self.centre.1);
        (
            (cos * dx + sin * dy) / self.scale.0 + self.fitted.0 / 2.0,
            (cos * dy - sin * dx) / self.scale.1 + self.fitted.1 / 2.0,
        )
    }
}

/// A brush stroke on the preview, as the file it went over has it.
pub(crate) struct Painted {
    /// The second of the file that was on screen.
    pub at: f64,
    /// Where it went, in shares of the file's picture.
    pub points: Vec<[f64; 2]>,
    /// How wide it is, a share of that picture's width.
    pub size: f64,
}

/// A stroke `size` of the frame's width across, over `points` in shares of
/// the frame, painted on `item` with the timeline at `at`.
pub(crate) fn painted(
    document: &Model,
    item: &dm::Item,
    project: &Path,
    at: f64,
    points: &[[f64; 2]],
    size: f64,
) -> Result<Painted, ApiError> {
    let shown = Shown::of(document, item, project)?;
    let fps = shown.rate.display_per_second();
    let (first, end) = shown.frames();
    let frame = (at * fps + 1e-3).floor();
    if !at.is_finite() || frame < first as f64 || frame >= end as f64 + 1.0 {
        return Err(ApiError::invalid("the clip is not on the screen there"));
    }
    let frame = (frame as i64).min(end - 1);
    let source = shown
        .source_at(frame)
        .ok_or_else(|| ApiError::failed("the clip shows nothing there"))?;
    let placing = shown.placing(frame);
    let points = points
        .iter()
        .map(|[x, y]| {
            let on = placing.back((x * shown.frame.0, y * shown.frame.1));
            let (x, y) = shown.in_file(on, source);
            [x, y]
        })
        .collect();
    let steady = shown
        .steady
        .as_ref()
        .map_or(1.0, |steady| steady.at(source).scale());
    let on_picture =
        size * shown.frame.0 / (placing.scale.0 * placing.scale.1).abs().sqrt().max(1e-6);
    Ok(Painted {
        at: source.max(0.0),
        points,
        size: on_picture / shown.fitted.0
            * (1.0 - shown.crop.left - shown.crop.right).max(1e-3)
            * steady,
    })
}

/// The frame of the timeline a clip starts on, and the one past its last.
fn frames_of(item: &dm::Item, rate: concat_doc::Rate) -> (i64, i64) {
    let fps = rate.display_per_second();
    let start = item.start.display_seconds();
    let first = (start * fps).round() as i64;
    let end = ((start + item.len.dur().display_seconds()) * fps).round() as i64;
    (first, end.max(first + 1))
}

/// A frame of the timeline on a clip's content time.
fn content_at(item: &dm::Item, rate: concat_doc::Rate, frame: i64) -> Option<Tick> {
    let (first, _) = frames_of(item, rate);
    Some(item.offset + (rate.frame_start(frame)? - rate.frame_start(first)?))
}

/// The thing at each frame, where it was seen; and what to do elsewhere.
struct Followed {
    /// The first frame.
    from: i64,
    poses: Vec<Pose>,
    seen: Vec<bool>,
}

/// The poses at frames `from` to `to`, evened out where the thing was seen
/// and filled in where it was not. `None` when it was nowhere seen.
fn filled(seen: Vec<Option<Pose>>, from: i64, lost: Lost, even: f64, fps: f64) -> Option<Followed> {
    let known: Vec<bool> = seen.iter().map(Option::is_some).collect();
    let first = known.iter().position(|k| *k)?;
    let mut poses: Vec<Pose> = Vec::with_capacity(seen.len());
    let mut last = seen[first]?;
    for pose in &seen {
        if let Some(pose) = pose {
            last = *pose;
        }
        poses.push(last);
    }
    // Stretch by stretch, so nothing is evened out across a gap.
    let mut start = 0;
    while start < known.len() {
        let end = known[start..]
            .iter()
            .position(|k| *k != known[start])
            .map_or(known.len(), |n| start + n);
        if known[start] {
            smooth(&mut poses[start..end], even * fps, STEADY.max(even) * fps);
        }
        start = end;
    }
    for i in 0..poses.len() {
        if known[i] {
            continue;
        }
        let before = (0..i).rev().find(|j| known[*j]);
        let after = (i..known.len()).find(|j| known[*j]);
        poses[i] = match (before, after) {
            (Some(a), Some(b)) if lost != Lost::Hold => {
                let t = (i - a) as f64 / (b - a) as f64;
                let (a, b) = (poses[a], poses[b]);
                let mix = |a: f64, b: f64| a + (b - a) * t;
                Pose {
                    x: mix(a.x, b.x),
                    y: mix(a.y, b.y),
                    scale: mix(a.scale, b.scale),
                    angle: mix(a.angle, b.angle),
                }
            }
            (Some(a), _) => poses[a],
            (None, Some(b)) => poses[b],
            (None, None) => return None,
        };
    }
    Some(Followed {
        from,
        poses,
        seen: known,
    })
}

/// The place evened out over `place` frames and the size and turn over
/// `rest`. The ends stay where they are.
fn smooth(poses: &mut [Pose], place: f64, rest: f64) {
    let even = |values: Vec<f64>, over: f64| -> Vec<f64> {
        if over < 0.3 || values.len() < 3 {
            return values;
        }
        let reach = (3.0 * over).ceil() as isize;
        let n = values.len() as isize;
        // Past an end, turned round it: a line stays one to its end.
        let at = |i: isize| {
            if i < 0 {
                2.0 * values[0] - values[(-i).min(n - 1) as usize]
            } else if i >= n {
                2.0 * values[n as usize - 1] - values[(2 * (n - 1) - i).max(0) as usize]
            } else {
                values[i as usize]
            }
        };
        (0..n)
            .map(|i| {
                let (mut sum, mut weights) = (0.0, 0.0);
                for d in -reach..=reach {
                    let weight = (-0.5 * (d as f64 / over).powi(2)).exp();
                    sum += weight * at(i + d);
                    weights += weight;
                }
                sum / weights
            })
            .collect()
    };
    let x = even(poses.iter().map(|p| p.x).collect(), place);
    let y = even(poses.iter().map(|p| p.y).collect(), place);
    let scale = even(poses.iter().map(|p| p.scale.max(1e-6).ln()).collect(), rest);
    let angle = even(poses.iter().map(|p| p.angle).collect(), rest);
    for (i, pose) in poses.iter_mut().enumerate() {
        *pose = Pose {
            x: x[i],
            y: y[i],
            scale: scale[i].exp(),
            angle: angle[i],
        };
    }
}

/// The frames of `values` that are needed for the rest to be within `off`
/// of a straight line from one to the next.
fn needed(values: &[f64], off: f64) -> Vec<usize> {
    let Some(last) = values.len().checked_sub(1) else {
        return Vec::new();
    };
    let mut keep = vec![false; values.len()];
    keep[0] = true;
    keep[last] = true;
    let mut open = vec![(0, last)];
    while let Some((a, b)) = open.pop() {
        let line =
            |i: usize| values[a] + (values[b] - values[a]) * (i - a) as f64 / (b - a).max(1) as f64;
        let far = (a + 1..b)
            .map(|i| (i, (values[i] - line(i)).abs()))
            .max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, away)) = far
            && away > off
        {
            keep[i] = true;
            open.push((a, i));
            open.push((i, b));
        }
    }
    let kept: Vec<usize> = (0..values.len()).filter(|i| keep[*i]).collect();
    let still = values.iter().all(|v| (v - values[0]).abs() <= off);
    if still { vec![0] } else { kept }
}

/// `values`, one a frame from `path.from`, as a number of `item`: keys, or
/// one value when it never changes.
fn keyed(
    item: &dm::Item,
    rate: concat_doc::Rate,
    from: i64,
    values: &[f64],
    off: f64,
) -> dm::Animated<f64> {
    let kept = needed(values, off);
    let mut number = dm::Animated::fixed(values.first().copied().unwrap_or(0.0));
    if kept.len() > 1 {
        number.keys = kept
            .into_iter()
            .filter_map(|i| {
                let at = content_at(item, rate, from + i as i64)?;
                Some(dm::Key::linear(at, values[i]))
            })
            .collect();
    }
    number
}

/// 1 while it is seen and 0 while it is not, from one frame to the next.
fn shows(seen: &[bool], full: f64) -> Vec<f64> {
    seen.iter().map(|s| if *s { full } else { 0.0 }).collect()
}

fn evenness(asked: Option<f64>, track: &Track) -> Result<f64, ApiError> {
    let much = asked.unwrap_or(if track.aim.head { 10.0 } else { 0.0 });
    finite("smooth", much, 0.0, 100.0)?;
    Ok(much / 100.0 * SMOOTHEST)
}

fn known(run: &Run<'_>, shown: &Shown<'_>, name: &str) -> Result<Track, ApiError> {
    Track::known(run.dirs, Path::new(&shown.file), name).ok_or_else(|| {
        ApiError::invalid(format!(
            "there is no track {name} of this clip's file here: clips.track first"
        ))
    })
}

/// What is worth saying of a clip whose picture goes where keys do not say.
/// Its entrance, exit and loop matter only to what lies `over` it:
/// they carry the picture and the masks on it together.
fn remarks(item: &dm::Item, shown: &Shown<'_>, path: &Followed, over: bool) -> Vec<String> {
    let mut notes = Vec::new();
    let fps = shown.rate.display_per_second();
    let lost = path.seen.iter().filter(|s| !**s).count();
    if lost > 0 {
        notes.push(format!(
            "it is not seen for {:.1} of {:.1} seconds: look there, and put it right with `fixes` in clips.track if it should be",
            lost as f64 / fps,
            path.seen.len() as f64 / fps
        ));
    }
    if shown.unsteady {
        notes.push("the clip is to be stabilized and is not measured yet, so what follows will be off once it is: attach again then".to_owned());
    }
    if over && item.picture.motion != dm::Motion::default() {
        notes.push("the clip followed comes on, goes off or loops with an animation, which is not followed".to_owned());
    }
    let moved: Vec<&str> = item
        .effects
        .iter()
        .filter_map(dm::Entry::known)
        .filter(|effect| effect.enabled && MOVES.contains(&effect.package.as_str()))
        .map(|effect| effect.package.as_str())
        .collect();
    if !moved.is_empty() {
        notes.push(format!(
            "what {} does to the picture is not followed",
            moved.join(" and ")
        ));
    }
    notes
}

/// Effects that move the picture they are on.
const MOVES: [&str; 3] = [
    crate::heads::BUMP,
    "overflow.pro-shake",
    "overflow.mixtape-shake",
];

impl Run<'_> {
    /// [`crate::bridge::Action::Attach`].
    pub(crate) fn attach(
        &mut self,
        id: ItemId,
        ask: &AttachAsk,
    ) -> Result<Option<String>, ApiError> {
        let (_, under) = self.item(&ask.to)?;
        let under = under.clone();
        let over = self
            .document
            .items
            .get(id)
            .map(|item| dm::Item::clone(item))
            .ok_or_else(|| ApiError::invalid("no such clip"))?;
        if ask.to == id.to_string() {
            return Err(ApiError::invalid(
                "a clip cannot go along with something in itself: attach what lies over it",
            ));
        }
        let shows_one = match &over.content {
            dm::Content::Media(cut) => {
                cut.take != dm::Take::Sound
                    && self
                        .document
                        .media
                        .get(cut.media)
                        .is_some_and(|m| m.kind != dm::MediaKind::Audio)
            }
            dm::Content::Title(_) | dm::Content::Shape(_) | dm::Content::Nest(_) => true,
            _ => false,
        };
        if !shows_one {
            return Err(ApiError::invalid(
                "only a title, a sticker, a picture or a video goes along with something; for an effect, attach_effect",
            ));
        }
        let of = |item: &dm::Item| self.document.lanes.get(item.lane).map(|l| l.sequence);
        if of(&over) != of(&under) {
            return Err(ApiError::invalid(
                "the two clips are on different timelines",
            ));
        }
        for (name, value) in [("dx", ask.dx), ("dy", ask.dy)] {
            finite(name, value, -20.0, 20.0)?;
        }
        let shown = Shown::of(&self.document, &under, &self.project)?;
        let track = known(self, &shown, &ask.track)?;
        let even = evenness(ask.smooth, &track)?;
        let rate = shown.rate;
        let fps = rate.display_per_second();

        // The frames both are on screen.
        let ((a, b), (c, d)) = (shown.frames(), frames_of(&over, rate));
        let (from, to) = (a.max(c), b.min(d));
        if to <= from {
            return Err(ApiError::invalid(
                "the two clips are never on screen together",
            ));
        }
        let seen: Vec<Option<Pose>> = (from..to).map(|k| shown.frame_pose(&track, k)).collect();
        let path = filled(seen, from, ask.lost, even, fps).ok_or_else(|| {
            ApiError::invalid("what was followed is never seen while this clip is on screen")
        })?;

        // The frame at which it is where it should be.
        let wanted = match ask.at {
            Some(at) => {
                finite("at", at, 0.0, 86_400.0)?;
                (at * fps + 1e-3).floor() as i64
            }
            None => (from..to)
                .min_by(|x, y| {
                    let away = |k: i64| {
                        shown
                            .source_at(k)
                            .map_or(f64::MAX, |s| (s - track.aim.at).abs())
                    };
                    away(*x).total_cmp(&away(*y))
                })
                .unwrap_or(from),
        };
        let wanted = wanted.clamp(from, to - 1);
        let base = path.poses[(wanted - from) as usize];

        // The clip as it is then: the point its size and turn leave alone.
        let at = content_at(&over, rate, wanted).unwrap_or(over.offset);
        let share =
            (at - over.offset).display_seconds() / over.len.dur().display_seconds().max(1e-9);
        let now = |number: &dm::Animated<f64>| value_at(&over, number, share.clamp(0.0, 1.0));
        let p = &over.picture;
        let (w, h) = shown.frame;
        let fitted = match &over.content {
            dm::Content::Media(_) => {
                Shown::of(&self.document, &over, &self.project).map_or((w, h), |shown| shown.fitted)
            }
            _ => (w, h),
        };
        let pivot = (p.anchor_x * fitted.0, p.anchor_y * fitted.1);
        let mut place = (
            (0.5 + now(&p.offset_x)) * w + pivot.0,
            (0.5 + now(&p.offset_y)) * h + pivot.1,
        );
        let (size, turn) = (now(&p.scale), now(&p.rotation));
        if ask.snap {
            let (wide, tall) = shown.extent(&track);
            let (x, y) = (ask.dx * wide * base.scale, ask.dy * tall * base.scale);
            let (sin, cos) = base.angle.sin_cos();
            place = if ask.rotation {
                (base.x + cos * x - sin * y, base.y + sin * x + cos * y)
            } else {
                (base.x + x, base.y + y)
            };
        }
        let arm = (place.0 - base.x, place.1 - base.y);

        let mut numbers: [Vec<f64>; 4] = Default::default();
        for pose in &path.poses {
            let grown = if ask.scale {
                pose.scale / base.scale
            } else {
                1.0
            };
            let turned = if ask.rotation {
                pose.angle - base.angle
            } else {
                0.0
            };
            let (sin, cos) = turned.sin_cos();
            let x = pose.x + grown * (cos * arm.0 - sin * arm.1);
            let y = pose.y + grown * (sin * arm.0 + cos * arm.1);
            numbers[0].push((x - pivot.0) / w - 0.5);
            numbers[1].push((y - pivot.1) / h - 0.5);
            numbers[2].push(size * grown);
            numbers[3].push(turn + turned.to_degrees());
        }
        let mut replaced = Vec::new();
        let mut commands = Vec::new();
        for (values, property, track, name, off, on) in [
            (
                &numbers[0],
                KeyProperty::OffsetX,
                &p.offset_x,
                "x",
                PLACE_OFF,
                true,
            ),
            (
                &numbers[1],
                KeyProperty::OffsetY,
                &p.offset_y,
                "y",
                PLACE_OFF,
                true,
            ),
            (
                &numbers[2],
                KeyProperty::Scale,
                &p.scale,
                "scale",
                SIZE_OFF * size,
                ask.scale,
            ),
            (
                &numbers[3],
                KeyProperty::Rotation,
                &p.rotation,
                "rotation",
                TURN_OFF,
                ask.rotation,
            ),
        ] {
            if !on {
                continue;
            }
            if track.is_keyed() {
                replaced.push(name);
            }
            let made = keyed(&over, rate, path.from, values, off);
            commands.extend(self.keys(id, property, &made));
        }
        let mut notes = remarks(&under, &shown, &path, true);
        if ask.lost == Lost::Hide && path.seen.contains(&false) {
            if p.opacity.is_keyed() {
                notes.push(
                    "its opacity has keys of its own, so it is not hidden while the thing is not seen"
                        .to_owned(),
                );
            } else {
                let made = stepped(&over, rate, path.from, &shows(&path.seen, p.opacity.value));
                commands.extend(self.keys(id, KeyProperty::Opacity, &made));
            }
        }
        if !replaced.is_empty() {
            notes.insert(
                0,
                format!("the keys on its {} were replaced", replaced.join(", ")),
            );
        }
        self.put(Doc::Batch { commands })?;
        Ok((!notes.is_empty()).then(|| notes.join("; ")))
    }

    /// One of a clip's numbers made to be `number`.
    fn keys(&self, item: ItemId, property: KeyProperty, number: &dm::Animated<f64>) -> Vec<Doc> {
        let mut out = vec![Doc::ClearClipKeys { item, property }];
        if number.is_keyed() {
            out.extend(number.keys.iter().map(|key| Doc::SetClipKey {
                item,
                property,
                at: key.at,
                value: key.value,
                ease: key.ease.clone(),
            }));
        } else {
            let only = |which| (which == property).then_some(number.value);
            out.push(Doc::SetClipTransform {
                item,
                offset_x: only(KeyProperty::OffsetX),
                offset_y: only(KeyProperty::OffsetY),
                rotation: only(KeyProperty::Rotation),
                scale: only(KeyProperty::Scale),
                stretch_x: None,
                stretch_y: None,
            });
        }
        out
    }

    /// [`crate::bridge::Action::AttachEffect`].
    pub(crate) fn attach_effect(
        &mut self,
        id: ItemId,
        ask: &EffectAsk,
    ) -> Result<Option<String>, ApiError> {
        check(&ask.effect, Kind::Effect, &ask.params)?;
        finite("grow", ask.grow, 0.1, 10.0)?;
        finite("feather", ask.feather, 0.0, 1.0)?;
        let item = self
            .document
            .items
            .get(id)
            .map(|item| dm::Item::clone(item))
            .ok_or_else(|| ApiError::invalid("no such clip"))?;
        let shown = Shown::of(&self.document, &item, &self.project)?;
        let track = known(self, &shown, &ask.track)?;
        let even = evenness(ask.smooth, &track)?;
        let rate = shown.rate;
        let (from, to) = shown.frames();
        let seen: Vec<Option<Pose>> = (from..to).map(|k| shown.picture_pose(&track, k)).collect();
        let path = filled(seen, from, ask.lost, even, rate.display_per_second())
            .ok_or_else(|| ApiError::invalid("what was followed is never seen in this clip"))?;

        let (w, h) = shown.fitted;
        let short = w.min(h);
        let (wide, tall) = shown.extent(&track);
        let number = |of: &dyn Fn(&Pose) -> f64, off: f64| {
            let values: Vec<f64> = path.poses.iter().map(of).collect();
            keyed(&item, rate, from, &values, off)
        };
        let mask = dm::Mask {
            mode: dm::MaskMode::None,
            invert: ask.outside,
            source: dm::MaskSource::Shape {
                shape: match ask.shape {
                    Region::Circle => dm::MaskShape::Circle,
                    Region::Rectangle => dm::MaskShape::Rectangle,
                },
                width: dm::Animated::fixed(wide * ask.grow / short),
                height: dm::Animated::fixed(tall * ask.grow / short),
                roundness: dm::Animated::fixed(0.0),
            },
            x: number(&|p| p.x / w - 0.5, PLACE_OFF),
            y: number(&|p| p.y / h - 0.5, PLACE_OFF),
            scale: number(&|p| p.scale, SIZE_OFF),
            rotation: number(&|p| p.angle.to_degrees(), TURN_OFF),
            feather: dm::Animated::fixed(ask.feather),
            opacity: if ask.lost == Lost::Hide && path.seen.contains(&false) {
                stepped(&item, rate, from, &shows(&path.seen, 1.0))
            } else {
                dm::Animated::fixed(1.0)
            },
            ..dm::Mask::circle(placeholder())
        };
        let had: Vec<dm::Mask> = item
            .masks
            .iter()
            .filter_map(dm::Entry::known)
            .cloned()
            .collect();
        let held: Vec<_> = had.iter().map(|mask| mask.id).collect();
        let masks = had.into_iter().chain([mask]).collect();
        self.put(Doc::UpdateClip {
            item: id,
            patch: ItemPatch {
                masks: Some(masks),
                ..ItemPatch::default()
            },
        })?;
        let made = self
            .document
            .items
            .get(id)
            .and_then(|item| {
                item.masks
                    .iter()
                    .filter_map(dm::Entry::known)
                    .map(|mask| mask.id)
                    .find(|mask| !held.contains(mask))
            })
            .ok_or_else(|| ApiError::failed("the mask was not made"))?;
        self.chain(id, |effects| {
            let mut effect = effect_of(&ask.effect, &ask.params);
            effect.mask = Some(made);
            let at = end_of(effects).min(effects.len());
            effects.insert(at, effect);
            Ok(())
        })?;
        let notes = remarks(&item, &shown, &path, false);
        Ok((!notes.is_empty()).then(|| notes.join("; ")))
    }
}

/// Values that change from one frame to the next and never in between.
fn stepped(
    item: &dm::Item,
    rate: concat_doc::Rate,
    from: i64,
    values: &[f64],
) -> dm::Animated<f64> {
    keyed(item, rate, from, values, 1e-6)
}

/// The heads and the shots of a clip, and which head is meant.
#[derive(Clone)]
struct Whom {
    index: usize,
    near: Option<(f64, f64)>,
}

/// Where the head meant is nearest the moment: a second of the file, and
/// its box there.
fn head_at(
    people: &People,
    order: &[u32],
    whom: &Whom,
    at: f64,
    (from, to): (f64, f64),
) -> Result<(f64, Area), ApiError> {
    let samples = || {
        people
            .samples
            .iter()
            .filter(|s| s.at >= from - 0.01 && s.at <= to + 0.01)
    };
    let who = match whom.near {
        Some((x, y)) => {
            // Whoever's head is pointed at, in the moments round this one.
            let away = |head: &Area| {
                let (cx, cy) = head.centre();
                let dx = (f64::from(cx) - x) / f64::from(head.width()).max(1e-6);
                let dy = (f64::from(cy) - y) / f64::from(head.height()).max(1e-6);
                dx.hypot(dy)
            };
            samples()
                .filter(|s| (s.at - at).abs() <= 2.0 * NEAR)
                .flat_map(|s| s.people.iter().map(move |p| (s.at, p)))
                .map(|(_, p)| (away(&p.head), p.who))
                .filter(|(away, _)| *away < 1.0)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, who)| who)
                .ok_or_else(|| {
                    ApiError::invalid(
                        "no head was found there: follow it as a point (`kind`: `point`)",
                    )
                })?
        }
        None => *order.get(whom.index).ok_or_else(|| {
            ApiError::invalid(match order.len() {
                0 => "no head was found in this clip: point at it instead (`kind`: `point`)"
                    .to_owned(),
                count => format!(
                    "there is no head {}: {count} were found, counted from 0",
                    whom.index
                ),
            })
        })?,
    };
    samples()
        .filter_map(|s| {
            let head = s.people.iter().find(|p| p.who == who)?.head;
            Some((s.at, head))
        })
        .min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs()))
        .map(|(seen, head)| {
            // Here now, or it is begun with where it is.
            let at = if (seen - at).abs() <= NEAR { at } else { seen };
            (at, head)
        })
        .ok_or_else(|| ApiError::failed("the head was not found again"))
}

/// What was found, as it is said.
fn found(shown: &Shown<'_>, name: &str, track: &Track, space: TrackSpace) -> TrackFound {
    let fps = shown.rate.display_per_second();
    let (from, to) = shown.frames();
    let (wide, tall) = shown.extent(track);
    let all: Vec<Option<Pose>> = (from..to)
        .map(|k| match space {
            TrackSpace::Picture => shown.picture_pose(track, k),
            TrackSpace::Frame => shown.frame_pose(track, k),
        })
        .collect();
    let mut lost: Vec<TrackGap> = Vec::new();
    for (k, pose) in (from..to).zip(&all) {
        if pose.is_some() {
            continue;
        }
        let (a, b) = (k as f64 / fps, (k + 1) as f64 / fps);
        match lost.last_mut() {
            Some(gap) if (gap.to - a).abs() < 0.5 / fps => gap.to = b,
            _ => lost.push(TrackGap { from: a, to: b }),
        }
    }
    let (w, h) = match space {
        TrackSpace::Picture => shown.fitted,
        TrackSpace::Frame => shown.frame,
    };
    let every = all.len().div_ceil(SAID).max(1);
    let path = (from..to)
        .zip(&all)
        .step_by(every)
        .filter_map(|(k, pose)| {
            let pose = (*pose)?;
            Some(TrackPoint {
                time: k as f64 / fps,
                x: pose.x / w,
                y: pose.y / h,
                width: wide * pose.scale / w,
                height: tall * pose.scale / h,
                rotation: pose.angle.to_degrees(),
                sure: shown
                    .source_at(k)
                    .and_then(|s| track.at(s))
                    .map_or(0.0, |spot| f64::from(spot.sure)),
            })
        })
        .collect();
    TrackFound {
        id: name.to_owned(),
        seen: all.iter().flatten().count() as f64 / all.len().max(1) as f64,
        lost,
        path,
    }
}

/// A thing to be followed, worked out from what was pointed at: what a
/// worker needs, and nothing of the window's or the session's.
pub struct Following {
    document: Document<Model>,
    item: dm::Item,
    project: PathBuf,
    aim: Option<Aim>,
    whom: Option<Whom>,
    /// The file's second it was pointed at.
    source: f64,
    put: Vec<Fix>,
    space: TrackSpace,
}

impl Following {
    /// See [`crate::Request::ClipsTrack`].
    pub fn of(
        document: &Document<Model>,
        project: &Path,
        clip_id: &str,
        target: &TrackTarget,
        at: Option<f64>,
        fixes: &[TrackFix],
        space: TrackSpace,
    ) -> Result<Following, ApiError> {
        let no = || ApiError::invalid(format!("no clip {clip_id} on the timeline"));
        let id: ItemId = clip_id.parse().map_err(|_| no())?;
        let item = document
            .items
            .get(id)
            .map(|item| dm::Item::clone(item))
            .ok_or_else(no)?;
        let shown = Shown::of(document, &item, project)?;
        let fps = shown.rate.display_per_second();
        let (first, end) = shown.frames();
        // A place on the timeline and in what was pointed at, in the file.
        let frame_of = |time: f64| -> Result<i64, ApiError> {
            let frame = (time * fps + 1e-3).floor();
            if !time.is_finite() || frame < first as f64 || frame >= end as f64 + 1.0 {
                return Err(ApiError::invalid(format!(
                    "{time} is outside the clip, which runs from {:.3} to {:.3}",
                    first as f64 / fps,
                    end as f64 / fps
                )));
            }
            Ok((frame as i64).min(end - 1))
        };
        let in_file = |frame: i64, x: f64, y: f64| -> Result<(f64, f64, f64), ApiError> {
            finite("x", x, 0.0, 1.0)?;
            finite("y", y, 0.0, 1.0)?;
            let source = shown
                .source_at(frame)
                .ok_or_else(|| ApiError::failed("the clip shows nothing there"))?;
            let on = match space {
                TrackSpace::Picture => (x * shown.fitted.0, y * shown.fitted.1),
                TrackSpace::Frame => shown
                    .placing(frame)
                    .back((x * shown.frame.0, y * shown.frame.1)),
            };
            let (x, y) = shown.in_file(on, source);
            if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                return Err(ApiError::invalid("that place is not on the clip's picture"));
            }
            Ok((source, x, y))
        };
        let moment = match at {
            Some(at) => frame_of(at)?,
            None => first,
        };
        let source = shown
            .source_at(moment)
            .ok_or_else(|| ApiError::failed("the clip shows nothing there"))?;
        let mut put: Vec<Fix> = Vec::new();
        for fix in fixes {
            let (at, x, y) = in_file(frame_of(fix.time)?, fix.x, fix.y)?;
            put.push(Fix { at, x, y });
        }
        let (aim, whom) = match target {
            TrackTarget::Point { x, y, size } => {
                let size = size.unwrap_or(SIZE);
                finite("size", size, 0.01, 1.0)?;
                let (at, x, y) = in_file(moment, *x, *y)?;
                // As large on the file as it was drawn over what is shown.
                let short = match space {
                    TrackSpace::Picture => shown.fitted.0.min(shown.fitted.1),
                    TrackSpace::Frame => {
                        let placing = shown.placing(moment);
                        shown.frame.0.min(shown.frame.1)
                            / (placing.scale.0 * placing.scale.1).sqrt()
                    }
                };
                let fit = shown.extent(&Track {
                    aim: Aim {
                        at,
                        x,
                        y,
                        width: 1.0,
                        height: 1.0,
                        head: false,
                    },
                    spots: Vec::new(),
                });
                let aim = Aim {
                    at,
                    x,
                    y,
                    width: (size * short / fit.0).min(1.0),
                    height: (size * short / fit.1).min(1.0),
                    head: false,
                };
                (Some(aim), None)
            }
            TrackTarget::Head { index, x, y } => {
                let near = match (x, y) {
                    (Some(x), Some(y)) => {
                        let (_, x, y) = in_file(moment, *x, *y)?;
                        Some((x, y))
                    }
                    (None, None) => None,
                    _ => return Err(ApiError::invalid("give both x and y, or neither")),
                };
                let index = index.unwrap_or(0);
                (None, Some(Whom { index, near }))
            }
        };
        drop(shown);
        Ok(Following {
            document: document.clone(),
            item,
            project: project.to_owned(),
            aim,
            whom,
            source,
            put,
            space,
        })
    }

    /// Follows it, saying how far it is, 0 to 1.
    pub fn run(
        &self,
        dirs: &AppDirs,
        stop: &AtomicBool,
        said: &mut dyn FnMut(f32),
    ) -> Result<TrackFound, ApiError> {
        let shown = Shown::of(&self.document, &self.item, &self.project)?;
        let halted = |halt| crate::halt_error(halt, "The following was cancelled");
        let file = PathBuf::from(&shown.file);
        let mut span = shown.span();
        // A little past what is shown, for the frame a cut falls in.
        span = ((span.0 - 0.1).max(0.0), span.1 + 0.1);
        let mut share = 0.0;
        let aim = match (self.aim, self.whom.clone()) {
            (Some(aim), _) => aim,
            (None, whom) => {
                let whom = whom.unwrap_or(Whom {
                    index: 0,
                    near: None,
                });
                let (people, order) =
                    crate::heads::ranked(dirs, &self.document, &self.item, stop, &mut |fraction| {
                        said(0.4 * fraction)
                    })
                    .map_err(halted)?;
                share = 0.4;
                let (at, head) = head_at(&people.0, &order, &whom, self.source, shown.span())?;
                if let Some(shot) = people
                    .1
                    .iter()
                    .flat_map(|shots| &shots.shots)
                    .find(|shot| at >= shot.from && at < shot.to)
                {
                    span = (span.0.max(shot.from), span.1.min(shot.to));
                }
                let (x, y) = head.centre();
                Aim {
                    at,
                    x: f64::from(x),
                    y: f64::from(y),
                    width: f64::from(head.width()),
                    height: f64::from(head.height()),
                    head: true,
                }
            }
        };
        let (name, track) = if shown.moves {
            Track::of(
                dirs,
                &file,
                aim,
                &self.put,
                span,
                2,
                stop,
                &mut |fraction| said(share + (1.0 - share) * fraction),
            )
            .map_err(halted)?
        } else {
            Track::still(dirs, &file, aim).map_err(halted)?
        };
        Ok(found(&shown, &name, &track, self.space))
    }
}

impl Api {
    /// [`crate::Request::ClipsTrack`].
    pub(crate) fn track_clip(
        &mut self,
        path: &str,
        clip_id: &str,
        target: &TrackTarget,
        at: Option<f64>,
        fixes: &[TrackFix],
        space: TrackSpace,
    ) -> Result<Started, ApiError> {
        let session = self.session(path)?;
        let document = session.document().clone();
        let project = session.path().to_owned();
        let following = Following::of(
            &document,
            Path::new(&project),
            clip_id,
            target,
            at,
            fixes,
            space,
        )?;

        let started = Started {
            job: self.jobs.mint(),
            path: project.clone(),
            output: String::new(),
        };
        let job = started.job.clone();
        let clip_id = clip_id.to_owned();
        let dirs = self.dirs.clone();
        let events = Arc::clone(&self.events);
        let stop = Arc::new(AtomicBool::new(false));
        self.looking.retain(|_, stop| Arc::strong_count(stop) > 1);
        self.looking.insert(started.job.clone(), Arc::clone(&stop));
        self.background(started, "following", move || {
            let mut last = -1.0_f32;
            let mut said = |fraction: f32| {
                if fraction - last >= 0.01 {
                    last = fraction;
                    events(Event::TrackProgress {
                        job: job.clone(),
                        path: project.clone(),
                        fraction,
                    });
                }
            };
            let went = following.run(&dirs, &stop, &mut said);
            match went {
                Ok(found) => Event::TrackDone {
                    job,
                    path: project,
                    clip_id,
                    found,
                },
                Err(error) => Event::TrackFailed {
                    job,
                    path: project,
                    error,
                },
            }
        })
    }
}
