// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Where the kick and the snare are in a sound, and how loud its low end,
//! middle and top are, moment by moment: what an effect is tied to.
//!
//! The sound is read once, in pieces, and turned into the loudness of
//! twelve bands 200 times a second. From those:
//! - every sharp rise is a *candidate*, placed to about 5 ms;
//! - each candidate is described by how much each part of the spectrum
//!   rose, what of it is still there 35 to 70 ms on - a snare's noise
//!   lasts, a kick's click does not - and how that compares with the
//!   song's own hardest;
//! - a line through those numbers ([`KICK`], [`SNARE`]) says how much it is
//!   like a kick and like a snare. It can be both: they often fall
//!   together;
//! - a song repeats its samples, so its surest few hits are then taken for
//!   a pattern, and a doubtful one that looks like it counts for more.
//!
//! The lines are fitted, not guessed: `src/scripts/hits.py` lays recorded
//! and machine drums under basses, chords and voices at known times and
//! prints the numbers below. It also says how they do on drums they were
//! not fitted on. A clap counts as a snare. What is told apart worst is a
//! snare under a voice's hiss, and a plucked bass from a kick.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use concat_core::Halt;
use concat_host::dirs::AppDirs;
use concat_media::samples::{AudioDecoder, AudioOptions, SampleFormat};
use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use serde::{Deserialize, Serialize};

use crate::store::{Fact, Key, Store};

mod lines;
use lines::{KICK, SNARE};

/// Samples a second the sound is heard at.
const RATE: usize = 24_000;
/// Samples from one frame to the next: 5 ms.
const HOP: usize = 120;
/// Frames a second.
const FRAMES: f64 = (RATE / HOP) as f64;
/// Taps the lower bands are heard through: enough to tell 40 Hz from 80.
const LONG: usize = 1024;
/// Taps the upper bands are heard through: short, to place a hit.
const SHORT: usize = 256;
/// Bands the spectrum is taken in, even by ear from 35 Hz to 11.5 kHz.
const BANDS: usize = 12;
/// The first band heard through [`SHORT`].
const UPPER: usize = 7;
/// The bands a kick's thump, a snare's body, its crack and a cymbal's hiss
/// are in.
const PARTS: [std::ops::Range<usize>; 4] = [0..3, 3..5, 7..10, 11..12];
/// Frames a rise is measured over, for each of [`PARTS`].
const LAGS: [usize; 4] = [5, 5, 2, 2];
/// Frames there are between two hits of one drum at the least: 60 ms.
const APART: usize = 12;
/// Levels a second in [`Hits::levels`].
pub const LEVELS: usize = 100;

/// One hit of a drum.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Hit {
    /// Seconds into the file.
    pub time: f64,
    /// How hard, 0 to 1 against the sound's own hardest.
    pub force: f32,
}

/// A part of the spectrum.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Band {
    /// Under 240 Hz: a kick and a bass.
    Low,
    /// Up to 2.7 kHz: voices, guitars, a snare's body.
    Mid,
    /// Over that: cymbals, hiss, a snare's crack.
    High,
}

impl Band {
    fn bands(self) -> std::ops::Range<usize> {
        match self {
            Band::Low => 0..4,
            Band::Mid => 4..9,
            Band::High => 9..BANDS,
        }
    }
}

/// What a sound's drums and bands do.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Hits {
    /// How long the sound is, in seconds.
    pub seconds: f64,
    /// Every kick, in order.
    pub kicks: Vec<Hit>,
    /// Every snare or clap, in order.
    pub snares: Vec<Hit>,
    /// How loud each [`Band`] is, [`LEVELS`] times a second: 255 is as loud
    /// as that band gets in this sound, but for its odd peak.
    pub levels: [Vec<u8>; 3],
}

impl Fact for Hits {
    const KIND: &'static str = "hits";
    const VERSION: u32 = 1;
}

impl Hits {
    /// The hits in a file's audio stream (the first when `None`), from the
    /// store when it was heard before. `progress` hears 0..1.
    pub fn of(
        dirs: &AppDirs,
        path: &Path,
        stream: Option<u32>,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<Hits, Halt> {
        let store = Store::open(dirs);
        let key = Key::of(path)?;
        let which = which(stream);
        if let Some(known) = store.get(&key, &which) {
            return Ok(known);
        }
        let begun = std::time::Instant::now();
        let hits = Hits::hear(path, stream, cancel, progress)?;
        log::info!(
            "footage: {} of sound heard for drums in {}: {} kicks, {} snares",
            concat_log::span(std::time::Duration::from_secs_f64(hits.seconds)),
            concat_log::span(begun.elapsed()),
            hits.kicks.len(),
            hits.snares.len(),
        );
        store.put(&key, &which, &hits);
        Ok(hits)
    }

    /// Hears a file through, whether or not it was heard before.
    pub fn hear(
        path: &Path,
        stream: Option<u32>,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<Hits, Halt> {
        Ok(read(path, stream, cancel, progress)?.hits())
    }

    /// What was heard before, if anybody listened.
    pub fn known(dirs: &AppDirs, path: &Path, stream: Option<u32>) -> Option<Hits> {
        Store::open(dirs).get(&Key::of(path).ok()?, &which(stream))
    }

    /// How loud a band is `at` seconds into the file, 0 to 1.
    pub fn level(&self, band: Band, at: f64) -> f64 {
        let levels = &self.levels[band as usize];
        let place = at * LEVELS as f64 - 0.5;
        if levels.is_empty() || !place.is_finite() || at < 0.0 || at > self.seconds {
            return 0.0;
        }
        let last = levels.len() - 1;
        let from = (place.max(0.0) as usize).min(last);
        let share = (place - from as f64).clamp(0.0, 1.0);
        let of = |index: usize| f64::from(levels[index.min(last)]) / 255.0;
        of(from) + (of(from + 1) - of(from)) * share
    }
}

fn which(stream: Option<u32>) -> String {
    stream.unwrap_or(0).to_string()
}

/// Reads a file through into its bands.
fn read(
    path: &Path,
    stream: Option<u32>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<Heard, Halt> {
    let told = |error: concat_media::Error| Halt::from(error.to_string());
    let whole = concat_media::probe(path)
        .ok()
        .and_then(|info| info.duration)
        .map_or(0.0, |duration| duration.as_f64());
    let mut decoder = AudioDecoder::open(
        path,
        &AudioOptions {
            rate: RATE as u32,
            channels: 1,
            format: SampleFormat::F32,
            stream: stream.map(|index| index as usize),
            ..AudioOptions::default()
        },
    )
    .map_err(told)?;
    let mut ear = Ear::new();
    while let Some(samples) = decoder.next_f32().map_err(told)? {
        if cancel.load(Ordering::Relaxed) {
            return Err(Halt::Cancelled);
        }
        ear.hear(&samples);
        if whole > 0.0 {
            progress((ear.taken as f64 / RATE as f64 / whole).min(1.0) as f32);
        }
    }
    Ok(ear.done())
}

/// One size of window over the sound.
struct Window {
    fft: Arc<dyn RealToComplex<f32>>,
    shape: Vec<f32>,
    input: Vec<f32>,
    out: Vec<Complex<f32>>,
    /// The magnitudes of the last frames, the newest at `at`.
    past: Vec<Vec<f32>>,
    at: usize,
    /// The bins of each of its bands, and which band that is.
    bands: Vec<(usize, std::ops::Range<usize>)>,
}

impl Window {
    fn new(taps: usize, bands: std::ops::Range<usize>) -> Window {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(taps);
        let edge = |band: usize| 35.0 * (11_500.0_f64 / 35.0).powf(band as f64 / BANDS as f64);
        let bin = |band: usize| (edge(band) * taps as f64 / RATE as f64).ceil() as usize;
        Window {
            shape: (0..taps)
                .map(|n| {
                    let turn = std::f64::consts::TAU * n as f64 / taps as f64;
                    ((0.5 - 0.5 * turn.cos()) / taps as f64) as f32
                })
                .collect(),
            input: fft.make_input_vec(),
            out: fft.make_output_vec(),
            past: vec![vec![0.0; taps / 2 + 1]; LAGS[0] + 1],
            at: 0,
            bands: bands.map(|band| (band, bin(band)..bin(band + 1))).collect(),
            fft,
        }
    }

    /// Hears one frame: as many samples as it has taps.
    fn hear(&mut self, samples: &[f32], frame: &mut Frame) {
        for ((to, from), shape) in self.input.iter_mut().zip(samples).zip(&self.shape) {
            *to = from * shape;
        }
        self.fft
            .process(&mut self.input, &mut self.out)
            .expect("the buffers are the plan's own size");
        let kept = self.past.len();
        self.at = (self.at + 1) % kept;
        for (to, from) in self.past[self.at].iter_mut().zip(&self.out) {
            *to = from.norm();
        }
        let now = &self.past[self.at];
        for (band, bins) in &self.bands {
            let power: f32 = now[bins.clone()].iter().map(|m| m * m).sum();
            frame.loud[*band] = power.sqrt();
            let Some(part) = PARTS.iter().position(|part| part.contains(band)) else {
                continue;
            };
            let before = &self.past[(self.at + kept - LAGS[part]) % kept];
            frame.rise[part] += now[bins.clone()]
                .iter()
                .zip(&before[bins.clone()])
                .map(|(now, before)| (now - before).max(0.0))
                .sum::<f32>();
        }
    }
}

/// 5 ms of a sound.
#[derive(Clone, Copy, Default)]
struct Frame {
    /// How loud each band is.
    loud: [f32; BANDS],
    /// How much each of [`PARTS`] rose, bin by bin, over its lag.
    rise: [f32; 4],
}

/// Turns samples into frames as they come.
struct Ear {
    long: Window,
    short: Window,
    /// Samples not yet done with.
    held: Vec<f32>,
    taken: usize,
    frames: Vec<Frame>,
}

impl Ear {
    fn new() -> Ear {
        Ear {
            long: Window::new(LONG, 0..UPPER),
            short: Window::new(SHORT, UPPER..BANDS),
            // Half a window of silence first: a frame is about its middle.
            held: vec![0.0; LONG / 2],
            taken: 0,
            frames: Vec::new(),
        }
    }

    fn hear(&mut self, samples: &[f32]) {
        self.taken += samples.len();
        self.held
            .extend(samples.iter().map(|s| if s.is_finite() { *s } else { 0.0 }));
        let mut at = 0;
        while at + LONG <= self.held.len() {
            let mut frame = Frame::default();
            self.long.hear(&self.held[at..at + LONG], &mut frame);
            let inner = at + (LONG - SHORT) / 2;
            self.short
                .hear(&self.held[inner..inner + SHORT], &mut frame);
            self.frames.push(frame);
            at += HOP;
        }
        self.held.drain(..at);
    }

    fn done(mut self) -> Heard {
        let taken = self.taken;
        self.hear(&[0.0; LONG / 2]);
        self.frames.truncate(taken.div_ceil(HOP));
        Heard {
            frames: self.frames,
            seconds: taken as f64 / RATE as f64,
        }
    }
}

/// How a candidate is told: see [`Heard::candidates`].
const TOLD: usize = 2 * BANDS + 11;

/// A line through a candidate's numbers, then one through how sure that
/// makes it and how like the song's surest it is.
struct Line {
    weights: [f32; TOLD],
    bias: f32,
    /// Weights of: the first line's answer; its distance from the song's
    /// surest; the likeness to them; its square.
    again: [f32; 4],
    again_bias: f32,
}

/// A place something may have been hit.
struct Candidate {
    frame: usize,
    told: [f32; TOLD],
}

/// A sound as its frames.
struct Heard {
    frames: Vec<Frame>,
    seconds: f64,
}

impl Heard {
    fn hits(&self) -> Hits {
        let refs = self.hardest();
        let candidates = self.candidates(&refs);
        let of = |line: &Line, part: usize| -> Vec<Hit> {
            // One drum is not hit twice this fast: the surer is the hit, the
            // other what the ear made of its ring.
            let mut sure: Vec<(usize, f32)> = Vec::new();
            for (candidate, here) in candidates.iter().zip(line.judge(&candidates)) {
                let at = candidate.frame;
                match sure.last_mut() {
                    _ if here <= 0.0 => {}
                    Some(last) if at <= last.0 + APART => {
                        if here > last.1 {
                            *last = (at, here);
                        }
                    }
                    _ => sure.push((at, here)),
                }
            }
            let mut out: Vec<Hit> = sure
                .into_iter()
                .map(|(at, _)| Hit {
                    time: seconds_of(at),
                    force: self.rise(at, part) / refs[part],
                })
                .collect();
            let mut forces: Vec<f32> = out.iter().map(|hit| hit.force).collect();
            let most = high(&mut forces, 0.95).max(1e-6);
            for hit in &mut out {
                hit.force = (hit.force / most).clamp(0.0, 1.0);
            }
            out
        };
        Hits {
            seconds: self.seconds,
            kicks: of(&KICK, 0),
            snares: of(&SNARE, 2),
            levels: [Band::Low, Band::Mid, Band::High].map(|band| self.levels(band)),
        }
    }

    /// A band's loudness, [`LEVELS`] times a second.
    fn levels(&self, band: Band) -> Vec<u8> {
        let every = FRAMES as usize / LEVELS;
        let loud: Vec<f32> = self
            .frames
            .chunks(every)
            .map(|frames| {
                let power: f32 = frames
                    .iter()
                    .flat_map(|frame| &frame.loud[band.bands()])
                    .map(|loud| loud * loud)
                    .sum();
                (power / frames.len() as f32).sqrt()
            })
            .collect();
        let most = high(&mut loud.clone(), 0.98).max(QUIET);
        loud.iter()
            .map(|level| (level / most * 255.0).round().clamp(0.0, 255.0) as u8)
            .collect()
    }

    /// The most a part rises close to a frame.
    fn rise(&self, at: usize, part: usize) -> f32 {
        let to = (at + 8).min(self.frames.len());
        self.frames[at.saturating_sub(4).min(to)..to]
            .iter()
            .map(|frame| frame.rise[part])
            .fold(0.0, f32::max)
    }

    /// How much each part rises at the hardest hits of the sound, about one
    /// a second of them.
    fn hardest(&self) -> [f32; 4] {
        std::array::from_fn(|part| {
            let mut peaks: Vec<f32> = self
                .peaks(part)
                .map(|at| self.frames[at].rise[part])
                .collect();
            peaks.sort_by(|a, b| b.total_cmp(a));
            peaks.truncate((self.frames.len() / FRAMES as usize).max(4));
            let mean = peaks.iter().sum::<f32>() / peaks.len().max(1) as f32;
            mean.max(QUIET)
        })
    }

    /// Frames where a part rises more than for 40 ms either side.
    fn peaks(&self, part: usize) -> impl Iterator<Item = usize> + '_ {
        const SIDE: usize = 8;
        let rise = move |at: usize| self.frames[at].rise[part];
        (0..self.frames.len()).filter(move |at| {
            let here = rise(*at);
            here > QUIET * 0.01
                && (at.saturating_sub(SIDE)..*at).all(|near| rise(near) < here)
                && (at + 1..(at + SIDE + 1).min(self.frames.len())).all(|near| rise(near) <= here)
        })
    }

    /// Every place something may have been hit, and what is told of it:
    /// the shape of what was added at once and of what lasted, band by
    /// band; how hard the four parts rose, by ear and, for the thump and
    /// the crack, as they are; how far three of them stand over what was
    /// there; and how much of the crack and the thump lasts.
    fn candidates(&self, refs: &[f32; 4]) -> Vec<Candidate> {
        let count = self.frames.len();
        let mut places: Vec<usize> = self.peaks(0).chain(self.peaks(2)).collect();
        places.sort_unstable();
        let mut out: Vec<Candidate> = Vec::new();
        for place in places {
            // Where the crack rises fastest: the thump's own rise is smeared
            // by the length of the window it takes to hear it.
            let from = place.saturating_sub(6);
            let edge = |at: usize| {
                let rise = &self.frames[at].rise;
                rise[2] / refs[2] + 0.3 * rise[0] / refs[0]
            };
            let Some(at) =
                (from..(place + 7).min(count)).max_by(|a, b| edge(*a).total_cmp(&edge(*b)))
            else {
                continue;
            };
            if out.last().is_some_and(|last| at <= last.frame + 5) {
                continue;
            }
            let hard: [f32; 4] = std::array::from_fn(|part| self.rise(at, part) / refs[part]);
            if hard[0] < 0.08 && hard[2] < 0.08 {
                continue;
            }
            out.push(Candidate {
                frame: at,
                told: self.told(at, &hard),
            });
        }
        out
    }

    fn told(&self, at: usize, hard: &[f32; 4]) -> [f32; TOLD] {
        let count = self.frames.len();
        // The mean of a band, or the root of some bands' summed power,
        // between two frames counted from here.
        let span = |from: isize, to: isize| {
            let to = (at as isize + to).clamp(1, count as isize) as usize;
            let from = ((at as isize + from).max(0) as usize).min(to - 1);
            &self.frames[from..to]
        };
        let mean = |from: isize, to: isize| -> [f32; BANDS] {
            let frames = span(from, to);
            std::array::from_fn(|band| {
                frames.iter().map(|frame| frame.loud[band]).sum::<f32>() / frames.len() as f32
            })
        };
        let most = |from: isize, to: isize| -> [f32; BANDS] {
            std::array::from_fn(|band| {
                span(from, to)
                    .iter()
                    .map(|frame| frame.loud[band])
                    .fold(0.0, f32::max)
            })
        };
        let part = |bands: &[f32; BANDS], part: usize| -> f32 {
            let power: f32 = bands[PARTS[part].clone()]
                .iter()
                .map(|loud| loud * loud)
                .sum();
            power.sqrt()
        };
        let (before, struck, lasting) = (mean(-10, -3), most(0, 5), mean(7, 14));
        let late = mean(25, 35);

        let mut told = [0.0; TOLD];
        for band in 0..BANDS {
            told[band] = (struck[band] - before[band]).max(0.0).sqrt();
            told[BANDS + band] = (lasting[band] - before[band]).max(0.0).sqrt();
        }
        let size = told.iter().map(|value| value * value).sum::<f32>().sqrt();
        for value in &mut told[..2 * BANDS] {
            *value /= size.max(1e-9);
        }
        let added = |part_: usize| (part(&struck, part_) - part(&before, part_)).max(1e-9);
        let left = |then: &[f32; BANDS], part_: usize| {
            ((part(then, part_) - part(&before, part_)) / added(part_)).clamp(-1.0, 1.5)
        };
        let over = |part_: usize| {
            let peak = part(&struck, part_) + 1e-6;
            (peak / (part(&before, part_) + 0.05 * peak)).ln()
        };
        let rest = [
            (hard[0] + 0.03).ln(),
            (hard[1] + 0.03).ln(),
            (hard[2] + 0.03).ln(),
            (hard[3] + 0.03).ln(),
            hard[0].min(2.0),
            hard[2].min(2.0),
            over(0),
            over(1),
            over(2),
            left(&lasting, 2),
            left(&late, 0),
        ];
        told[2 * BANDS..].copy_from_slice(&rest);
        told
    }
}

/// Rises and levels under this are silence.
const QUIET: f32 = 1e-4;

/// When a frame's rise was: it is measured from [`LAGS`] before, so it was
/// halfway.
fn seconds_of(frame: usize) -> f64 {
    frame.saturating_sub(LAGS[2] / 2) as f64 / FRAMES
}

/// The value `share` of the way up some numbers; zero of none.
fn high(values: &mut [f32], share: f64) -> f32 {
    let Some(last) = values.len().checked_sub(1) else {
        return 0.0;
    };
    let at = (last as f64 * share).round() as usize;
    *values.select_nth_unstable_by(at, f32::total_cmp).1
}

impl Line {
    fn first(&self, told: &[f32; TOLD]) -> f32 {
        let sum: f32 = self.weights.iter().zip(told).map(|(w, t)| w * t).sum();
        sum + self.bias
    }

    /// How sure each candidate is one, over zero for yes.
    fn judge(&self, candidates: &[Candidate]) -> Vec<f32> {
        alike(candidates, |told| self.first(told))
            .iter()
            .map(|told| {
                let sum: f32 = self.again.iter().zip(told).map(|(w, t)| w * t).sum();
                sum + self.again_bias
            })
            .collect()
    }
}

/// Each candidate's first answer, its distance from the surest, and its
/// likeness to them with its square.
fn alike(candidates: &[Candidate], first: impl Fn(&[f32; TOLD]) -> f32) -> Vec<[f32; 4]> {
    let sure: Vec<f32> = candidates.iter().map(|one| first(&one.told)).collect();
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    order.sort_by(|a, b| sure[*b].total_cmp(&sure[*a]));
    order.truncate((candidates.len() * 6 / 100).max(4));
    let shape = |index: usize| &candidates[index].told[..2 * BANDS];
    let pattern: Vec<f32> = (0..2 * BANDS)
        .map(|value| {
            let mut all: Vec<f32> = order.iter().map(|index| shape(*index)[value]).collect();
            high(&mut all, 0.5)
        })
        .collect();
    let size = pattern.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
    let top = order.iter().map(|index| sure[*index]).sum::<f32>() / order.len().max(1) as f32;
    (0..candidates.len())
        .map(|index| {
            let like: f32 = shape(index).iter().zip(&pattern).map(|(a, b)| a * b).sum();
            let like = like / size;
            [sure[index], sure[index] - top, like, like * like]
        })
        .collect()
}

/// What `src/scripts/hits.py` fits the lines to: for each candidate of a
/// file, its time and what is told of it.
#[doc(hidden)]
pub fn told_of(path: &Path) -> Result<Vec<(f64, Vec<f32>)>, Halt> {
    let heard = read(path, None, &AtomicBool::new(false), &mut |_| {})?;
    Ok(heard
        .candidates(&heard.hardest())
        .into_iter()
        .map(|one| (seconds_of(one.frame), one.told.to_vec()))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::Dice;

    /// Twelve seconds at 120 a minute: a kick on every beat but the second
    /// bar's, a snare on the second and fourth, a hat on every half, and a
    /// held bass under it. Where each was laid comes with it.
    fn groove(bass: f32) -> (Vec<f32>, Vec<f64>, Vec<f64>) {
        let mut dice = Dice::new(7);
        let mut out: Vec<f32> = (0..12 * RATE)
            .map(|n| (n as f32 / RATE as f32 * 55.0 * std::f32::consts::TAU).sin() * bass)
            .collect();
        let (mut kicks, mut snares) = (Vec::new(), Vec::new());
        let mut lay = |time: f64, long: f64, sound: &mut dyn FnMut(f64) -> f64| {
            let first = (time * RATE as f64) as usize;
            for n in 0..(long * RATE as f64) as usize {
                if let Some(to) = out.get_mut(first + n) {
                    *to += sound(n as f64 / RATE as f64) as f32;
                }
            }
        };
        for half in 0..46 {
            let time = 0.25 + f64::from(half) * 0.25;
            let mut last = 0.0;
            lay(time, 0.05, &mut |t| {
                // Noise with its low end taken off.
                let noise = dice.unit() * 2.0 - 1.0;
                let hiss = noise - last;
                last = noise;
                hiss * 0.08 * (-t * 90.0).exp()
            });
            if half % 2 == 1 {
                continue;
            }
            let beat = half / 2;
            if !(4..8).contains(&beat) {
                kicks.push(time);
                let mut turn = 0.0;
                lay(time, 0.3, &mut |t| {
                    turn +=
                        std::f64::consts::TAU * (50.0 + 130.0 * (-t * 35.0).exp()) / RATE as f64;
                    0.7 * turn.sin() * (-t * 12.0).exp()
                });
            }
            if beat % 2 == 1 {
                snares.push(time);
                lay(time, 0.25, &mut |t| {
                    let noise = dice.unit() * 2.0 - 1.0;
                    let body = (std::f64::consts::TAU * 190.0 * t).sin() * (-t * 25.0).exp();
                    0.35 * noise * (-t * 18.0).exp() + 0.3 * body
                });
            }
        }
        (out, kicks, snares)
    }

    fn heard(samples: &[f32], piece: usize) -> Hits {
        let mut ear = Ear::new();
        for samples in samples.chunks(piece) {
            ear.hear(samples);
        }
        ear.done().hits()
    }

    fn matches(hits: &[Hit], laid: &[f64]) {
        let times: Vec<f64> = hits.iter().map(|hit| hit.time).collect();
        assert_eq!(times.len(), laid.len(), "{times:?} for {laid:?}");
        for (time, laid) in times.iter().zip(laid) {
            assert!((time - laid).abs() < 0.015, "{time} for {laid}");
        }
        assert!(hits.iter().all(|hit| hit.force > 0.5 && hit.force <= 1.0));
    }

    #[test]
    fn a_kick_and_a_snare_are_told_apart_and_a_hat_and_a_bass_are_neither() {
        for bass in [0.0, 0.15] {
            let (samples, kicks, snares) = groove(bass);
            let hits = heard(&samples, 4096);
            assert!((hits.seconds - 12.0).abs() < 1e-9);
            matches(&hits.kicks, &kicks);
            matches(&hits.snares, &snares);
        }
    }

    #[test]
    fn how_the_sound_comes_in_changes_nothing() {
        let (samples, _, _) = groove(0.1);
        assert_eq!(heard(&samples, 77), heard(&samples, 1 << 20));
    }

    #[test]
    fn a_band_is_as_loud_as_its_own_part_of_the_sound() {
        let tone = |hz: f32, n: usize| (n as f32 / RATE as f32 * hz * std::f32::consts::TAU).sin();
        // A second each of 60 Hz, 1 kHz, 6 kHz and nothing.
        let samples: Vec<f32> = (0..4 * RATE)
            .map(|n| match n / RATE {
                0 => tone(60.0, n) * 0.5,
                1 => tone(1000.0, n) * 0.5,
                2 => tone(6000.0, n) * 0.5,
                _ => 0.0,
            })
            .collect();
        let hits = heard(&samples, 5000);
        for (index, band) in [Band::Low, Band::Mid, Band::High].into_iter().enumerate() {
            assert_eq!(hits.levels[index].len(), 4 * LEVELS);
            for second in 0..4 {
                let level = hits.level(band, second as f64 + 0.5);
                let right = if second == index {
                    level > 0.95
                } else {
                    level < 0.05
                };
                assert!(right, "{band:?} at {second}: {level}");
            }
        }
        assert_eq!(hits.level(Band::Low, 9.0), 0.0, "past the end");
    }

    #[test]
    fn silence_and_next_to_nothing_have_no_hits() {
        for samples in [vec![], vec![0.0; 40], vec![0.0; RATE * 2]] {
            let hits = heard(&samples, 1000);
            assert!(hits.kicks.is_empty() && hits.snares.is_empty());
            assert!(hits.levels[0].iter().all(|level| *level == 0));
        }
    }
}
