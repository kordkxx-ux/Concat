// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The bridge's `repeat_edit`, `live_photo`, `clones` and `collage` through
//! the requests a front end sends.

use concat_doc::model::{Content, Item, MediaKind};
use serde_json::json;

use super::football_tests::{document, in_a_row, is_song, items, long, run, secs, shown, stage};
use super::tests::{api, ok};
use super::*;

/// Three shots, cut at 1.0 and 1.6, 3 s in all.
const PATTERN: &str = "color=red:s=160x90:r=30:d=1[a];testsrc=s=160x90:r=30:d=0.6[b];color=white:s=160x90:r=30:d=1.4[c];[a][b][c]concat=n=3:v=1:a=0";

fn film(at: usize) -> String {
    format!("testsrc=size=160x90:rate=30:duration={at}")
}

fn find(api: &Api, path: &str, file: &str) -> (ItemId, Item) {
    let document = document(api, path);
    items(api, path)
        .into_iter()
        .find(|(_, item)| match &item.content {
            Content::Media(cut) => document
                .media
                .get(cut.media)
                .is_some_and(|media| media.path.ends_with(file)),
            _ => false,
        })
        .expect("on the timeline")
}

fn undo(api: &mut Api, path: &str) {
    ok(api.dispatch(Request::EditUndo {
        path: path.to_owned(),
    }));
}

#[test]
fn an_edit_is_cut_where_the_pattern_is() {
    let (mut api, scratch, _events) = api();
    let (a, b) = (film(4), film(1));
    let clips = [
        ("a.mp4", a.as_str()),
        ("b.mp4", b.as_str()),
        ("pattern.mp4", PATTERN),
        ("photo.png", "color=blue:size=90x160:duration=1"),
    ];
    let Some(path) = stage(&mut api, scratch.path(), &clips) else {
        return; // no ffmpeg on this machine
    };
    let pattern = find(&api, &path, "pattern.mp4").0.to_string();
    let ask = json!({ "do": "repeat_edit", "pattern": pattern });
    let early = run(&mut api, &path, &ask);
    assert!(!early.ok, "nobody has watched it");
    ok(api.dispatch(Request::ClipsScenes {
        path: path.clone(),
        clip_id: pattern.clone(),
    }));
    api.finish();
    let before = items(&api, &path);
    let sounds = |api: &Api| {
        let document = document(api, &path);
        items(api, &path)
            .into_iter()
            .filter(|(_, item)| !beats::is_picture(&document, item) && !is_song(api, &path, item))
            .count()
    };
    assert_eq!(sounds(&api), 0);
    let report = run(&mut api, &path, &ask);
    assert!(report.ok, "{report:?}");
    let all = shown(&api, &path);
    in_a_row(&all);
    let starts: Vec<f64> = all.iter().map(|item| secs(item.start)).collect();
    assert_eq!(starts.len(), 3, "{starts:?}");
    for (at, wanted) in starts.iter().zip([0.0, 1.0, 1.6]) {
        assert!((at - wanted).abs() < 0.04, "{starts:?}");
    }
    let end = all.last().map(|item| secs(item.start) + long(item));
    // The file's own length: some builds of FFmpeg write a few frames more.
    let whole = long(
        &before
            .iter()
            .find(|(id, _)| id.to_string() == pattern)
            .expect("it")
            .1,
    );
    assert!((end.expect("a shot") - whole).abs() < 0.08, "{end:?}");
    assert!(all.iter().all(|item| item.sound.muted));
    assert_eq!(sounds(&api), 1, "the pattern's sound stays");
    undo(&mut api, &path);
    assert!(items(&api, &path) == before, "one step");

    let report = run(
        &mut api,
        &path,
        &json!({ "do": "repeat_edit", "pattern": pattern, "no_sound": true, "shuffle": 3 }),
    );
    assert!(report.ok, "{report:?}");
    assert_eq!(sounds(&api), 0);
    assert_eq!(shown(&api, &path).len(), 3);
    undo(&mut api, &path);

    // One shot is no pattern, and its own clips are left as they were.
    let single = find(&api, &path, "b.mp4").0.to_string();
    ok(api.dispatch(Request::ClipsScenes {
        path: path.clone(),
        clip_id: single.clone(),
    }));
    api.finish();
    let no = run(
        &mut api,
        &path,
        &json!({ "do": "repeat_edit", "pattern": single }),
    );
    assert!(!no.ok);
    assert!(items(&api, &path) == before);
}

#[test]
fn photos_come_to_life_and_characters_are_cloned() {
    let (mut api, scratch, _events) = api();
    let a = film(3);
    let clips = [
        ("one.png", "color=blue:size=90x160:duration=1"),
        ("two.png", "color=red:size=160x90:duration=1"),
        ("a.mp4", a.as_str()),
    ];
    let Some(path) = stage(&mut api, scratch.path(), &clips) else {
        return; // no ffmpeg on this machine
    };
    let before = items(&api, &path);
    let report = run(
        &mut api,
        &path,
        &json!({ "do": "live_photo", "blur": 40.0 }),
    );
    assert!(report.ok, "{report:?}");
    assert_eq!(report.clips.len(), 2, "the photos, not the video");
    for name in &report.clips {
        let (_, front) = items(&api, &path)
            .into_iter()
            .find(|(id, _)| id.to_string() == *name)
            .expect("made");
        let back = items(&api, &path)
            .into_iter()
            .map(|(_, item)| item)
            .find(|item| item.start == front.start && item.picture.cutout.is_none())
            .filter(|item| !item.effects.is_empty())
            .expect("the photo under it");
        assert!(front.picture.cutout.is_some());
        assert_eq!(front.len, back.len);
        for (near, far) in front
            .picture
            .scale
            .keys
            .iter()
            .zip(&back.picture.scale.keys)
        {
            assert!(near.value >= far.value && far.value >= 1.0);
        }
        assert_eq!(front.picture.scale.keys.len(), 2);
    }
    undo(&mut api, &path);
    assert!(items(&api, &path) == before, "one step");

    let (video, item) = find(&api, &path, "a.mp4");
    let ask = json!({ "do": "clones", "clip": video.to_string(), "count": 3, "delay": 0.2, "fade": 20.0 });
    let report = run(&mut api, &path, &ask);
    assert!(report.ok, "{report:?}");
    assert_eq!(report.clips.len(), 4);
    let made: Vec<Item> = report
        .clips
        .iter()
        .map(|name| {
            items(&api, &path)
                .into_iter()
                .find(|(id, _)| id.to_string() == *name)
                .expect("made")
                .1
        })
        .collect();
    for (step, clone) in [3.0, 2.0, 1.0, 0.0].into_iter().zip(&made) {
        assert!((secs(clone.start) - secs(item.start) - 0.2 * step).abs() < 1e-3);
        let end = secs(clone.start) + long(clone);
        assert!((end - secs(item.start) - long(&item)).abs() < 1e-3, "{end}");
        assert!(clone.sound.muted && clone.picture.cutout.is_some());
    }
    let across: Vec<f64> = made
        .iter()
        .map(|item| item.picture.offset_x.value)
        .collect();
    assert_eq!(across, [-0.36, 0.18, -0.18, 0.0]);
    assert!(made[0].picture.opacity.value < made[2].picture.opacity.value);
    undo(&mut api, &path);
    let no = run(
        &mut api,
        &path,
        &json!({ "do": "clones", "clip": video.to_string(), "count": 6, "delay": 1.0 }),
    );
    assert!(!no.ok, "longer than the clip");
    assert!(items(&api, &path) == before);
}

#[test]
fn a_collage_shows_its_clips_at_once() {
    let (mut api, scratch, _events) = api();
    let (a, b) = (film(4), film(2));
    let clips = [
        ("a.mp4", a.as_str()),
        ("b.mp4", b.as_str()),
        ("c.png", "color=blue:size=90x160:duration=1"),
        ("after.mp4", b.as_str()),
    ];
    let Some(path) = stage(&mut api, scratch.path(), &clips) else {
        return; // no ffmpeg on this machine
    };
    let before = items(&api, &path);
    let ids: Vec<String> = ["a.mp4", "b.mp4", "c.png"]
        .iter()
        .map(|file| find(&api, &path, file).0.to_string())
        .collect();
    // The shortest, as long as this machine's FFmpeg made it.
    let whole = long(&find(&api, &path, "b.mp4").1);
    let report = run(
        &mut api,
        &path,
        &json!({ "do": "collage", "clips": ids, "stagger": 0.3, "round": 30.0 }),
    );
    assert!(report.ok, "{report:?}");
    let all: Vec<Item> = ["a.mp4", "b.mp4", "c.png"]
        .iter()
        .map(|file| find(&api, &path, file).1)
        .collect();
    for (at, item) in all.iter().enumerate() {
        assert!((secs(item.start) - 0.3 * at as f64).abs() < 1e-3);
        assert!((secs(item.start) + long(item) - whole).abs() < 0.05);
        assert!(item.picture.crop.is_some());
        assert_eq!(item.masks.len(), 1);
        assert_eq!(item.sound.muted, at > 0);
    }
    assert!(all[0].lane != all[1].lane && all[1].lane != all[2].lane);
    let after = find(&api, &path, "after.mp4").1;
    assert!((secs(after.start) - whole).abs() < 0.05, "no hole after it");
    undo(&mut api, &path);
    assert!(items(&api, &path) == before, "one step");

    let beats = run(
        &mut api,
        &path,
        &json!({ "do": "collage", "clips": ids, "layout": "big_top", "on_beats": true }),
    );
    assert!(beats.ok, "{beats:?}");
    let second = find(&api, &path, "b.mp4").1;
    assert!(secs(second.start) > 0.2, "on a beat");
    undo(&mut api, &path);
    for clips in [json!([ids[0]]), json!([ids[0], "clip-none"])] {
        let no = run(&mut api, &path, &json!({ "do": "collage", "clips": clips }));
        assert!(!no.ok);
    }
    let songs = document(&api, &path)
        .media
        .iter()
        .filter(|(_, media)| media.kind == MediaKind::Audio)
        .count();
    assert_eq!(songs, 1);
}

#[test]
fn a_drawing_lies_over_everything_and_shows_what_is_under_it() {
    let (mut api, scratch, _events) = api();
    let clips = [("blue.png", "color=blue:size=90x160:duration=1")];
    let Some(path) = stage(&mut api, scratch.path(), &clips) else {
        return; // no ffmpeg on this machine
    };
    let was = items(&api, &path).len();
    let ask = json!({
        "do": "doodle", "start": 0.0, "seconds": 2.0, "draw": 1.0, "still": true,
        "lines": [{ "points": [[0.1, 0.5], [0.9, 0.5]], "color": "#ff0000", "width": 0.2 }]
    });
    let tried = match ok(api.dispatch(Request::BridgeRun {
        path: path.clone(),
        actions: vec![ask.clone()],
        dry_run: true,
    })) {
        Reply::Bridge(report) => report,
        _ => panic!("not a report"),
    };
    assert!(tried.actions[0].ok, "{:?}", tried.actions[0].error);
    assert!(!Path::new(&path).join("doodles").exists(), "only tried");

    let drawn = run(&mut api, &path, &ask);
    assert!(drawn.ok, "{:?}", drawn.error);
    assert_eq!(items(&api, &path).len(), was + 1);
    let pixel = |api: &mut Api, time: f64, x: usize, y: usize| {
        let (width, height, px) = api.pixels(&path, time, None).expect("draws");
        let at = (y * height as usize / 100 * width as usize + x * width as usize / 100) * 4;
        (i32::from(px[at]), i32::from(px[at + 2]))
    };
    let red = |(r, b): (i32, i32)| r > 150 && b < 100;
    assert!(red(pixel(&mut api, 1.5, 50, 50)) && red(pixel(&mut api, 1.5, 85, 50)));
    assert!(red(pixel(&mut api, 0.5, 20, 50)), "drawn so far");
    assert!(!red(pixel(&mut api, 0.5, 85, 50)), "not drawn yet");
    let (r, b) = pixel(&mut api, 1.5, 50, 20);
    assert!(r < 60 && b > 180, "the clip under it shows: {r} {b}");

    // Another drawing goes on the same lane where there is room.
    let lanes = document(&api, &path).lanes.len();
    let mut later = ask.clone();
    later["start"] = json!(2.5);
    assert!(run(&mut api, &path, &later).ok);
    assert_eq!(document(&api, &path).lanes.len(), lanes);
    assert!(
        !run(
            &mut api,
            &path,
            &json!({ "do": "doodle", "start": 0.0, "lines": [] })
        )
        .ok
    );
}

#[test]
fn a_version_is_gone_back_to_even_after_undo_and_another_day() {
    let (mut api, scratch, _events) = api();
    let clips = [
        ("one.png", "color=blue:size=90x160:duration=1"),
        ("two.png", "color=red:size=90x160:duration=1"),
    ];
    let Some(path) = stage(&mut api, scratch.path(), &clips) else {
        return; // no ffmpeg on this machine
    };
    let versions = |reply: Reply| match reply {
        Reply::Versions(list) => list,
        _ => panic!("not versions"),
    };
    let listed = |api: &mut Api| {
        versions(ok(
            api.dispatch(Request::VersionsList { path: path.clone() })
        ))
    };
    let back = |api: &mut Api, id: &str| {
        ok(api.dispatch(Request::VersionsRestore {
            path: path.clone(),
            id: id.to_owned(),
        }))
    };
    assert!(listed(&mut api).is_empty());
    let full = versions(ok(api.dispatch(Request::VersionsKeep {
        path: path.clone(),
        name: " With both ".to_owned(),
    })));
    assert_eq!((full[0].name.as_str(), full[0].clips), ("With both", 3));
    assert!(full[0].seconds > 0.0 && !full[0].unasked);

    let cut = items(&api, &path)[0].0.to_string();
    assert!(
        run(
            &mut api,
            &path,
            &json!({ "do": "remove_clips", "clips": [cut] })
        )
        .ok
    );
    assert_eq!(items(&api, &path).len(), 2);
    back(&mut api, &full[0].id);
    assert_eq!(items(&api, &path).len(), 3);
    let now = listed(&mut api);
    assert_eq!(now.len(), 2, "what was replaced is kept");
    assert!(now[0].unasked && now[0].clips == 2);
    undo(&mut api, &path);
    assert_eq!(items(&api, &path).len(), 2, "going back is a step");

    // On another day, with no history and a new clip's ids handed out.
    for _ in 0..2 {
        undo(&mut api, &path);
    }
    ok(api.dispatch(Request::ProjectClose {
        path: path.clone(),
        save: true,
    }));
    ok(api.dispatch(Request::ProjectOpen { path: path.clone() }));
    back(&mut api, &full[0].id);
    assert_eq!(items(&api, &path).len(), 3);
    let word = json!({ "do": "add_text", "text": "a", "start": 0.0, "end": 1.0 });
    assert!(run(&mut api, &path, &word).ok, "ids go on from there");

    // Going back again and again keeps only the last few by itself.
    for _ in 0..8 {
        back(&mut api, &full[0].id);
        assert!(run(&mut api, &path, &word).ok);
    }
    let now = listed(&mut api);
    assert_eq!(now.iter().filter(|version| version.unasked).count(), 5);
    assert!(now.iter().any(|version| version.id == full[0].id));
    let left = versions(ok(api.dispatch(Request::VersionsRemove {
        path: path.clone(),
        id: full[0].id.clone(),
    })));
    assert!(left.iter().all(|version| version.unasked));
    for bad in ["../concat", "1", ""] {
        assert!(matches!(
            api.dispatch(Request::VersionsRestore {
                path: path.clone(),
                id: bad.to_owned(),
            }),
            Response::Error(_)
        ));
    }
}
