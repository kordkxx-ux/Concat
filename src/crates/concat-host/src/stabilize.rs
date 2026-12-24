// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! Measuring how the camera moved, for the clips that are stabilized.
//!
//! A stabilized clip needs its media's movement measured over the stretch
//! of source it shows, and a little either side for the smoothing to read.
//! This is the job that measures it: the media decoded small and grey
//! along each stretch not measured yet, every frame tracked against the one
//! before (see `concat_vision::stabilize::track`), and the movement merged
//! into the media's cache in the project folder. Only the stretches clips
//! use are read: a clip of twenty seconds from a twenty-minute recording
//! costs twenty seconds, not twenty minutes.
//!
//! Nothing here is the correction itself. That is worked out from the
//! cache whenever the timeline is built, from the clip's own settings, so
//! moving a slider never runs this again; trimming a clip longer does, for
//! the new part only.
//!
//! One job at a time through a [`SingleFlight`], like the cutout's, and
//! guarded by a [`Tripwire`] so footage the app died measuring is not
//! measured again by itself on the next open.
//!
//! [`Stabilizers::clips`] says how each stabilized clip stands: whether it
//! is measured, and how far its picture is zoomed to hide its edges.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use concat_core::Halt;
use concat_core::time::Rational;
use concat_doc::model::{ItemId, Model};
use concat_export::{ClipKind, ExportClip};
use concat_media::{DecodeOptions, Decoder, FrameSource};
use concat_vision::stabilize::track::{Gray, Measured, Tracker};
use concat_vision::stabilize::{ANALYSIS_SIDE, FrameMotion, Motion, Similarity, Step, motion_dir};

use crate::jobs::{Job, SingleFlight, Tripwire};

/// What the slot's job is called where a second is refused.
const ANALYSIS: &str = "stabilization analysis";

/// What one analysis covers: one media file, the stretches of it clips
/// show.
#[derive(Clone, Debug, PartialEq)]
pub struct StabilizeRequest {
    /// The project folder the movement is cached under.
    pub project: PathBuf,
    /// The media file to measure.
    pub media_path: String,
    /// The media's picture size, when the document knows it: what the
    /// analysis size is worked out from.
    pub media_size: Option<(u32, u32)>,
    /// The stretches of source, in seconds, to measure, margins included.
    pub ranges: Vec<(f64, f64)>,
}

/// Source read either side of what a clip shows, for the smoothing to
/// see where the camera was going: a second and a half at the clip's own
/// pace, more for a clip sped up.
fn margin(speed: f64) -> f64 {
    (1.5 * speed.max(1.0)).min(10.0)
}

/// The stretch of source, in seconds, `clip` needs measured, margins
/// included.
fn stretch(clip: &ExportClip) -> (f64, f64) {
    let speed = clip.speed.max(0.0625);
    let pad = margin(speed);
    (
        (clip.source_start - pad).max(0.0),
        clip.source_start + clip.duration * speed + pad,
    )
}

/// Counts the analyses that ended: a preview planned before the last one
/// does not know of its measurement.
static MADE: AtomicU64 = AtomicU64::new(0);

/// See [`MADE`].
pub(crate) fn made() -> u64 {
    MADE.load(Ordering::Acquire)
}

/// How one stabilized clip stands.
#[derive(Clone, Debug, PartialEq)]
pub struct SteadyClip {
    /// The clip.
    pub item: ItemId,
    /// The file it shows.
    pub media_path: String,
    /// How it is steadied, once all it shows is measured; `None` before,
    /// and for footage too short to have a movement.
    pub steadied: Option<Steadied>,
    /// Whether all it shows is measured.
    pub measured: bool,
    /// Whether the app died measuring its file last time; see
    /// [`Stabilizers::tripped`]. Only meaningful while nothing is measured.
    pub tripped: bool,
}

/// What a clip's correction comes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steadied {
    /// The zoom its picture is drawn at to hide the edges, `>= 1`.
    pub zoom: f64,
    /// The zoom that would steady every frame in full; more than `zoom`
    /// where the clip's own limit held it back.
    pub needed: f64,
    /// How shaky it is as shot, as a share of the frame's height.
    pub shake: f64,
}

/// The analysis service: the one-job slot.
pub struct Stabilizers {
    gate: Arc<SingleFlight>,
}

impl Default for Stabilizers {
    fn default() -> Self {
        Stabilizers::new()
    }
}

impl Stabilizers {
    /// A service with nothing running.
    pub fn new() -> Stabilizers {
        Stabilizers {
            gate: Arc::new(SingleFlight::new()),
        }
    }

    /// Whether an analysis is running.
    pub fn is_busy(&self) -> bool {
        self.gate.is_busy()
    }

    /// Asks the running analysis to stop after the frame in hand. What it
    /// measured so far is kept.
    pub fn cancel(&self) {
        self.gate.cancel();
    }

    /// What the active timeline's stabilized clips need measured: one
    /// request per media, covering every stretch its stabilized clips
    /// show, paired with the media's id in the document. The window asks after every
    /// change and the API before an export; both get the same list.
    pub fn requests(project: &Model, project_dir: &Path) -> Vec<(String, StabilizeRequest)> {
        let mut wanted: Vec<StabilizeRequest> = Vec::new();
        let Some(sequence) = project.view.showing else {
            return Vec::new();
        };
        for clip in concat_export::flatten::clips(project, sequence, None) {
            if clip.stabilize.is_none() || clip.kind != ClipKind::Video {
                continue;
            }
            match wanted
                .iter_mut()
                .find(|request| request.media_path == clip.path)
            {
                Some(request) => request.ranges.push(stretch(&clip)),
                None => wanted.push(StabilizeRequest {
                    project: project_dir.to_path_buf(),
                    media_path: clip.path.clone(),
                    media_size: clip.media_width.zip(clip.media_height),
                    ranges: vec![stretch(&clip)],
                }),
            }
        }
        wanted
            .into_iter()
            .map(|request| {
                let media = project
                    .media
                    .iter()
                    .find(|(_, media)| media.path == request.media_path)
                    .map_or_else(|| request.media_path.clone(), |(id, _)| id.to_string());
                (media, request)
            })
            .collect()
    }

    /// How each of the active timeline's stabilized clips stands, in the
    /// timeline's order.
    pub fn clips(project: &Model, project_dir: &Path) -> Vec<SteadyClip> {
        let mut standing = Vec::new();
        let Some(sequence) = project.view.showing else {
            return standing;
        };
        for (lane, _) in project.lanes.index().of(sequence) {
            for (item, _, _) in project.items.index().on_lane(lane) {
                if project
                    .items
                    .get(item)
                    .is_none_or(|item| item.picture.stabilize.is_none())
                {
                    continue;
                }
                // Alone, as the renderer is given it.
                let alone = concat_export::flatten::clips_of(
                    project,
                    sequence,
                    Some(&[item]),
                    Some(project_dir),
                );
                let Some(clip) = alone
                    .iter()
                    .find(|clip| clip.kind == ClipKind::Video && clip.stabilize.is_some())
                else {
                    continue;
                };
                let request = StabilizeRequest {
                    project: project_dir.to_path_buf(),
                    media_path: clip.path.clone(),
                    media_size: clip.media_width.zip(clip.media_height),
                    ranges: vec![stretch(clip)],
                };
                let measured = Self::outstanding(&request).is_empty();
                standing.push(SteadyClip {
                    item,
                    steadied: measured
                        .then(|| concat_export::correction_of(clip))
                        .flatten()
                        .map(|correction| Steadied {
                            zoom: correction.zoom,
                            needed: correction.needed,
                            shake: correction.shake,
                        }),
                    measured,
                    tripped: Self::tripped(&request),
                    media_path: request.media_path,
                });
            }
        }
        standing
    }

    /// Where `request`'s movement is kept.
    pub fn dir(request: &StabilizeRequest) -> PathBuf {
        motion_dir(&request.project, &request.media_path)
    }

    /// Whether the app died measuring `request` last time, so it is not to
    /// be measured again by itself. See [`Tripwire`].
    pub fn tripped(request: &StabilizeRequest) -> bool {
        Tripwire::tripped(&Self::dir(request))
    }

    /// The stretches `request` still needs measured, without measuring.
    pub fn outstanding(request: &StabilizeRequest) -> Vec<(f64, f64)> {
        match Motion::read(&Self::dir(request)) {
            Some(motion) => motion.missing(&request.ranges),
            None => Motion::default().missing(&request.ranges),
        }
    }

    /// Lets `request` be measured again though the app died measuring it:
    /// for when the person asks for it anew.
    pub fn untrip(request: &StabilizeRequest) {
        Tripwire::clear(&Self::dir(request));
    }

    /// Measures what `request` is missing. Blocks for the whole run, so
    /// run it on its own thread; `progress` is told `0..=1` of the source
    /// seconds wanted as it goes. Returns how many frames were measured.
    pub fn analyse(
        &self,
        request: &StabilizeRequest,
        progress: &mut dyn FnMut(f32),
    ) -> Result<usize, Halt> {
        let job = self.gate.begin(ANALYSIS)?;
        self.run(&job, &AtomicBool::new(false), request, progress)
    }

    /// [`Stabilizers::analyse`], after the analysis already running where
    /// there is one, and stopped by `stop` as well: for a job with a stop
    /// flag of its own, which may want what the other is measuring.
    pub fn analyse_in_turn(
        &self,
        request: &StabilizeRequest,
        stop: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<usize, Halt> {
        let job = self.gate.begin_in_turn(ANALYSIS, stop)?;
        self.run(&job, stop, request, progress)
    }

    fn run(
        &self,
        job: &Job,
        stop: &AtomicBool,
        request: &StabilizeRequest,
        progress: &mut dyn FnMut(f32),
    ) -> Result<usize, Halt> {
        let measured = self.measure(job, stop, request, progress);
        MADE.fetch_add(1, Ordering::Release);
        measured
    }

    fn measure(
        &self,
        job: &Job,
        stop: &AtomicBool,
        request: &StabilizeRequest,
        progress: &mut dyn FnMut(f32),
    ) -> Result<usize, Halt> {
        let dir = Self::dir(request);
        let wanted = Self::outstanding(request);
        let total: f64 = wanted.iter().map(|(a, b)| b - a).sum();
        if wanted.is_empty() || total <= 0.0 {
            return Ok(0);
        }
        let _wire = Tripwire::arm(&dir);
        let mut motion = Motion::read(&dir)
            .map(|motion| (*motion).clone())
            .unwrap_or_default();
        let size = analysis_size(request)?;
        if motion.aspect <= 0.0 {
            motion.aspect = f64::from(size.0) / f64::from(size.1);
        }
        progress(0.0);

        let mut done_seconds = 0.0;
        let mut measured = 0usize;
        let mut tracker = Tracker::new();
        for &(from, to) in &wanted {
            // From a little before the stretch, so its first frame is one
            // already measured where there is one, and the stretch joins
            // what is there rather than starting afresh.
            let lead = (from - 0.1).max(0.0);
            let options = DecodeOptions::default()
                .starting_at(Rational::approximate(lead).unwrap_or(Rational::ZERO))
                .scaled_to(size.0, size.1);
            let mut decoder = Decoder::open(&request.media_path, &options)
                .map_err(|error| format!("{}: {error}", request.media_path))?;
            tracker.reset();
            let mut run: Vec<FrameMotion> = Vec::new();
            let mut reached = from;
            let mut cancelled = false;
            loop {
                if job.cancelled() || stop.load(Ordering::Relaxed) {
                    cancelled = true;
                    break;
                }
                let Some(frame) = decoder.next_frame().map_err(|error| error.to_string())? else {
                    // The file ran out before its stated length: what was
                    // measured is what there is, and the rest counts as
                    // covered so it is not asked for again.
                    reached = to;
                    break;
                };
                let at = decoder
                    .position()
                    .map(|position| position.as_f64())
                    .unwrap_or_else(|| run.last().map_or(lead, |last| last.at + 1.0 / 30.0));
                let (step, movement) = match tracker.push(Gray::of_frame(&frame)) {
                    Measured::First => (Step::Start, Similarity::IDENTITY),
                    Measured::Moved(similarity) => (Step::Tracked, similarity),
                    Measured::Flat => (Step::Flat, Similarity::IDENTITY),
                };
                run.push(FrameMotion {
                    at,
                    step,
                    motion: movement,
                });
                measured += 1;
                reached = at.min(to);
                progress(((done_seconds + (reached - from).max(0.0)) / total).min(1.0) as f32);
                if at >= to {
                    break;
                }
            }
            if let Some(first) = run.first() {
                let span = (first.at.min(from), if cancelled { reached } else { to });
                motion.merge(&run, span);
                motion.write(&dir)?;
            } else if !cancelled {
                // Nothing to read in the stretch at all: past the end.
                motion.merge(&[], (from, to));
                motion.write(&dir)?;
            }
            if cancelled {
                return Err(Halt::Cancelled);
            }
            done_seconds += to - from;
        }
        progress(1.0);
        Ok(measured)
    }
}

/// The size the analysis decodes `request`'s media at: its longest side
/// [`ANALYSIS_SIDE`], or its own when smaller, even on both sides. The
/// file is opened to ask when the document does not know.
fn analysis_size(request: &StabilizeRequest) -> Result<(u32, u32), String> {
    let (width, height) = match request.media_size.filter(|(w, h)| *w > 0 && *h > 0) {
        Some(size) => size,
        None => {
            let decoder =
                Decoder::open(&request.media_path, &DecodeOptions::default().limited_to(1))
                    .map_err(|error| format!("{}: {error}", request.media_path))?;
            (decoder.width(), decoder.height())
        }
    };
    if width == 0 || height == 0 {
        return Err(format!("{}: no picture to measure", request.media_path));
    }
    let longest = width.max(height);
    let scale = (f64::from(ANALYSIS_SIDE) / f64::from(longest)).min(1.0);
    let even = |side: u32| (((f64::from(side) * scale).round() as u32).max(16)) & !1;
    Ok((even(width), even(height)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_analysis_size_keeps_the_aspect_and_stays_even() {
        let request = |size| StabilizeRequest {
            project: PathBuf::new(),
            media_path: String::new(),
            media_size: Some(size),
            ranges: Vec::new(),
        };
        assert_eq!(analysis_size(&request((1920, 1080))), Ok((480, 270)));
        assert_eq!(analysis_size(&request((1080, 1920))), Ok((270, 480)));
        assert_eq!(analysis_size(&request((320, 240))), Ok((320, 240)));
    }

    #[test]
    fn a_faster_clip_reads_a_wider_margin() {
        assert_eq!(margin(1.0), 1.5);
        assert_eq!(margin(0.5), 1.5);
        assert_eq!(margin(4.0), 6.0);
        assert_eq!(margin(100.0), 10.0);
    }
}
