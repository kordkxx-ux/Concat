// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! What each effect and transition costs a preview, and what is left of
//! that with its blur left out; see `concat_host::showing`. One line each:
//! the middle of `CONCAT_COST_FRAMES` frames (9) in milliseconds, whole and
//! without blur, and a hash of each picture, to compare two builds by.
//!
//! Ignored: a measurement. `cargo test -p concat-host --release --features
//! gpu --test preview_cost -- --ignored --nocapture`; `CONCAT_COST_ONLY`
//! names the packages by a part of their id, in place of every one that has
//! a blur, `CONCAT_COST_SIZE` the frame
//! (540x960).
//!
//! `copies_cost` says what a video's light copy saves: `CONCAT_COST_FOOTAGE`
//! is the video. How long its copy takes to write and how large it is, then
//! a frame at a jump, nearest and exact, and one after another as playback
//! reads them, from the video and from the copy.
#![cfg(feature = "gpu")]

use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::Instant;

use concat_effects::manifest::Kind;
use concat_effects::{AppliedFilter, Catalogue};
use concat_export::{ClipKind, ExportClip, TransitionSpec};
use concat_host::preview::{FrameSpec, Monitor};
use concat_host::showing::Showing;

fn env<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

#[test]
#[ignore = "a measurement, not a check"]
fn preview_cost() {
    let only: String = env("CONCAT_COST_ONLY", String::new());
    let size: String = env("CONCAT_COST_SIZE", "540x960".to_owned());
    let (width, height) = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .expect("a size like 540x960");
    let frames: usize = env("CONCAT_COST_FRAMES", 9);
    let still = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/card-still.jpg");
    let monitor = Monitor::new();
    let settings = concat_doc::model::Frame::hd();
    let picture = |start: f64| ExportClip {
        path: still.to_owned(),
        ..ExportClip::blank(ClipKind::Image, start, 2.0, 0)
    };
    let cost = |clips: &Arc<Vec<ExportClip>>| {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        let mut times: Vec<f64> = (0..=frames)
            .map(|index| {
                let begun = Instant::now();
                let pixels = monitor
                    .frame(
                        Arc::clone(clips),
                        &settings,
                        FrameSpec {
                            // Round the cut at two seconds, moving.
                            time: 1.9 + index as f64 / 30.0,
                            width,
                            height,
                            moving: true,
                            proxy: false,
                            color_space: Default::default(),
                            canvas: [0, 0, 0, 255],
                            nearest: false,
                        },
                    )
                    .expect("a frame");
                let took = begun.elapsed().as_secs_f64() * 1000.0;
                pixels.hash(&mut hasher);
                took
            })
            // The first compiles the shader.
            .skip(1)
            .collect();
        times.sort_by(f64::total_cmp);
        (times[times.len() / 2], hasher.finish())
    };
    let bare = cost(&Arc::new(vec![picture(0.0), picture(2.0)]));
    eprintln!("{:<32}{:>8.1} ms", "no effect", bare.0);
    for package in Catalogue::builtin().packages() {
        let id = package.id();
        if !id.contains(&only) {
            continue;
        }
        let mut clips = vec![picture(0.0), picture(2.0)];
        match package.manifest.effect.kind {
            Kind::Effect => {
                for clip in &mut clips {
                    clip.effects.push(AppliedFilter::new(id));
                }
            }
            Kind::Transition => clips.push(ExportClip {
                transition: Some(TransitionSpec {
                    kind: id.to_owned(),
                    duration: 1.0,
                    params: Default::default(),
                }),
                ..ExportClip::blank(ClipKind::Transition, 1.5, 1.0, 0)
            }),
            _ => continue,
        }
        let clips = Arc::new(clips);
        let unblurred = Showing::NoBlur.of(&clips);
        if only.is_empty() && unblurred == clips {
            continue;
        }
        let (whole, whole_hash) = cost(&clips);
        let (less, less_hash) = cost(&unblurred);
        eprintln!("{id:<32}{whole:>8.1} ms{less:>8.1} ms  {whole_hash:016x} {less_hash:016x}");
    }
}

#[test]
#[ignore = "a measurement, not a check"]
fn copies_cost() {
    use concat_core::time::Rational;
    use concat_host::proxy;
    use concat_media::{FrameRequest, ReaderPool};
    let Ok(footage) = std::env::var("CONCAT_COST_FOOTAGE") else {
        return;
    };
    let info = concat_media::probe(&footage).expect("probes");
    let video = info.require_video().expect("a picture");
    let length = info.duration.expect("a length").as_f64();
    let size = proxy::size_for(video.width, video.height);
    let dir = tempfile::tempdir().expect("a folder");
    let copy = dir.path().join("copy.mp4");
    let recipe = proxy::Recipe {
        chip: false,
        hdr: false,
        crf: env("CONCAT_COST_CRF", 25),
    };
    let begun = Instant::now();
    proxy::write(&footage, &copy, size, None, &recipe, &mut |_| true).expect("writes");
    let bytes = std::fs::metadata(&copy).expect("a copy").len() as f64;
    eprintln!(
        "{}x{} of {length:.1} s: a {}x{} copy in {:.1} s, {:.0} MB a minute, {:.3} bytes a pixel",
        video.width,
        video.height,
        size.0,
        size.1,
        begun.elapsed().as_secs_f64(),
        bytes / length * 60.0 / 1e6,
        bytes / (f64::from(size.0) * f64::from(size.1) * length * video.cadence.fps().as_f64())
    );
    for from_copy in [false, true] {
        let request = |seconds: f64| {
            FrameRequest::new(
                &footage,
                Rational::approximate(seconds).expect("a time"),
                size.0,
                size.1,
            )
            .from_proxy(from_copy)
        };
        let pool = ReaderPool::new(256 << 20, 4);
        pool.adopt_proxy(std::path::Path::new(&footage), copy.clone());
        let middle = |times: Vec<f64>| {
            let mut times = times;
            times.sort_by(f64::total_cmp);
            (times[times.len() / 2], times[times.len() - 1])
        };
        let timed = |work: &dyn Fn()| {
            let begun = Instant::now();
            work();
            begun.elapsed().as_secs_f64() * 1000.0
        };
        let place = |index: usize| ((index * 7 + 3) % 17) as f64 / 17.0 * (length - 0.5);
        let nearest = middle(
            (0..17)
                .map(|index| {
                    timed(&|| {
                        pool.frame_nearest(&request(place(index))).expect("reads");
                    })
                })
                .collect(),
        );
        let exact = middle(
            (0..17)
                .map(|index| {
                    timed(&|| {
                        pool.frame(&request(place(index) + 0.21)).expect("reads");
                    })
                })
                .collect(),
        );
        let running = middle(
            (0..60)
                .map(|index| {
                    timed(&|| {
                        pool.frame(&request(1.0 + f64::from(index) / 30.0))
                            .expect("reads");
                    })
                })
                .collect(),
        );
        eprintln!(
            "from the {}: a jump, nearest {:.1} ms ({:.0} at worst), exact {:.1} ({:.0}); \
             playing {:.1} ({:.0})",
            if from_copy { "copy" } else { "video" },
            nearest.0,
            nearest.1,
            exact.0,
            exact.1,
            running.0,
            running.1
        );
    }
}
