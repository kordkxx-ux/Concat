// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Brush strokes from a finger on the preview to the file under it.

use concat_host::RegionRequest;
use serde_json::{Value, json};

use super::*;

struct Desk {
    api: Api,
    path: String,
    clip: String,
    _scratch: tempfile::TempDir,
}

impl Desk {
    /// A square timeline with a wide video on it, which need not be there.
    fn new() -> Desk {
        let scratch = tempfile::tempdir().expect("scratch");
        let mut desk = Desk {
            api: Api::with_dirs(
                AppDirs {
                    config: scratch.path().join("config"),
                    data: scratch.path().join("data"),
                },
                Arc::new(|_| {}),
            ),
            path: scratch.path().join("Cut").to_string_lossy().into_owned(),
            clip: String::new(),
            _scratch: scratch,
        };
        let location = desk._scratch.path().to_string_lossy().into_owned();
        let settings = json!({ "location": location, "name": "Cut", "video": {
                "width": 1000, "height": 1000, "rateNum": 30, "rateDen": 1 } });
        desk.ask("project.create", settings).expect("a project");
        let media = desk.edit(json!({ "op": "addMedia", "item": {
            "path": "/footage/a.mp4", "name": "a.mp4", "duration": 10.0, "kind": "video",
            "width": 2000, "height": 1000, "frameRateFraction": "30/1", "hasAudio": false,
        }}));
        let media = media["createdId"].as_str().expect("the media").to_owned();
        let made = desk.edit(json!({ "op": "addClipAtFirstFree", "mediaId": media, "start": 1.0 }));
        desk.clip = made["createdId"].as_str().expect("the clip").to_owned();
        desk
    }

    fn ask(&mut self, method: &str, mut params: Value) -> Result<Value, ApiError> {
        params["method"] = json!(method);
        params["path"] = json!(self.path);
        let request: Request = serde_json::from_value(params).expect("a request");
        match self.api.dispatch(request) {
            Response::Result(reply) => Ok(serde_json::to_value(reply).expect("JSON")),
            Response::Error(error) => Err(error),
        }
    }

    fn edit(&mut self, command: Value) -> Value {
        self.ask("edit.apply", json!({ "command": command }))
            .expect("edited")
    }

    fn paint(&mut self, tool: &str, points: Value, at: f64) -> Result<Value, ApiError> {
        let clip = self.clip.clone();
        self.ask(
            "cutout.paint",
            json!({ "clipId": clip, "tool": tool, "size": 0.1, "points": points, "at": at, "subject": "person" }),
        )
    }

    fn cutout(&self) -> Option<dm::Cutout> {
        let document = self.api.session(&self.path).expect("open").document();
        let id: ItemId = self.clip.parse().expect("an id");
        document
            .items
            .get(id)
            .expect("the clip")
            .picture
            .cutout
            .clone()
    }

    fn regions(&self) -> Vec<(String, RegionRequest)> {
        let session = self.api.session(&self.path).expect("open");
        RegionRequest::all(&session.document(), Path::new(session.path()))
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn a_stroke_lands_on_what_was_under_the_finger() {
    let mut desk = Desk::new();
    let clip = desk.clip.clone();
    // The left fifth cut off, mirrored, at half its size, to the right.
    desk.edit(json!({ "op": "updateClip", "clipId": clip, "patch": {
        "crop": { "left": 0.2, "top": 0.0, "right": 0.0, "bottom": 0.0 }, "flipH": true } }));
    desk.edit(json!({ "op": "setClipTransform", "clipId": clip, "scale": 0.5, "offsetX": 0.25 }));
    // Shown at twice its pace, a second in: two seconds into the file.
    desk.edit(json!({ "op": "setClipSpeed", "clipId": clip, "speed": 2.0, "ripple": true }));
    // The picture is 1600 x 1000, fitted to 1000 x 625 and drawn 500 wide
    // about (750, 500): (625, 500) is a quarter of the way across it.
    desk.paint("brush", json!([[0.625, 0.5], [0.75, 0.5]]), 2.0)
        .expect("painted");
    let cutout = desk.cutout().expect("cut out");
    assert_eq!(cutout.mode, dm::CutoutMode::Custom);
    assert_eq!(cutout.subject, dm::Subject::Person);
    let [stroke] = &cutout.strokes[..] else {
        panic!("one stroke: {:?}", cutout.strokes);
    };
    // Mirrored: three quarters across what the crop leaves of the file.
    assert!(near(stroke.points[0][0], 0.2 + 0.75 * 0.8), "{stroke:?}");
    assert!(near(stroke.points[0][1], 0.5), "{stroke:?}");
    assert!(near(stroke.points[1][0], 0.6), "{stroke:?}");
    // A tenth of the frame is a fifth of the picture drawn.
    assert!(near(stroke.size, 0.2 * 0.8), "{stroke:?}");
    assert!(near(stroke.at.expect("a time").display_seconds(), 2.0));
}

#[test]
fn a_stroke_beside_the_picture_is_refused_and_one_from_beside_it_is_not() {
    let mut desk = Desk::new();
    // The wide picture leaves the top quarter of the square frame empty.
    desk.paint("brush", json!([[0.5, 0.1]]), 1.5)
        .expect_err("nothing there");
    assert!(desk.cutout().is_none());
    desk.paint("brush", json!([[0.5, 0.5]]), 0.5)
        .expect_err("the clip is not on yet");
    desk.paint("smartBrush", json!([[0.5, 0.1], [0.5, 0.5]]), 1.5)
        .expect("painted");
    let cutout = desk.cutout().expect("cut out");
    assert_eq!(cutout.strokes[0].points.len(), 1, "{cutout:?}");
}

#[test]
fn a_long_stroke_keeps_its_ends_and_not_every_place() {
    let mut desk = Desk::new();
    let points: Vec<[f64; 2]> = (0..=1000).map(|k| [f64::from(k) / 1000.0, 0.5]).collect();
    desk.paint("eraser", json!(points), 1.5).expect("painted");
    let stroke = desk.cutout().expect("cut out").strokes.remove(0);
    assert!(stroke.points.len() <= 202, "{}", stroke.points.len());
    assert!(near(stroke.points[0][0], 0.0));
    assert!(near(stroke.points.last().expect("an end")[0], 1.0));
}

#[test]
fn tuning_a_cutout_leaves_the_rest_of_it() {
    let mut desk = Desk::new();
    desk.ask(
        "cutout.tune",
        json!({ "clipId": desk.clip, "feather": 0.02 }),
    )
    .expect_err("not cut out");
    for x in [0.3, 0.5, 0.7] {
        desk.paint("brush", json!([[x, 0.5]]), 1.5)
            .expect("painted");
    }
    let clip = desk.clip.clone();
    desk.ask("cutout.tune", json!({ "clipId": clip, "strokes": 2 }))
        .expect("the last one off");
    desk.ask(
        "cutout.tune",
        json!({ "clipId": clip, "feather": 0.02, "subject": "object" }),
    )
    .expect("softer");
    let cutout = desk.cutout().expect("cut out");
    assert_eq!(cutout.strokes.len(), 2);
    assert_eq!(cutout.subject, dm::Subject::Object);
    assert!(near(cutout.feather, 0.02));
    desk.ask("cutout.tune", json!({ "clipId": clip, "strokes": 0 }))
        .expect("all of them off");
    assert_eq!(desk.cutout().expect("cut out").mode, dm::CutoutMode::Auto);
}

#[test]
fn both_halves_of_a_cut_clip_ask_for_their_stroke_once() {
    let mut desk = Desk::new();
    desk.paint("brush", json!([[0.4, 0.5]]), 1.5)
        .expect("painted");
    assert!(desk.regions().is_empty(), "a plain brush asks for nothing");
    desk.paint("smartBrush", json!([[0.5, 0.5]]), 1.5)
        .expect("painted");
    let clip = desk.clip.clone();
    desk.edit(json!({ "op": "splitClips", "clipIds": [clip], "time": 4.0 }));
    let regions = desk.regions();
    let [(media, request)] = &regions[..] else {
        panic!("one request: {regions:?}");
    };
    assert_eq!(media, "/footage/a.mp4");
    assert_eq!(request.ranges.len(), 2, "{:?}", request.ranges);
    assert!(request.outstanding());
}

#[test]
fn a_mask_sent_back_whole_keeps_the_keys_beyond_a_trim() {
    let mut desk = Desk::new();
    let clip = desk.clip.clone();
    let across = |desk: &Desk| -> Vec<(i64, f64)> {
        let document = desk.api.session(&desk.path).expect("open").document();
        let id: ItemId = desk.clip.parse().expect("an id");
        let item = document.items.get(id).expect("the clip");
        let mask = item.masks[0].known().expect("a mask");
        mask.x.keys.iter().map(|k| (k.at.get(), k.value)).collect()
    };
    let ride = |far: f64| {
        json!([{ "source": { "kind": "shape", "shape": "circle" }, "x": 0.1,
        "keys": { "x": [{ "at": 0.0, "value": -0.2 }, { "at": far, "value": 0.2 }] } }])
    };
    desk.edit(json!({ "op": "updateClip", "clipId": clip, "patch": { "masks": ride(1.0) } }));
    let before = across(&desk);
    desk.edit(
        json!({ "op": "trimClip", "clipId": clip, "edge": "end", "delta": -5.0, "ripple": false }),
    );
    assert_eq!(across(&desk), before);
    // What the project says of it now: the second key a clip's length past its end.
    desk.edit(json!({ "op": "updateClip", "clipId": clip, "patch": { "masks": ride(2.0) } }));
    assert_eq!(across(&desk), before);
}
