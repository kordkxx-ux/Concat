// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! What else an export writes than the whole timeline as a video: a stretch
//! of it, a GIF, the one frame as a PNG, and H.264 where the codec asked for
//! will not open.

use super::consolidate::{counting, number_of};
use super::*;

/// The counting clip at one second on a lane, and the clock's sound under
/// it from the start.
fn timeline(scratch: &Scratch, name: &str) -> Studio {
    let count = scratch.path().join("count.mp4");
    counting(&count);
    let clock = scratch.path().join("clock.wav");
    clock_wav(&clock, 3);
    let mut studio = Studio::new(scratch.path(), name, video(WIDTH, HEIGHT, 30, 1));
    let count = studio.import(&count);
    let clock = studio.import(&clock);
    let lanes = studio.lanes();
    studio.made(Command::AddClip {
        media: count,
        lane: lanes[0],
        start: at(1.0),
        ripple: false,
    });
    let lane = *studio.lanes().last().expect("a lane");
    studio.made(Command::AddClip {
        media: clock,
        lane,
        start: at(0.0),
        ripple: false,
    });
    studio
}

fn spec(studio: &Studio, file: &str) -> (ExportSpec, PathBuf) {
    let output = studio.exports.join(file);
    let spec = ExportSpec {
        output: output.to_string_lossy().into_owned(),
        crf: 8,
        preset: "fast".into(),
        ..Default::default()
    };
    (spec, output)
}

/// Renders `spec`; every stage it reported, in order, once each.
fn stages(studio: &Studio, spec: &ExportSpec, part_frames: Option<i64>) -> Vec<&'static str> {
    let mut request = export::request(&studio.session, spec, Vec::new());
    if let Some(resume) = request.resume.as_mut() {
        resume.part_frames = part_frames;
    }
    let mut seen = Vec::new();
    export::run(&request, &AtomicBool::new(false), |progress| {
        assert!(
            (0..=progress.total).contains(&progress.frame),
            "{} of {} while {}",
            progress.frame,
            progress.total,
            progress.stage
        );
        if !seen.contains(&progress.stage) {
            seen.push(progress.stage);
        }
    })
    .expect("exports");
    seen
}

fn numbers(file: &Exported) -> Vec<Option<u32>> {
    file.frames.iter().map(number_of).collect()
}

/// A stretch holds the frames and the sound the whole export has there,
/// whether it is written in one go or in parts.
#[test]
fn a_stretch_is_the_whole_export_between_two_times() {
    let scratch = Scratch::new("span");
    let studio = timeline(&scratch, "Span");
    let mut expected: Vec<Option<u32>> = vec![None; 15];
    expected.extend((0..30).map(Some));
    for (label, part_frames) in [("one go", None), ("parts", Some(10))] {
        let (mut spec, output) = spec(&studio, &format!("{label}.mp4"));
        spec.span = Some((0.5, 2.0));
        stages(&studio, &spec, part_frames);
        let file = Exported::read(label, &output, (30, 1));
        file.expect_length(1.5);
        file.expect_sound(1.5);
        assert_eq!(
            numbers(&file),
            expected,
            "{label}: the frames from 0.5 to 2"
        );
        // The clock ticks from one second to two: half a second in.
        let audio = file.audio.as_ref().expect("sound");
        let loud = |from: f64, to: f64| {
            let place = |s: f64| (s * f64::from(RATE)) as usize * 2;
            let part = &audio[place(from)..place(to).min(audio.len())];
            (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).sqrt()
        };
        assert!(loud(0.05, 0.4) < 0.02, "{label}: {}", loud(0.05, 0.4));
        assert!(loud(0.6, 1.4) > 0.2, "{label}: {}", loud(0.6, 1.4));
    }

    let (mut spec, _) = spec(&studio, "nothing.mp4");
    spec.span = Some((50.0, 60.0));
    let request = export::request(&studio.session, &spec, Vec::new());
    let refused = export::run(&request, &AtomicBool::new(false), |_| {});
    assert!(refused.is_err(), "nothing is past the end");
}

#[test]
fn a_gif_shows_the_stretch_without_its_sound() {
    let scratch = Scratch::new("gif");
    let studio = timeline(&scratch, "Gif");
    let (mut spec, output) = spec(&studio, "count.gif");
    spec.codec = VideoCodec::Gif;
    spec.span = Some((1.0, 2.0));
    stages(&studio, &spec, None);
    let bytes = std::fs::read(&output).expect("the file");
    assert!(bytes.starts_with(b"GIF89a"));
    let file = Exported::read("gif", &output, (30, 1));
    let mut shown = numbers(&file);
    shown.dedup();
    assert_eq!(
        shown,
        (0..30).map(Some).collect::<Vec<_>>(),
        "every frame, in order"
    );
    file.expect_no_sound();

    // Named for a video it would be a file nothing opens.
    let (mut wrong, _) = self::spec(&studio, "count.mp4");
    wrong.codec = VideoCodec::Gif;
    let request = export::request(&studio.session, &wrong, Vec::new());
    assert!(export::run(&request, &AtomicBool::new(false), |_| {}).is_err());
}

#[test]
fn a_png_is_the_one_frame_asked_for() {
    let scratch = Scratch::new("png");
    let studio = timeline(&scratch, "Png");
    // At 1.5 s the count is at 15; asked for at the very end, the last frame.
    for (from, number) in [(1.5, Some(15)), (99.0, None)] {
        let (mut spec, output) = spec(&studio, "frame.png");
        spec.codec = VideoCodec::Png;
        spec.span = Some((from, from));
        stages(&studio, &spec, None);
        let bytes = std::fs::read(&output).expect("the file");
        assert!(bytes.starts_with(b"\x89PNG"));
        let mut decoder = Decoder::open(&output, &DecodeOptions::default()).expect("opens");
        let frame = decoder.next_frame().expect("decodes").expect("a frame");
        assert_eq!((frame.width(), frame.height()), (WIDTH, HEIGHT));
        assert_eq!(number_of(&frame), number, "the frame at {from}");
    }
}

/// MPEG-4 counts time in at most 65535 steps a second, so its encoder does
/// not open at 120000/1001: what a phone's chip does with a size it lacks.
#[test]
fn a_codec_that_does_not_open_falls_back_to_h264_when_asked_to() {
    let scratch = Scratch::new("fallback");
    let studio = timeline(&scratch, "Fallback");
    let (mut spec, output) = spec(&studio, "fallback.mp4");
    spec.codec = VideoCodec::Mpeg4;
    spec.span = Some((1.0, 1.2));
    let request = |spec: &ExportSpec| {
        let mut request = export::request(&studio.session, spec, Vec::new());
        (request.rate_num, request.rate_den) = (120_000, 1001);
        request
    };
    let refused = export::run(&request(&spec), &AtomicBool::new(false), |_| {});
    assert!(refused.is_err(), "not without being asked to: {refused:?}");
    assert!(!output.exists());

    spec.fallback = true;
    let mut said = false;
    export::run(&request(&spec), &AtomicBool::new(false), |progress| {
        said |= progress.stage == export::RENDERING_IN_H264;
    })
    .expect("H.264 in its place");
    assert!(said, "the caller is told");
    let info = concat_media::probe(&output).expect("probes");
    assert_eq!(
        info.video.expect("a picture").codec,
        "h264",
        "the file is H.264"
    );
}
