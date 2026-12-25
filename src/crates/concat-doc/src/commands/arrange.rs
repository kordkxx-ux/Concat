// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Arranging by hand to a beat: a clip slipped under its cuts, clips and
//! looks copied, and marked places on the timeline.

use crate::id::TypedId;
use crate::model::ids::known;
use crate::model::{
    Color, Content, Entry, Item, ItemId, Marker, MarkerId, MediaKind, Residual, SequenceId, Take,
    Title,
};
use crate::time::{Tick, TickDur, TickLen};

use super::place::is_free;
use super::speed::{covered, map_of, move_keys, share_kept, with_in_point};
use super::{CommandError, Ed, HAIR, refuse};

const NO_SLIP: &str = "Only a clip of a video or a sound can be slipped.";

impl Ed<'_> {
    /// Whether an item is cut from a still, all of which shows all the time.
    fn is_still(&self, item: &Item) -> bool {
        let Content::Media(cut) = &item.content else {
            return false;
        };
        self.d
            .media
            .get(cut.media)
            .is_some_and(|file| file.kind == MediaKind::Image)
    }

    /// `slipClip`.
    pub(crate) fn slip(&mut self, id: ItemId, by: TickDur) -> Result<(), CommandError> {
        let item = self.item(id)?;
        let (Some(map), Some((from, span))) = (map_of(&item), covered(&item)) else {
            return refuse(NO_SLIP);
        };
        if self.is_still(&item) {
            return refuse(NO_SLIP);
        }
        // The earlier end of what it shows, whichever way it plays.
        let (first, last) = (from.min(from + span), from.max(from + span));
        let mut by = by;
        if let Some(length) = self.file_length(&item) {
            by = by.min(Tick::ZERO + length.dur() - last);
        }
        by = by.max(Tick::ZERO - first);
        if by == TickDur::ZERO {
            return Ok(());
        }
        let Some(map) = with_in_point(map, item.offset, from + by) else {
            return Ok(());
        };
        self.update(id, |item| match &mut item.content {
            Content::Media(cut) => cut.time = map,
            Content::Nest(nest) => nest.time = map,
            _ => {}
        })
    }

    /// How long the file a clip is cut from runs, where that is known.
    fn file_length(&self, item: &Item) -> Option<TickLen> {
        let Content::Media(cut) = &item.content else {
            return None;
        };
        self.d.media.get(cut.media)?.length
    }

    /// `copyClips`.
    pub(crate) fn copy_clips(&mut self, items: &[ItemId], at: Tick) -> Result<(), CommandError> {
        let showing = self.showing()?;
        let mut held = Vec::new();
        for id in items {
            let item = self.item(*id)?;
            if !held.iter().any(|(other, _)| other == id) {
                held.push((*id, item));
            }
        }
        held.sort_by_key(|(id, item)| (item.start, *id));
        let Some(origin) = held.first().map(|(_, item)| item.start) else {
            return Ok(());
        };
        let at = at.max(Tick::ZERO);
        let mut copies = Vec::with_capacity(held.len());
        let mut pairs = std::collections::BTreeMap::new();
        for (id, item) in &held {
            let mut copy = self.copy_of(item)?;
            self.own_group(&mut copy)?;
            copy.cut_in = None;
            copy.link = None;
            copy.start = at + (item.start - origin);
            copy.lane = if self.sequence_of(item.lane)? != showing {
                self.first_free(showing, copy.start, copy.len)?
            } else if is_free(self.d, item.lane, copy.start, copy.len, &[]) {
                item.lane
            } else {
                self.free_from(item.lane, copy.start, copy.len, &[])?
            };
            let copy = self.insert_item(copy)?;
            pairs.insert(*id, copy);
            copies.push(copy);
        }
        self.tie_copies(&pairs)?;
        self.out.created = copies.first().map(|id| id.any());
        self.out.selection = Some(copies);
        Ok(())
    }

    /// Whether an item is heard and not seen.
    fn is_sound(&self, item: &Item) -> bool {
        match &item.content {
            Content::Media(cut) => {
                cut.take == Take::Sound
                    || self
                        .d
                        .media
                        .get(cut.media)
                        .is_some_and(|file| file.kind == MediaKind::Audio)
            }
            Content::SoundLayer => true,
            _ => false,
        }
    }

    /// `copyLook`.
    pub(crate) fn copy_look(
        &mut self,
        from: ItemId,
        items: &[ItemId],
        placement: bool,
    ) -> Result<(), CommandError> {
        let mut source = Item::clone(&*self.item(from)?);
        let sound = self.is_sound(&source);
        // Only what is given is copied, so no id is made for nothing.
        source.markers.clear();
        source.cut_in = None;
        if sound {
            source.effects.clear();
            source.masks.clear();
        } else {
            source.filters.clear();
        }
        let mut given = false;
        for id in items {
            let Some(target) = self.d.items.get(*id).cloned() else {
                continue;
            };
            // A transition is its package: it has no look to give or take.
            if *id == from
                || source.is_transition()
                || target.is_transition()
                || self.is_sound(&target) != sound
            {
                continue;
            }
            given = true;
            let mut look = self.copy_of(&source)?;
            move_keys(
                &mut look,
                share_kept(source.offset, source.len, target.offset, target.len),
            );
            self.update(*id, |item| wear(item, look, sound, placement))?;
        }
        if given {
            Ok(())
        } else {
            refuse("None of these clips can take that look.")
        }
    }

    /// The marker, and the sequence it is on.
    fn marker(&self, marker: MarkerId) -> Result<(SequenceId, Marker), CommandError> {
        self.d
            .sequences
            .iter()
            .find_map(|(id, sequence)| {
                let held = known(&sequence.markers).find(|held| held.id == marker)?;
                Some((id, held.clone()))
            })
            .ok_or(CommandError::Gone {
                what: "marker",
                id: marker.any(),
            })
    }

    /// `addMarker`.
    pub(crate) fn add_marker(
        &mut self,
        at: Tick,
        name: &str,
        color: Option<Color>,
    ) -> Result<(), CommandError> {
        let sequence = self.showing()?;
        let at = at.max(Tick::ZERO);
        let there = self.d.sequences.get(sequence).and_then(|held| {
            known(&held.markers)
                .find(|marker| marker.at <= at + HAIR && at <= marker.at + HAIR)
                .map(|marker| marker.id)
        });
        if let Some(there) = there {
            self.out.created = Some(there.any());
            return Ok(());
        }
        let id: MarkerId = self.mint()?;
        let marker = Marker {
            id,
            at,
            len: TickDur::ZERO,
            name: name.trim().to_owned(),
            color,
            residual: Residual::default(),
        };
        self.d
            .sequences
            .update(sequence, |held| held.markers.push(Entry::Known(marker)))?;
        self.out.created = Some(id.any());
        Ok(())
    }

    /// `setMarker`.
    pub(crate) fn set_marker(
        &mut self,
        marker: MarkerId,
        at: Option<Tick>,
        name: Option<&str>,
        color: Option<Option<Color>>,
    ) -> Result<(), CommandError> {
        let (sequence, _) = self.marker(marker)?;
        self.d.sequences.update(sequence, |held| {
            for one in held.markers.iter_mut().filter_map(Entry::known_mut) {
                if one.id != marker {
                    continue;
                }
                if let Some(at) = at {
                    one.at = at.max(Tick::ZERO);
                }
                if let Some(name) = name {
                    one.name = name.trim().to_owned();
                }
                if let Some(color) = color {
                    one.color = color;
                }
            }
        })?;
        Ok(())
    }

    /// `removeMarkers`.
    pub(crate) fn remove_markers(&mut self, markers: &[MarkerId]) -> Result<(), CommandError> {
        for marker in markers {
            let (sequence, _) = self.marker(*marker)?;
            self.d.sequences.update(sequence, |held| {
                held.markers
                    .retain(|entry| entry.known().is_none_or(|held| held.id != *marker));
            })?;
        }
        Ok(())
    }
}

/// Puts `look`, a copy of the clip it is taken from with its keys already on
/// `item`'s time, on `item`.
fn wear(item: &mut Item, look: Item, sound: bool, placement: bool) {
    if sound {
        item.filters = look.filters;
        item.sound.volume = look.sound.volume;
        item.sound.fade_in = look.sound.fade_in;
        item.sound.fade_out = look.sound.fade_out;
        return;
    }
    item.effects = look.effects;
    item.masks = look.masks;
    let (from, to) = (look.picture, &mut item.picture);
    to.opacity = from.opacity;
    to.blend = from.blend;
    to.motion = from.motion;
    if placement {
        to.offset_x = from.offset_x;
        to.offset_y = from.offset_y;
        to.scale = from.scale;
        to.rotation = from.rotation;
        to.stretch_x = from.stretch_x;
        to.stretch_y = from.stretch_y;
        to.anchor_x = from.anchor_x;
        to.anchor_y = from.anchor_y;
        to.flip_h = from.flip_h;
        to.flip_v = from.flip_v;
        to.crop = from.crop;
    }
    match (&mut item.content, look.content) {
        (Content::Title(own), Content::Title(style)) => {
            *own = Title {
                content: std::mem::take(&mut own.content),
                runs: std::mem::take(&mut own.runs),
                words: std::mem::take(&mut own.words),
                ..style
            };
        }
        (Content::Shape(own), Content::Shape(style)) => *own = style,
        _ => {}
    }
}
