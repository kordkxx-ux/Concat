// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Smooth slow motion: the span a clip shows of its file written once
//! more with the frames between its frames, so that slowed down it moves
//! instead of stepping.
//!
//! The copy runs as long as the span and at the same pace, only with more
//! frames a second; a clip's speed and curve are left as they are. It is
//! put in the project's cache and the clip shows it as its enhanced copy,
//! so the original is one switch away. One runs at a time, as reverses do.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use concat_core::{Frame, FrameRate, Halt, Rational};
use concat_media::audio::{AudioClip, mix_to_file, mux};
use concat_media::{
    DecodeOptions, Decoder, EncodeOptions, Encoder, FrameSink, FrameSource, RateMode, VideoCodec,
};

use crate::flow::{Between, Small};
use crate::jobs::SingleFlight;

/// The most frames a second a copy has: a phone still plays it.
const MOST_RATE: f64 = 125.0;
/// The longest side of a copy.
const MOST_SIDE: u32 = 1920;
/// The longest span one job writes, in seconds.
pub const LONGEST: f64 = 60.0;

/// What one job covers.
#[derive(Clone, Debug)]
pub struct SmoothRequest {
    /// The media file to read.
    pub media_path: String,
    /// Seconds into the file where the span begins.
    pub start: f64,
    /// Seconds of the file the span covers.
    pub duration: f64,
    /// Where the copy goes; see [`target_for`].
    pub target: PathBuf,
}

/// The service: its one-job slot.
pub struct Smoothers {
    gate: Arc<SingleFlight>,
}

/// Where the copy of `media`'s span lives under `project`, named as a
/// reversed copy is.
pub fn target_for(project: &Path, media: &str, start: f64, duration: f64) -> Option<PathBuf> {
    let meta = std::fs::metadata(media).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    media.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    if let Ok(modified) = meta.modified()
        && let Ok(since) = modified.duration_since(std::time::UNIX_EPOCH)
    {
        since.as_secs().hash(&mut hasher);
    }
    Some(project.join("cache").join(format!(
        "smooth-{:016x}-{}-{}.mp4",
        hasher.finish(),
        (start * 1000.0).round() as u64,
        (duration * 1000.0).round() as u64
    )))
}

/// How many frames are made of each, for a file of `rate` a second.
pub fn times(rate: f64) -> u32 {
    [4_u32, 3, 2]
        .into_iter()
        .find(|times| rate * f64::from(*times) <= MOST_RATE)
        .unwrap_or(1)
}

impl Default for Smoothers {
    fn default() -> Self {
        Self::new()
    }
}

impl Smoothers {
    /// A service with its slot free.
    pub fn new() -> Smoothers {
        Smoothers {
            gate: Arc::new(SingleFlight::new()),
        }
    }

    /// Whether a job is running.
    pub fn is_busy(&self) -> bool {
        self.gate.is_busy()
    }

    /// Asks the running job to stop after the frame in hand.
    pub fn cancel(&self) {
        self.gate.cancel();
    }

    /// Writes the copy `request` asks for, or finds it already written.
    /// Blocks until done; `progress` is called with a fraction as it goes.
    pub fn smooth(
        &self,
        request: &SmoothRequest,
        progress: &mut dyn FnMut(f32),
    ) -> Result<PathBuf, Halt> {
        if request.target.is_file() {
            return Ok(request.target.clone());
        }
        if !request.start.is_finite() || !request.duration.is_finite() || request.duration <= 0.0 {
            return Err("nothing to smooth".into());
        }
        if request.duration > LONGEST {
            return Err(format!("the clip shows more than {LONGEST:.0} seconds").into());
        }
        let job = self.gate.begin("smooth motion")?;
        if let Some(folder) = request.target.parent() {
            std::fs::create_dir_all(folder)
                .map_err(|error| format!("{}: {error}", folder.display()))?;
        }
        progress(0.0);
        let partial = request.target.with_extension("part.mp4");
        let written = write(request, &partial, &job, progress);
        if let Err(halt) = written {
            let _ = std::fs::remove_file(&partial);
            return Err(halt);
        }
        with_sound(request, &partial)?;
        Ok(request.target.clone())
    }
}

fn write(
    request: &SmoothRequest,
    partial: &Path,
    job: &crate::jobs::Job,
    progress: &mut dyn FnMut(f32),
) -> Result<(), Halt> {
    let told = |error: concat_media::Error| error.to_string();
    let info = concat_media::probe(&request.media_path).map_err(told)?;
    let video = info
        .video
        .as_ref()
        .ok_or_else(|| "no video stream".to_owned())?;
    let rate = video.frame_rate;
    let fps = rate.fps().as_f64();
    let times = times(fps);
    if times < 2 {
        return Err("the video already has as many frames as a copy would".into());
    }
    // No larger than 1080p: four times the frames of a 4K file is more
    // than a phone reads back.
    let shrink = f64::from(video.width.max(video.height)) / f64::from(MOST_SIDE);
    let side = |size: u32| ((f64::from(size) / shrink.max(1.0)).round() as u32) & !1;
    let (width, height) = (side(video.width), side(video.height));
    if width == 0 || height == 0 {
        return Err("the picture is too small".into());
    }
    let start = Rational::approximate(request.start).unwrap_or(Rational::ZERO);
    let mut options = DecodeOptions::default()
        .in_software()
        .threaded(2)
        .starting_at(start);
    if shrink > 1.0 {
        options = options.scaled_to(width, height);
    }
    let mut decoder = Decoder::open(&request.media_path, &options).map_err(told)?;
    // An encoder that will not take so many frames a second is asked for
    // twice what there were.
    let at = |times: u32| FrameRate::new(rate.fps() * Rational::from_int(i64::from(times)));
    let open = |more| Encoder::create(partial, width, height, more, &copy_options());
    let mut more = at(times);
    let mut encoder = match open(more) {
        Ok(encoder) => encoder,
        Err(_) if times > 2 => {
            more = at(2);
            open(more).map_err(told)?
        }
        Err(error) => return Err(told(error).into()),
    };
    let whole = (request.duration * more.fps().as_f64()).ceil().max(1.0) as u64;
    let when = |frame: u64| request.start + frame as f64 / more.fps().as_f64();
    let mut before: Option<(Frame, Small, f64)> = None;
    let (mut read, mut written) = (0_u64, 0_u64);
    // By each frame's own time, not by count: a phone's camera does not
    // keep an even one.
    while written < whole {
        if job.cancelled() {
            return Err(Halt::Cancelled);
        }
        let Some(frame) = decoder.next_frame().map_err(told)? else {
            break;
        };
        let at = decoder
            .position()
            .map_or(request.start + read as f64 / fps, |at| at.as_f64());
        read += 1;
        let frame = crate::enhance::crop(&frame, width, height);
        let small = Small::of(&frame);
        if let Some((held, held_small, held_at)) = &before {
            let gap = (at - held_at).max(1e-6);
            let mut between: Option<Between> = None;
            while written < whole && when(written) < at - 1e-6 {
                let t = ((when(written) - held_at) / gap).clamp(0.0, 1.0) as f32;
                if t < 0.02 {
                    encoder.write_frame(held).map_err(told)?;
                } else if t > 0.98 {
                    encoder.write_frame(&frame).map_err(told)?;
                } else {
                    let drawn = between
                        .get_or_insert_with(|| Between::of(held_small, &small))
                        .draw(held, &frame, t)
                        .ok_or_else(|| "a frame could not be drawn".to_owned())?;
                    encoder.write_frame(&drawn).map_err(told)?;
                }
                written += 1;
            }
        }
        before = Some((frame, small, at));
        progress((written as f64 / whole as f64).min(0.98) as f32);
    }
    let Some((last, _, _)) = before else {
        return Err("the span holds no frames".into());
    };
    while written < whole {
        encoder.write_frame(&last).map_err(told)?;
        written += 1;
    }
    encoder.finish().map_err(told)?;
    Ok(())
}

/// The span's own sound beside the picture, when the file has any.
fn with_sound(request: &SmoothRequest, partial: &Path) -> Result<(), String> {
    let place = |from: &Path| {
        std::fs::rename(from, &request.target)
            .map_err(|error| format!("{}: {error}", request.target.display()))
    };
    let heard = concat_media::probe(&request.media_path).is_ok_and(|info| info.audio.is_some());
    if !heard {
        return place(partial);
    }
    let sound = request.target.with_extension("part.m4a");
    let whole = request.target.with_extension("muxed.part.mp4");
    let clip = AudioClip {
        path: PathBuf::from(&request.media_path),
        stream: None,
        start: 0.0,
        duration: request.duration,
        source_start: request.start,
        speed: 1.0,
        tempo: Vec::new(),
        preserve_pitch: true,
        volume: 1.0,
        volume_curve: concat_core::animate::Track::new(Vec::new()),
        fade_in: 0.0,
        fade_out: 0.0,
        filter_chain: String::new(),
    };
    let muxed = mix_to_file(&[clip], request.duration, &sound)
        .and_then(|()| mux(partial, &sound, &whole))
        .map_err(|error| error.to_string());
    let _ = std::fs::remove_file(partial);
    let _ = std::fs::remove_file(&sound);
    if let Err(error) = muxed {
        let _ = std::fs::remove_file(&whole);
        return Err(error);
    }
    place(&whole)
}

/// As a reversed copy is written: nothing is lost through it, on the
/// machine's own encoder.
fn copy_options() -> EncodeOptions {
    EncodeOptions {
        codec: VideoCodec::H264,
        preset: "medium".to_owned(),
        crf: concat_media::KEEP_CRF,
        rate_mode: RateMode::Vbr,
        bitrate_kbps: 0,
        ten_bit: false,
        color_range: concat_media::ColorRange::Limited,
        hardware: true,
        threads: 2,
        software_only: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_added_up_to_what_a_phone_plays() {
        assert_eq!(times(23.976), 4);
        assert_eq!(times(30.0), 4);
        assert_eq!(times(50.0), 2);
        assert_eq!(times(59.94), 2);
        assert_eq!(times(120.0), 1);
    }

    /// Writes the copy of a real file: `SMOOTH_IN`, `SMOOTH_FROM`,
    /// `SMOOTH_FOR` and `SMOOTH_OUT` say which.
    #[test]
    #[ignore = "wants a file of one's own"]
    fn a_real_file() {
        let of = |name: &str| std::env::var(name).unwrap_or_default();
        let request = SmoothRequest {
            media_path: of("SMOOTH_IN"),
            start: of("SMOOTH_FROM").parse().unwrap_or(0.0),
            duration: of("SMOOTH_FOR").parse().unwrap_or(1.0),
            target: PathBuf::from(of("SMOOTH_OUT")),
        };
        let started = std::time::Instant::now();
        Smoothers::new()
            .smooth(&request, &mut |_| {})
            .expect("written");
        println!("{:.1} s", started.elapsed().as_secs_f64());
    }
}
