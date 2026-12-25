// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Clips tied to a parent, groups and cameras: what the commands do to the
//! document, that nothing moves on screen by being tied, untied, grouped or
//! ungrouped, that each is one step undone exactly, and that the file holds
//! it all.

use std::sync::Arc;

use concat_doc::commands::{Applied, ClipMove, Command, CommandError, ItemPatch, KeyProperty, run};
use concat_doc::model::rig::{parent_of, stand_at};
use concat_doc::model::{
    Background, Content, Ease, Item, ItemId, LaneId, LinkKind, Media, MediaId, MediaKind, Model,
    SequenceId, Size,
};
use concat_doc::{Document, Origin, TICKS_PER_SECOND, Tick, TickLen};

/// A project under the commands, with what was before each of them.
struct Edit {
    now: Document<Model>,
    before: Vec<Document<Model>>,
}

fn secs(s: f64) -> Tick {
    Tick::new((s * TICKS_PER_SECOND as f64).round() as i64)
}

fn len(s: f64) -> TickLen {
    TickLen::new((s * TICKS_PER_SECOND as f64).round() as i64).unwrap()
}

impl Edit {
    fn new() -> Edit {
        let mut edit = Edit {
            now: Document::new(),
            before: Vec::new(),
        };
        edit.run(Command::AddTimeline);
        edit
    }

    fn run(&mut self, command: Command) -> Applied {
        self.try_run(command)
            .unwrap_or_else(|why| panic!("refused: {why}"))
    }

    /// Runs it, and holds the document after it to a save and an opening.
    fn try_run(&mut self, command: Command) -> Result<Applied, CommandError> {
        let outcome = run(&self.now, &command, Origin(0))?;
        if let Some(commit) = outcome.commit {
            self.before.push(self.now.clone());
            self.now = commit.document().clone();
            let text = concat_doc::file::write(&self.now);
            let opened = concat_doc::file::read(text.as_bytes()).unwrap();
            assert_eq!(opened.notes, [], "{command:?}");
            assert_eq!(opened.document.tables(), self.now.tables(), "{command:?}");
        }
        Ok(outcome.applied)
    }

    fn picture(&mut self) -> MediaId {
        let made = self.run(Command::AddMedia {
            media: Media {
                path: "a".into(),
                name: "a".into(),
                kind: MediaKind::Video,
                length: Some(len(60.0)),
                size: Size::new(1920, 1080),
                has_sound: true,
                ..Media::default()
            },
        });
        made.created.unwrap().typed().unwrap()
    }

    /// Clips of four seconds from the start, each a lane above the last.
    fn stack(&mut self, count: usize) -> Vec<ItemId> {
        let media = self.picture();
        let lanes = self.lanes();
        (0..count)
            .map(|n| {
                let made = self.run(Command::AddClip {
                    media,
                    lane: lanes[n],
                    start: Tick::ZERO,
                    ripple: false,
                });
                let id: ItemId = made.created.unwrap().typed().unwrap();
                self.run(Command::TrimClip {
                    item: id,
                    edge: concat_doc::commands::Edge::Tail,
                    delta: secs(4.0) - self.item(id).end().unwrap(),
                    ripple: false,
                });
                id
            })
            .collect()
    }

    fn showing(&self) -> SequenceId {
        self.now.view.showing.unwrap()
    }

    fn lanes(&self) -> Vec<LaneId> {
        self.now
            .lanes
            .index()
            .of(self.showing())
            .map(|(id, _)| id)
            .collect()
    }

    fn item(&self, id: ItemId) -> Arc<Item> {
        self.now.items.get(id).unwrap().clone()
    }

    fn patch(&mut self, id: ItemId, patch: ItemPatch) {
        self.run(Command::UpdateClip { item: id, patch });
    }

    fn place(&mut self, id: ItemId, x: f64, y: f64, scale: f64, rotation: f64) {
        self.run(Command::SetClipTransform {
            item: id,
            offset_x: Some(x),
            offset_y: Some(y),
            rotation: Some(rotation),
            scale: Some(scale),
            stretch_x: None,
            stretch_y: None,
        });
    }

    fn key(&mut self, id: ItemId, property: KeyProperty, at: f64, value: f64) {
        self.run(Command::SetClipKey {
            item: id,
            property,
            at: secs(at),
            value,
            ease: Ease::LINEAR,
        });
    }

    fn tie(&mut self, child: ItemId, parent: Option<ItemId>, at: f64) {
        self.run(Command::SetClipParent {
            items: vec![child],
            parent,
            at: secs(at),
        });
    }

    fn group(&mut self, items: &[ItemId]) -> ItemId {
        let made = self.run(Command::GroupClips {
            items: items.to_vec(),
            name: "Group".into(),
        });
        made.created.unwrap().typed().unwrap()
    }

    /// Where a clip stands at a time: across, down, size, turn.
    fn stands(&self, id: ItemId, at: f64) -> [f64; 4] {
        let s = stand_at(self.now.tables(), id, secs(at), true).unwrap();
        [s.x, s.y, s.scale, s.rotation]
    }

    fn inside(&self, group: ItemId) -> Vec<ItemId> {
        let sequence = self.item(group).nests().unwrap();
        self.now
            .lanes
            .index()
            .of(sequence)
            .flat_map(|(lane, _)| self.now.items.index().on_lane(lane).collect::<Vec<_>>())
            .map(|(id, _, _)| id)
            .collect()
    }
}

#[track_caller]
fn near(a: [f64; 4], b: [f64; 4]) {
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() < 1e-6, "{a:?} is not {b:?}");
    }
}

#[test]
fn tying_moves_nothing_until_the_parent_moves() {
    let mut e = Edit::new();
    let clips = e.stack(2);
    let (child, parent) = (clips[0], clips[1]);
    e.place(child, 0.2, -0.1, 0.5, 10.0);
    e.place(parent, 0.1, 0.1, 0.8, 30.0);
    let was = e.stands(child, 1.0);
    e.tie(child, Some(parent), 1.0);
    near(e.stands(child, 1.0), was);
    assert_eq!(parent_of(&e.item(child)), Some(parent));

    // Twice the size and a shift: the child is twice as far from it.
    e.place(parent, 0.3, 0.1, 1.6, 30.0);
    let now = e.stands(child, 1.0);
    near(
        now,
        [
            0.3 + (was[0] - 0.1) * 2.0,
            0.1 + (was[1] - 0.1) * 2.0,
            1.0,
            10.0,
        ],
    );
    // Let go, it stays there with no parent to thank for it.
    e.tie(child, None, 1.0);
    assert_eq!(e.item(child).link, None);
    near(e.stands(child, 1.0), now);
}

#[test]
fn a_turned_parent_swings_its_child_round_in_pixels() {
    let mut e = Edit::new();
    let clips = e.stack(2);
    let (child, parent) = (clips[0], clips[1]);
    e.place(child, 0.25, 0.0, 0.5, 0.0);
    e.tie(child, Some(parent), 0.0);
    e.place(parent, 0.0, 0.0, 1.0, 90.0);
    let now = e.stands(child, 0.0);
    // A quarter of the width is 480 pixels, and that much of the height
    // straight below: a turn is clockwise.
    near(now, [0.0, 480.0 / 1080.0, 0.5, 90.0]);
}

#[test]
fn keys_survive_being_let_go() {
    let mut e = Edit::new();
    let clips = e.stack(2);
    let (child, parent) = (clips[0], clips[1]);
    e.key(child, KeyProperty::OffsetX, 0.0, -0.2);
    e.key(child, KeyProperty::OffsetX, 2.0, 0.4);
    e.key(child, KeyProperty::Scale, 0.0, 0.5);
    e.key(child, KeyProperty::Scale, 3.0, 1.0);
    e.tie(child, Some(parent), 0.0);
    e.place(parent, 0.1, -0.2, 0.5, 45.0);
    let was: Vec<_> = [0.0, 0.5, 1.0, 2.0, 3.5]
        .iter()
        .map(|at| e.stands(child, *at))
        .collect();
    e.tie(child, None, 0.0);
    for (at, was) in [0.0, 0.5, 1.0, 2.0, 3.5].iter().zip(was) {
        near(e.stands(child, *at), was);
    }
}

#[test]
fn a_parent_cannot_be_its_childs_child() {
    let mut e = Edit::new();
    let clips = e.stack(3);
    e.tie(clips[0], Some(clips[1]), 0.0);
    e.tie(clips[1], Some(clips[2]), 0.0);
    let refused = e.try_run(Command::SetClipParent {
        items: vec![clips[2]],
        parent: Some(clips[0]),
        at: Tick::ZERO,
    });
    assert!(matches!(refused, Err(CommandError::Refused(_))));
}

#[test]
fn a_parent_removed_hands_its_children_to_its_own() {
    let mut e = Edit::new();
    let clips = e.stack(3);
    e.tie(clips[0], Some(clips[1]), 0.0);
    e.tie(clips[1], Some(clips[2]), 0.0);
    e.place(clips[1], 0.2, 0.0, 0.5, 0.0);
    let was = e.stands(clips[0], 0.0);
    e.run(Command::RemoveClips {
        items: vec![clips[1]],
        ripple: false,
    });
    near(e.stands(clips[0], 0.0), was);
    assert_eq!(parent_of(&e.item(clips[0])), Some(clips[2]));
    e.run(Command::RemoveClips {
        items: vec![clips[2]],
        ripple: false,
    });
    near(e.stands(clips[0], 0.0), was);
    assert_eq!(e.item(clips[0]).link, None);
}

#[test]
fn copies_of_a_family_are_a_family() {
    let mut e = Edit::new();
    let clips = e.stack(2);
    e.tie(clips[0], Some(clips[1]), 0.0);
    e.place(clips[1], 0.2, 0.0, 0.5, 0.0);
    let made = e.run(Command::DuplicateClips {
        items: clips.clone(),
    });
    let copies = made.selection.unwrap();
    assert_eq!(copies.len(), 2);
    let child = copies
        .iter()
        .find(|id| parent_of(&e.item(**id)).is_some())
        .copied()
        .unwrap();
    assert!(copies.contains(&parent_of(&e.item(child)).unwrap()));
    near(e.stands(child, 4.0), e.stands(clips[0], 0.0));
}

#[test]
fn a_split_parent_keeps_the_children_over_each_piece() {
    let mut e = Edit::new();
    let clips = e.stack(2);
    e.run(Command::SplitClips {
        items: vec![clips[0]],
        at: secs(2.0),
    });
    let later = e
        .now
        .items
        .index()
        .at(e.item(clips[0]).lane, secs(2.0))
        .unwrap();
    e.tie(clips[0], Some(clips[1]), 0.0);
    e.tie(later, Some(clips[1]), 2.0);
    e.run(Command::SplitClips {
        items: vec![clips[1]],
        at: secs(2.0),
    });
    let tail = e
        .now
        .items
        .index()
        .at(e.item(clips[1]).lane, secs(2.0))
        .unwrap();
    assert_eq!(parent_of(&e.item(clips[0])), Some(clips[1]));
    assert_eq!(parent_of(&e.item(later)), Some(tail));
}

#[test]
fn a_camera_moves_what_is_beneath_and_the_far_less() {
    let mut e = Edit::new();
    let clips = e.stack(3);
    let made = e.run(Command::AddCamera {
        start: Tick::ZERO,
        len: Some(len(2.0)),
        name: "Camera".into(),
        lane: None,
    });
    let camera: ItemId = made.created.unwrap().typed().unwrap();
    assert_eq!(e.item(camera).content, Content::Camera);
    e.patch(
        clips[1],
        ItemPatch {
            depth: Some(1.0),
            ..ItemPatch::default()
        },
    );
    // At rest a camera changes nothing, however far a thing is.
    for clip in &clips {
        near(e.stands(*clip, 1.0), [0.0, 0.0, 1.0, 0.0]);
    }
    e.place(camera, 0.2, 0.0, 1.0, 0.0);
    near(e.stands(clips[0], 1.0), [-0.2, 0.0, 1.0, 0.0]);
    near(e.stands(clips[1], 1.0), [-0.1, 0.0, 1.0, 0.0]);
    // Twice as near the plane, a thing as far again behind it grows less.
    e.place(camera, 0.0, 0.0, 2.0, 0.0);
    near(e.stands(clips[0], 1.0), [0.0, 0.0, 2.0, 0.0]);
    near(e.stands(clips[1], 1.0), [0.0, 0.0, 2.0 / 1.5, 0.0]);
    // Past its end it is not there.
    near(e.stands(clips[0], 3.0), [0.0, 0.0, 1.0, 0.0]);
    // Over what is above it, never.
    e.run(Command::MoveClips {
        moves: vec![ClipMove {
            item: clips[2],
            start: secs(10.0),
            lane: None,
        }],
    });
}

#[test]
fn a_group_is_one_clip_where_its_clips_were() {
    let mut e = Edit::new();
    let clips = e.stack(3);
    e.run(Command::MoveClips {
        moves: clips[1..]
            .iter()
            .map(|item| ClipMove {
                item: *item,
                start: secs(2.0),
                lane: None,
            })
            .collect(),
    });
    let tabs = e.now.view.tabs.clone();
    let group = e.group(&clips[1..]);
    let it = e.item(group);
    assert_eq!((it.start, it.len), (secs(2.0), len(4.0)));
    assert_eq!(e.now.view.tabs, tabs, "a group is no tab");
    assert_eq!(e.inside(group), clips[1..], "the clips keep their ids");
    assert_eq!(e.item(clips[1]).start, Tick::ZERO);
    assert!(it.lane != e.item(clips[0]).lane);

    // Taken apart, copies stand where the clips stood.
    let made = e.run(Command::UngroupClips { item: group });
    let out = made.selection.unwrap();
    assert_eq!(out.len(), 2);
    for id in &out {
        let item = e.item(*id);
        assert_eq!((item.start, item.len), (secs(2.0), len(4.0)));
        near(e.stands(*id, 3.0), [0.0, 0.0, 1.0, 0.0]);
    }
    assert_eq!(
        e.now.sequences.iter().count(),
        1,
        "its timeline went with it"
    );
    assert_eq!(e.now.items.iter().count(), 3);
}

#[test]
fn a_group_takes_the_family_and_the_sound_along() {
    let mut e = Edit::new();
    let clips = e.stack(2);
    e.tie(clips[0], Some(clips[1]), 0.0);
    e.run(Command::DetachAudio { item: clips[1] });
    let sound = e
        .now
        .items
        .iter()
        .find(|(_, item)| {
            item.link
                .as_ref()
                .is_some_and(|link| link.kind == LinkKind::SoundOf)
        })
        .map(|(id, _)| id)
        .unwrap();
    let group = e.group(&clips[..1]);
    let mut inside = e.inside(group);
    inside.sort_unstable();
    let mut all = vec![clips[0], clips[1], sound];
    all.sort_unstable();
    assert_eq!(inside, all);
    assert_eq!(parent_of(&e.item(clips[0])), Some(clips[1]));
}

#[test]
fn a_group_moved_and_turned_comes_apart_as_it_stood() {
    let mut e = Edit::new();
    let clips = e.stack(3);
    e.place(clips[1], 0.2, 0.1, 0.5, 15.0);
    e.place(clips[2], -0.2, 0.0, 0.5, 0.0);
    e.tie(clips[1], Some(clips[2]), 0.0);
    e.place(clips[2], -0.2, 0.2, 0.7, 20.0);
    let was = e.stands(clips[1], 1.0);
    let group = e.group(&clips[1..]);
    e.place(group, 0.1, 0.0, 0.5, 0.0);
    let made = e.run(Command::UngroupClips { item: group });
    let child = made
        .selection
        .unwrap()
        .into_iter()
        .find(|id| parent_of(&e.item(*id)).is_some())
        .unwrap();
    near(
        e.stands(child, 1.0),
        [0.1 + was[0] * 0.5, was[1] * 0.5, was[2] * 0.5, was[3]],
    );
}

#[test]
fn a_copied_group_has_a_timeline_of_its_own() {
    let mut e = Edit::new();
    let clips = e.stack(2);
    let group = e.group(&clips);
    let made = e.run(Command::DuplicateClips { items: vec![group] });
    let copy = made.selection.unwrap()[0];
    assert_ne!(e.item(copy).nests(), e.item(group).nests());
    assert_eq!(e.inside(copy).len(), 2);
    e.run(Command::RemoveClips {
        items: vec![group],
        ripple: false,
    });
    assert_eq!(e.now.sequences.iter().count(), 2, "only its own went");
    // Its two pieces show one timeline, which goes with the last.
    e.run(Command::SplitClips {
        items: vec![copy],
        at: secs(6.0),
    });
    e.run(Command::RemoveClips {
        items: vec![copy],
        ripple: false,
    });
    assert_eq!(e.now.sequences.iter().count(), 2);
}

#[test]
fn a_group_grows_with_what_is_in_it() {
    let mut e = Edit::new();
    let clips = e.stack(2);
    let group = e.group(&clips);
    let (outer, inner) = (e.showing(), e.item(group).nests().unwrap());
    e.run(Command::SelectTimeline { sequence: inner });
    assert_eq!(e.showing(), inner);
    assert_eq!(e.now.view.tabs, vec![outer], "opened, still no tab");
    e.run(Command::TrimClip {
        item: clips[0],
        edge: concat_doc::commands::Edge::Tail,
        delta: secs(2.0) - Tick::ZERO,
        ripple: false,
    });
    assert_eq!(e.item(group).len, len(6.0));
}

#[test]
fn a_group_over_other_pictures_brings_no_background() {
    let mut e = Edit::new();
    let clips = e.stack(3);
    let sequence = e.showing();
    let blur = Background::Blur { amount: 0.5 };
    e.run(Command::SetTimelineBackground {
        sequence,
        background: blur.clone(),
    });
    let over = e.group(&clips[2..]);
    let inner = e.item(over).nests().unwrap();
    assert_eq!(
        e.now.sequences.get(inner).unwrap().background,
        Background::None
    );
    let under = e.group(&clips[..1]);
    let inner = e.item(under).nests().unwrap();
    assert_eq!(e.now.sequences.get(inner).unwrap().background, blur);
}

#[test]
fn a_new_picture_size_reaches_the_groups() {
    let mut e = Edit::new();
    let clips = e.stack(2);
    let group = e.group(&clips);
    let outer = e.showing();
    let mut frame = e.now.sequences.get(outer).unwrap().frame.clone();
    std::mem::swap(&mut frame.width, &mut frame.height);
    e.run(Command::SetTimelineVideo {
        sequence: outer,
        frame: frame.clone(),
    });
    let inner = e.item(group).nests().unwrap();
    assert_eq!(e.now.sequences.get(inner).unwrap().frame, frame);
}
