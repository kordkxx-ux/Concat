// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! What an export is planned to be, and exports taking turns.

use std::num::NonZeroU32;
use std::path::Path;
use std::time::Duration;

use serde_json::json;

use super::*;
use crate::message::{ErrorCode, Event, JobState, JobStatus};
use crate::tests::{api, err, ok, project, still, view};
use crate::wire::Command;
use crate::{Api, Reply, Request};

fn frame(width: u32, height: u32, rate: u32) -> dm::Frame {
    dm::Frame {
        width: NonZeroU32::new(width).expect("a width"),
        height: NonZeroU32::new(height).expect("a height"),
        rate: concat_doc::Rate::new(rate, 1).expect("a rate"),
        ..dm::Frame::hd()
    }
}

/// The spec as a caller writes it.
fn spec(fields: serde_json::Value) -> ExportSpec {
    let mut fields = fields;
    fields["output"] = json!("/out");
    serde_json::from_value(fields).expect("a spec")
}

fn said(fields: serde_json::Value, frame: &dm::Frame, length: f64) -> ExportPlan {
    match plan(&spec(fields), frame, length) {
        Ok(planned) => planned.said,
        Err(error) => panic!("refused: {error}"),
    }
}

fn refused(fields: serde_json::Value) -> ApiError {
    match plan(&spec(fields), &frame(1080, 1920, 30), 10.0) {
        Ok(planned) => panic!("planned: {:?}", planned.said),
        Err(error) => {
            assert_eq!(error.code, ErrorCode::Invalid, "{error}");
            error
        }
    }
}

fn codes(plan: &ExportPlan) -> Vec<NoteCode> {
    plan.notes.iter().map(|note| note.code).collect()
}

#[test]
fn an_export_that_says_nothing_is_the_timeline_in_h264() {
    let plan = said(json!({}), &frame(1920, 1080, 30), 10.0);
    assert_eq!((plan.width, plan.height), (1920, 1080));
    assert_eq!((plan.rate_num, plan.rate_den, plan.frames), (30, 1, 300));
    assert_eq!(
        (plan.codec.as_str(), plan.container.as_str()),
        ("h264", "mp4")
    );
    assert!(plan.notes.is_empty() && !plan.hdr);
    assert!(plan.video_kbps.is_some() && plan.bytes.is_some());
}

#[test]
fn a_target_settles_the_size_the_rate_and_the_bitrate() {
    for target in ["tiktok", "reels", "shorts"] {
        let plan = said(json!({ "target": target }), &frame(2160, 3840, 30), 20.0);
        assert_eq!((plan.width, plan.height), (1080, 1920), "{target}");
        assert_eq!(plan.video_kbps, Some(12_000), "{target}");
        assert!(plan.notes.is_empty(), "{target}: {:?}", plan.notes);

        let plan = said(json!({ "target": target }), &frame(720, 1280, 120), 20.0);
        assert_eq!((plan.width, plan.height), (1080, 1920), "{target}");
        assert_eq!((plan.rate_num, plan.rate_den), (60, 1), "{target}");
        assert_eq!(plan.video_kbps, Some(16_000), "{target}");
    }
    let slow = said(json!({ "target": "tiktok" }), &frame(1080, 1920, 12), 20.0);
    assert_eq!(slow.rate_num, 30, "TikTok takes 23 frames a second and up");
    // What the caller says wins.
    let own = said(
        json!({ "target": "tiktok", "bitrateKbps": 8000, "width": 720, "height": 1280 }),
        &frame(1080, 1920, 30),
        20.0,
    );
    assert_eq!((own.width, own.video_kbps), (720, Some(8000)));
}

#[test]
fn a_target_says_what_does_not_fit_and_stops_nothing() {
    let upright = frame(1080, 1920, 30);
    let of = |target: &str, frame: &dm::Frame, length: f64| {
        codes(&said(json!({ "target": target }), frame, length))
    };
    assert_eq!(of("shorts", &upright, 180.0), []);
    assert_eq!(of("shorts", &upright, 181.0), [NoteCode::TooLong]);
    assert_eq!(of("tiktok", &upright, 200.0), [NoteCode::LongForReach]);
    assert_eq!(of("tiktok", &upright, 700.0), [NoteCode::TooLong]);
    assert_eq!(of("reels", &upright, 2.0), [NoteCode::TooShort]);
    // 200 seconds at 12 Mb/s are 305 MB: over Instagram's 300.
    assert_eq!(
        of("reels", &upright, 200.0),
        [NoteCode::LongForReach, NoteCode::TooLarge]
    );
    let square = frame(1080, 1080, 30);
    assert_eq!(of("shorts", &square, 20.0), []);
    assert_eq!(of("reels", &square, 20.0), [NoteCode::Shape]);
    assert_eq!(
        of("shorts", &frame(1920, 1080, 30), 20.0),
        [NoteCode::Shape]
    );
    // A stretch is judged by its own length.
    let cut = said(
        json!({ "target": "shorts", "from": 100, "to": 160 }),
        &upright,
        700.0,
    );
    assert_eq!((cut.frames, codes(&cut)), (1800, vec![]));
}

#[test]
fn a_bitrate_says_how_large_the_file_is() {
    let plan = said(json!({ "bitrateKbps": 7808 }), &frame(1080, 1920, 30), 10.0);
    assert_eq!(plan.video_kbps, Some(7808));
    // With the sound's 192: 8 Mb/s for ten seconds.
    assert_eq!(plan.bytes, Some(10_000_000));
    refused(json!({ "bitrateKbps": 99 }));
    refused(json!({ "bitrateKbps": 200_001 }));
    refused(json!({ "bitrateKbps": 8000, "crf": 20 }));
    refused(json!({ "bitrateKbps": 8000, "codec": "prores-4444" }));
    refused(json!({ "bitrateKbps": 8000, "codec": "gif" }));
}

#[test]
fn a_gif_and_a_png_are_planned_as_pictures() {
    let tall = frame(1080, 1920, 60);
    let gif = said(json!({ "codec": "gif", "from": 1, "to": 3 }), &tall, 10.0);
    assert_eq!((gif.width, gif.height), (480, 854));
    assert_eq!((gif.rate_num, gif.frames), (15, 30));
    assert_eq!((gif.container.as_str(), gif.video_kbps), ("gif", None));
    assert!(gif.bytes.is_some());

    let png = said(json!({ "codec": "png", "from": 4 }), &tall, 10.0);
    assert_eq!((png.width, png.height, png.frames), (1080, 1920, 1));
    assert_eq!((png.duration, png.bytes), (0.0, None));

    refused(json!({ "codec": "gif", "rateNum": 60 }));
    refused(json!({ "codec": "gif", "target": "tiktok" }));
}

#[test]
fn a_spec_that_makes_no_sense_is_refused() {
    let unknown = refused(json!({ "target": "vine" }));
    assert!(unknown.message.contains("tiktok, reels or shorts"));
    refused(json!({ "codec": "divx" }));
    refused(json!({ "from": 5, "to": 5 }));
    refused(json!({ "from": 11 }));
    refused(json!({ "from": -1 }));
    refused(json!({ "crf": 99 }));
}

#[test]
fn hdr_goes_to_a_target_as_standard_range() {
    let hdr = dm::Frame {
        color: dm::ColorSpace::Hlg,
        ..frame(1080, 1920, 30)
    };
    let plan = said(json!({ "target": "reels" }), &hdr, 20.0);
    assert_eq!((plan.codec.as_str(), plan.hdr), ("h264", false));
    assert_eq!(codes(&plan), [NoteCode::ToneMapped]);
    let error = plan_error(json!({ "codec": "h264" }), &hdr);
    assert!(error.message.contains("does not carry HDR"));
}

fn plan_error(fields: serde_json::Value, frame: &dm::Frame) -> ApiError {
    match plan(&spec(fields), frame, 20.0) {
        Ok(planned) => panic!("planned: {:?}", planned.said),
        Err(error) => error,
    }
}

#[test]
fn the_codecs_are_known_once_asked_about() {
    let (mut api, _scratch, _) = api();
    let mut ask = || match ok(api.dispatch(Request::ExportCodecs {
        width: None,
        height: None,
        rate_num: None,
        rate_den: None,
    })) {
        Reply::Codecs(codecs) => codecs,
        _ => panic!("not the codecs"),
    };
    let first = ask();
    assert_eq!((first.width, first.height), (1080, 1920));
    let of = |info: &CodecsInfo, name: &str| {
        let found = info.codecs.iter().find(|codec| codec.codec == name);
        found.expect("listed").clone()
    };
    assert_eq!(of(&first, "gif").supported, Some(true));
    assert!(!of(&first, "png").sound && of(&first, "png").alpha);
    let mut last = first;
    for _ in 0..600 {
        if last.ready {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        last = ask();
    }
    assert!(last.ready, "{last:?}");
    assert_eq!(of(&last, "h264").supported, Some(true));
}

/// A project with one still on its timeline, and the still's path.
fn stills(api: &mut Api, scratch: &tempfile::TempDir, name: &str, picture: &str) -> String {
    let path = project(api, scratch, name);
    let added = view(ok(api.dispatch(Request::EditApply {
        path: path.clone(),
        gesture: None,
        command: Box::new(Command::AddMedia {
            item: still(picture),
        }),
    })));
    ok(api.dispatch(Request::EditApply {
        path: path.clone(),
        gesture: None,
        command: Box::new(Command::AddClipAtFirstFree {
            media_id: added.created_id.expect("minted"),
            start: 0.0,
        }),
    }));
    path
}

/// A picture on disk an export can draw.
fn picture(scratch: &tempfile::TempDir) -> String {
    let mut frame = concat_core::frame::Frame::black(64, 36);
    frame.fill([200, 40, 40, 255]);
    let path = scratch.path().join("still.png");
    std::fs::write(&path, concat_media::jpeg(&frame, 2).expect("a picture")).expect("written");
    path.to_string_lossy().into_owned()
}

/// One frame of the project as a PNG called `name`: the quickest export.
fn snap(path: &str, folder: &Path, name: &str, queue: bool) -> Request {
    Request::ExportRun {
        path: path.to_owned(),
        spec: ExportSpec {
            output: folder.join(name).to_string_lossy().into_owned(),
            codec: Some("png".to_owned()),
            queue: Some(queue),
            ..ExportSpec::default()
        },
    }
}

fn started(reply: Reply) -> String {
    match reply {
        Reply::Started(started) => started.job,
        _ => panic!("not a job"),
    }
}

fn list(api: &mut Api) -> Vec<JobStatus> {
    match ok(api.dispatch(Request::ExportList)) {
        Reply::Jobs(jobs) => jobs,
        _ => panic!("not the exports"),
    }
}

fn states(api: &mut Api) -> Vec<(String, JobState)> {
    list(api)
        .into_iter()
        .map(|status| (status.job, status.state))
        .collect()
}

/// Four exports asked for while a window's own has the slot: they wait, the
/// one taken out goes at once, the rest run in the order asked for, and the
/// one that fails takes none with it.
#[test]
fn exports_asked_to_wait_take_their_turn() {
    let (mut api, scratch, events) = api();
    let drawn = picture(&scratch);
    let good = stills(&mut api, &scratch, "Good", &drawn);
    let bad = stills(&mut api, &scratch, "Bad", "/nowhere/still.png");
    let window = api.exporter().begin().expect("the slot is free");

    let busy = err(api.dispatch(snap(&good, scratch.path(), "no.png", false)));
    assert_eq!(busy.code, ErrorCode::Busy);
    assert!(list(&mut api).is_empty(), "a refused one is no export");

    let mut ask =
        |path: &str, name: &str| started(ok(api.dispatch(snap(path, scratch.path(), name, true))));
    let first = ask(&good, "1.png");
    let second = ask(&bad, "2.png");
    let third = ask(&good, "3.png");
    let fourth = ask(&good, "4.png");
    let waiting = |job: &String| (job.clone(), JobState::Queued);
    assert_eq!(
        states(&mut api),
        [&first, &second, &third, &fourth].map(waiting)
    );

    ok(api.dispatch(Request::ExportCancel { job: third.clone() }));
    assert_eq!(states(&mut api)[2], (third.clone(), JobState::Cancelled));
    assert!(!window.cancelled(), "the window's own export goes on");

    drop(window);
    api.finish();
    assert_eq!(
        states(&mut api),
        [
            (first.clone(), JobState::Done),
            (second.clone(), JobState::Failed),
            (third.clone(), JobState::Cancelled),
            (fourth.clone(), JobState::Done),
        ]
    );
    let ended: Vec<String> = events
        .lock()
        .expect("events")
        .iter()
        .filter(|event| matches!(event, Event::ExportDone { .. } | Event::ExportFailed { .. }))
        .map(|event| event.job().to_owned())
        .collect();
    assert_eq!(ended, [third, first, second, fourth]);
    for (name, there) in [
        ("1.png", true),
        ("2.png", false),
        ("3.png", false),
        ("4.png", true),
    ] {
        assert_eq!(scratch.path().join(name).exists(), there, "{name}");
    }

    // The line is empty and its runner gone: the next one starts at once.
    let after = started(ok(api.dispatch(snap(
        &good,
        scratch.path(),
        "5.png",
        false,
    ))));
    api.finish();
    assert_eq!(states(&mut api).last(), Some(&(after, JobState::Done)));
}

/// The one at the head of the line, waiting for a slot that is a window's,
/// can be cancelled as the others can, and leaves the window's alone.
#[test]
fn the_next_in_line_can_be_cancelled() {
    let (mut api, scratch, _) = api();
    let drawn = picture(&scratch);
    let path = stills(&mut api, &scratch, "Next", &drawn);
    let window = api.exporter().begin().expect("the slot is free");
    let job = started(ok(api.dispatch(snap(&path, scratch.path(), "1.png", true))));
    ok(api.dispatch(Request::ExportCancel { job: job.clone() }));
    api.finish();
    assert_eq!(states(&mut api), [(job, JobState::Cancelled)]);
    assert!(!window.cancelled(), "the window's own export goes on");
}
