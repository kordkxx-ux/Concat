// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Reading what a smart stroke lies on.
//!
//! A smart brush or smart eraser names a thing in one frame, and the
//! whole of it is kept or dropped. This is the job that finds the thing
//! and follows it: it decodes the frame the stroke was painted at, runs
//! the brush model's encoder on it and its decoder on the stroke's
//! points, and then walks the clip's analysed instants forward and
//! backward from there. From each frame to the next the region is carried
//! with the picture under it, and a few times a second the model reads the
//! frame again and puts it right, so the region moves with its thing. Every
//! region goes beside the media's masks, one per instant, where
//! `concat-vision` paints it in. Where the thing is lost the rest of the run
//! gets an empty region: nothing kept, nothing dropped, and the grid
//! complete so the job is not asked again. The model's two files download
//! on first use, like the segmenters'.
//!
//! One stroke at a time through a [`SingleFlight`]; the window queues the
//! rest behind it. An embedding is kept for a few frames, so a second
//! stroke on the same frame costs the decoder alone.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use concat_core::Halt;
use concat_core::frame::Frame;
use concat_core::time::{FrameRate, Rational};
use concat_doc::model::{CutoutMode, Model, Stroke, Subject};
use concat_export::ClipKind;
use concat_media::{DecodeOptions, Decoder, FrameSource};
use concat_vision::{
    Brush, Embedding, MASK_RATE, Mask, MaskStore, ModelId, Seen, mask_dir, models, region_dir,
};

use crate::cutout::Progress;
use crate::jobs::{SingleFlight, Tripwire};

/// One stroke to read.
#[derive(Clone, Debug)]
pub struct RegionRequest {
    /// The project folder the masks are cached under.
    pub project: PathBuf,
    /// The media file the stroke was painted on.
    pub media_path: String,
    /// The media's picture size.
    pub media_size: (u32, u32),
    /// A still: its one frame, whatever the stroke's instant.
    pub still: bool,
    /// The cutout's subject, which names the masks' directory.
    pub subject: Subject,
    /// The stretches of source, in seconds, the clip shows: where the
    /// region is followed to.
    pub ranges: Vec<(f64, f64)>,
    /// The stroke, with its instant.
    pub stroke: Stroke,
}

impl RegionRequest {
    /// Every smart stroke on the active timeline, one request each: two
    /// clips of one file with the same stroke, as a cut leaves them, share
    /// its regions, so they share a request that covers what both show.
    /// Paired with the file's path, as [`crate::Cutouts::requests`] pairs
    /// its own.
    pub fn all(project: &Model, project_dir: &Path) -> Vec<(String, RegionRequest)> {
        let mut wanted: Vec<(PathBuf, String, RegionRequest)> = Vec::new();
        let Some(sequence) = project.view.showing else {
            return Vec::new();
        };
        for clip in concat_export::flatten::clips(project, sequence, None) {
            let Some(cutout) = clip.cutout.as_ref() else {
                continue;
            };
            if cutout.mode != CutoutMode::Custom
                || !matches!(clip.kind, ClipKind::Video | ClipKind::Image)
            {
                continue;
            }
            let range = (
                clip.source_start,
                clip.source_start + clip.duration * clip.speed.max(0.0625),
            );
            for stroke in &cutout.strokes {
                if !concat_vision::strokes::is_smart(stroke) || stroke.at.is_none() {
                    continue;
                }
                let request = RegionRequest {
                    project: project_dir.to_path_buf(),
                    media_path: clip.path.clone(),
                    media_size: (
                        clip.media_width.unwrap_or(0),
                        clip.media_height.unwrap_or(0),
                    ),
                    still: clip.kind == ClipKind::Image,
                    subject: cutout.subject.clone(),
                    ranges: vec![range],
                    stroke: stroke.clone(),
                };
                let dir = request.dir();
                match wanted.iter_mut().find(|(held, _, _)| *held == dir) {
                    Some((_, _, held)) => held.ranges.push(range),
                    None => wanted.push((dir, clip.path.clone(), request)),
                }
            }
        }
        wanted
            .into_iter()
            .map(|(_, path, request)| (path, request))
            .collect()
    }

    /// Where the regions go.
    pub fn dir(&self) -> PathBuf {
        region_dir(
            &mask_dir(&self.project, &self.media_path, &self.subject),
            &self.stroke,
        )
    }

    /// Whether any instant the clip shows still wants a region.
    pub fn outstanding(&self) -> bool {
        if !concat_vision::strokes::is_smart(&self.stroke) || self.stroke.at.is_none() {
            return false;
        }
        let store = MaskStore::open(&self.dir());
        if self.still {
            return store.is_empty();
        }
        !missing(&store, &self.ranges).is_empty()
    }

    /// Whether the app died while reading this stroke last time, so it is
    /// not to be read again by itself. See [`Tripwire`].
    pub fn tripped(&self) -> bool {
        Tripwire::tripped(&self.dir())
    }
}

/// How many frames' embeddings stay in memory. Each is a few megabytes;
/// a few frames is a session of strokes on one shot.
const EMBEDDINGS: usize = 6;
/// The backward walk decodes this many frames at a time and holds them,
/// since a decoder only runs forward.
const BACKWARD_CHUNK: usize = 8;
/// The model reads one instant in this many, four a second; between them
/// the region is carried with the picture. On real shots of things that move
/// that held on to them no worse than reading every instant from where the
/// thing had been, and mostly better, in a fifth of the readings.
const READ_EVERY: u64 = 5;
/// Readings in a row that may fail to know the thing again while the
/// picture says it is still there, before it is lost.
const DOUBTS: u32 = 3;

/// A frame read lately: its media and source millisecond, and what the
/// encoder made of it.
type Read = ((String, u64), Arc<Embedding>);

/// The brush service: the model, loaded once, and the one-job slot.
pub struct Brushes {
    gate: Arc<SingleFlight>,
    data: PathBuf,
    brush: Mutex<Option<Arc<Brush>>>,
    /// Frames read lately, by media and source millisecond.
    embeddings: Mutex<VecDeque<Read>>,
}

impl Brushes {
    /// A service with nothing loaded yet, keeping its models under `data`.
    pub fn new(data: &Path) -> Brushes {
        Brushes {
            gate: Arc::new(SingleFlight::new()),
            data: data.to_path_buf(),
            brush: Mutex::new(None),
            embeddings: Mutex::new(VecDeque::new()),
        }
    }

    /// Whether a stroke is being read.
    pub fn is_busy(&self) -> bool {
        self.gate.is_busy()
    }

    /// Asks the running job to stop.
    pub fn cancel(&self) {
        self.gate.cancel();
    }

    fn brush(
        &self,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Arc<Brush>, Halt> {
        if let Some(loaded) = self
            .brush
            .lock()
            .map_err(|_| "brush slot poisoned")?
            .as_ref()
        {
            return Ok(Arc::clone(loaded));
        }
        let encoder = models::model_file(&self.data, ModelId::BrushEncoder);
        let decoder = models::model_file(&self.data, ModelId::BrushDecoder);
        if !models::installed(&self.data, ModelId::BrushEncoder) {
            crate::cutout::fetch(ModelId::BrushEncoder, &encoder, cancel, progress)?;
        }
        if !models::installed(&self.data, ModelId::BrushDecoder) {
            crate::cutout::fetch(ModelId::BrushDecoder, &decoder, cancel, progress)?;
        }
        let brush = Arc::new(Brush::load(&encoder, &decoder)?);
        *self.brush.lock().map_err(|_| "brush slot poisoned")? = Some(Arc::clone(&brush));
        Ok(brush)
    }

    /// The encoder's reading of `frame` at `millis` of `media`, from the
    /// recent few when it is there.
    fn embed(
        &self,
        brush: &Brush,
        media: &str,
        millis: u64,
        frame: &Frame,
    ) -> Result<Arc<Embedding>, String> {
        let key = (media.to_owned(), millis);
        if let Some(held) = self
            .embeddings
            .lock()
            .map_err(|_| "embeddings poisoned")?
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, embedding)| Arc::clone(embedding))
        {
            return Ok(held);
        }
        let embedding = Arc::new(brush.embed(frame)?);
        if let Ok(mut held) = self.embeddings.lock() {
            held.push_back((key, Arc::clone(&embedding)));
            while held.len() > EMBEDDINGS {
                held.pop_front();
            }
        }
        Ok(embedding)
    }

    /// Reads the regions under `request`'s stroke, along the clip, and
    /// writes them. Blocks for the whole run, so run it on its own
    /// thread; `progress` is called as it goes.
    pub fn read(
        &self,
        request: &RegionRequest,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), Halt> {
        let read = self.reading(request, progress);
        crate::cutout::written();
        read
    }

    fn reading(
        &self,
        request: &RegionRequest,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), Halt> {
        let job = self.gate.begin("brush reading")?;
        let cancel = job.cancel_handle();
        let Some(at) = request.stroke.at.map(concat_doc::Tick::display_seconds) else {
            return Err("the stroke has no instant".into());
        };
        let _wire = Tripwire::arm(&request.dir());
        let mut store = MaskStore::open(&request.dir());
        let brush = self.brush(&cancel, progress)?;
        progress(Progress::Analysing(0.0));

        let (width, height) = Brush::input_size(request.media_size.0, request.media_size.1);
        let step = 1000 / u64::from(MASK_RATE);
        let stopped = || cancel.load(Ordering::Relaxed);
        let open = |from: u64, count: usize| -> Result<Decoder, String> {
            let mut options = DecodeOptions::default()
                .scaled_to(width, height)
                .limited_to(count as u64);
            if !request.still {
                options = options
                    .starting_at(Rational::new(from as i64, 1000))
                    .at_rate(FrameRate::new(Rational::new(i64::from(MASK_RATE), 1)));
            }
            Decoder::open(&request.media_path, &options).map_err(|error| error.to_string())
        };

        // The seed: the thing under the stroke, in the frame it was
        // painted on, held to the analysis grid.
        let seed_ms = if request.still {
            0
        } else {
            ((at * 1000.0) / step as f64).round() as u64 * step
        };
        if store.mask_at(seed_ms as f64 / 1000.0).is_none() || request.still && store.is_empty() {
            let frame = open(seed_ms, 1)?
                .next_frame()
                .map_err(|error| error.to_string())?
                .ok_or_else(|| format!("{}: no picture at the stroke", request.media_path))?;
            if stopped() {
                return Err(Halt::Cancelled);
            }
            let embedding = self.embed(&brush, &request.media_path, seed_ms, &frame)?;
            let region = brush.region(&embedding, &request.stroke.points)?;
            store.put(seed_ms, &region)?;
            // The frame painted on is right before the rest is followed.
            crate::cutout::written();
        }
        if request.still {
            progress(Progress::Analysing(1.0));
            return Ok(());
        }

        // Then the rest of what the clip shows, followed from the seed:
        // forward in one decode, backward in chunks.
        let wanted = missing(&store, &request.ranges);
        let total = wanted.len();
        if total == 0 {
            progress(Progress::Analysing(1.0));
            return Ok(());
        }
        let mut done = 0usize;
        let lost_after = |store: &mut MaskStore, instants: &[u64]| -> Result<(), String> {
            for &millis in instants {
                store.put(millis, &Mask::filled(1, 1, 0))?;
            }
            Ok(())
        };
        // One more frame followed into: its region, or `None` when the thing
        // is lost there.
        let on = |trail: &mut Trail, millis: u64, frame: &Frame| -> Result<Option<Mask>, String> {
            let due = (millis.abs_diff(seed_ms) / step).is_multiple_of(READ_EVERY);
            trail.on(Seen::of(frame), due, |moved| {
                let embedding = self.embed(&brush, &request.media_path, millis, frame)?;
                brush.track(&embedding, moved)
            })
        };

        let forward: Vec<u64> = wanted.iter().copied().filter(|&m| m > seed_ms).collect();
        for run in runs(&forward, step) {
            // The frame before; past a stretch that no clip shows, the
            // last one known, so the clip after it still has its thing.
            let (at, region) = known_before(&store, run[0], seed_ms, step)
                .ok_or_else(|| "brush: the region before is missing".to_owned())?;
            let beside = at + step == run[0];
            let mut decoder = open(
                if beside { at } else { run[0] },
                run.len() + usize::from(beside),
            )?;
            let mut trail = Trail::from(region);
            if beside {
                trail.seen = decoder
                    .next_frame()
                    .map_err(|error| error.to_string())?
                    .map(|frame| Seen::of(&frame));
            }
            for (index, &millis) in run.iter().enumerate() {
                if stopped() {
                    return Err(Halt::Cancelled);
                }
                let region = match decoder.next_frame().map_err(|error| error.to_string())? {
                    Some(frame) => on(&mut trail, millis, &frame)?,
                    None => None,
                };
                let Some(region) = region else {
                    lost_after(&mut store, &run[index..])?;
                    done += run.len() - index;
                    break;
                };
                store.put(millis, &region)?;
                done += 1;
                progress(Progress::Analysing(done as f32 / total as f32));
            }
        }

        let backward: Vec<u64> = wanted.iter().copied().filter(|&m| m < seed_ms).collect();
        for run in runs(&backward, step).into_iter().rev() {
            // Nearest the seed first: the run's tail, in chunks, each
            // decoded forward and walked backward.
            let mut chunk_end = run.len();
            let after = known_after(&store, run[chunk_end - 1], seed_ms, step);
            let beside = after
                .as_ref()
                .map(|(at, _)| *at)
                .filter(|&at| at == run[chunk_end - 1] + step);
            let mut trail = after.map(|(_, region)| Trail::from(region));
            while let (Some(following), true) = (trail.as_mut(), chunk_end > 0) {
                let chunk_start = chunk_end.saturating_sub(BACKWARD_CHUNK);
                let mut chunk = run[chunk_start..chunk_end].to_vec();
                // With the first chunk comes the frame it is walked from.
                let from = beside.filter(|_| chunk_end == run.len());
                chunk.extend(from);
                let mut decoder = open(chunk[0], chunk.len())?;
                let mut frames: Vec<(u64, Frame)> = Vec::with_capacity(chunk.len());
                for &millis in &chunk {
                    if stopped() {
                        return Err(Halt::Cancelled);
                    }
                    match decoder.next_frame().map_err(|error| error.to_string())? {
                        Some(frame) => frames.push((millis, frame)),
                        None => break,
                    }
                }
                let mut lost = false;
                for &(millis, ref frame) in frames.iter().rev() {
                    if stopped() {
                        return Err(Halt::Cancelled);
                    }
                    if Some(millis) == from {
                        following.seen = Some(Seen::of(frame));
                        continue;
                    }
                    let Some(region) = on(following, millis, frame)? else {
                        lost = true;
                        break;
                    };
                    store.put(millis, &region)?;
                    done += 1;
                    progress(Progress::Analysing(done as f32 / total as f32));
                }
                if lost {
                    break;
                }
                chunk_end = chunk_start;
            }
            // Whatever the walk did not reach - lost, or the file short -
            // is empty, so the grid is whole.
            let left = missing_of(&store, &run);
            done += left.len();
            lost_after(&mut store, &left)?;
        }
        progress(Progress::Analysing(1.0));
        Ok(())
    }
}

/// A region on its way along a clip, away from the stroke.
struct Trail {
    region: Arc<Mask>,
    /// The frame `region` lies over, unless it is not at hand.
    seen: Option<Seen>,
    /// Readings in a row that did not know the thing again.
    unsure: u32,
}

impl Trail {
    fn from(region: Arc<Mask>) -> Trail {
        Trail {
            region,
            seen: None,
            unsure: 0,
        }
    }

    /// The region in the next frame, `seen`: carried there with the picture,
    /// and read by the model where a reading is `due` or the picture changed
    /// too much to carry it. `None` when the thing is lost.
    fn on(
        &mut self,
        seen: Seen,
        due: bool,
        read: impl FnOnce(&Mask) -> Result<Option<Mask>, String>,
    ) -> Result<Option<Mask>, String> {
        let carried = self
            .seen
            .as_ref()
            .map(|before| before.carry(&seen, &self.region));
        let (moved, sure, there) = carried.map_or_else(
            || (Mask::clone(&self.region), false, false),
            |carried| (carried.mask, carried.sure, carried.there),
        );
        let region = if due || !sure {
            match read(&moved)? {
                Some(region) => {
                    self.unsure = 0;
                    region
                }
                // The picture says it is still there; the model may have
                // met a blurred frame.
                None if there && self.unsure < DOUBTS => {
                    self.unsure += 1;
                    moved
                }
                None => return Ok(None),
            }
        } else {
            moved
        };
        self.seen = Some(seen);
        self.region = Arc::new(region.clone());
        Ok(Some(region))
    }
}

/// The region nearest before `millis`, looking back as far as `seed`, and
/// its instant.
fn known_before(store: &MaskStore, millis: u64, seed: u64, step: u64) -> Option<(u64, Arc<Mask>)> {
    let mut at = millis.checked_sub(step)?;
    loop {
        if let Some(found) = known_at(store, at) {
            return Some((at, found));
        }
        if at <= seed {
            return None;
        }
        at = at.saturating_sub(step);
    }
}

/// The region nearest after `millis`, looking on as far as `seed`, and its
/// instant.
fn known_after(store: &MaskStore, millis: u64, seed: u64, step: u64) -> Option<(u64, Arc<Mask>)> {
    let mut at = millis + step;
    loop {
        if let Some(found) = known_at(store, at) {
            return Some((at, found));
        }
        if at >= seed {
            return None;
        }
        at += step;
    }
}

/// The region of this very instant, not of one near it.
fn known_at(store: &MaskStore, millis: u64) -> Option<Arc<Mask>> {
    let seconds = millis as f64 / 1000.0;
    (store.nearest_millis(seconds) == Some(millis)).then(|| store.mask_at(seconds))?
}

/// Which of `instants` the store has no region for.
fn missing_of(store: &MaskStore, instants: &[u64]) -> Vec<u64> {
    instants
        .iter()
        .copied()
        .filter(|&millis| known_at(store, millis).is_none())
        .collect()
}

/// Every instant the ranges need that the store lacks, ascending, once.
fn missing(store: &MaskStore, ranges: &[(f64, f64)]) -> Vec<u64> {
    let mut wanted: Vec<u64> = ranges
        .iter()
        .flat_map(|&(from, to)| store.missing(from, to))
        .collect();
    wanted.sort_unstable();
    wanted.dedup();
    wanted
}

/// The instants split into runs a step apart.
fn runs(instants: &[u64], step: u64) -> Vec<Vec<u64>> {
    let mut out: Vec<Vec<u64>> = Vec::new();
    for &at in instants {
        match out.last_mut() {
            Some(run) if run.last().is_some_and(|&last| last + step == at) => run.push(at),
            _ => out.push(vec![at]),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grainy picture whose grain is `shift` pixels further right.
    fn seen(shift: usize) -> Seen {
        let mut frame = Frame::transparent(160, 96);
        for (at, pixel) in frame.pixels_mut().chunks_exact_mut(4).enumerate() {
            let (x, y) = ((at % 160 + 400 - shift) as f32, (at / 160) as f32);
            let wave = (x * 0.5).sin() + (y * 0.43).cos() + (x * 0.19 + y * 0.31).sin();
            let value = (128.0 + wave * 35.0) as u8;
            pixel.copy_from_slice(&[value, value, value, 255]);
        }
        Seen::of(&frame)
    }

    fn block() -> Arc<Mask> {
        let mut mask = Mask::filled(160, 96, 0);
        for y in 30..60 {
            mask.bytes_mut()[y * 160 + 50..y * 160 + 90].fill(255);
        }
        Arc::new(mask)
    }

    #[test]
    fn between_readings_the_region_goes_with_the_picture() {
        let mut trail = Trail::from(block());
        trail.seen = Some(seen(0));
        let moved = trail
            .on(seen(6), false, |_| panic!("no reading is due"))
            .expect("followed")
            .expect("not lost");
        assert!(moved.at(93, 45) >= 128 && moved.at(52, 45) < 128);
        // A reading is asked about the place it moved to, and its answer
        // stands.
        let read = trail
            .on(seen(12), true, |asked| {
                assert!(asked.at(99, 45) >= 128);
                Ok(Some(Mask::filled(4, 4, 255)))
            })
            .expect("read");
        assert_eq!(read, Some(Mask::filled(4, 4, 255)));
    }

    #[test]
    fn a_few_bad_readings_are_forgiven_and_a_cut_is_not() {
        let mut trail = Trail::from(block());
        trail.seen = Some(seen(0));
        for at in 1..=DOUBTS as usize {
            assert!(trail.on(seen(at), true, |_| Ok(None)).unwrap().is_some());
        }
        assert!(trail.on(seen(5), true, |_| Ok(None)).unwrap().is_none());

        let mut trail = Trail::from(block());
        trail.seen = Some(seen(0));
        let mut noise = Frame::transparent(160, 96);
        for (at, value) in noise.pixels_mut().iter_mut().enumerate() {
            *value = ((at / 4 * 7919) % 251) as u8;
        }
        let cut = trail.on(Seen::of(&noise), false, |_| Ok(None));
        assert!(cut.unwrap().is_none());

        // With no frame beside it the region is read at once, due or not.
        let mut trail = Trail::from(block());
        assert!(trail.on(seen(0), false, |_| Ok(None)).unwrap().is_none());
    }
}
