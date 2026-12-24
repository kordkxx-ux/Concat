// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Where one thing in a file's picture goes, frame by frame: a point
//! somebody pointed at, or somebody's head.
//!
//! Following starts from one moment ([`Aim`]) and goes both ways from it to
//! the ends of the stretch asked for, so the moment is whichever shows the
//! thing best. The measuring is [`concat_vision::follow`]'s; here are the
//! frames, read small and in either direction, and two things that know
//! more than one frame does:
//!
//! - **A head** is followed like anything else and looked for in every
//!   frame as a face too. The following is smooth and slowly drifts; the
//!   faces do not drift and jitter. So the one is moved by how far it is
//!   from the other, evened out over a few tenths of a second. A head stays
//!   in its shot: nothing here knows a face, so whoever is there after a
//!   cut is somebody else.
//! - **A place put right by hand** ([`Fix`]) starts the following again
//!   from there. Where it had been sure of a wrong place, what it was off
//!   by is spread over the way there, so nothing jumps.
//!
//! A frame the thing is not seen in says so ([`Spot::sure`] is 0). What to
//! do then is the edit's to decide and not the fact's.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use concat_core::Halt;
use concat_core::frame::Frame;
use concat_core::time::Rational;
use concat_host::dirs::AppDirs;
use concat_media::{DecodeOptions, Decoder, FrameSource};
use concat_vision::faces::{Face, Faces};
use concat_vision::follow::Follower;
use concat_vision::stabilize::Similarity;
use concat_vision::stabilize::track::Gray;
use serde::{Deserialize, Serialize};

use crate::people::{self, Area};
use crate::picture::Reading;
use crate::store::{Fact, Key, Store, digest};

/// The longer side frames are read at. A fraction of a pixel here is under
/// a pixel of a 1080p frame.
const SIDE: u32 = 640;
/// Seconds of frames held at once when reading backwards.
const BACK: f64 = 2.0;
/// Read before a moment, so the frame on screen at it is among those read.
const LEAD: f64 = 0.25;
/// How far the difference between a head followed and a face found is
/// evened out, in seconds.
const EVEN: f64 = 0.2;
/// The share of a head's box that is followed: the face and not what is
/// behind the hair.
const INNER: f64 = 0.8;
/// A face found this lately says how large the head is, in seconds.
const LATELY: f64 = 1.0;
/// Faces found elsewhere this many frames running are where the head is.
const ELSEWHERE: usize = 5;

/// What to follow, and from when. Places are shares of the file's picture.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aim {
    /// Seconds into the file.
    pub at: f64,
    /// Its middle, across.
    pub x: f64,
    /// Its middle, down.
    pub y: f64,
    /// How wide it is.
    pub width: f64,
    /// How tall it is.
    pub height: f64,
    /// It is somebody's head: faces help.
    pub head: bool,
}

/// Where it is at a moment, by hand.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    /// Seconds into the file.
    pub at: f64,
    /// Its middle, across.
    pub x: f64,
    /// Its middle, down.
    pub y: f64,
}

/// Where it is in one frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    /// The frame, in seconds into the file.
    pub at: f64,
    /// Its middle, as shares of the picture.
    pub x: f64,
    /// The same down.
    pub y: f64,
    /// How large it is against [`Aim::at`]'s frame.
    pub scale: f64,
    /// How far it has turned since, clockwise radians, past a full turn
    /// where it went round.
    pub angle: f64,
    /// How sure, 0 to 1. At 0 it is not seen, and the place is the last.
    pub sure: f32,
}

/// One thing followed through a stretch of a file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    /// What was followed. Its place and size are as they were taken, which
    /// for a head is the face found there.
    pub aim: Aim,
    /// Every frame, in order.
    pub spots: Vec<Spot>,
}

impl Fact for Track {
    const KIND: &'static str = "track";
    const VERSION: u32 = 1;
}

impl Track {
    /// The frame on screen at a second of the file, if it was looked at.
    pub fn at(&self, seconds: f64) -> Option<&Spot> {
        let next = self.spots.partition_point(|s| s.at <= seconds + 1e-4);
        let spot = self.spots.get(next.checked_sub(1)?)?;
        let usual = self.interval();
        (seconds - spot.at <= 2.5 * usual).then_some(spot)
    }

    /// The usual time between two frames.
    fn interval(&self) -> f64 {
        let mut gaps: Vec<f64> = self.spots.windows(2).map(|w| w[1].at - w[0].at).collect();
        gaps.sort_by(f64::total_cmp);
        gaps.get(gaps.len() / 2).copied().unwrap_or(f64::MAX / 4.0)
    }

    /// The track called `name` of a file, if it was made on this machine.
    pub fn known(dirs: &AppDirs, path: &Path, name: &str) -> Option<Track> {
        Store::open(dirs).get(&Key::of(path).ok()?, name)
    }

    /// A thing in a still picture, which stays where it is: kept and named
    /// as one that was followed.
    pub fn still(dirs: &AppDirs, path: &Path, aim: Aim) -> Result<(String, Track), Halt> {
        let track = Track {
            aim: Aim { at: 0.0, ..aim },
            spots: vec![Spot {
                at: 0.0,
                x: aim.x,
                y: aim.y,
                scale: 1.0,
                angle: 0.0,
                sure: 1.0,
            }],
        };
        let asked = serde_json::to_vec(&track.aim).map_err(|e| e.to_string())?;
        let name = format!("s{}", digest(&asked));
        Store::open(dirs).put(&Key::of(path)?, &name, &track);
        Ok((name, track))
    }

    /// Follows `aim` from the file's second `from` to `to`, or reads what
    /// was found when just this was asked before. Its name comes with it,
    /// for [`Track::known`]. For a head
    /// that is not to go past the shot it is in. `threads` is the cores the job was given.
    #[allow(clippy::too_many_arguments)]
    pub fn of(
        dirs: &AppDirs,
        path: &Path,
        aim: Aim,
        fixes: &[Fix],
        (from, to): (f64, f64),
        threads: usize,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<(String, Track), Halt> {
        let store = Store::open(dirs);
        let key = Key::of(path)?;
        let asked = serde_json::to_vec(&(aim, fixes, from, to)).map_err(|e| e.to_string())?;
        let name = format!("t{}", digest(&asked));
        if let Some(track) = store.get(&key, &name) {
            return Ok((name, track));
        }
        let begun = std::time::Instant::now();
        let track = Track::find(path, aim, fixes, (from, to), threads, cancel, progress)?;
        log::info!(
            "footage: a {} followed through {} frames in {}",
            if aim.head { "head" } else { "point" },
            track.spots.len(),
            concat_log::span(begun.elapsed()),
        );
        store.put(&key, &name, &track);
        Ok((name, track))
    }

    /// The same without the store.
    pub fn find(
        path: &Path,
        aim: Aim,
        fixes: &[Fix],
        (from, to): (f64, f64),
        threads: usize,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<Track, Halt> {
        let (reading, _) = Reading::of(path, SIDE, threads)?;
        let faces = aim.head.then(Faces::new).transpose().map_err(Halt::from)?;
        let reader = Reader {
            path,
            reading,
            faces: faces.as_ref(),
            cancel,
        };
        let from = from.max(0.0).min(aim.at);
        let whole = (to - from).max(1e-3);
        let mut tell = |done: f64| progress((done / whole).clamp(0.0, 1.0) as f32);
        tell(0.0);

        // Onwards, from the frame on screen at the moment.
        let mut held: Option<Look> = None;
        let mut walk: Option<Walk> = None;
        let mut start: Option<Look> = None;
        let mut later: Vec<Fix> = fixes.iter().filter(|f| f.at > aim.at).copied().collect();
        later.sort_by(|a, b| a.at.total_cmp(&b.at));
        let mut begin = |look: Look, start: &mut Option<Look>| -> Result<Walk, Halt> {
            let walk = Walk::new(&look, reading.size, aim, later.drain(..).collect(), 1.0)?;
            *start = Some(look);
            Ok(walk)
        };
        reader.read((aim.at - LEAD).max(0.0), &mut |look| {
            if look.at <= aim.at + 1e-4 || (held.is_none() && walk.is_none()) {
                held = Some(look);
                return Ok(true);
            }
            if walk.is_none()
                && let Some(first) = held.take()
            {
                walk = Some(begin(first, &mut start)?);
            }
            if look.at >= to {
                return Ok(false);
            }
            tell(look.at - aim.at);
            if let Some(walk) = &mut walk {
                walk.see(&look);
            }
            Ok(true)
        })?;
        if walk.is_none()
            && let Some(first) = held.take()
        {
            walk = Some(begin(first, &mut start)?);
        }
        let (Some(onwards), Some(start)) = (walk, start) else {
            return Err(Halt::from(format!("{}: no picture there", path.display())));
        };
        let aim = onwards.aim;

        // And back, a couple of seconds of frames at a time.
        let mut earlier: Vec<Fix> = fixes.iter().filter(|f| f.at <= aim.at).copied().collect();
        earlier.sort_by(|a, b| b.at.total_cmp(&a.at));
        let mut back = Walk::new(&start, reading.size, aim, earlier.into(), -1.0)?;
        let mut reached = start.at;
        while reached > from + 1e-4 {
            let open = (reached - BACK).max(from);
            let mut looks: Vec<Look> = Vec::new();
            reader.read(open, &mut |look| {
                if look.at >= reached - 1e-4 {
                    return Ok(false);
                }
                // A decoder may begin a frame early; that one is the next
                // stretch's, or before all that was asked for.
                if look.at >= open - 1e-4 {
                    looks.push(look);
                }
                Ok(true)
            })?;
            for look in looks.iter().rev() {
                back.see(look);
            }
            reached = open;
            tell((to - aim.at).max(0.0) + aim.at - reached);
        }

        let mut spots = back.spots();
        spots.reverse();
        // The moment itself is in both.
        spots.pop();
        spots.extend(onwards.spots());
        even_out(&mut spots, aim.at);
        tell(whole);
        Ok(Track { aim, spots })
    }
}

/// Measured from the frame following began at, and turned past a full turn
/// rather than back round.
fn even_out(spots: &mut [Spot], at: f64) {
    let tau = std::f64::consts::TAU;
    for i in 1..spots.len() {
        let turn = spots[i].angle - spots[i - 1].angle;
        spots[i].angle -= (turn / tau).round() * tau;
    }
    let first = spots.partition_point(|s| s.at <= at + 1e-4);
    let Some(first) = first.checked_sub(1).map(|i| spots[i]) else {
        return;
    };
    for spot in spots {
        spot.scale /= first.scale.max(1e-6);
        spot.angle -= first.angle;
    }
}

/// One frame, as it is looked at.
struct Look {
    at: f64,
    grey: Vec<u8>,
    faces: Vec<Face>,
}

/// Reads frames for the following.
struct Reader<'a> {
    path: &'a Path,
    reading: Reading,
    faces: Option<&'a Faces>,
    cancel: &'a AtomicBool,
}

impl Reader<'_> {
    /// Every frame from `from` on, until `each` has had enough.
    fn read(
        &self,
        from: f64,
        each: &mut dyn FnMut(Look) -> Result<bool, Halt>,
    ) -> Result<(), Halt> {
        let told =
            |error: concat_media::Error| Halt::from(format!("{}: {error}", self.path.display()));
        let (w, h) = self.reading.size;
        let mut options = DecodeOptions::default().scaled_to(w, h);
        options = match self.reading.chip {
            Some(chip) => options.accelerated(chip),
            None => options
                .in_software()
                .threaded(self.reading.threads.min(usize::from(u16::MAX)) as u16),
        };
        if from > 0.0 {
            options = options.starting_at(Rational::approximate(from).unwrap_or(Rational::ZERO));
        }
        let mut decoder = Decoder::open(self.path, &options).map_err(told)?;
        let mut last: Option<f64> = None;
        while let Some(frame) = decoder.next_frame().map_err(told)? {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(Halt::Cancelled);
            }
            let at = decoder
                .position()
                .map(Rational::as_f64)
                .unwrap_or_else(|| last.map_or(from, |last| last + 1.0 / 30.0));
            last = Some(at);
            let faces = match self.faces {
                Some(faces) => faces.find(&frame).map_err(Halt::from)?,
                None => Vec::new(),
            };
            let look = Look {
                at,
                grey: grey(&frame),
                faces,
            };
            if !each(look)? {
                break;
            }
        }
        Ok(())
    }
}

fn grey(frame: &Frame) -> Vec<u8> {
    frame
        .pixels()
        .chunks_exact(4)
        .map(|p| ((u32::from(p[0]) * 77 + u32::from(p[1]) * 150 + u32::from(p[2]) * 29) >> 8) as u8)
        .collect()
}

/// A head as a face shows it, in the pixels frames are read at.
#[derive(Clone, Copy, Debug)]
struct Seen {
    x: f64,
    y: f64,
    tall: f64,
    /// How far it leans, where the eyes say: from the side they do not.
    angle: Option<f64>,
    sure: f32,
}

/// One frame as it was followed.
struct Raw {
    at: f64,
    pose: Similarity,
    sure: f32,
    /// Raised each time following starts again.
    run: usize,
    face: Option<Seen>,
}

/// The following in one direction.
struct Walk {
    follower: Follower,
    size: (usize, usize),
    /// What is followed, as it was taken.
    aim: Aim,
    /// The face it was taken from.
    first: Option<Seen>,
    fixes: VecDeque<Fix>,
    /// 1 onwards, -1 back.
    way: f64,
    raw: Vec<Raw>,
    run: usize,
    elsewhere: usize,
    /// The last frame in which it was surely itself, and not carried on from
    /// the one before.
    surely: usize,
    /// How tall the head was when a face was last found there, and when.
    lately: Option<(f64, f64)>,
}

impl Walk {
    fn new(
        look: &Look,
        (w, h): (u32, u32),
        mut aim: Aim,
        fixes: VecDeque<Fix>,
        way: f64,
    ) -> Result<Walk, Halt> {
        let size = (w as usize, h as usize);
        let (fw, fh) = (f64::from(w), f64::from(h));
        let first = if aim.head {
            let tall = aim.height * fh;
            nearest(look, size, (aim.x * fw, aim.y * fh), tall, 0.8)
        } else {
            None
        };
        if let Some(face) = &first {
            (aim.x, aim.y) = (face.x / fw, face.y / fh);
            aim.width *= face.tall / (aim.height * fh).max(1e-6);
            aim.height = face.tall / fh;
        }
        let inner = if aim.head { INNER } else { 1.0 };
        let half = (aim.width * fw / 2.0 * inner, aim.height * fh / 2.0 * inner);
        let follower = Follower::new(image(look, size), (aim.x * fw, aim.y * fh), half)
            .ok_or_else(|| {
                Halt::from(
                    "there is nothing to hold on to there: choose a place with some detail in it",
                )
            })?;
        let raw = vec![Raw {
            at: look.at,
            pose: follower.pose(),
            sure: 1.0,
            run: 0,
            face: first,
        }];
        Ok(Walk {
            follower,
            size,
            aim,
            first,
            fixes,
            way,
            raw,
            run: 0,
            elsewhere: 0,
            surely: 0,
            lately: first.map(|face| (look.at, face.tall)),
        })
    }

    fn see(&mut self, look: &Look) {
        let step = self.follower.step(image(look, self.size));
        let (mut pose, mut sure) = (step.pose, step.sure);
        let (w, h) = (self.size.0 as f64, self.size.1 as f64);

        let before = self.raw.last().map_or(look.at, |raw| raw.at);
        let gap = (look.at - before).abs();
        let due = |fix: &Fix| {
            if self.way > 0.0 {
                // On screen until the next frame.
                look.at + gap > fix.at + 1e-4
            } else {
                look.at <= fix.at + 1e-4
            }
        };
        let mut fixed = None;
        while self.fixes.front().is_some_and(due) {
            fixed = self.fixes.pop_front();
        }
        if let Some(fix) = fixed {
            let (x, y) = (fix.x * w, fix.y * h);
            if sure > 0.0 {
                let run = self.run;
                let began = self.raw.iter().position(|raw| raw.run == run);
                let off = [x - pose.tx, y - pose.ty, 0.0, 0.0];
                self.spread(began.unwrap_or(0), look.at, off);
            }
            pose = Similarity {
                tx: x,
                ty: y,
                ..pose
            };
            self.follower.put(pose);
            self.run += 1;
            self.raw.push(Raw {
                at: look.at,
                pose,
                sure: 1.0,
                run: self.run,
                face: None,
            });
            return;
        }

        if let Some(guess) = step.slipped {
            // Drift comes on little by little, and is taken out so.
            let off = [
                pose.tx - guess.tx,
                pose.ty - guess.ty,
                (pose.scale() / guess.scale().max(1e-9)).max(1e-9).ln(),
                turned(guess.angle(), pose.angle()),
            ];
            self.spread(self.surely, look.at, off);
        }

        let mut face = None;
        if let Some(first) = &self.first {
            let lost = sure == 0.0;
            // By the last face there and not by what is followed, which may
            // be what has gone wrong.
            let tall = match self.lately {
                Some((at, tall)) if (look.at - at).abs() < LATELY => tall,
                _ => first.tall * pose.scale().clamp(0.4, 2.5),
            };
            let near = nearest(
                look,
                self.size,
                (pose.tx, pose.ty),
                tall,
                if lost { 2.5 } else { 0.6 },
            );
            face = near;
            let off = near.is_some_and(|seen| {
                let grown = seen.tall / first.tall / pose.scale();
                let turn = seen
                    .angle
                    .zip(first.angle)
                    .map_or(0.0, |(now, then)| turned(pose.angle(), now - then));
                !(1.0 / 1.3..1.3).contains(&grown) || turn.abs() > 0.4
            });
            if off {
                // There, but not as large or as turned as is believed.
                self.elsewhere += 1;
            } else if near.is_some() {
                self.elsewhere = 0;
            } else if sure < 0.8 {
                // It holds on to something, and not surely: a face nearby
                // that stays is the head.
                face = nearest(look, self.size, (pose.tx, pose.ty), tall, 1.8);
                self.elsewhere = if face.is_some() {
                    self.elsewhere + 1
                } else {
                    0
                };
            }
            let again = lost || self.elsewhere >= ELSEWHERE;
            match face {
                Some(seen) if again => {
                    let angle = seen
                        .angle
                        .zip(first.angle)
                        .map_or(pose.angle(), |(now, then)| now - then);
                    pose = Similarity::new(angle, seen.tall / first.tall, seen.x, seen.y);
                    self.lately = Some((look.at, seen.tall));
                    if self.follower.put(pose) {
                        self.run += 1;
                        self.elsewhere = 0;
                        sure = seen.sure;
                    } else {
                        face = None;
                    }
                }
                Some(seen) if near.is_some() => self.lately = Some((look.at, seen.tall)),
                Some(_) => face = None,
                None => {}
            }
        }
        if step.sure > 0.0 && step.held {
            self.surely = self.raw.len();
        }
        self.raw.push(Raw {
            at: look.at,
            pose,
            sure,
            run: self.run,
            face,
        });
    }

    /// What this run was off by at `at`, taken out little by little from
    /// frame `from` on: how far right, down, larger (its logarithm) and
    /// turned.
    fn spread(&mut self, from: usize, at: f64, [dx, dy, grown, turn]: [f64; 4]) {
        let run = self.run;
        let Some(began) = self.raw.get(from).map(|raw| raw.at) else {
            return;
        };
        let long = (at - began).abs().max(1e-6);
        for raw in self.raw[from..].iter_mut().filter(|raw| raw.run == run) {
            let share = (raw.at - began).abs() / long;
            let pose = raw.pose;
            raw.pose = Similarity::new(
                pose.angle() + turn * share,
                pose.scale() * (grown * share).exp(),
                pose.tx + dx * share,
                pose.ty + dy * share,
            );
        }
    }

    /// The frames in the order they were seen, moved by the faces.
    fn spots(&self) -> Vec<Spot> {
        let (w, h) = (self.size.0 as f64, self.size.1 as f64);
        let off: Vec<Option<[Option<f64>; 4]>> = self
            .raw
            .iter()
            .map(|raw| {
                let (face, first) = (raw.face?, self.first?);
                let turn = face
                    .angle
                    .zip(first.angle)
                    .map(|(now, then)| turned(raw.pose.angle(), now - then));
                Some([
                    Some(face.x - raw.pose.tx),
                    Some(face.y - raw.pose.ty),
                    Some((face.tall / first.tall / raw.pose.scale()).ln()),
                    turn,
                ])
            })
            .collect();
        (0..self.raw.len())
            .map(|i| {
                let raw = &self.raw[i];
                let by: [f64; 4] = std::array::from_fn(|n| self.evened(&off, i, n));
                Spot {
                    at: raw.at,
                    x: (raw.pose.tx + by[0]) / w,
                    y: (raw.pose.ty + by[1]) / h,
                    scale: raw.pose.scale() * by[2].exp(),
                    angle: raw.pose.angle() + by[3],
                    sure: raw.sure,
                }
            })
            .collect()
    }

    /// Number `n` of what the faces are off by, evened out round frame `i`
    /// over its own run; past the last face, as it was there.
    fn evened(&self, off: &[Option<[Option<f64>; 4]>], i: usize, n: usize) -> f64 {
        let here = &self.raw[i];
        let (mut sum, mut weights) = (0.0, 0.0);
        let mut nearest: Option<(f64, f64)> = None;
        for way in [-1isize, 1] {
            let mut j = if way < 0 { i as isize } else { i as isize + 1 };
            while let Some(raw) = usize::try_from(j).ok().and_then(|j| self.raw.get(j)) {
                let away = (raw.at - here.at).abs();
                if raw.run != here.run || (away > 4.0 * EVEN && nearest.is_some()) {
                    break;
                }
                if let Some(value) = off[j as usize].and_then(|all| all[n]) {
                    let weight = (-0.5 * (away / EVEN).powi(2)).exp();
                    sum += weight * value;
                    weights += weight;
                    if nearest.is_none_or(|(had, _)| away < had) {
                        nearest = Some((away, value));
                    }
                }
                j += way;
            }
        }
        match nearest {
            Some((_, value)) if weights < 1e-3 => value,
            Some(_) => sum / weights,
            None => 0.0,
        }
    }
}

/// From one angle to another, the short way round.
fn turned(from: f64, to: f64) -> f64 {
    let turn = to - from;
    turn - (turn / std::f64::consts::TAU).round() * std::f64::consts::TAU
}

fn image(look: &Look, (width, height): (usize, usize)) -> Gray {
    Gray {
        width,
        height,
        data: look.grey.iter().map(|&v| f32::from(v)).collect(),
    }
}

/// The head nearest `middle`, no further than `reach` of its heights and
/// about as tall as `tall`. All in pixels.
fn nearest(
    look: &Look,
    (w, h): (usize, usize),
    middle: (f64, f64),
    tall: f64,
    reach: f64,
) -> Option<Seen> {
    let (w, h) = (w as f64, h as f64);
    look.faces
        .iter()
        .map(|face| {
            let Area {
                left,
                top,
                right,
                bottom,
            } = people::head_of_face(face);
            let across =
                |a: (f32, f32), b: (f32, f32)| (f64::from(b.0 - a.0) * w, f64::from(b.1 - a.1) * h);
            let (ex, ey) = across(face.eyes[0], face.eyes[1]);
            let wide = f64::from(right - left) * w;
            Seen {
                x: f64::from(left + right) / 2.0 * w,
                y: f64::from(top + bottom) / 2.0 * h,
                tall: f64::from(bottom - top) * h,
                angle: (ex.hypot(ey) > 0.25 * wide).then(|| ey.atan2(ex)),
                sure: face.sure,
            }
        })
        .map(|seen| {
            let away = (seen.x - middle.0).hypot(seen.y - middle.1) / tall.max(1e-6);
            (away, seen)
        })
        .filter(|(away, seen)| {
            *away <= reach && (1.0 / 1.8..1.8).contains(&(seen.tall / tall.max(1e-6)))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, seen)| seen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::{self, Place};

    const W: usize = 640;
    const H: usize = 360;
    const FPS: f64 = 30.0;

    /// Where the thing is at a second: its middle in pixels, size, turn.
    fn truth(t: f64) -> (f64, f64, f64, f64) {
        (
            170.0 + 90.0 * t,
            180.0 + 60.0 * (2.0 * t).sin(),
            1.0 + 0.15 * t,
            0.2 * t,
        )
    }

    /// A film of a round thing over a place the camera slides along, `gone`
    /// between two seconds.
    fn film(name: &str, seconds: f64, gone: (f64, f64)) -> std::path::PathBuf {
        let path = synthetic::folder(name).join("film.mp4");
        let (behind, thing) = (Place::new(5, 1200, 700), Place::new(9, 200, 200));
        let count = (seconds * FPS) as usize;
        synthetic::write(&path, count, "veryfast", &mut |i| {
            let t = i as f64 / FPS;
            let (cx, cy, scale, angle) = truth(t);
            let (sin, cos) = angle.sin_cos();
            let mut frame = behind.view(100.0 + 40.0 * t, 60.0, 1.0, W as u32, H as u32);
            for (k, px) in frame.pixels_mut().chunks_exact_mut(4).enumerate() {
                let (x, y) = ((k % W) as f64, (k / W) as f64);
                let (dx, dy) = (x - cx, y - cy);
                let (qx, qy) = ((cos * dx + sin * dy) / scale, (cos * dy - sin * dx) / scale);
                if qx.hypot(qy) < 45.0 && !(gone.0..gone.1).contains(&t) {
                    px[..3].copy_from_slice(&thing.at(100.0 + qx, 100.0 + qy));
                }
            }
            frame
        });
        path
    }

    fn aim(at: f64) -> Aim {
        let (x, y, scale, _) = truth((at * FPS + 1e-6).floor() / FPS);
        Aim {
            at,
            x: x / W as f64,
            y: y / H as f64,
            width: 70.0 * scale / W as f64,
            height: 70.0 * scale / H as f64,
            head: false,
        }
    }

    fn follow(path: &Path, aim: Aim, fixes: &[Fix], span: (f64, f64)) -> Track {
        let go = AtomicBool::new(false);
        Track::find(path, aim, fixes, span, 2, &go, &mut |_| {}).expect("followed")
    }

    #[test]
    fn a_thing_is_followed_both_ways_and_a_gap_is_said() {
        let path = film("follow-both", 3.0, (2.0, 2.4));
        let from = 1.31;
        let track = follow(&path, aim(from), &[], (0.0, 3.0));
        assert_eq!(track.spots.len(), 90, "every frame once");
        assert!(track.spots.windows(2).all(|w| w[0].at < w[1].at));
        let first = truth((from * FPS).floor() / FPS);
        for spot in &track.spots {
            let (x, y, scale, angle) = truth(spot.at);
            let gone = (2.0 - 1e-4..2.4 - 1e-4).contains(&spot.at);
            assert_eq!(spot.sure == 0.0, gone, "{spot:?}");
            if !gone {
                let off = (spot.x * W as f64 - x).hypot(spot.y * H as f64 - y);
                assert!(off < 1.5, "{off} px off: {spot:?}");
                assert!(
                    (spot.scale / (scale / first.2) - 1.0).abs() < 0.03,
                    "{spot:?}"
                );
                assert!((spot.angle - (angle - first.3)).abs() < 0.04, "{spot:?}");
            }
        }
        // Between two frames, the one on screen; past the end, none.
        assert_eq!(
            track.at(1.0 + 0.5 / FPS).map(|s| s.at),
            track.at(1.0).map(|s| s.at)
        );
        assert!(track.at(9.0).is_none());
    }

    #[test]
    fn put_right_by_hand_it_does_not_jump() {
        let path = film("follow-fixed", 1.5, (9.0, 9.0));
        // Told at one second that it is 12 pixels further right.
        let (x, y, _, _) = truth(1.0);
        let fix = Fix {
            at: 1.0,
            x: (x + 12.0) / W as f64,
            y: y / H as f64,
        };
        let track = follow(&path, aim(0.0), &[fix], (0.0, 1.5));
        let off = |t: f64| {
            track
                .at(t)
                .map_or(f64::NAN, |s| s.x * W as f64 - truth(s.at).0)
        };
        assert!(off(0.0).abs() < 1.0);
        assert!((off(0.5) - 6.0).abs() < 2.0, "{}", off(0.5));
        assert!((off(1.0) - 12.0).abs() < 1.0, "{}", off(1.0));
        assert!((off(1.4) - 12.0).abs() < 3.0, "{}", off(1.4));
    }

    #[test]
    fn it_can_be_stopped() {
        let path = film("follow-stopped", 0.5, (9.0, 9.0));
        let stop = AtomicBool::new(true);
        let went = Track::find(&path, aim(0.0), &[], (0.0, 0.5), 1, &stop, &mut |_| {});
        assert!(matches!(went, Err(Halt::Cancelled)));
    }
}
