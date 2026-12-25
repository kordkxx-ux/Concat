// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! What is drawn of clips tied to a parent, of groups and through cameras:
//! that grouping and tying change nothing on screen by themselves, that an
//! effect on a group takes all of it, and that the monitor, the software
//! compositor and the export agree. Each skips without FFmpeg, and those
//! that draw where there is nothing to draw on.

use std::path::PathBuf;

use concat_core::frame::Frame;
use concat_doc::commands::{ClipMove, Command, ItemPatch, KeyProperty};
use concat_doc::model::{Ease, Effect, ItemId, LaneId, Media, MediaId, MediaKind, Size};
use concat_media::{Decoder, FrameSource};
use concat_render::{CpuCompositor, WgpuCompositor};

use crate::test_doc::{Doc, at, long};
use crate::*;

const WIDTH: u32 = 160;
const HEIGHT: u32 = 120;
const RED: [u8; 3] = [200, 40, 40];
const GREEN: [u8; 3] = [40, 190, 60];
const BLUE: [u8; 3] = [50, 70, 210];

/// A document with stills in it, and the folder they are in.
struct Scene {
    doc: Doc,
    dir: PathBuf,
    pool: concat_media::ReaderPool,
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Scene {
    /// None without FFmpeg to write a still with.
    fn new(name: &str) -> Option<Scene> {
        let dir = std::env::temp_dir().join(format!("concat-group-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let mut doc = Doc::new();
        let sequence = doc.0.view.showing.expect("a timeline");
        let mut frame = doc.0.sequences.get(sequence).expect("it").frame.clone();
        let size = Size::new(WIDTH, HEIGHT).expect("a size");
        (frame.width, frame.height) = (size.width, size.height);
        doc.apply(Command::SetTimelineVideo { sequence, frame });
        let scene = Scene {
            doc,
            dir,
            pool: concat_media::ReaderPool::new(64 * 1024 * 1024, 2),
        };
        concat_media::jpeg(&Frame::black(8, 8), 90).ok()?;
        Some(scene)
    }

    /// A still of one colour with a dark corner at the top left, so that a
    /// turn or a flip shows.
    fn still(&mut self, name: &str, [r, g, b]: [u8; 3]) -> MediaId {
        let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let corner = x < WIDTH / 3 && y < HEIGHT / 3;
                let part = |full: u8| if corner { full / 4 } else { full };
                pixels.extend_from_slice(&[part(r), part(g), part(b), 255]);
            }
        }
        let frame = Frame::from_rgba(WIDTH, HEIGHT, pixels).expect("a frame");
        let path = self.dir.join(format!("{name}.jpg"));
        std::fs::write(&path, concat_media::jpeg(&frame, 98).expect("a still")).expect("writes");
        self.doc.media(Media {
            path: path.to_string_lossy().into_owned(),
            name: name.into(),
            kind: MediaKind::Image,
            size: Size::new(WIDTH, HEIGHT),
            ..Media::default()
        })
    }

    fn lane(&mut self) -> LaneId {
        let made = self.doc.apply(Command::AddTrack { bottom: false });
        made.created.expect("a lane").typed().expect("a lane")
    }

    /// A clip of a still on a lane of its own on top, `from` to `to`.
    fn clip(&mut self, media: MediaId, from: f64, to: f64) -> ItemId {
        let lane = self.lane();
        self.clip_on(media, lane, from, to)
    }

    fn clip_on(&mut self, media: MediaId, lane: LaneId, from: f64, to: f64) -> ItemId {
        let item = self.doc.item(Command::AddClip {
            media,
            lane,
            start: at(from),
            ripple: false,
        });
        let length = self.doc.0.items.get(item).expect("the clip").len.get();
        self.doc.apply(Command::TrimClip {
            item,
            edge: concat_doc::commands::Edge::Tail,
            delta: concat_doc::TickDur::new(at(to - from).get() - length),
            ripple: false,
        });
        item
    }

    fn stand(&mut self, item: ItemId, x: f64, y: f64, scale: f64, rotation: f64) {
        self.doc.apply(Command::SetClipTransform {
            item,
            offset_x: Some(x),
            offset_y: Some(y),
            rotation: Some(rotation),
            scale: Some(scale),
            stretch_x: None,
            stretch_y: None,
        });
    }

    fn key(&mut self, item: ItemId, property: KeyProperty, second: f64, value: f64) {
        let offset = {
            let item = self.doc.0.items.get(item).expect("the clip");
            item.offset.get() - item.start.get()
        };
        self.doc.apply(Command::SetClipKey {
            item,
            property,
            at: concat_doc::Tick::new(at(second).get() + offset),
            value,
            ease: Ease::LINEAR,
        });
    }

    fn patch(&mut self, item: ItemId, patch: ItemPatch) {
        self.doc.apply(Command::UpdateClip { item, patch });
    }

    fn effect(&mut self, item: ItemId, package: &str, params: &[(&str, f64)]) {
        let mut effect = Effect::new(concat_doc::commands::placeholder(), package.to_owned());
        for (name, value) in params {
            effect.params.insert(
                (*name).to_owned(),
                concat_doc::model::Param::fixed(Some(*value)),
            );
        }
        self.patch(
            item,
            ItemPatch {
                effects: Some(vec![effect]),
                ..ItemPatch::default()
            },
        );
    }

    fn group(&mut self, items: &[ItemId]) -> ItemId {
        self.doc.item(Command::GroupClips {
            items: items.to_vec(),
            name: "Group".into(),
        })
    }

    fn sources(&self, time: f64) -> PreviewSources {
        let request = PreviewFrameRequest {
            canvas: [0, 0, 0, 255],
            time,
            width: WIDTH,
            height: HEIGHT,
            rate_num: 30,
            rate_den: 1,
            clips: self.doc.flat(),
            color_space: ColorSpace::Sdr,
        };
        preview_sources(&self.pool, &request).expect("a frame's pictures")
    }

    fn shot(&self, gpu: &mut WgpuCompositor, time: f64) -> Shot {
        let shot = Shot(self.sources(time).composite(gpu).into_pixels());
        shot.kept(&format!("{}-{time:.2}", self.dir.display()));
        shot
    }

    fn on_cpu(&self, time: f64) -> Shot {
        Shot(
            self.sources(time)
                .composite(&mut CpuCompositor)
                .into_pixels(),
        )
    }

    /// The timeline exported and read back.
    fn exported(&self) -> Vec<Shot> {
        let request = ExportRequest {
            canvas: [0, 0, 0, 255],
            output: self.dir.join("out.mp4").to_string_lossy().into_owned(),
            width: WIDTH,
            height: HEIGHT,
            rate_num: 30,
            rate_den: 1,
            crf: 2,
            preset: "ultrafast".into(),
            codec: VideoCodec::H264,
            ten_bit: false,
            rate_mode: RateMode::Vbr,
            bitrate_kbps: 0,
            color_range: concat_media::ColorRange::Limited,
            color_space: ColorSpace::Sdr,
            hdr: false,
            effect_time_offset: 0.0,
            span: None,
            fallback: false,
            clips: self.doc.flat(),
            resume: None,
        };
        let cancel = AtomicBool::new(false);
        let mut progress = |_: i64, _: i64, _: &'static str| {};
        let written = render_on(
            &request,
            None,
            Reporter {
                progress: &mut progress,
                cancel: &cancel,
            },
        )
        .unwrap_or_else(|_| panic!("the export stopped"));
        let mut decoder = Decoder::open(&written, &DecodeOptions::default()).expect("opens");
        std::iter::from_fn(|| decoder.next_frame().expect("decodes"))
            .map(|frame| {
                let mut pixels = Vec::new();
                for y in 0..HEIGHT {
                    for x in 0..WIDTH {
                        pixels.extend_from_slice(&frame.pixel(x, y).expect("a pixel"));
                    }
                }
                Shot(pixels)
            })
            .collect()
    }
}

/// A drawn frame.
struct Shot(Vec<u8>);

impl Shot {
    /// The colour at a place given in shares of the frame.
    fn at(&self, x: f64, y: f64) -> [u8; 3] {
        let x = (x * f64::from(WIDTH)) as usize;
        let y = (y * f64::from(HEIGHT)) as usize;
        let index = (y * WIDTH as usize + x) * 4;
        [self.0[index], self.0[index + 1], self.0[index + 2]]
    }

    fn is(&self, x: f64, y: f64, colour: [u8; 3]) -> bool {
        self.at(x, y)
            .iter()
            .zip(colour)
            .all(|(have, want)| have.abs_diff(want) < 14)
    }

    /// The mean difference from another, and the share of pixels more than
    /// a dozen levels away.
    fn from(&self, other: &Shot) -> (f64, f64) {
        assert_eq!(self.0.len(), other.0.len());
        let sum: u64 = (self.0.iter().zip(&other.0))
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        let far = (self.0.chunks(4).zip(other.0.chunks(4)))
            .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 12))
            .count();
        (
            sum as f64 / self.0.len() as f64,
            far as f64 / (self.0.len() / 4) as f64,
        )
    }

    /// The shot written out to be looked at, where `CONCAT_SHOTS` names a
    /// folder.
    fn kept(&self, name: &str) {
        let Some(folder) = std::env::var_os("CONCAT_SHOTS") else {
            return;
        };
        let name = name.rsplit('/').next().unwrap_or(name);
        let mut file = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
        for pixel in self.0.chunks(4) {
            file.extend_from_slice(&pixel[..3]);
        }
        let _ = std::fs::write(PathBuf::from(folder).join(format!("{name}.ppm")), file);
    }
}

#[track_caller]
fn alike(what: &str, a: &Shot, b: &Shot, mean: f64, far: f64) {
    let (is_mean, is_far) = a.from(b);
    assert!(
        is_mean <= mean && is_far <= far,
        "{what}: {is_mean:.3} levels off on average and {:.2}% of it far off",
        is_far * 100.0
    );
}

fn gpu() -> Option<WgpuCompositor> {
    let gpu = WgpuCompositor::new();
    if gpu.is_none() {
        eprintln!("nothing to draw on here; skipped");
    }
    gpu
}

/// Three clips that overlap, turned, moving and half clear, the first and
/// the last not on for the whole of it.
fn three(scene: &mut Scene) -> Vec<ItemId> {
    let (red, green, blue) = (
        scene.still("red", RED),
        scene.still("green", GREEN),
        scene.still("blue", BLUE),
    );
    let a = scene.clip(red, 0.5, 2.5);
    let b = scene.clip(green, 1.0, 3.0);
    let c = scene.clip(blue, 1.5, 2.8);
    scene.stand(a, -0.2, -0.1, 0.5, 0.0);
    scene.stand(b, 0.15, 0.1, 0.45, 20.0);
    scene.stand(c, 0.1, -0.2, 0.3, -35.0);
    scene.key(a, KeyProperty::OffsetX, 0.5, -0.3);
    scene.key(a, KeyProperty::OffsetX, 2.5, 0.2);
    scene.patch(
        c,
        ItemPatch {
            opacity: Some(0.5),
            ..ItemPatch::default()
        },
    );
    vec![a, b, c]
}

#[test]
fn grouping_and_ungrouping_change_nothing_on_screen() {
    let (Some(mut scene), Some(mut gpu)) = (Scene::new("same"), gpu()) else {
        return;
    };
    let back = scene.still("back", [120, 120, 90]);
    scene.clip(back, 0.0, 4.0);
    let items = three(&mut scene);
    let times = [0.2, 0.6, 1.2, 1.8, 2.6, 2.9, 3.4];
    let before: Vec<Shot> = times.map(|t| scene.shot(&mut gpu, t)).into();

    let group = scene.group(&items);
    assert!(
        scene.doc.flat().iter().any(|clip| clip.group.is_some()),
        "the group is one clip of the timeline"
    );
    for (time, before) in times.iter().zip(&before) {
        let now = scene.shot(&mut gpu, *time);
        alike(&format!("grouped, at {time}"), before, &now, 0.6, 0.012);
    }
    // A group in a group.
    let outer = scene.group(&[group]);
    for (time, before) in times.iter().zip(&before) {
        let now = scene.shot(&mut gpu, *time);
        alike(&format!("twice over, at {time}"), before, &now, 0.6, 0.012);
    }
    scene.doc.apply(Command::UngroupClips { item: outer });
    let inner = (scene.doc.0.items.iter())
        .find(|(_, item)| item.nests().is_some())
        .map(|(id, _)| id)
        .expect("the group inside");
    scene.doc.apply(Command::UngroupClips { item: inner });
    for (time, before) in times.iter().zip(&before) {
        let now = scene.shot(&mut gpu, *time);
        alike(&format!("ungrouped, at {time}"), before, &now, 0.05, 0.0);
    }
}

#[test]
fn a_group_is_placed_and_faded_as_one_picture() {
    let (Some(mut scene), Some(mut gpu)) = (Scene::new("placed"), gpu()) else {
        return;
    };
    let (red, green) = (scene.still("red", RED), scene.still("green", GREEN));
    let a = scene.clip(red, 0.0, 2.0);
    let b = scene.clip(green, 0.0, 2.0);
    scene.stand(a, -0.25, 0.0, 0.5, 0.0);
    scene.stand(b, 0.25, 0.0, 0.5, 0.0);
    let group = scene.group(&[a, b]);
    scene.stand(group, 0.0, 0.25, 0.5, 0.0);
    let shot = scene.shot(&mut gpu, 1.0);
    assert!(shot.is(0.4, 0.8, RED), "{:?}", shot.at(0.4, 0.8));
    assert!(shot.is(0.65, 0.8, GREEN), "{:?}", shot.at(0.65, 0.8));
    assert!(shot.is(0.4, 0.4, [0, 0, 0]), "{:?}", shot.at(0.4, 0.4));

    // Where the two lie over one another a group at half shows the upper
    // one at half, and never the lower through it.
    scene.stand(group, 0.0, 0.0, 1.0, 0.0);
    scene.stand(a, 0.0, 0.0, 0.8, 0.0);
    scene.stand(b, 0.0, 0.0, 0.8, 0.0);
    scene.patch(
        group,
        ItemPatch {
            opacity: Some(0.5),
            ..ItemPatch::default()
        },
    );
    let shot = scene.shot(&mut gpu, 1.0);
    // Half of the light, which is not half of the number for it.
    let half = [29, 142, 44];
    assert!(shot.is(0.6, 0.6, half), "{:?}", shot.at(0.6, 0.6));
}

#[test]
fn an_effect_on_a_group_takes_all_of_it_and_nothing_else() {
    let (Some(mut scene), Some(mut gpu)) = (Scene::new("effect"), gpu()) else {
        return;
    };
    let back = scene.still("back", BLUE);
    scene.clip(back, 0.0, 2.0);
    let (red, green) = (scene.still("red", RED), scene.still("green", GREEN));
    let a = scene.clip(red, 0.0, 2.0);
    let b = scene.clip(green, 0.0, 2.0);
    scene.stand(a, -0.25, 0.0, 0.3, 0.0);
    scene.stand(b, 0.25, 0.0, 0.3, 0.0);
    let group = scene.group(&[a, b]);
    let plain = scene.shot(&mut gpu, 1.0);
    scene.effect(group, "concat.saturation", &[("amount", -100.0)]);
    let shot = scene.shot(&mut gpu, 1.0);
    for x in [0.27, 0.77] {
        let [r, g, b] = shot.at(x, 0.52);
        assert!(
            r.abs_diff(g) < 8 && g.abs_diff(b) < 8,
            "no colour is left at {x}: {:?} from {:?}",
            [r, g, b],
            plain.at(x, 0.52)
        );
    }
    assert!(shot.is(0.5, 0.52, BLUE), "{:?}", shot.at(0.5, 0.52));
    assert!(shot.is(0.8, 0.9, BLUE), "{:?}", shot.at(0.8, 0.9));
}

#[test]
fn a_transition_in_a_group_leaves_what_is_around_it_alone() {
    let (Some(mut scene), Some(mut gpu)) = (Scene::new("transition"), gpu()) else {
        return;
    };
    let back = scene.still("back", BLUE);
    scene.clip(back, 0.0, 3.0);
    let (red, green) = (scene.still("red", RED), scene.still("green", GREEN));
    let lane = scene.lane();
    let a = scene.clip_on(red, lane, 0.0, 1.5);
    let b = scene.clip_on(green, lane, 1.5, 3.0);
    scene.stand(a, 0.0, 0.0, 0.4, 0.0);
    scene.stand(b, 0.0, 0.0, 0.4, 0.0);
    let cut = scene.doc.item(Command::AddTransitionClip {
        start: at(1.2),
        len: Some(long(0.6)),
        package: "concat.dissolve".into(),
        name: "Fade".into(),
        lane: None,
    });
    scene.group(&[a, b, cut]);
    for time in [0.5, 1.3, 1.5, 1.7, 2.5] {
        let shot = scene.shot(&mut gpu, time);
        assert!(
            shot.is(0.9, 0.9, BLUE),
            "what is under the group shows at {time}: {:?}",
            shot.at(0.9, 0.9)
        );
    }
    let middle = scene.shot(&mut gpu, 1.5).at(0.55, 0.55);
    assert!(
        middle[0] > 80 && middle[0] < 170 && middle[1] > 75 && middle[1] < 165,
        "half one and half the other: {middle:?}"
    );
}

#[test]
fn a_child_goes_where_its_parent_goes() {
    let (Some(mut scene), Some(mut gpu)) = (Scene::new("child"), gpu()) else {
        return;
    };
    let (red, green) = (scene.still("red", RED), scene.still("green", GREEN));
    let parent = scene.clip(red, 0.0, 3.0);
    let child = scene.clip(green, 0.0, 3.0);
    scene.stand(parent, -0.2, 0.0, 0.4, 0.0);
    scene.stand(child, 0.2, 0.0, 0.2, 0.0);
    let before = scene.shot(&mut gpu, 0.5);
    scene.doc.apply(Command::SetClipParent {
        items: vec![child],
        parent: Some(parent),
        at: at(0.5),
    });
    alike("tied", &before, &scene.shot(&mut gpu, 0.5), 0.05, 0.0);

    scene.stand(parent, -0.2, 0.25, 0.4, 0.0);
    let moved = scene.shot(&mut gpu, 0.5);
    assert!(moved.is(0.72, 0.77, GREEN), "{:?}", moved.at(0.72, 0.77));
    assert!(
        moved.is(0.72, 0.52, [0, 0, 0]),
        "{:?}",
        moved.at(0.72, 0.52)
    );

    // A quarter turn takes the child from beside its parent to under it.
    scene.stand(parent, 0.0, -0.3, 0.4, 90.0);
    let turned = scene.shot(&mut gpu, 0.5);
    let across = 0.4 * f64::from(WIDTH) / f64::from(HEIGHT) - 0.3;
    assert!(
        turned.is(0.52, 0.5 + across, GREEN),
        "{:?}",
        turned.at(0.52, 0.5 + across)
    );
}

#[test]
fn a_camera_moves_the_near_more_than_the_far() {
    let (Some(mut scene), Some(mut gpu)) = (Scene::new("camera"), gpu()) else {
        return;
    };
    let (red, green, blue) = (
        scene.still("red", RED),
        scene.still("green", GREEN),
        scene.still("blue", BLUE),
    );
    let far = scene.clip(red, 0.0, 3.0);
    let near = scene.clip(green, 0.0, 3.0);
    scene.stand(far, 0.0, -0.25, 0.2, 0.0);
    scene.stand(near, 0.0, 0.25, 0.2, 0.0);
    let plain = scene.shot(&mut gpu, 0.5);
    let camera = scene.doc.item(Command::AddCamera {
        start: at(0.0),
        len: Some(long(3.0)),
        name: "Camera".into(),
        lane: None,
    });
    let over = scene.clip(blue, 0.0, 3.0);
    scene.stand(over, 0.4, 0.4, 0.1, 0.0);
    scene.stand(camera, 0.0, 0.0, 1.0, 0.0);
    let rest = scene.shot(&mut gpu, 0.5);
    assert!(rest.is(0.52, 0.77, GREEN) && plain.is(0.52, 0.77, GREEN));
    assert!(rest.is(0.92, 0.92, BLUE));

    // The camera to the right: what it sees goes left, and what lies over
    // the camera's lane does not.
    scene.stand(camera, 0.2, 0.0, 1.0, 0.0);
    let shot = scene.shot(&mut gpu, 0.5);
    assert!(shot.is(0.32, 0.77, GREEN), "{:?}", shot.at(0.32, 0.77));
    assert!(shot.is(0.32, 0.27, RED), "{:?}", shot.at(0.32, 0.27));
    assert!(shot.is(0.92, 0.92, BLUE), "{:?}", shot.at(0.92, 0.92));

    // Twice as far from it as the frame is, a clip goes half as far.
    scene.patch(
        far,
        ItemPatch {
            depth: Some(1.0),
            ..ItemPatch::default()
        },
    );
    let shot = scene.shot(&mut gpu, 0.5);
    assert!(shot.is(0.32, 0.77, GREEN), "{:?}", shot.at(0.32, 0.77));
    assert!(shot.is(0.47, 0.27, RED), "{:?}", shot.at(0.47, 0.27));
    assert!(shot.is(0.27, 0.27, [0, 0, 0]), "{:?}", shot.at(0.27, 0.27));
}

/// Everything at once: a group with an effect whose clips are tied and
/// moving, and a camera that moves over it.
fn busy(scene: &mut Scene) {
    let back = scene.still("back", [120, 120, 90]);
    scene.clip(back, 0.0, 2.0);
    let items = three(scene);
    scene.doc.apply(Command::SetClipParent {
        items: vec![items[1]],
        parent: Some(items[0]),
        at: at(1.2),
    });
    let group = scene.group(&items);
    scene.key(group, KeyProperty::Scale, 0.5, 0.8);
    scene.key(group, KeyProperty::Scale, 2.0, 1.2);
    let camera = scene.doc.item(Command::AddCamera {
        start: at(0.0),
        len: Some(long(3.0)),
        name: "Camera".into(),
        lane: None,
    });
    scene.key(camera, KeyProperty::OffsetX, 0.0, -0.1);
    scene.key(camera, KeyProperty::OffsetX, 2.0, 0.1);
    scene.key(camera, KeyProperty::Rotation, 0.0, 0.0);
    scene.key(camera, KeyProperty::Rotation, 2.0, 15.0);
}

#[test]
fn the_monitor_the_software_and_the_export_agree() {
    let (Some(mut scene), Some(mut gpu)) = (Scene::new("agree"), gpu()) else {
        return;
    };
    busy(&mut scene);
    let exported = scene.exported();
    for frame in [3usize, 20, 40, 55] {
        let time = frame as f64 / 30.0;
        let monitor = scene.shot(&mut gpu, time);
        alike(
            &format!("the software, at {time:.2}"),
            &monitor,
            &scene.on_cpu(time),
            1.0,
            0.02,
        );
        // A file halves the colour both ways, which at this size shows
        // along every edge, group or none: what tells is that the frame is
        // near, and nearer than the ones either side of it.
        let [before, own, after] =
            [frame - 1, frame, frame + 1].map(|at| monitor.from(&exported[at]).0);
        assert!(
            own < 2.5 && own < before && own < after,
            "the export, at {time:.2}: {own:.2} off, {before:.2} and {after:.2} either side"
        );
    }
}

#[test]
fn a_group_off_the_frame_grid_cuts_on_the_frames_it_did() {
    let (Some(mut scene), Some(mut gpu)) = (Scene::new("grid"), gpu()) else {
        return;
    };
    let (red, green) = (scene.still("red", RED), scene.still("green", GREEN));
    let lane = scene.lane();
    let a = scene.clip_on(red, lane, 0.512, 1.021);
    let b = scene.clip_on(green, lane, 1.021, 1.549);
    let frames = 12..50;
    let seen = |scene: &Scene, gpu: &mut WgpuCompositor| -> Vec<char> {
        (frames.clone())
            .map(|frame| {
                let shot = scene.shot(gpu, f64::from(frame) / 30.0);
                match (shot.is(0.6, 0.6, RED), shot.is(0.6, 0.6, GREEN)) {
                    (true, _) => 'r',
                    (_, true) => 'g',
                    _ => '.',
                }
            })
            .collect()
    };
    let before = seen(&scene, &mut gpu);
    scene.group(&[a, b]);
    assert_eq!(before, seen(&scene, &mut gpu));
}

#[test]
fn a_group_is_heard_as_its_clips_were() {
    let mut doc = Doc::new();
    let media = doc.media(test_doc::video("a.mp4", 60.0, (1920, 1080), true));
    let lane = doc.main_lane();
    let first = doc.item(Command::AddClip {
        media,
        lane,
        start: at(1.0),
        ripple: false,
    });
    let made = doc.apply(Command::SplitClips {
        items: vec![first],
        at: at(5.0),
    });
    let second = made
        .created
        .expect("the second half")
        .typed()
        .expect("a clip");
    doc.apply(Command::MoveClips {
        moves: vec![ClipMove {
            item: second,
            start: at(6.0),
            lane: None,
        }],
    });
    doc.apply(Command::UpdateClip {
        item: first,
        patch: ItemPatch {
            volume: Some(0.5),
            ..ItemPatch::default()
        },
    });
    let heard = |doc: &Doc| -> Vec<(f64, f64, f64, f64)> {
        let round = |value: f64| (value * 1000.0).round() / 1000.0;
        let mut pieces: Vec<_> = doc
            .flat()
            .iter()
            .filter(|clip| !clip.muted && clip.has_audio != Some(false))
            .filter(|clip| matches!(clip.kind, ClipKind::Video | ClipKind::Audio))
            .map(|clip| {
                (
                    round(clip.start),
                    round(clip.duration),
                    round(clip.source_start),
                    round(clip.volume),
                )
            })
            .collect();
        pieces.sort_by(|a, b| a.partial_cmp(b).expect("numbers"));
        pieces
    };
    let before = heard(&doc);
    assert_eq!(before.len(), 2, "{before:?}");
    let group = doc.item(Command::GroupClips {
        items: vec![first, second],
        name: "Group".into(),
    });
    assert_eq!(heard(&doc), before);

    // Half of the group is half of each.
    doc.apply(Command::UpdateClip {
        item: group,
        patch: ItemPatch {
            volume: Some(0.5),
            ..ItemPatch::default()
        },
    });
    let quieter: Vec<f64> = heard(&doc).iter().map(|piece| piece.3).collect();
    assert_eq!(quieter, [0.25, 0.5]);

    doc.apply(Command::UpdateClip {
        item: group,
        patch: ItemPatch {
            muted: Some(true),
            ..ItemPatch::default()
        },
    });
    assert_eq!(heard(&doc), []);
}
