// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Clips tied to one another as parent and child, and cameras.
//!
//! Tying keeps every picture where it is: the tie remembers where the
//! parent stood, and the child moves by what the parent does from there.
//! Untying keeps it where it is too, by writing what the parent had done
//! into the child's own placement.

use std::collections::{BTreeMap, BTreeSet};

use concat_core::rig::Stand;
use concat_core::timeline::Transform;

use crate::id::TypedId;
use crate::model::rig::{aspect, fitted, home, is_seen, mover, parent_of, rig, stand_at};
use crate::model::{Animated, Content, Ease, Item, ItemId, Key, LaneId, Link, LinkKind};
use crate::time::{Tick, TickLen};

use super::{CommandError, Ed, TITLE_LEN, refuse};

impl Ed<'_> {
    /// `setClipParent`.
    pub(crate) fn set_parent(
        &mut self,
        items: &[ItemId],
        parent: Option<ItemId>,
        at: Tick,
    ) -> Result<(), CommandError> {
        if let Some(parent) = parent {
            let above = self.item(parent)?;
            if !is_seen(self.d, &above) {
                return refuse("Only a clip with a picture can carry others.");
            }
        }
        let mut tied = false;
        for id in items {
            let item = self.item(*id)?;
            let Some(parent) = parent else {
                self.untie(*id, at)?;
                tied = true;
                continue;
            };
            if *id == parent || !is_seen(self.d, &item) {
                continue;
            }
            let above = self.item(parent)?;
            if home(self.d, &above) != home(self.d, &item) {
                return refuse("A clip can be tied only to one on its own timeline.");
            }
            if self.moves(*id, parent) {
                return refuse("That clip is itself moved by this one.");
            }
            tied = true;
            if parent_of(&item) == Some(parent) {
                continue;
            }
            // A detached sound's tie is not a picture's, and stays.
            if item.link.is_some() && parent_of(&item).is_none() {
                continue;
            }
            self.untie(*id, at)?;
            self.tie(*id, parent, at)?;
        }
        if tied {
            Ok(())
        } else {
            refuse("Only a clip with a picture can be tied to another.")
        }
    }

    /// Whether `id` moves `other`, at any remove.
    fn moves(&self, id: ItemId, other: ItemId) -> bool {
        let mut seen = BTreeSet::new();
        let mut at = Some(other);
        while let Some(now) = at.filter(|now| seen.insert(*now)) {
            if now == id {
                return true;
            }
            at = self.d.items.get(now).and_then(parent_of);
        }
        false
    }

    /// Ties `id` to `parent` as they both stand at `at`.
    fn tie(&mut self, id: ItemId, parent: ItemId, at: Tick) -> Result<(), CommandError> {
        let rest = stand_at(self.d, parent, at, false).map(Into::into);
        self.update(id, |item| {
            item.link = Some(Link {
                to: parent,
                kind: LinkKind::ChildOf,
                rest,
            });
        })
    }

    /// Takes a child off its parent, left standing where it stands at `at`
    /// or, if it is not there then, at the end of it nearest that.
    pub(crate) fn untie(&mut self, id: ItemId, at: Tick) -> Result<(), CommandError> {
        let item = self.item(id)?;
        if parent_of(&item).is_none() {
            return Ok(());
        }
        let own = self.on_its_own(id, at)?;
        self.update(id, |item| *item = own)
    }

    /// The item with nothing moving it, standing where its parents have it
    /// at `at`.
    pub(crate) fn on_its_own(&self, id: ItemId, at: Tick) -> Result<Item, CommandError> {
        let mut item = Item::clone(&*self.item(id)?);
        let frame = home(self.d, &item)
            .and_then(|sequence| self.d.sequences.get(sequence))
            .map(|sequence| sequence.frame.clone());
        if let (Some(rig), Some(frame)) = (rig(self.d, id, false), frame) {
            let at = at.max(item.start).min(item.start + item.len);
            let size = fitted(self.d, &item, &frame);
            let time = at.display_seconds();
            carry(&mut item, size, aspect(&frame), |stand| {
                rig.stand_at(stand, time)
            });
        }
        item.link = None;
        Ok(item)
    }

    /// Lets go of what an item moves, before it goes: each is tied to what
    /// moved the item, if anything did, and stands where it stood.
    pub(crate) fn hand_on(&mut self, id: ItemId) -> Result<(), CommandError> {
        let children: Vec<ItemId> = self
            .d
            .items
            .index()
            .tied_to(id)
            .filter(|child| self.d.items.get(*child).and_then(parent_of) == Some(id))
            .collect();
        let above = self.d.items.get(id).and_then(parent_of);
        for child in children {
            let at = self.item(child)?.start;
            self.untie(child, at)?;
            if let Some(above) = above {
                self.tie(child, above, at)?;
            }
        }
        Ok(())
    }

    /// Ties copies as what they are copies of were tied: to the parent's
    /// copy where it was copied too, and else to the same parent. `copies`
    /// is each original and its copy; a copy on another timeline than the
    /// parent keeps the place it had.
    pub(crate) fn tie_copies(
        &mut self,
        copies: &BTreeMap<ItemId, ItemId>,
    ) -> Result<(), CommandError> {
        for (was, now) in copies {
            let original = self.item(*was)?;
            let Some(parent) = parent_of(&original) else {
                continue;
            };
            let copy = self.item(*now)?;
            let to = copies.get(&parent).copied().or_else(|| {
                (home(self.d, &copy) == home(self.d, &original)).then_some(parent)
            });
            match to {
                Some(to) => {
                    let link = original.link.clone().map(|link| Link { to, ..link });
                    self.update(*now, |item| item.link = link)?;
                }
                None => {
                    let own = self.on_its_own(*was, original.start)?;
                    self.update(*now, |item| item.picture = own.picture)?;
                }
            }
        }
        Ok(())
    }

    /// `addCamera`.
    pub(crate) fn add_camera(
        &mut self,
        start: Tick,
        len: Option<TickLen>,
        name: &str,
        lane: Option<LaneId>,
    ) -> Result<(), CommandError> {
        let start = start.max(Tick::ZERO);
        let len = len.unwrap_or(TITLE_LEN);
        let lane = self.lane_for(lane, true, start, len)?;
        let mut item = Item::new(lane, start, len, Content::Camera);
        item.name = name.to_owned();
        let id = self.insert_item(item)?;
        self.out.created = Some(id.any());
        self.out.selection = Some(vec![id]);
        Ok(())
    }

    /// Everything tied to a set of items, however far off: parents,
    /// children and detached sounds.
    pub(crate) fn families(&self, items: &mut BTreeSet<ItemId>) {
        let mut todo: Vec<ItemId> = items.iter().copied().collect();
        while let Some(id) = todo.pop() {
            let to = self.d.items.get(id).and_then(|item| item.link.as_ref());
            let to = to.map(|link| link.to);
            for relative in self.d.items.index().tied_to(id).chain(to) {
                if items.insert(relative) {
                    todo.push(relative);
                }
            }
        }
    }
}

/// Writes a move of the whole picture, `to`, into an item's own placement:
/// its numbers and every key of them. `to` turns, sizes and shifts what it
/// is given, the same for any stand.
pub(super) fn carry(
    item: &mut Item,
    size: (f64, f64),
    aspect: f64,
    to: impl Fn(Stand) -> Stand,
) {
    let base = to(Stand::REST);
    let (grow, turn) = (base.scale, base.rotation);
    let was = item.picture.clone();
    let each = |number: &mut Animated<f64>, change: &dyn Fn(f64) -> f64| {
        number.value = change(number.value);
        for key in &mut number.keys {
            key.value = change(key.value);
        }
    };
    each(&mut item.picture.scale, &|v| (v * grow).max(1e-4));
    each(&mut item.picture.rotation, &|v| v + turn);
    // Where the picture goes at a tick, or with its numbers off their keys.
    let at = |tick: Option<Tick>| {
        let value = |number: &Animated<f64>| match tick {
            Some(tick) if number.is_keyed() => value_at(number, tick),
            _ => number.value,
        };
        let transform = Transform {
            scale: value(&was.scale),
            offset_x: value(&was.offset_x),
            offset_y: value(&was.offset_y),
            rotation: value(&was.rotation),
            stretch_x: value(&was.stretch_x),
            stretch_y: value(&was.stretch_y),
            anchor_x: was.anchor_x,
            anchor_y: was.anchor_y,
        };
        let moved = to(Stand::of(&transform, size, aspect)).put(&transform, size, aspect);
        (moved.offset_x, moved.offset_y)
    };
    let (x, y) = at(None);
    let p = &mut item.picture;
    let turned = turn.abs() > 1e-9 && (p.offset_x.is_keyed() || p.offset_y.is_keyed());
    if turned {
        // A turn mixes the two, so each has a key wherever either had.
        let mut ticks: Vec<Tick> = was
            .offset_x
            .keys
            .iter()
            .chain(&was.offset_y.keys)
            .map(|key| key.at)
            .collect();
        ticks.sort_unstable();
        ticks.dedup();
        let ease = |tick: Tick| {
            was.offset_x
                .keys
                .iter()
                .chain(&was.offset_y.keys)
                .find(|key| key.at == tick)
                .map_or(Ease::LINEAR, |key| key.ease.clone())
        };
        let (mut across, mut down) = (Vec::new(), Vec::new());
        for tick in ticks {
            let (x, y) = at(Some(tick));
            let key = |value| Key {
                at: tick,
                value,
                ease: ease(tick),
            };
            across.push(key(x));
            down.push(key(y));
        }
        p.offset_x.keys = across;
        p.offset_y.keys = down;
    } else {
        for key in &mut p.offset_x.keys {
            key.value = at(Some(key.at)).0;
        }
        for key in &mut p.offset_y.keys {
            key.value = at(Some(key.at)).1;
        }
    }
    p.offset_x.value = x;
    p.offset_y.value = y;
}

/// A keyed number at a tick of its item's content.
fn value_at(number: &Animated<f64>, tick: Tick) -> f64 {
    let mut before = match number.keys.first() {
        Some(first) if tick > first.at => first,
        Some(first) => return first.value,
        None => return number.value,
    };
    for key in &number.keys[1..] {
        if tick <= key.at {
            let t = (tick - before.at).get() as f64 / ((key.at - before.at).get().max(1)) as f64;
            let eased = match &key.ease {
                Ease::Bezier { x1, y1, x2, y2 } => {
                    concat_core::animate::Ease::new(*x1, *y1, *x2, *y2).apply(t)
                }
                Ease::Unknown(_) => t,
            };
            return before.value + (key.value - before.value) * eased;
        }
        before = key;
    }
    before.value
}

/// Where a group stands at a place on its timeline, for what comes out of
/// it to stand there too.
pub(super) fn group_stand(
    model: &crate::model::Model,
    item: &Item,
    at: Tick,
) -> Option<(Stand, f64)> {
    let frame = &model.sequences.get(home(model, item)?)?.frame;
    let aspect = aspect(frame);
    let mut still = item.clone();
    still.picture.motion = Default::default();
    Some((
        mover(model, &still, frame).stand_at(at.display_seconds(), aspect),
        aspect,
    ))
}
