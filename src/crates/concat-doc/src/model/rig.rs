// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! What moves an item from outside it, worked out of the document: the
//! items it is tied to as a child, and the cameras on the lanes over it.
//!
//! The renderer draws with what [`rig`] gives, and an edit that ties or
//! unties an item reads the same, so nothing jumps between the two.

use concat_core::animate::{Ease as EngineEase, Key as EngineKey, Track};
use concat_core::motion::{Cycle, Looping, Motion as EngineMotion, Move as EngineMove, Moving};
use concat_core::rig::{Mover, Rig, Stand, Step};
use concat_core::timeline::Transform;

use super::{
    Animated, Content, Ease, Frame, Item, ItemId, LinkKind, Model, Motion, Rest, SequenceId, Take,
};
use crate::time::{Tick, TickLen};

/// How many parents up a tie is followed: more than anybody makes, and an
/// end to a file that ties things in a ring.
const DEEPEST: usize = 64;

impl From<Rest> for Stand {
    fn from(rest: Rest) -> Stand {
        Stand {
            x: rest.x,
            y: rest.y,
            scale: rest.scale,
            rotation: rest.rotation,
        }
    }
}

impl From<Stand> for Rest {
    fn from(stand: Stand) -> Rest {
        Rest {
            x: stand.x,
            y: stand.y,
            scale: stand.scale,
            rotation: stand.rotation,
        }
    }
}

/// The item that moves this one, if one does.
pub fn parent_of(item: &std::sync::Arc<Item>) -> Option<ItemId> {
    item.link
        .as_ref()
        .filter(|link| link.kind == LinkKind::ChildOf)
        .map(|link| link.to)
}

/// Whether an item has a picture that can be moved: footage, a still, a
/// title, a shape or a group.
pub fn is_seen(model: &Model, item: &Item) -> bool {
    match &item.content {
        Content::Media(cut) => {
            cut.take == Take::Whole
                && model
                    .media
                    .get(cut.media)
                    .is_some_and(|media| media.kind.has_picture() == Some(true))
        }
        Content::Nest(_) | Content::Title(_) | Content::Shape(_) => true,
        _ => false,
    }
}

/// The sequence an item is on.
pub fn home(model: &Model, item: &Item) -> Option<SequenceId> {
    model.lanes.get(item.lane).map(|lane| lane.sequence)
}

/// A frame's width over its height.
pub fn aspect(frame: &Frame) -> f64 {
    f64::from(frame.width.get()) / f64::from(frame.height.get())
}

/// How many frames wide and high an item's picture is once it is fitted
/// in `frame`, before its scale: what an anchor is a share of. Whatever has
/// no size of its own is painted for the frame, and is the frame's.
pub fn fitted(model: &Model, item: &Item, frame: &Frame) -> (f64, f64) {
    let size = match &item.content {
        Content::Media(cut) => model
            .media
            .get(cut.media)
            .and_then(|media| media.size)
            .map(|size| (size.width, size.height)),
        Content::Nest(nest) => model
            .sequences
            .get(nest.sequence)
            .map(|sequence| (sequence.frame.width, sequence.frame.height)),
        _ => None,
    };
    let Some((width, height)) = size else {
        return (1.0, 1.0);
    };
    let crop = item.picture.crop;
    let kept = |a: f64, b: f64| (1.0 - a - b).max(0.1);
    let (across, down) = crop.map_or((1.0, 1.0), |c| {
        (kept(c.left, c.right), kept(c.top, c.bottom))
    });
    let shape = f64::from(width.get()) * across / (f64::from(height.get()) * down);
    let frame = aspect(frame);
    if shape >= frame {
        (1.0, frame / shape)
    } else {
        (shape / frame, 1.0)
    }
}

/// An easing as four numbers; one this build cannot read is a straight
/// line.
fn ease_of(ease: &Ease) -> EngineEase {
    match ease {
        Ease::Bezier { x1, y1, x2, y2 } => EngineEase::new(*x1, *y1, *x2, *y2),
        Ease::Unknown(_) => EngineEase::LINEAR,
    }
}

/// One number's keys by share of its item, past its ends too.
fn track(item: &Item, number: &Animated<f64>) -> Track {
    Track::unclipped(
        number
            .keys
            .iter()
            .map(|key| EngineKey {
                at: (key.at - item.offset).get() as f64 / item.len.get() as f64,
                value: key.value,
                ease: ease_of(&key.ease),
            })
            .collect(),
    )
}

/// An item's entrance, exit and loop as the engine plays them; a move this
/// build does not know is left out.
pub fn motion(motion: &Motion) -> Option<EngineMotion> {
    let seconds = |len: TickLen| crate::time::TickDur::from(len).display_seconds();
    let moving = |m: &super::Move| {
        Some(Moving {
            kind: EngineMove::parse(&m.name)?,
            seconds: seconds(m.len),
        })
    };
    let engine = EngineMotion {
        enter: motion.enter.as_ref().and_then(moving),
        exit: motion.exit.as_ref().and_then(moving),
        cycle: motion.repeat.as_ref().and_then(|l| {
            Some(Looping {
                kind: Cycle::parse(&l.name)?,
                seconds: seconds(l.lap),
                amount: l.amount,
            })
        }),
    };
    (!engine.is_empty()).then_some(engine)
}

/// An item as what moves others: its placement, its keys and its moves
/// along its sequence.
pub fn mover(model: &Model, item: &Item, frame: &Frame) -> Mover {
    let p = &item.picture;
    // A keyed number's keys are the number itself, so they ride on a
    // neutral one, as the renderer has it.
    let own = |number: &Animated<f64>, neutral: f64| {
        if number.is_keyed() {
            neutral
        } else {
            number.value
        }
    };
    Mover {
        start: item.start.display_seconds(),
        duration: crate::time::TickDur::from(item.len).display_seconds(),
        transform: Transform {
            scale: own(&p.scale, 1.0),
            offset_x: own(&p.offset_x, 0.0),
            offset_y: own(&p.offset_y, 0.0),
            rotation: own(&p.rotation, 0.0),
            stretch_x: p.stretch_x.value,
            stretch_y: p.stretch_y.value,
            anchor_x: p.anchor_x,
            anchor_y: p.anchor_y,
        },
        size: fitted(model, item, frame),
        scale: track(item, &p.scale),
        offset_x: track(item, &p.offset_x),
        offset_y: track(item, &p.offset_y),
        rotation: track(item, &p.rotation),
        motion: motion(&p.motion),
    }
}

/// What moves an item from outside it, or None for one on its own: its
/// parents, nearest first, and then, with `cameras`, those on the shown
/// lanes over it that run while it does, lowest first.
pub fn rig(model: &Model, id: ItemId, cameras: bool) -> Option<Rig> {
    let item = model.items.get(id)?;
    let sequence = home(model, item)?;
    let frame = &model.sequences.get(sequence)?.frame;
    let mut steps = Vec::new();
    if is_seen(model, item) || matches!(item.content, Content::Camera) {
        let mut at = item;
        for _ in 0..DEEPEST {
            let Some(link) = at
                .link
                .as_ref()
                .filter(|link| link.kind == LinkKind::ChildOf)
            else {
                break;
            };
            let Some(parent) = model.items.get(link.to) else {
                break;
            };
            steps.push(Step::Parent {
                mover: mover(model, parent, frame),
                rest: link.rest.map_or(Stand::REST, Stand::from),
            });
            at = parent;
        }
    }
    if cameras && is_seen(model, item) {
        let end = item.start + item.len;
        let over = model
            .lanes
            .index()
            .of(sequence)
            .map(|(lane, _)| lane)
            .skip_while(|lane| *lane != item.lane)
            .skip(1)
            .filter(|lane| model.lanes.get(*lane).is_some_and(|lane| lane.visible));
        for lane in over {
            for (camera, _, _) in model.items.index().overlapping(lane, item.start, end) {
                let Some(camera) = model
                    .items
                    .get(camera)
                    .filter(|camera| camera.content == Content::Camera)
                else {
                    continue;
                };
                steps.push(Step::Camera {
                    mover: mover(model, camera, frame),
                    depth: item.picture.depth,
                });
            }
        }
    }
    (!steps.is_empty()).then(|| Rig {
        aspect: aspect(frame),
        steps,
        edge: None,
    })
}

/// Where an item's picture stands at a place on its sequence, with what
/// moves it counted in: its parents, and with `cameras` those over it.
pub fn stand_at(model: &Model, id: ItemId, at: Tick, cameras: bool) -> Option<Stand> {
    let item = model.items.get(id)?;
    let sequence = model.sequences.get(home(model, item)?)?;
    let time = at.display_seconds();
    let own = mover(model, item, &sequence.frame).stand_at(time, aspect(&sequence.frame));
    Some(match rig(model, id, cameras) {
        Some(rig) => rig.stand_at(own, time),
        None => own,
    })
}
