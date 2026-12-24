// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! What an export will be before it runs, and whose turn it is.
//!
//! [`plan`] is the one place an [`ExportSpec`] becomes a size, a rate, a
//! codec and a bitrate: [`crate::Request::ExportPlan`] says what it decided
//! and [`crate::Request::ExportRun`] renders exactly that, so a sheet cannot
//! promise one file and write another. [`Queue`] is the exports waiting for
//! the one slot there is.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use concat_core::Halt;
use concat_core::time::FrameRate;
use concat_doc::model as dm;
use concat_host::export::{self, Exporter, VideoCodec};
use concat_host::jobs::sched::Ticket;

use crate::job::Book;
use crate::message::{
    ApiError, CodecInfo, CodecsInfo, ExportNote, ExportPlan, ExportSpec, NoteCode, TargetInfo,
};
use crate::{DEFAULT_CRF, DEFAULT_PRESET, ExportJob, MAX_CRF, checked_rate, checked_size};

/// The sound's bitrate in every export, in kbps.
const AUDIO_KBPS: u32 = 192;
/// The bitrates a caller may ask for, in kbps.
const BITRATES: std::ops::RangeInclusive<u32> = 100..=200_000;
/// A GIF's short side and rate when nobody says: what a chat shows, at a
/// size that can still be sent.
const GIF_SIDE: u32 = 480;
const GIF_RATE: i64 = 15;

const MB: u64 = 1_000_000;

/// A place an export can be made for, and what it takes.
///
/// Checked in December 2026 against TikTok's Content Posting API media
/// requirements, YouTube's help pages on upload settings and three-minute
/// Shorts, and Meta's Reel specifications as third parties quote them, since
/// Meta's own page could not be read. The apps' own upload buttons may take
/// more than an API does; what is over a limit is a note, never a refusal.
struct Target {
    id: &'static str,
    name: &'static str,
    /// Seconds a video may run.
    seconds: (f64, f64),
    /// Seconds past which it is taken but not shown to people who do not
    /// follow the author, or not open to every account.
    reach: f64,
    /// The largest file.
    bytes: Option<u64>,
    /// Square is taken as well as upright.
    square: bool,
}

const TARGETS: [Target; 3] = [
    // https://developers.tiktok.com/doc/content-posting-api-media-requirements
    // 4 GB, ten minutes; every account may post three.
    Target {
        id: "tiktok",
        name: "TikTok",
        seconds: (0.0, 600.0),
        reach: 180.0,
        bytes: Some(4_000 * MB),
        square: false,
    },
    // "IG User Media", Reel specifications: 3 s to 15 minutes, 300 MB, 25
    // Mb/s at most, 23-60 fps. Instagram recommends reels up to three
    // minutes to people who do not follow their author (January 2025).
    Target {
        id: "reels",
        name: "Instagram Reels",
        seconds: (3.0, 900.0),
        reach: 180.0,
        bytes: Some(300 * MB),
        square: false,
    },
    // https://support.google.com/youtube/answer/15424877: square or upright,
    // three minutes; longer or wider is an ordinary video.
    Target {
        id: "shorts",
        name: "YouTube Shorts",
        seconds: (0.0, 180.0),
        reach: 180.0,
        bytes: None,
        square: true,
    },
];

/// The short side every target is written at: all three show 1080x1920.
const TARGET_SIDE: u32 = 1080;
/// The rates all three take.
const TARGET_RATES: (f64, f64) = (23.0, 60.0);

/// The average bitrate of a target's H.264 file, in kbps, at 1080x1920. All
/// three encode again whatever they are sent, so the file is above YouTube's
/// recommended 8 and 12 Mb/s; and below Instagram's ceiling of 25 even in a
/// busy passage, which may run half again over the average.
fn target_kbps(codec: VideoCodec, width: u32, height: u32, fps: f64) -> u32 {
    let at_1080 = if fps > 30.5 { 16_000.0 } else { 12_000.0 };
    let pixels = f64::from(width) * f64::from(height) / (1080.0 * 1920.0);
    let factor = f64::from(codec.size_factor().min(1.0));
    ((at_1080 * pixels * factor).round() as u32).clamp(1_000, 16_000)
}

/// [`crate::Request::ExportTargets`].
pub(crate) fn targets() -> Vec<TargetInfo> {
    TARGETS
        .iter()
        .map(|target| TargetInfo {
            id: target.id.to_owned(),
            name: target.name.to_owned(),
            width: TARGET_SIDE,
            height: TARGET_SIDE * 16 / 9,
            min_seconds: target.seconds.0,
            max_seconds: target.seconds.1,
            reach_seconds: target.reach,
            max_bytes: target.bytes,
        })
        .collect()
}

/// The timeline's shape with its short side at `short`, both sides even.
fn sized(width: u32, height: u32, short: u32) -> (u32, u32) {
    let scale = f64::from(short) / f64::from(width.min(height).max(1));
    let even = |side: u32| ((f64::from(side) * scale / 2.0).round() as u32 * 2).max(2);
    (even(width), even(height))
}

/// What an export comes to: what the renderer is handed, and what a caller
/// is told of it.
pub(crate) struct Planned {
    pub(crate) host: export::ExportSpec,
    pub(crate) said: ExportPlan,
}

/// `spec` settled for a timeline of `frame`, `length` seconds long: every
/// field the caller left out decided, and every one that cannot be had
/// refused.
pub(crate) fn plan(spec: &ExportSpec, frame: &dm::Frame, length: f64) -> Result<Planned, ApiError> {
    let mut notes = Vec::new();
    let mut note = |code: NoteCode, message: String| notes.push(ExportNote { code, message });

    let target = match spec.target.as_deref() {
        None => None,
        Some(id) => Some(
            TARGETS
                .iter()
                .find(|target| target.id == id)
                .ok_or_else(|| {
                    ApiError::invalid(format!("unknown target {id:?}: tiktok, reels or shorts"))
                })?,
        ),
    };
    if let Some(crf) = spec.crf
        && crf > MAX_CRF
    {
        return Err(ApiError::invalid(format!("crf {crf} is over {MAX_CRF}")));
    }

    // The codec. A timeline is HDR where it is one, nobody asked otherwise,
    // and this machine writes ten bits: a phone does not, and its file is
    // tone-mapped rather than failing.
    let named = match spec.codec.as_deref() {
        None => None,
        Some(name) => Some(VideoCodec::parse(name).ok_or_else(|| {
            ApiError::invalid(format!(
                "unknown codec {name:?}: h264, hevc, av1, prores-4444, vp9-alpha, gif or png"
            ))
        })?),
    };
    let picture = named.is_some_and(VideoCodec::is_picture);
    if picture && (target.is_some() || spec.bitrate_kbps.is_some()) {
        return Err(ApiError::invalid(
            "a GIF or a PNG has no bitrate, and is no video for a target",
        ));
    }
    if target.is_some() && frame.color != dm::ColorSpace::Sdr {
        note(
            NoteCode::ToneMapped,
            "the file is standard range, which every app shows alike".to_owned(),
        );
    }
    let deep = named.unwrap_or(VideoCodec::Hevc);
    let mut hdr = frame.color != dm::ColorSpace::Sdr
        && !picture
        && target.is_none()
        && spec.hdr.unwrap_or(true);
    if hdr && spec.hdr.is_none() && deep != VideoCodec::H264 && !deep.ten_bit_available() {
        hdr = false;
        note(
            NoteCode::ToneMapped,
            "HDR cannot be written here: the file is standard range".to_owned(),
        );
    }
    let mut codec = named.unwrap_or(if hdr {
        VideoCodec::Hevc
    } else {
        VideoCodec::H264
    });
    if hdr && codec == VideoCodec::H264 {
        return Err(ApiError::invalid(
            "H.264 does not carry HDR: hevc or av1, or hdr false for SDR".to_owned(),
        ));
    }
    let color_range = match spec.color_range.as_deref() {
        None => export::ColorRange::Limited,
        Some(name) => export::ColorRange::parse(name).ok_or_else(|| {
            ApiError::invalid(format!("unknown colour range {name:?}: limited or full"))
        })?,
    };

    // The size.
    let (own_width, own_height) = (frame.width.get(), frame.height.get());
    let (width, height) = if target.is_some() {
        sized(own_width, own_height, TARGET_SIDE)
    } else if codec == VideoCodec::Gif && own_width.min(own_height) > GIF_SIDE {
        sized(own_width, own_height, GIF_SIDE)
    } else {
        (own_width, own_height)
    };
    let (width, height) = checked_size(spec.width.unwrap_or(width), spec.height.unwrap_or(height))?;

    // The rate.
    let own = (i64::from(frame.rate.num()), i64::from(frame.rate.den()));
    let own_fps = own.0 as f64 / own.1.max(1) as f64;
    let settled = if target.is_some() && own_fps > TARGET_RATES.1 + 0.01 {
        (60, 1)
    } else if target.is_some() && own_fps < TARGET_RATES.0 {
        (30, 1)
    } else if codec == VideoCodec::Gif && own_fps > GIF_RATE as f64 {
        (GIF_RATE, 1)
    } else {
        own
    };
    let (rate_num, rate_den) = match (spec.rate_num, spec.rate_den) {
        (None, None) => settled,
        (num, den) => (num.unwrap_or(own.0), den.unwrap_or(own.1)),
    };
    checked_rate(rate_num, rate_den)?;
    let rate = FrameRate::checked(rate_num, rate_den)
        .ok_or_else(|| ApiError::invalid(format!("{rate_num}/{rate_den} is no frame rate")))?;
    let fps = rate_num as f64 / rate_den as f64;
    if codec == VideoCodec::Gif && fps > concat_media::pictures::GIF_MAX_RATE {
        return Err(ApiError::invalid(format!(
            "a GIF plays at {} frames a second at most",
            concat_media::pictures::GIF_MAX_RATE
        )));
    }

    // The stretch.
    let from = spec.from.unwrap_or(0.0);
    let to = spec.to.unwrap_or(length).min(length);
    if !from.is_finite() || !to.is_finite() || from < 0.0 {
        return Err(ApiError::invalid(
            "`from` and `to` are seconds on the timeline",
        ));
    }
    let first = (from * fps).round();
    let frames = if codec == VideoCodec::Png {
        1
    } else {
        ((to * fps).round() - first) as i64
    };
    if frames < 1 {
        return Err(ApiError::invalid(format!(
            "there is nothing from {from} to {to} s: the timeline is {length:.2} s long"
        )));
    }
    let span = (codec == VideoCodec::Png || spec.from.is_some() || spec.to.is_some())
        .then_some((from, to));
    let duration = if codec == VideoCodec::Png {
        0.0
    } else {
        frames as f64 / fps
    };

    // What this machine is already known not to write. What is not known
    // yet is found out by the export itself.
    let fallback = spec.fallback.unwrap_or(false) && !hdr && !codec.keeps_alpha() && !picture;
    if fallback
        && codec != VideoCodec::H264
        && codec.encodable_at_known(width, height, rate) == Some(false)
    {
        note(
            NoteCode::CodecFallback,
            format!(
                "{} cannot be written here at {width}×{height}: the file is H.264",
                codec.label()
            ),
        );
        codec = VideoCodec::H264;
    }

    // The bitrate, and what the file comes to.
    if let Some(kbps) = spec.bitrate_kbps {
        if !BITRATES.contains(&kbps) {
            return Err(ApiError::invalid(format!(
                "{kbps} kbps is outside {} to {}",
                BITRATES.start(),
                BITRATES.end()
            )));
        }
        if spec.crf.is_some() {
            return Err(ApiError::invalid(
                "`crf` asks for a quality and `bitrateKbps` for a size: one of them",
            ));
        }
        if !codec.rate_controlled() {
            return Err(ApiError::invalid(format!(
                "{} is not steered by a bitrate",
                codec.label()
            )));
        }
    }
    let average = match (spec.bitrate_kbps, target) {
        (Some(kbps), _) => Some(kbps),
        (None, Some(_)) if spec.crf.is_none() => Some(target_kbps(codec, width, height, fps)),
        _ => None,
    };
    let crf = spec.crf.unwrap_or(DEFAULT_CRF);
    let video_kbps = match codec {
        VideoCodec::Gif | VideoCodec::Png => None,
        _ => Some(
            average
                .unwrap_or_else(|| concat_media::encode::kbps_for(codec, crf, width, height, fps)),
        ),
    };
    let bytes = match codec {
        VideoCodec::Png => None,
        // About two pixels to the byte on moving footage: a detailed
        // photograph sliding whole came to 1.7, and what stands still
        // costs next to nothing.
        VideoCodec::Gif => {
            Some(u64::from(width) * u64::from(height) * u64::try_from(frames).unwrap_or(0) / 2)
        }
        _ => {
            let kbps = f64::from(video_kbps.unwrap_or(0) + AUDIO_KBPS);
            Some((kbps * 1000.0 * duration / 8.0).round() as u64)
        }
    };

    if let Some(target) = target {
        if duration > target.seconds.1 + 0.05 {
            note(
                NoteCode::TooLong,
                format!("{} takes {} s at most", target.name, target.seconds.1),
            );
        } else if duration > target.reach + 0.05 {
            note(
                NoteCode::LongForReach,
                format!(
                    "over {} s, {} may not take it from every account or show it widely",
                    target.reach, target.name
                ),
            );
        }
        if duration < target.seconds.0 {
            note(
                NoteCode::TooShort,
                format!("{} takes {} s at least", target.name, target.seconds.0),
            );
        }
        if let (Some(bytes), Some(most)) = (bytes, target.bytes)
            && bytes > most
        {
            note(
                NoteCode::TooLarge,
                format!("{} takes {} MB at most", target.name, most / MB),
            );
        }
        let aspect = f64::from(width) / f64::from(height);
        let fits = if target.square {
            aspect <= 1.001
        } else {
            (aspect - 9.0 / 16.0).abs() < 0.01
        };
        if !fits {
            note(
                NoteCode::Shape,
                format!(
                    "{} shows {} video: this one is {width}×{height}",
                    target.name,
                    if target.square {
                        "square or upright"
                    } else {
                        "9:16"
                    }
                ),
            );
        }
    }

    Ok(Planned {
        said: ExportPlan {
            width,
            height,
            rate_num,
            rate_den,
            codec: codec.name().to_owned(),
            container: codec.container().to_owned(),
            video_kbps,
            frames,
            duration,
            bytes,
            hdr,
            notes,
        },
        host: export::ExportSpec {
            output: spec.output.clone(),
            crf,
            preset: spec
                .preset
                .clone()
                .unwrap_or_else(|| DEFAULT_PRESET.to_owned()),
            codec,
            ten_bit: spec.ten_bit.unwrap_or(false),
            rate_mode: if average.is_some() {
                export::RateMode::Average
            } else {
                export::RateMode::Vbr
            },
            bitrate_kbps: average.unwrap_or(0),
            color_range,
            hdr,
            span,
            fallback,
        },
    })
}

/// Every format an export can be asked for, video first.
fn formats() -> impl Iterator<Item = VideoCodec> {
    VideoCodec::ALL
        .into_iter()
        .chain([VideoCodec::Gif, VideoCodec::Png])
}

/// [`crate::Request::ExportCodecs`]: what is known now, and unless `busy`
/// the rest being found out on a thread of its own, one at a time.
pub(crate) fn codecs(
    (width, height): (u32, u32),
    rate: FrameRate,
    busy: bool,
    asking: &Arc<AtomicBool>,
) -> CodecsInfo {
    let codecs: Vec<CodecInfo> = formats()
        .map(|codec| CodecInfo {
            codec: codec.name().to_owned(),
            label: codec.label().to_owned(),
            container: codec.container().to_owned(),
            supported: codec.encodable_at_known(width, height, rate),
            hardware: codec.hardware_encoded_known(true, false),
            alpha: codec.keeps_alpha(),
            sound: !codec.is_picture(),
        })
        .collect();
    let ready = codecs
        .iter()
        .all(|codec| codec.supported.is_some() && codec.hardware.is_some());
    if !ready && !busy && !asking.swap(true, Ordering::AcqRel) {
        /// Lets the next question be asked however this one ends.
        struct Asked(Arc<AtomicBool>);
        impl Drop for Asked {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let asked = Asked(Arc::clone(asking));
        let thread = std::thread::Builder::new()
            .name("concat-codecs".to_owned())
            .spawn(move || {
                let _asked = asked;
                for codec in formats() {
                    if codec.encodable_at(width, height, rate) {
                        codec.hardware_encoded(true, false);
                    }
                }
            });
        if let Err(error) = thread {
            log::warn!("could not ask what the encoders take: {error}");
        }
    }
    CodecsInfo {
        width,
        height,
        ready,
        codecs,
    }
}

/// How often an export at the head of the line looks whether the slot is
/// free, where it is another's: a window's own export.
const SLOT_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// Runs `first`, in `slot` where it was given one already, and then every
/// export waiting behind it, on the calling thread. One that fails, or
/// brings its thread down, does not take the rest with it.
pub(crate) fn run_line(
    queue: &Queue,
    exporter: &Exporter,
    book: &Book,
    first: Waiting,
    slot: Option<concat_host::jobs::Job>,
) {
    let mut turn = Some((first, slot));
    while let Some((waiting, slot)) = turn.take() {
        let Waiting { job, cancel } = waiting;
        let mut slot = slot;
        while slot.is_none() && !cancel.load(Ordering::Relaxed) {
            slot = exporter.begin().ok();
            if slot.is_none() {
                std::thread::sleep(SLOT_POLL);
            }
        }
        match slot {
            None => job.failed(Halt::Cancelled),
            Some(slot) => {
                book.turn(&job.name, slot.cancel_handle());
                let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job.run(slot)));
                if ran.is_err() {
                    job.failed(Halt::Failed("the export stopped without a result".into()));
                }
            }
        }
        turn = queue.next().map(|next| (next, None));
    }
}

/// An export that has not had its turn.
pub(crate) struct Waiting {
    pub(crate) job: ExportJob,
    /// Its stop flag until it has the slot, whose own it is after.
    pub(crate) cancel: Arc<AtomicBool>,
}

/// The exports waiting behind the one that runs, in the order asked for.
#[derive(Default)]
pub(crate) struct Queue {
    inner: Mutex<Line>,
}

#[derive(Default)]
pub(crate) struct Line {
    pub(crate) waiting: VecDeque<Waiting>,
    /// The thread that runs them one after the other, while there is one:
    /// what is put in `waiting` meanwhile it takes.
    pub(crate) runner: Option<Ticket>,
    /// Every export asked for, oldest first, for listing them.
    pub(crate) asked: Vec<String>,
}

impl Queue {
    pub(crate) fn line(&self) -> MutexGuard<'_, Line> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The next to run, or the runner's leave to go.
    pub(crate) fn next(&self) -> Option<Waiting> {
        let mut line = self.line();
        let next = line.waiting.pop_front();
        if next.is_none() {
            line.runner = None;
        }
        next
    }

    /// Takes `job` out of the line, if it is still in it.
    pub(crate) fn leave(&self, job: &str) -> Option<Waiting> {
        let mut line = self.line();
        let at = line
            .waiting
            .iter()
            .position(|waiting| waiting.job.name == job)?;
        line.waiting.remove(at)
    }
}

#[cfg(test)]
#[path = "exports_tests.rs"]
mod tests;
