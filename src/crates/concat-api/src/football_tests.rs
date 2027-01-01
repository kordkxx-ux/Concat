// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The bridge's football edit through the requests a front end sends: out
//! of photos, out of videos with their ways back written first, again over
//! itself, and into a mixtape and back.

use concat_doc::model::{Content, Entry, Item, Key};
use serde_json::{Value, json};

use super::tests::{api, ok};
use super::*;
use crate::message::BridgeResult;

/// Eight seconds of a soft click, then the drop.
const SONG: &str = "aevalsrc='(0.12+0.8*gte(t,8))*(sin(2*PI*90*t)*exp(-18*mod(t,0.6))+0.4*sin(2*PI*2400*t)*exp(-60*mod(t,0.6)))':d=28";

/// A project with these pictures one after another and the song under them,
/// listened to; `None` where there is no ffmpeg.
pub(super) fn stage(api: &mut Api, folder: &Path, pictures: &[(&str, &str)]) -> Option<String> {
    ok(api.dispatch(Request::ProjectCreate {
        location: folder.to_string_lossy().into_owned(),
        name: "Match".to_owned(),
        video: None,
    }));
    let path = folder.join("Match").to_string_lossy().into_owned();
    let mut at = 0.0;
    for (name, source) in pictures.iter().chain([&("song.wav", SONG)]) {
        let file = folder.join(name).to_string_lossy().into_owned();
        let mut ffmpeg = std::process::Command::new("ffmpeg");
        ffmpeg.args(["-v", "error", "-y", "-f", "lavfi", "-i", source]);
        if name.ends_with("png") {
            ffmpeg.args(["-frames:v", "1"]);
        } else if name.ends_with("mp4") {
            ffmpeg.args(["-f", "lavfi", "-i", "sine=duration=20", "-shortest"]);
            ffmpeg.args(["-pix_fmt", "yuv420p"]);
        }
        if !ffmpeg.arg(&file).status().is_ok_and(|ran| ran.success()) {
            return None;
        }
        let media = media::probe(&file).expect("probes").to_new_media();
        api.apply_doc(&path, DocCommand::AddMedia { media })
            .expect("added");
        let media_id = document(api, &path)
            .media
            .iter()
            .find(|(_, media)| media.path == file)
            .map(|(id, _)| id.to_string())
            .expect("in the bin");
        let song = name.ends_with("wav");
        ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            command: Box::new(Command::AddClipAtFirstFree {
                media_id,
                start: if song { 0.0 } else { at },
            }),
            gesture: None,
        }));
        at = items(api, &path)
            .iter()
            .map(|(_, item)| secs(item.start) + long(item))
            .fold(0.0, f64::max);
    }
    let clip_id = items(api, &path)
        .into_iter()
        .find(|(_, item)| is_song(api, &path, item))
        .map(|(id, _)| id.to_string())?;
    ok(api.dispatch(Request::BeatsFind {
        path: path.clone(),
        clip_id,
        watch: false,
    }));
    api.finish();
    Some(path)
}

pub(super) fn document(api: &Api, path: &str) -> Document<Model> {
    api.open_session(path).expect("open").document()
}

pub(super) fn items(api: &Api, path: &str) -> Vec<(ItemId, Item)> {
    let document = document(api, path);
    let mut out: Vec<(ItemId, Item)> = document
        .items
        .iter()
        .map(|(id, item)| (id, item.as_ref().clone()))
        .collect();
    out.sort_by_key(|(_, item)| item.start);
    out
}

pub(super) fn is_song(api: &Api, path: &str, item: &Item) -> bool {
    file(api, path, item).is_some_and(|media| media.kind == dm::MediaKind::Audio)
}

fn file(api: &Api, path: &str, item: &Item) -> Option<dm::Media> {
    match &item.content {
        Content::Media(cut) => document(api, path)
            .media
            .get(cut.media)
            .map(|media| dm::Media::clone(media)),
        _ => None,
    }
}

pub(super) fn secs(at: concat_doc::Tick) -> f64 {
    at.display_seconds()
}

pub(super) fn long(item: &Item) -> f64 {
    concat_doc::TickDur::from(item.len).display_seconds()
}

/// The pictures in order.
pub(super) fn shown(api: &Api, path: &str) -> Vec<Item> {
    let document = document(api, path);
    items(api, path)
        .into_iter()
        .map(|(_, item)| item)
        .filter(|item| beats::is_picture(&document, item))
        .collect()
}

/// What a knob of the item's effect stands at.
fn knob(item: &Item, package: &str, name: &str) -> Option<f64> {
    item.effects
        .iter()
        .filter_map(Entry::known)
        .find(|effect| effect.package == package)
        .and_then(|effect| effect.params.get(name)?.value)
}

/// The keys on a knob, of whichever of these effects has some.
fn keys(item: &Item, package: &str, name: &str) -> Vec<Key<f64>> {
    item.effects
        .iter()
        .filter_map(Entry::known)
        .filter(|effect| effect.package == package)
        .filter_map(|effect| effect.params.get(name))
        .flat_map(|param| param.keys.clone())
        .collect()
}

pub(super) fn run(api: &mut Api, path: &str, action: &Value) -> BridgeResult {
    match ok(api.dispatch(Request::BridgeRun {
        path: path.to_owned(),
        actions: vec![action.clone()],
        dry_run: false,
    })) {
        Reply::Bridge(report) => report.actions[0].clone(),
        _ => panic!("not a report"),
    }
}

/// Runs into the next with no gap and nothing over one another.
pub(super) fn in_a_row(pictures: &[Item]) {
    for two in pictures.windows(2) {
        let gap = secs(two[1].start) - secs(two[0].start) - long(&two[0]);
        assert!(gap.abs() < 1e-6, "a gap of {gap}");
    }
}

/// Photos alone: a beat each before the drop, pulled out of, the last four
/// into grey, then a beat each there and back, and the black at the end
/// under a name.
#[test]
fn photos_become_a_football_edit() {
    let (mut api, scratch, _events) = api();
    let names: Vec<String> = (0..8).map(|at| format!("{at}.png")).collect();
    let sources: Vec<String> = (0..8)
        .map(|at| format!("color=0x{:02x}4080:size=90x160:duration=1", at * 30))
        .collect();
    let pictures: Vec<(&str, &str)> = names
        .iter()
        .map(String::as_str)
        .zip(sources.iter().map(String::as_str))
        .collect();
    let Some(path) = stage(&mut api, scratch.path(), &pictures) else {
        return; // no ffmpeg on this machine
    };
    // One has colours of its own, which are the person's.
    let first = items(&api, &path)
        .into_iter()
        .find(|(_, item)| !is_song(&api, &path, item))
        .map(|(id, _)| id)
        .expect("a photo");
    let own = bridge::effect_of(
        "concat.adjust",
        &BTreeMap::from([("contrast".to_owned(), 40.0)]),
    );
    let colours = DocCommand::UpdateClip {
        item: first,
        patch: concat_doc::commands::ItemPatch {
            effects: Some(vec![own]),
            ..Default::default()
        },
    };
    api.apply_doc(&path, colours).expect("coloured");
    let coloured = |api: &Api| {
        shown(api, &path)
            .iter()
            .filter(|item| knob(item, "concat.adjust", "contrast") == Some(40.0))
            .count()
    };
    assert_eq!(coloured(&api), 1);
    let before = items(&api, &path);
    let ask = json!({ "do": "football", "caption": "the last minute", "tag": "ZAKK" });
    let report = run(&mut api, &path, &ask);
    assert!(report.ok, "{report:?}");

    let all = shown(&api, &path);
    in_a_row(&all);
    let way = |item: &Item| knob(item, football::ZOOM, "way").expect("a zoom");
    let intro = all.iter().take_while(|item| way(item) == 3.0).count();
    assert!(intro >= 8, "{intro} before the drop");
    let after = &all[intro..];
    assert!(
        (secs(after[0].start) - 8.0).abs() < 1.0,
        "{}",
        secs(after[0].start)
    );
    assert_eq!(after.len(), 16, "{report:?}");
    for (index, item) in after.iter().enumerate() {
        assert_eq!(way(item), f64::from(index as u8 % 2), "shot {index}");
        assert!((long(item) - 0.6).abs() < 0.08, "{}", long(item));
        let length = knob(item, football::ZOOM, "length").expect("a length");
        assert!((length / 1000.0 - long(item)).abs() < 0.001);
    }
    let grey = all[..intro]
        .iter()
        .map(|item| keys(item, "concat.adjust", "saturation").len())
        .collect::<Vec<_>>();
    assert_eq!(grey[..intro - 4], vec![0; intro - 4]);
    assert_eq!(grey[intro - 4..], [2; 4]);
    // Four red ones and the drop's.
    let flashes = items(&api, &path)
        .iter()
        .filter(|(_, item)| {
            item.name == football::NAME && !matches!(item.content, Content::Title(_))
        })
        .count();
    assert_eq!(flashes, 5);
    let words: Vec<Item> = items(&api, &path)
        .into_iter()
        .map(|(_, item)| item)
        .filter(|item| matches!(item.content, Content::Title(_)))
        .collect();
    assert_eq!(words.len(), 2);
    let last = all.last().expect("a shot");
    let end = secs(last.start) + long(last);
    assert!(secs(words[0].start) < 0.01 && secs(words[0].start) + long(&words[0]) < 8.0);
    assert!((secs(words[1].start) - end).abs() < 0.01, "on the black");
    let song = items(&api, &path)
        .into_iter()
        .map(|(_, item)| item)
        .find(|item| is_song(&api, &path, item))
        .expect("the song");
    assert!((long(&song) - end - 1.4).abs() < 0.05, "{}", long(&song));

    assert!(coloured(&api) > 0, "they stay");
    let looks = |api: &Api| {
        shown(api, &path)
            .iter()
            .flat_map(|item| item.effects.iter().filter_map(Entry::known))
            .filter(|effect| football::is_look(effect))
            .count()
    };
    assert_eq!(looks(&api), all.len());

    // Again is the same edit, not one on top of the other.
    let count = items(&api, &path).len();
    assert!(run(&mut api, &path, &ask).ok);
    assert!(items(&api, &path).len() <= count);
    assert_eq!(looks(&api), shown(&api, &path).len());
    ok(api.dispatch(Request::EditUndo { path: path.clone() }));
    ok(api.dispatch(Request::EditUndo { path: path.clone() }));
    assert!(items(&api, &path) == before, "one step each");
    let no = run(&mut api, &path, &json!({ "do": "football", "length": 5.0 }));
    assert!(!no.ok, "over before the drop");
}

/// Videos: the goal before the drop with its sound, then every shot plays
/// there and, from the file written for it, back.
#[test]
fn videos_play_there_and_back() {
    let (mut api, scratch, events) = api();
    let film = "testsrc=size=160x90:rate=30:duration=9";
    // One of another rate: its frames are not the timeline's.
    let slow = "testsrc=size=160x90:rate=24:duration=9";
    let pictures = [("a.mp4", film), ("b.mp4", film), ("c.mp4", slow)];
    let Some(path) = stage(&mut api, scratch.path(), &pictures) else {
        return; // no ffmpeg on this machine
    };
    let ask = json!({ "do": "football", "length": 12.0 });
    let before = items(&api, &path);
    let forward = run(&mut api, &path, &ask);
    let said = forward.note.as_deref().unwrap_or_default();
    assert!(forward.ok && said.contains("bridge.prepare"), "{forward:?}");
    ok(api.dispatch(Request::EditUndo { path: path.clone() }));

    let prepare = |api: &mut Api| {
        ok(api.dispatch(Request::BridgePrepare {
            path: path.clone(),
            actions: vec![ask.clone()],
        }));
        api.finish();
        events
            .lock()
            .expect("events")
            .iter()
            .rev()
            .find_map(|event| match event {
                Event::BridgeDone { files, .. } => Some(*files),
                Event::BridgeFailed { error, .. } => panic!("{error}"),
                _ => None,
            })
            .expect("done")
    };
    let written = prepare(&mut api);
    assert!(written >= 3, "{written}");
    assert!(items(&api, &path) == before, "nothing is changed");
    assert_eq!(prepare(&mut api), 0, "all of them are there");

    let report = run(&mut api, &path, &ask);
    let said = report.note.as_deref().unwrap_or_default();
    assert!(report.ok && !said.contains("only forward"), "{report:?}");
    let all = shown(&api, &path);
    in_a_row(&all);
    let goal = &all[0];
    assert!(long(goal) > 3.0 && !goal.sound.muted, "{}", long(goal));
    assert!(knob(goal, football::ZOOM, "way").is_none());
    let shots = &all[1..];
    assert_eq!(shots.len() % 2, 0);
    for two in shots.chunks(2) {
        let (there, back) = (&two[0], &two[1]);
        assert!(there.sound.muted && back.sound.muted);
        let (one, other) = (
            file(&api, &path, there).expect("a file"),
            file(&api, &path, back).expect("a file"),
        );
        assert!(!one.name.contains("reversed") && other.name.contains("reversed"));
        assert_eq!(back.name, football::CARRIED);
        assert!(long(there) + 1e-6 >= long(back));
        // One zoom over the two of them.
        for name in ["way", "length", "turn"] {
            assert_eq!(
                knob(there, football::ZOOM, name),
                knob(back, football::ZOOM, name)
            );
        }
        let start = knob(back, football::ZOOM, "start").expect("a start");
        assert!((start / 1000.0 - long(there)).abs() < 1e-3);
    }

    // The next one, of another style too, has whole clips to work with.
    for next in [json!({ "do": "mixtape", "length": 12.0 }), ask.clone()] {
        let report = run(&mut api, &path, &next);
        assert!(report.ok, "{next}: {report:?}");
        let zooms = shown(&api, &path)
            .iter()
            .filter(|item| knob(item, football::ZOOM, "way").is_some())
            .count();
        assert_eq!(zooms > 0, next["do"] == "football");
    }
}
