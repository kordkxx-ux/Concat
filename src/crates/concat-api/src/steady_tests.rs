// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! A shaky shot steadied through the requests a front end sends: measured
//! as a job while it looks on, shown steadied by the preview, stopped,
//! gone on with, and exported while it is still being measured.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use concat_core::frame::Frame;
use concat_core::time::FrameRate;
use concat_media::{ColorRange, EncodeOptions, Encoder, FrameSink, RateMode, VideoCodec};
use serde_json::{Value, json};

use super::*;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;
const FRAMES: usize = 45;
/// Longer than anything here takes.
const PATIENCE: Duration = Duration::from_secs(120);

/// A still scene with corners all over it, filmed by a hand that jumps a
/// few pixels every frame.
fn shoot(path: &Path) {
    const EDGE: usize = 12;
    let (w, h) = (WIDTH as usize + 2 * EDGE, HEIGHT as usize + 2 * EDGE);
    let scene: Vec<u8> = (0..w * h)
        .map(|at| {
            let (x, y) = ((at % w) as f64, (at / w) as f64);
            let waves = (x * 0.071 + y * 0.023).sin()
                + (x * -0.031 + y * 0.083).sin()
                + (x * 0.11 + y * 0.097).sin();
            let bumps = (3.0 * (x / 5.4).sin() * (y / 4.1).sin()).tanh();
            (125.0 + 25.0 * waves + 35.0 * bumps) as u8
        })
        .collect();
    let options = EncodeOptions {
        codec: VideoCodec::H264,
        preset: "ultrafast".to_owned(),
        crf: 14,
        rate_mode: RateMode::Vbr,
        bitrate_kbps: 0,
        ten_bit: false,
        color_range: ColorRange::Limited,
        hardware: false,
        threads: 0,
        software_only: false,
    };
    let mut encoder =
        Encoder::create(path, WIDTH, HEIGHT, FrameRate::THIRTY, &options).expect("encodes");
    for k in 0..FRAMES {
        let k = k as f64;
        let across = (EDGE as f64 + (5.0 * (1.9 * k).sin()).round()) as usize;
        let down = (EDGE as f64 + (4.0 * (1.3 * k).cos()).round()) as usize;
        let mut frame = Frame::black(WIDTH, HEIGHT);
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let v = scene[(y as usize + down) * w + x as usize + across];
                frame.set_pixel(x, y, [v, v, v, 255]);
            }
        }
        encoder.write_frame(&frame).expect("writes a frame");
    }
    encoder.finish().expect("finishes");
}

/// What the jobs said, and a gate the first word of a measurement waits
/// at while it is shut: a measurement caught in the act.
#[derive(Default)]
struct Heard {
    events: Mutex<Vec<Event>>,
    more: Condvar,
    shut: AtomicBool,
}

impl Heard {
    fn hear(&self, event: Event) {
        let measuring = matches!(event, Event::StabilizeProgress { .. });
        self.events.lock().expect("events").push(event);
        self.more.notify_all();
        let begun = Instant::now();
        while measuring && self.shut.load(Ordering::Acquire) && begun.elapsed() < PATIENCE {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The first event of `job` that `wanted` picks, once it is there.
    fn wait(&self, job: &str, wanted: impl Fn(&Event) -> bool) -> Event {
        let mut events = self.events.lock().expect("events");
        let begun = Instant::now();
        loop {
            if let Some(event) = events.iter().find(|e| e.job() == job && wanted(e)) {
                return event.clone();
            }
            assert!(begun.elapsed() < PATIENCE, "{job} never said it");
            events = self
                .more
                .wait_timeout(events, Duration::from_secs(1))
                .expect("events")
                .0;
        }
    }

    fn end(&self, job: &str) -> Event {
        self.wait(job, |event| {
            matches!(
                event,
                Event::StabilizeDone { .. }
                    | Event::StabilizeFailed { .. }
                    | Event::ExportDone { .. }
                    | Event::ExportFailed { .. }
            )
        })
    }
}

/// An API with the shaky shot on its timeline, asked to be steady.
struct Desk {
    api: Api,
    scratch: tempfile::TempDir,
    heard: Arc<Heard>,
    path: String,
    clip: String,
}

impl Desk {
    fn new() -> Desk {
        let scratch = tempfile::tempdir().expect("scratch");
        let shot = scratch.path().join("shaky.mp4");
        shoot(&shot);
        let heard = Arc::new(Heard::default());
        let sink = Arc::clone(&heard);
        let api = Api::with_dirs(
            AppDirs {
                config: scratch.path().join("config"),
                data: scratch.path().join("data"),
            },
            Arc::new(move |event| sink.hear(event)),
        );
        let mut desk = Desk {
            api,
            path: scratch.path().join("Cut").to_string_lossy().into_owned(),
            scratch,
            heard,
            clip: String::new(),
        };
        let location = desk.scratch.path().to_string_lossy().into_owned();
        desk.ask(
            "project.create",
            json!({ "location": location, "name": "Cut" }),
        )
        .expect("a project");
        let media = desk
            .ask("media.import", json!({ "file": shot.to_string_lossy() }))
            .expect("imported")["createdId"]
            .as_str()
            .expect("the media")
            .to_owned();
        desk.clip = desk
            .edit(json!({ "op": "addClipAtFirstFree", "mediaId": media, "start": 0.0 }))["createdId"]
            .as_str()
            .expect("the clip")
            .to_owned();
        desk
    }

    /// What `method` answers, sent as JSON with the project's path.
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

    fn steady(&mut self, smoothness: f64, max_zoom: f64) {
        let clip = self.clip.clone();
        self.edit(json!({
            "op": "setClipStabilize",
            "clipId": clip,
            "stabilize": { "smoothness": smoothness, "maxZoom": max_zoom },
        }));
    }

    /// Starts `method`; the job's name.
    fn start(&mut self, method: &str, params: Value) -> String {
        self.ask(method, params).expect("started")["job"]
            .as_str()
            .expect("a job")
            .to_owned()
    }

    /// Asks for the measurement and has it caught at its first word.
    fn caught(&mut self) -> String {
        self.heard.shut.store(true, Ordering::Release);
        let job = self.start("stabilize.prepare", json!({}));
        self.heard.wait(&job, |event| {
            matches!(event, Event::StabilizeProgress { .. })
        });
        job
    }

    fn let_go(&self) {
        self.heard.shut.store(false, Ordering::Release);
    }

    /// The one clip's standing, and whether something is being measured.
    fn standing(&mut self) -> (SteadyClip, bool) {
        let info = self.ask("stabilize.status", json!({})).expect("answered");
        let mut info: SteadyInfo = serde_json::from_value(info).expect("a standing");
        assert_eq!(info.clips.len(), 1);
        let clip = info.clips.remove(0);
        assert_eq!(clip.clip_id, self.clip);
        (clip, info.measuring)
    }

    /// The preview's picture of frame `k`.
    fn shown(&mut self, k: usize) -> Vec<u8> {
        self.api
            .pixels(&self.path, k as f64 / 30.0, Some((WIDTH, HEIGHT)))
            .expect("drawn")
            .2
    }

    /// How much the preview's picture moves from frame to frame, over the
    /// middle half where no edge reaches.
    fn wobble(&mut self) -> f64 {
        let frames: Vec<Vec<u8>> = (18..24).map(|k| self.shown(k)).collect();
        let (w, h) = (WIDTH as usize, HEIGHT as usize);
        let (mut sum, mut count) = (0.0, 0.0);
        for pair in frames.windows(2) {
            for y in h / 4..3 * h / 4 {
                for x in w / 4..3 * w / 4 {
                    let at = (y * w + x) * 4;
                    sum += (f64::from(pair[0][at]) - f64::from(pair[1][at])).abs();
                    count += 1.0;
                }
            }
        }
        sum / count
    }
}

#[test]
fn a_shaky_clip_is_measured_on_request_and_the_preview_shows_it_steadied() {
    let mut desk = Desk::new();
    assert_eq!(
        desk.ask("stabilize.status", json!({})).expect("answered"),
        json!({ "measuring": false, "clips": [] })
    );
    let nothing = desk.start("stabilize.prepare", json!({}));
    assert!(matches!(
        desk.heard.end(&nothing),
        Event::StabilizeDone { .. }
    ));

    desk.steady(0.6, 1.4);
    let (clip, measuring) = desk.standing();
    assert!(!clip.measured && !clip.skipped && !measuring);
    assert_eq!(clip.zoom, None);
    // Drawn before it is measured, so the preview holds a plan that does
    // not know of the measurement.
    let shaky = desk.wobble();

    let job = desk.start("stabilize.prepare", json!({}));
    let ended = desk.heard.end(&job);
    assert!(
        matches!(&ended, Event::StabilizeDone { skipped, .. } if skipped.is_empty()),
        "{ended:?}"
    );
    let media = doc_media(&desk);
    let fractions: Vec<f32> = desk
        .heard
        .events
        .lock()
        .expect("events")
        .iter()
        .filter_map(|event| match event {
            Event::StabilizeProgress {
                job: of,
                media_id,
                fraction,
                ..
            } if *of == job => {
                assert_eq!(*media_id, media, "named by its id");
                Some(*fraction)
            }
            _ => None,
        })
        .collect();
    assert!(fractions.len() > 5, "{fractions:?}");
    assert!(fractions.is_sorted(), "{fractions:?}");
    let status = desk
        .ask("export.status", json!({ "job": job }))
        .expect("known");
    assert_eq!(status["state"], "done");

    // Nothing in the document changed, and the preview shows it steadied.
    let held = desk.wobble();
    assert!(held < shaky * 0.5, "as shot {shaky:.2}, steadied {held:.2}");
    let (clip, _) = desk.standing();
    let (zoom, needed) = (clip.zoom.expect("zoomed"), clip.needed.expect("known"));
    assert!(clip.measured && clip.shake.expect("known") > 0.0);
    assert!(zoom > 1.0 && zoom <= 1.4 && needed >= zoom);

    // A tighter limit holds it back, with nothing to measure again.
    desk.steady(0.6, 1.01);
    let (clip, _) = desk.standing();
    assert!(clip.measured);
    assert!((clip.zoom.expect("zoomed") - 1.01).abs() < 1e-9);
    assert!(clip.needed.expect("known") > 1.01);
}

/// The one media's id.
fn doc_media(desk: &Desk) -> String {
    let document = desk.api.open_session(&desk.path).expect("open").document();
    let (id, _) = document.media.iter().next().expect("one media");
    id.to_string()
}

#[test]
fn a_measurement_is_stopped_and_gone_on_with() {
    let mut desk = Desk::new();
    desk.steady(0.5, 1.2);
    let job = desk.caught();
    let refused = desk
        .ask("stabilize.prepare", json!({}))
        .expect_err("one at a time");
    assert_eq!(refused.code, ErrorCode::Busy);
    assert!(desk.standing().1, "says it is measuring");
    assert!(!desk.standing().0.skipped, "at work is not a death");

    desk.ask("stabilize.cancel", json!({ "job": job }))
        .expect("stopped");
    desk.let_go();
    match desk.heard.end(&job) {
        Event::StabilizeFailed { error, .. } => assert_eq!(error.code, ErrorCode::Cancelled),
        other => panic!("{other:?}"),
    }
    assert!(!desk.standing().0.measured);

    let again = desk.start("stabilize.prepare", json!({}));
    assert!(matches!(
        desk.heard.end(&again),
        Event::StabilizeDone { .. }
    ));
    assert!(desk.standing().0.measured);
}

#[test]
fn an_export_waits_for_the_measurement_and_stopping_it_leaves_that_alone() {
    let mut desk = Desk::new();
    desk.steady(0.5, 1.2);
    let measuring = desk.caught();
    let output = |desk: &Desk, name: &str| {
        let file = desk.scratch.path().join(name);
        json!({ "output": file.to_string_lossy(), "preset": "ultrafast" })
    };

    let spec = output(&desk, "stopped.mp4");
    let stopped = desk.start("export.run", spec);
    desk.ask("export.cancel", json!({ "job": stopped }))
        .expect("stopped");
    match desk.heard.end(&stopped) {
        Event::ExportFailed { error, .. } => assert_eq!(error.code, ErrorCode::Cancelled),
        other => panic!("{other:?}"),
    }
    assert!(desk.standing().1, "the measurement goes on");

    // The slot is let go a moment after the export says it ended.
    let spec = output(&desk, "steady.mp4");
    let begun = Instant::now();
    let export = loop {
        match desk.ask("export.run", spec.clone()) {
            Ok(started) => break started["job"].as_str().expect("a job").to_owned(),
            Err(error) if error.code == ErrorCode::Busy && begun.elapsed() < PATIENCE => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("{error}"),
        }
    };
    desk.let_go();
    assert!(matches!(
        desk.heard.end(&measuring),
        Event::StabilizeDone { .. }
    ));
    let ended = desk.heard.end(&export);
    assert!(matches!(ended, Event::ExportDone { .. }), "{ended:?}");
}

#[test]
fn footage_the_app_died_measuring_is_left_until_it_is_asked_for_anew() {
    let mut desk = Desk::new();
    desk.steady(0.5, 1.2);
    let (_, request) = {
        let session = desk.api.open_session(&desk.path).expect("open");
        Stabilizers::requests(&session.document(), Path::new(session.path())).remove(0)
    };
    // The mark a measurement leaves where the process died inside it.
    let dir = Stabilizers::dir(&request);
    std::fs::create_dir_all(&dir).expect("a folder");
    std::fs::write(dir.join("running"), "died").expect("a mark");

    assert!(desk.standing().0.skipped);
    let left = desk.start("stabilize.prepare", json!({}));
    match desk.heard.end(&left) {
        Event::StabilizeDone { skipped, .. } => assert_eq!(skipped, [doc_media(&desk)]),
        other => panic!("{other:?}"),
    }
    assert!(!desk.standing().0.measured);

    let retried = desk.start("stabilize.prepare", json!({ "retry": true }));
    assert!(matches!(
        desk.heard.end(&retried),
        Event::StabilizeDone { .. }
    ));
    let (clip, _) = desk.standing();
    assert!(clip.measured && !clip.skipped);
}
