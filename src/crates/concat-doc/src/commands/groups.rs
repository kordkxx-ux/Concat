// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Groups: clips put on a timeline of their own that is placed as one
//! clip, so they are moved, cut and treated together, and taken out again.
//!
//! A group's timeline is in no tab. It is there for as long as something
//! nests it, and goes with the last that does; opening the group shows it
//! as any timeline is shown.

use std::collections::{BTreeMap, BTreeSet};

use concat_core::rig::Stand;

use crate::id::TypedId;
use crate::model::rig::{fitted, home, is_seen};
use crate::model::{
    Blend, Content, Entry, Frame, Item, ItemId, LaneId, LinkKind, Model, Nest, Sequence,
    SequenceId, TimeMap,
};
use crate::time::{Tick, TickDur, TickLen};

use super::excerpt::cut_to;
use super::place::{Stack, is_free, lanes};
use super::rig::{carry, group_stand};
use super::{CommandError, Ed, refuse};

/// How far a sequence's items reach.
pub(crate) fn extent(m: &Model, sequence: SequenceId) -> Option<TickLen> {
    m.lanes
        .index()
        .of(sequence)
        .flat_map(|(lane, _)| m.items.index().on_lane(lane))
        .map(|(_, _, end)| end)
        .max()
        .and_then(|end| (end - Tick::ZERO).to_len())
}

/// The sequences that are nested somewhere, and how far each reaches.
pub(crate) type Nested = BTreeMap<SequenceId, Option<TickLen>>;

/// See [`Nested`].
pub(crate) fn nested(m: &Model) -> Nested {
    m.sequences
        .ids()
        .filter(|id| m.items.index().nesting(*id).next().is_some())
        .map(|id| (id, extent(m, id)))
        .collect()
}

impl Ed<'_> {
    /// `groupClips`.
    pub(crate) fn group(&mut self, items: &[ItemId], name: &str) -> Result<(), CommandError> {
        let mut chosen: BTreeSet<ItemId> = BTreeSet::new();
        for id in items {
            // The sound of a whole timeline is not a part of a group of its
            // clips: it stays over everything.
            if self.item(*id)?.content != Content::SoundLayer {
                chosen.insert(*id);
            }
        }
        // What moves with them comes along, and the sound taken off them.
        self.families(&mut chosen);
        let mut homes = chosen
            .iter()
            .filter_map(|id| home(self.d, self.d.items.get(*id)?))
            .collect::<BTreeSet<_>>()
            .into_iter();
        let (Some(outer), None) = (homes.next(), homes.next()) else {
            return refuse("Choose clips on one timeline to group.");
        };
        let all = lanes(self.d, outer);
        self.with_their_transitions(&all, &mut chosen);

        let held: Vec<(ItemId, std::sync::Arc<Item>)> = chosen
            .iter()
            .filter_map(|id| Some((*id, self.d.items.get(*id).cloned()?)))
            .collect();
        let start = held.iter().map(|(_, item)| item.start).min();
        let end = held.iter().map(|(_, item)| item.start + item.len).max();
        let (Some(start), Some(end)) = (start, end) else {
            return refuse("Choose clips to group.");
        };
        let Some(len) = (end - start).to_len() else {
            return refuse("Choose clips to group.");
        };

        let Some(sequence) = self.d.sequences.get(outer).cloned() else {
            return refuse("That timeline is not there any more.");
        };
        // The ground is where backgrounds draw. The group takes the
        // timeline's only with a clip that was standing on it, so nothing
        // over other pictures is given one that covers them.
        let ground = all.iter().copied().find(|lane| {
            let on = self.d.items.index().on_lane(*lane);
            on.into_iter()
                .any(|(id, _, _)| self.d.items.get(id).is_some_and(|i| self.is_ground(i)))
        });
        let grounded = held
            .iter()
            .any(|(_, item)| Some(item.lane) == ground && self.is_ground(item));
        let name = name.trim();
        let mut inner = Sequence::new(
            if name.is_empty() { "Group" } else { name },
            sequence.frame.clone(),
        );
        if grounded {
            inner.background = sequence.background.clone();
        }
        let inner_id: SequenceId = self.mint()?;
        self.d.sequences.insert(inner_id, inner)?;
        let mut places: BTreeMap<LaneId, LaneId> = BTreeMap::new();
        for lane in &all {
            if !held.iter().any(|(_, item)| item.lane == *lane) {
                continue;
            }
            places.insert(*lane, self.lane_like(*lane, inner_id)?);
        }

        let first_on: BTreeMap<LaneId, ItemId> = held
            .iter()
            .filter(|(_, item)| item.start == start)
            .map(|(id, item)| (item.lane, *id))
            .collect();
        let top = all
            .iter()
            .copied()
            .rfind(|lane| held.iter().any(|(_, item)| item.lane == *lane));
        let Some(top) = top else {
            return refuse("Choose clips to group.");
        };
        // A transition on the cut into the group's first clip is on the cut
        // into the group.
        let cut_in = first_on
            .get(&top)
            .and_then(|id| self.d.items.get(*id)?.cut_in.clone());

        // Captions left outside are heard in nothing from now on.
        for (id, _) in &held {
            let outside: Vec<ItemId> = self
                .d
                .items
                .index()
                .heard_in(*id)
                .filter(|caption| !chosen.contains(caption))
                .collect();
            for caption in outside {
                self.update(caption, |item| item.heard = None)?;
            }
        }
        for (id, item) in &held {
            let ends_here = |other: &Item| other.start + other.len == item.start;
            let alone = !held
                .iter()
                .any(|(_, other)| other.lane == item.lane && ends_here(other));
            let on_ground = Some(item.lane) == ground;
            let places = &places;
            let chosen = &chosen;
            self.update(*id, |item| {
                item.lane = places.get(&item.lane).copied().unwrap_or(item.lane);
                item.start = Tick::ZERO + (item.start - start);
                if alone {
                    item.cut_in = None;
                }
                if !on_ground {
                    item.picture.background = None;
                }
                if item
                    .heard
                    .is_some_and(|heard| !chosen.contains(&heard.clip))
                {
                    item.heard = None;
                }
                for hidden in &mut item.unheard {
                    hidden.lane = places.get(&hidden.lane).copied().unwrap_or(item.lane);
                }
            })?;
        }

        let lane = if is_free(self.d, top, start, len, &[]) {
            top
        } else {
            self.new_lane(outer, Stack::Above(top))?
        };
        let mut nest = Item::new(
            lane,
            start,
            len,
            Content::Nest(Nest {
                sequence: inner_id,
                time: TimeMap::default(),
            }),
        );
        nest.name = if name.is_empty() { "Group" } else { name }.to_owned();
        if lane == top {
            nest.cut_in = cut_in;
        }
        let made = self.insert_item(nest)?;
        self.sweep_transitions(outer)?;
        self.out.created = Some(made.any());
        self.out.selection = Some(vec![made]);
        Ok(())
    }

    /// Whether an item can stand on the ground lane, which backgrounds
    /// draw behind: a picture of a file, or a group.
    fn is_ground(&self, item: &Item) -> bool {
        matches!(item.content, Content::Media(_) | Content::Nest(_)) && is_seen(self.d, item)
    }

    /// Holds the transitions of a choice to those between the chosen clips:
    /// something chosen begins or ends under it, and nothing that is left
    /// outside does. What only runs on beneath one is not part of it.
    fn with_their_transitions(&self, all: &[LaneId], chosen: &mut BTreeSet<ItemId>) {
        let mut over = Vec::new();
        for (at, lane) in all.iter().enumerate() {
            for (id, start, end) in self.d.items.index().transitions_on(*lane) {
                let (mut ours, mut theirs, mut beneath, mut outside) = (false, false, false, false);
                for (other, from, to) in all[..at]
                    .iter()
                    .flat_map(|below| self.d.items.index().overlapping(*below, start, end))
                {
                    if !self.d.items.get(other).is_some_and(|i| is_seen(self.d, i)) {
                        continue;
                    }
                    let cut = from > start || to < end;
                    if chosen.contains(&other) {
                        ours |= cut;
                        beneath = true;
                    } else {
                        theirs |= cut;
                        outside = true;
                    }
                }
                if !theirs && (ours || (beneath && !outside)) {
                    over.push(id);
                }
            }
        }
        // One over anything left outside stays where it is.
        chosen.retain(|id| !self.d.items.get(*id).is_some_and(|i| i.is_transition()));
        chosen.extend(over);
    }

    /// A lane on top of `sequence` with another's settings.
    fn lane_like(&mut self, lane: LaneId, sequence: SequenceId) -> Result<LaneId, CommandError> {
        let made = self.new_lane(sequence, Stack::Top)?;
        if let Some(was) = self.d.lanes.get(lane).cloned() {
            self.d.lanes.update(made, |lane| {
                lane.visible = was.visible;
                lane.muted = was.muted;
                lane.captions.clone_from(&was.captions);
            })?;
        }
        Ok(made)
    }

    /// `ungroupClips`.
    pub(crate) fn ungroup(&mut self, id: ItemId) -> Result<(), CommandError> {
        let group = self.item(id)?;
        let Content::Nest(nest) = &group.content else {
            return refuse("Only a group can be taken apart.");
        };
        let TimeMap::Linear { src_in, speed } = nest.time else {
            return refuse("Set the group's speed back to 1x to take it apart.");
        };
        if speed.num() < 0 || speed.num().unsigned_abs() != speed.den() {
            return refuse("Set the group's speed back to 1x to take it apart.");
        }
        let (inner, outer) = (nest.sequence, self.sequence_of(group.lane)?);
        // The stretch of the inner timeline the group shows, and what takes
        // a place on it to one on the outer.
        let from = src_in + (group.offset - Tick::ZERO);
        let to = from + group.len;
        let stand = group_stand(self.d, &group, group.start);
        self.hand_on(id)?;
        let sources = lanes(self.d, inner);
        let mut copies: BTreeMap<ItemId, ItemId> = BTreeMap::new();
        let mut under = group.lane;
        for source in sources {
            let there: Vec<ItemId> = self
                .d
                .items
                .index()
                .on_lane(source)
                .filter(|(_, start, end)| *start < to && *end > from)
                .map(|(id, _, _)| id)
                .collect();
            if there.is_empty() {
                continue;
            }
            let lane = self.new_lane(outer, Stack::Above(under))?;
            under = lane;
            if let Some(was) = self.d.lanes.get(source).cloned() {
                self.d.lanes.update(lane, |lane| {
                    lane.visible = was.visible;
                    lane.muted = was.muted;
                    lane.captions.clone_from(&was.captions);
                })?;
            }
            for was in there {
                let item = self.item(was)?;
                let mut piece = self.copy_of(&item)?;
                self.own_group(&mut piece)?;
                if !cut_to(&mut piece, from, to) {
                    continue;
                }
                piece.lane = lane;
                piece.start = group.start + (piece.start - from);
                piece.link = None;
                self.wear_group(&mut piece, &item, &group, stand)?;
                copies.insert(was, self.insert_item(piece)?);
            }
        }
        for (was, now) in &copies {
            let item = self.item(*was)?;
            let heard = item.heard.and_then(|mut heard| {
                heard.clip = *copies.get(&heard.clip)?;
                Some(heard)
            });
            let link = item
                .link
                .clone()
                .filter(|link| link.kind != LinkKind::ChildOf)
                .and_then(|mut link| {
                    link.to = *copies.get(&link.to)?;
                    Some(link)
                });
            self.update(*now, |item| {
                item.heard = heard;
                item.link = link;
            })?;
        }
        self.tie_copies(&copies)?;
        // Where a parent stood when its child was tied goes with the group's
        // own placement, as the parent did.
        if let Some((group, aspect)) = stand {
            for now in copies.values() {
                self.update(*now, |item| {
                    if let Some(rest) = item.link.as_mut().and_then(|link| link.rest.as_mut()) {
                        *rest = Stand::from(*rest)
                            .carried(&Stand::REST, &group, aspect)
                            .into();
                    }
                })?;
            }
        }
        self.take_out(id)?;
        if self.d.items.index().on_lane(group.lane).next().is_none()
            && lanes(self.d, outer).len() > 1
        {
            self.d.lanes.remove(group.lane)?;
        }
        self.sweep_transitions(outer)?;
        let made: Vec<ItemId> = copies.into_values().collect();
        self.out.created = made.first().map(|id| id.any());
        self.out.selection = Some(made);
        Ok(())
    }

    /// What a group did to its picture and its sound as a whole, done to
    /// one clip out of it: its placement as it is at the group's start, its
    /// strength, its blend and its chains.
    fn wear_group(
        &mut self,
        piece: &mut Item,
        was: &Item,
        group: &Item,
        stand: Option<(Stand, f64)>,
    ) -> Result<(), CommandError> {
        // The chains' effects are ids of the group's: each clip has its own.
        let mut worn = group.clone();
        worn.masks.clear();
        worn.markers.clear();
        worn.cut_in = None;
        for effect in worn
            .effects
            .iter_mut()
            .chain(&mut worn.filters)
            .filter_map(Entry::known_mut)
        {
            effect.mask = None;
        }
        // Keys are on the group's time, and would be read on the clip's.
        for effect in worn.effects.iter_mut().filter_map(Entry::known_mut) {
            for param in effect.params.values_mut() {
                param.value = param.value.or(param.keys.first().map(|key| key.value));
                param.keys.clear();
            }
        }
        if is_seen(self.d, was) {
            let copy = self.copy_of(&worn)?;
            piece.effects.extend(copy.effects);
            if let Some((stand, aspect)) = stand
                && stand != Stand::REST
                && let Some(frame) = self
                    .d
                    .sequences
                    .get(home(self.d, was).unwrap_or(self.showing()?))
                    .map(|sequence| sequence.frame.clone())
            {
                let size = fitted(self.d, was, &frame);
                carry(piece, size, aspect, |own| {
                    own.carried(&Stand::REST, &stand, aspect)
                });
            }
            let strength = group.picture.opacity.value.clamp(0.0, 1.0);
            piece.picture.opacity.value *= strength;
            for key in &mut piece.picture.opacity.keys {
                key.value *= strength;
            }
            if piece.picture.blend == Blend::Normal {
                piece.picture.blend = group.picture.blend.clone();
            }
        }
        if matches!(was.content, Content::Media(_) | Content::Nest(_)) {
            if !group.filters.is_empty() {
                let copy = self.copy_of(&worn)?;
                piece.filters.extend(copy.filters);
            }
            piece.sound.muted |= group.sound.muted;
            let volume = group.sound.volume.value;
            piece.sound.volume.value *= volume;
            for key in &mut piece.sound.volume.keys {
                key.value *= volume;
            }
        }
        Ok(())
    }

    /// Gives a copy of a group a timeline of its own, so that changing what
    /// is in the one leaves the other. Nothing for any other item.
    pub(crate) fn own_group(&mut self, copy: &mut Item) -> Result<(), CommandError> {
        if let Content::Nest(nest) = &mut copy.content {
            nest.sequence = self.copy_sequence(nest.sequence)?;
        }
        Ok(())
    }

    /// A copy of a sequence, in no tab.
    fn copy_sequence(&mut self, sequence: SequenceId) -> Result<SequenceId, CommandError> {
        let Some(original) = self.d.sequences.get(sequence).cloned() else {
            return refuse("That timeline is not there any more.");
        };
        let mut copy = (*original).clone();
        copy.residual.derived = None;
        copy.markers.retain(|entry| entry.known().is_some());
        for marker in copy.markers.iter_mut().filter_map(Entry::known_mut) {
            marker.id = self.mint()?;
            marker.residual.derived = None;
        }
        let new: SequenceId = self.mint()?;
        self.d.sequences.insert(new, copy)?;
        let mut copies: BTreeMap<ItemId, ItemId> = BTreeMap::new();
        for source in lanes(self.d, sequence) {
            let lane = self.lane_like(source, new)?;
            let there: Vec<ItemId> = self
                .d
                .items
                .index()
                .on_lane(source)
                .map(|(id, _, _)| id)
                .collect();
            for id in there {
                let item = self.item(id)?;
                let mut piece = self.copy_of(&item)?;
                self.own_group(&mut piece)?;
                piece.lane = lane;
                piece.link = None;
                copies.insert(id, self.insert_item(piece)?);
            }
        }
        for (was, now) in &copies {
            let item = self.item(*was)?;
            let link = item.link.clone().and_then(|mut link| {
                link.to = *copies.get(&link.to)?;
                Some(link)
            });
            let heard = item.heard.and_then(|mut heard| {
                heard.clip = *copies.get(&heard.clip)?;
                Some(heard)
            });
            self.update(*now, |item| {
                item.link = link;
                item.heard = heard;
            })?;
        }
        Ok(new)
    }

    /// `setTimelineVideo`: a sequence's frame, and that of the groups in it
    /// that had the same one.
    pub(crate) fn set_frame(
        &mut self,
        sequence: SequenceId,
        frame: &Frame,
    ) -> Result<(), CommandError> {
        let Some(was) = self.d.sequences.get(sequence).map(|s| s.frame.clone()) else {
            return Ok(());
        };
        let mut todo = vec![sequence];
        while let Some(sequence) = todo.pop() {
            self.d
                .sequences
                .update(sequence, |held| held.frame = frame.clone())?;
            let inside: Vec<SequenceId> = lanes(self.d, sequence)
                .into_iter()
                .flat_map(|lane| self.d.items.index().on_lane(lane).collect::<Vec<_>>())
                .filter_map(|(id, _, _)| self.d.items.get(id)?.nests())
                .filter(|inner| self.d.sequences.get(*inner).is_some_and(|s| s.frame == was))
                .collect();
            if *frame != was {
                todo.extend(inside);
            }
        }
        Ok(())
    }

    /// The pass after a command: a group that showed all of its timeline
    /// goes on showing all of it, and a timeline that was only ever a
    /// group's goes with the last group that showed it.
    pub(crate) fn follow_groups(&mut self, before: &Nested) -> Result<(), CommandError> {
        for (sequence, was) in before {
            let now = extent(self.d, *sequence);
            let (Some(was), Some(now)) = (*was, now) else {
                continue;
            };
            if was == now {
                continue;
            }
            let holders: Vec<ItemId> = self.d.items.index().nesting(*sequence).collect();
            for id in holders {
                let item = self.item(id)?;
                let Content::Nest(nest) = &item.content else {
                    continue;
                };
                let whole = nest.time.source_of(item.offset + item.len) == Some(Tick::ZERO + was);
                let TimeMap::Linear { speed, .. } = &nest.time else {
                    continue;
                };
                if !whole || speed.num() <= 0 {
                    continue;
                }
                let more = (now.dur() - was.dur()).get() as f64 / speed.display();
                let mut change = TickDur::new(more.round() as i64);
                let end = item.start + item.len;
                let next = self
                    .d
                    .items
                    .index()
                    .on_lane(item.lane)
                    .filter(|(other, start, _)| *other != id && *start >= end)
                    .map(|(_, start, _)| start)
                    .min();
                if let Some(next) = next {
                    change = change.min(next - end);
                }
                if let Some(len) = (item.len.dur() + change).to_len()
                    && len != item.len
                {
                    self.update(id, |item| item.len = len)?;
                }
            }
        }
        // Emptied from the outside in: a group in a group goes after it.
        let mut left: BTreeSet<SequenceId> = before.keys().copied().collect();
        loop {
            let gone: Vec<SequenceId> = left
                .iter()
                .copied()
                .filter(|id| {
                    self.d.sequences.contains(*id)
                        && self.d.items.index().nesting(*id).next().is_none()
                        && self.d.view.showing != Some(*id)
                        && !self.d.view.tabs.contains(id)
                })
                .collect();
            if gone.is_empty() {
                return Ok(());
            }
            for sequence in gone {
                left.remove(&sequence);
                self.drop_sequence(sequence)?;
            }
        }
    }

    /// A sequence with its lanes and what is on them, gone.
    pub(crate) fn drop_sequence(&mut self, sequence: SequenceId) -> Result<(), CommandError> {
        for lane in lanes(self.d, sequence) {
            let on: Vec<ItemId> = self
                .d
                .items
                .index()
                .on_lane(lane)
                .map(|(id, _, _)| id)
                .collect();
            for id in on {
                self.d.items.remove(id)?;
            }
            self.d.lanes.remove(lane)?;
        }
        self.d.sequences.remove(sequence)?;
        Ok(())
    }
}
