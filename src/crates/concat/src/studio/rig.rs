// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Layers that move as one: a clip tied to another, clips put in a group,
//! and the camera over them all. What the clip's menu, the keys and the
//! OverFlow page's Layers do; the moving itself is the engine's.

use concat_core::rig::Stand;

use super::*;

/// The numbers a camera move is made of.
const NUMBERS: [KeyProperty; 4] = [
    KeyProperty::OffsetX,
    KeyProperty::OffsetY,
    KeyProperty::Scale,
    KeyProperty::Rotation,
];

/// A camera move put on in one click: where the camera stands at its start
/// and at its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraMove {
    pub id: &'static str,
    from: Stand,
    to: Stand,
}

const fn stand(x: f64, y: f64, scale: f64, rotation: f64) -> Stand {
    Stand {
        x,
        y,
        scale,
        rotation,
    }
}

pub const CAMERA_MOVES: [CameraMove; 7] = [
    CameraMove {
        id: "in",
        from: Stand::REST,
        to: stand(0.0, 0.0, 1.35, 0.0),
    },
    CameraMove {
        id: "out",
        from: stand(0.0, 0.0, 1.35, 0.0),
        to: Stand::REST,
    },
    CameraMove {
        id: "left",
        from: stand(0.1, 0.0, 1.25, 0.0),
        to: stand(-0.1, 0.0, 1.25, 0.0),
    },
    CameraMove {
        id: "right",
        from: stand(-0.1, 0.0, 1.25, 0.0),
        to: stand(0.1, 0.0, 1.25, 0.0),
    },
    CameraMove {
        id: "up",
        from: stand(0.0, 0.1, 1.25, 0.0),
        to: stand(0.0, -0.1, 1.25, 0.0),
    },
    CameraMove {
        id: "down",
        from: stand(0.0, -0.1, 1.25, 0.0),
        to: stand(0.0, 0.1, 1.25, 0.0),
    },
    CameraMove {
        id: "roll",
        from: stand(0.0, 0.0, 1.35, -6.0),
        to: stand(0.0, 0.0, 1.35, 6.0),
    },
];

fn number(stand: &Stand, property: KeyProperty) -> f64 {
    match property {
        KeyProperty::OffsetX => stand.x,
        KeyProperty::OffsetY => stand.y,
        KeyProperty::Scale => stand.scale,
        _ => stand.rotation,
    }
}

/// The edits that put a camera at `at` for good, its keys gone.
fn held_still(item: ItemId, camera: &Item, at: &Stand) -> Vec<Command> {
    let mut commands: Vec<Command> = NUMBERS
        .into_iter()
        .filter(|property| doc_view::animated(camera, *property).is_keyed())
        .map(|property| Command::ClearClipKeys { item, property })
        .collect();
    commands.push(Command::SetClipTransform {
        item,
        offset_x: Some(at.x),
        offset_y: Some(at.y),
        rotation: Some(at.rotation),
        scale: Some(at.scale),
        stretch_x: None,
        stretch_y: None,
    });
    commands
}

impl CameraMove {
    fn commands(&self, item: ItemId, camera: &Item) -> Vec<Command> {
        let mut commands = held_still(item, camera, &self.from);
        for property in NUMBERS {
            let (first, last) = (number(&self.from, property), number(&self.to, property));
            if first == last {
                continue;
            }
            let key = |at, value, ease| Command::SetClipKey {
                item,
                property,
                at,
                value,
                ease,
            };
            commands.push(key(camera.offset, first, model::Ease::LINEAR));
            commands.push(key(
                camera.offset + camera.len,
                last,
                doc_view::ease_of([0.42, 0.0, 0.58, 1.0]),
            ));
        }
        commands
    }

    /// Whether the camera moves so now.
    pub fn on(&self, camera: &Item) -> bool {
        let end = camera.offset + camera.len;
        [(camera.offset, &self.from), (end, &self.to)]
            .iter()
            .all(|(at, stand)| {
                NUMBERS.into_iter().all(|property| {
                    let held = doc_view::value_at(doc_view::animated(camera, property), *at);
                    (held - number(stand, property)).abs() < 1e-3
                })
            })
    }
}

/// Whether a camera stands at rest with nothing moving it.
pub fn at_rest(camera: &Item) -> bool {
    NUMBERS.into_iter().all(|property| {
        let held = doc_view::animated(camera, property);
        !held.is_keyed() && (held.value - number(&Stand::REST, property)).abs() < 1e-9
    })
}

impl Studio {
    /// One thing by itself, or several as one step.
    fn rig_apply(&mut self, mut commands: Vec<Command>) {
        let command = match commands.len() {
            0 => return,
            1 => commands.remove(0),
            _ => Command::Batch { commands },
        };
        self.apply(command);
        self.request_preview();
    }

    // ── ties ──

    /// The clips `id` can be tied to: those with a picture on screen while
    /// it is, but for the ones it moves itself.
    pub(crate) fn rig_parents(&self, id: &str) -> Vec<String> {
        let Some(clip) = self.clip(id) else {
            return Vec::new();
        };
        let me = [id.to_owned()];
        doc_view::items(self.doc())
            .into_iter()
            .filter(|(other, _)| other.to_string() != id)
            .filter(|(_, other)| {
                self.kind(other).is_visual()
                    && other.start < doc_view::end(clip)
                    && doc_view::end(other) > clip.start
                    && !self.moved_by(other, &me)
            })
            .map(|(other, _)| other.to_string())
            .collect()
    }

    /// What the clip is tied to.
    pub(crate) fn rig_parent(&self, id: &str) -> Option<String> {
        let link = self.clip(id)?.link.as_ref()?;
        (link.kind == model::LinkKind::ChildOf).then(|| link.to.to_string())
    }

    /// The clips chosen that can be tied to something.
    pub(crate) fn rig_chosen(&self) -> Vec<String> {
        self.selection
            .iter()
            .filter(|id| {
                self.clip(id)
                    .is_some_and(|clip| self.kind(clip).is_visual() && !self.lane_locked(clip.lane))
            })
            .cloned()
            .collect()
    }

    /// The clips moved by `parent` from here on, or on their own again:
    /// nothing jumps at the playhead.
    pub(crate) fn rig_tie(&mut self, clips: &[String], parent: Option<&str>) {
        let items: Vec<ItemId> = clips
            .iter()
            .filter(|id| Some(id.as_str()) != parent)
            .filter_map(|id| doc_view::parse(id))
            .collect();
        if items.is_empty() {
            return;
        }
        self.rig_apply(vec![Command::SetClipParent {
            items,
            parent: parent.and_then(doc_view::parse),
            at: doc_view::tick(f64::from(self.playhead)),
        }]);
    }

    // ── groups ──

    /// Whether Group has something to work on: a clip or more, none of it
    /// on a locked lane.
    pub(crate) fn can_group(&self) -> bool {
        !self.selection.is_empty()
            && self.selection.iter().all(|id| {
                self.clip(id).is_some_and(|clip| {
                    self.kind(clip) != Kind::SoundLayer && !self.lane_locked(clip.lane)
                })
            })
    }

    /// The chosen clips put in a group, left selected.
    pub(crate) fn group_selected(&mut self) {
        if !self.can_group() {
            self.notify(&t("studio.selectClipTimelineFirst"), true);
            return;
        }
        let items = self
            .selection
            .iter()
            .filter_map(|id| doc_view::parse(id))
            .collect();
        let made = self.apply(Command::GroupClips {
            items,
            name: t("phoneRig.group"),
        });
        if let Some(id) = made_item(made) {
            self.selection = vec![id];
        }
        self.request_preview();
    }

    /// The groups chosen taken apart, their clips back where they were.
    pub(crate) fn ungroup_selected(&mut self) {
        let commands = self
            .selection
            .iter()
            .filter(|id| {
                self.clip(id).is_some_and(|clip| {
                    self.kind(clip) == Kind::Group && !self.lane_locked(clip.lane)
                })
            })
            .filter_map(|id| {
                Some(Command::UngroupClips {
                    item: doc_view::parse(id)?,
                })
            })
            .collect();
        self.rig_apply(commands);
    }

    /// Into the group: its own timeline shown, the playhead on the frame it
    /// was on.
    pub(crate) fn open_group(&mut self, id: &str) {
        self.flush_commit();
        let Some(clip) = self.clip(id) else {
            return;
        };
        let (Some(sequence), Some(outer)) = (clip.nests(), doc_view::showing(self.doc())) else {
            return;
        };
        let at = f64::from(self.playhead);
        let held = at.clamp(doc_view::start_s(clip), doc_view::end_s(clip));
        let inside = doc_view::source_second(clip, held);
        self.outside.insert(outer.to_string(), self.playhead);
        self.selection.clear();
        self.crop_mode = None;
        self.apply(Command::SelectTimeline { sequence });
        self.seek(inside as f32);
    }

    /// The group whose clips are on the lanes, and the timeline it is on.
    pub(crate) fn group_open(&self) -> Option<(ItemId, model::SequenceId)> {
        let doc = self.doc();
        let group = doc.items.index().nesting(doc_view::showing(doc)?).next()?;
        let outer = doc_view::sequence_of(doc, doc_view::item(doc, group)?)?;
        Some((group, outer))
    }

    /// Out of the group its clips are on the lanes of, the group selected
    /// and the playhead where it was.
    pub(crate) fn leave_group(&mut self) -> bool {
        self.flush_commit();
        let Some((group, sequence)) = self.group_open() else {
            return false;
        };
        let back = self.outside.remove(&sequence.to_string());
        self.crop_mode = None;
        self.apply(Command::SelectTimeline { sequence });
        let id = group.to_string();
        let start = self
            .clip(&id)
            .map_or(0.0, |clip| doc_view::start_s(clip) as f32);
        self.selection = vec![id];
        self.seek(back.unwrap_or(start));
        true
    }

    /// Out of every group: what an export is of.
    pub(crate) fn leave_groups(&mut self) {
        // A group in a group, as deep as they go; a file that nests them in
        // a ring still ends.
        for _ in 0..64 {
            if !self.leave_group() {
                return;
            }
        }
    }

    // ── the camera ──

    /// The camera chosen, or the one over the lanes at the playhead.
    pub(crate) fn rig_camera(&self) -> Option<String> {
        let chosen = self
            .selection
            .iter()
            .find(|id| self.kind_by(id) == Kind::Camera);
        chosen.cloned().or_else(|| {
            let at = doc_view::tick(f64::from(self.playhead));
            doc_view::items(self.doc())
                .into_iter()
                .find(|(_, item)| {
                    self.kind(item) == Kind::Camera && item.start <= at && at < doc_view::end(item)
                })
                .map(|(id, _)| id.to_string())
        })
    }

    /// A camera over the whole of the timeline, or the one already there at
    /// the playhead; selected either way.
    pub(crate) fn add_camera(&mut self) {
        if let Some(id) = self.rig_camera() {
            self.selection = vec![id];
            return;
        }
        let doc = self.doc();
        if !doc_view::items(doc)
            .iter()
            .any(|(_, item)| self.kind(item).is_visual())
        {
            self.notify(&t("phoneRig.nothingToFilm"), true);
            return;
        }
        let len = doc_view::duration(doc) - Tick::ZERO;
        let made = self.apply(Command::AddCamera {
            start: Tick::ZERO,
            len: len.to_len(),
            name: t("phoneRig.camera"),
            lane: None,
        });
        if let Some(id) = made_item(made) {
            self.selection = vec![id];
        }
        self.request_preview();
    }

    /// A move put on the camera in place of what it did; none holds it
    /// still.
    pub(crate) fn move_camera(&mut self, id: &str, to: Option<&CameraMove>) {
        let (Some(item), Some(camera)) = (doc_view::parse(id), self.clip(id)) else {
            return;
        };
        let commands = match to {
            Some(to) => to.commands(item, camera),
            None => held_still(item, camera, &Stand::REST),
        };
        self.rig_apply(commands);
    }

    /// Whether a camera films the clip at any time it is on.
    pub(crate) fn rig_filmed(&self, id: &str) -> bool {
        let Some(clip) = self.clip(id) else {
            return false;
        };
        doc_view::items(self.doc()).iter().any(|(_, item)| {
            self.kind(item) == Kind::Camera
                && item.start < doc_view::end(clip)
                && doc_view::end(item) > clip.start
        })
    }

    /// How far behind the camera's plane the clips are: on the echo, and
    /// one step for the whole drag.
    pub(crate) fn rig_depth(&mut self, clips: &[String], depth: f64) {
        // On the frame is easy to come back to.
        let depth = if depth.abs() < 0.06 { 0.0 } else { depth };
        let commands: Vec<Command> = clips
            .iter()
            .filter_map(|id| {
                Some(Command::UpdateClip {
                    item: doc_view::parse(id)?,
                    patch: ItemPatch {
                        depth: Some(depth),
                        ..ItemPatch::default()
                    },
                })
            })
            .collect();
        if commands.is_empty() {
            return;
        }
        self.flush_commit();
        let now = std::time::Instant::now();
        self.continue_gesture("rig-depth", now);
        self.apply_within("rig-depth", Command::Batch { commands });
        self.last_commit = Some(("rig-depth".to_owned(), now));
        self.request_preview();
    }
}

#[cfg(test)]
mod tests {
    use concat_doc::model::MediaKind;

    use super::*;
    use crate::doc_view::bench::Bench;

    #[test]
    fn a_camera_move_is_known_by_its_ends_and_taken_off_whole() {
        let mut bench = Bench::new();
        let lane = bench.main_lane();
        let media = bench.add_media("a.mov", MediaKind::Video, 4.0);
        bench.add_clip(media, lane, 0.0);
        let made = bench.apply(&Command::AddCamera {
            start: Tick::ZERO,
            len: (doc_view::duration(bench.doc()) - Tick::ZERO).to_len(),
            name: "Camera".to_owned(),
            lane: None,
        });
        let id = made
            .created
            .and_then(|id| id.typed::<ItemId>())
            .expect("a camera");
        let camera = |bench: &Bench| doc_view::item(bench.doc(), id).cloned().expect("there");
        assert_eq!(doc_view::kind(bench.doc(), &camera(&bench)), Kind::Camera);
        assert!(at_rest(&camera(&bench)));
        for one in &CAMERA_MOVES {
            let commands = one.commands(id, &camera(&bench));
            bench.apply(&Command::Batch { commands });
            let on: Vec<&str> = CAMERA_MOVES
                .iter()
                .filter(|other| other.on(&camera(&bench)))
                .map(|other| other.id)
                .collect();
            assert_eq!(on, [one.id]);
            assert!(!at_rest(&camera(&bench)));
        }
        let commands = held_still(id, &camera(&bench), &Stand::REST);
        bench.apply(&Command::Batch { commands });
        assert!(at_rest(&camera(&bench)));
    }

    #[test]
    fn a_way_back_through_a_carry_undoes_it() {
        let carry = Carry {
            scale: 2.0,
            turn: 90.0,
        };
        // Seen to go down by 20, it went right by 10 itself.
        let (x, y) = carry.back((0.0, 20.0));
        assert!((x - 10.0).abs() < 1e-9 && y.abs() < 1e-9, "{x} {y}");
    }
}
