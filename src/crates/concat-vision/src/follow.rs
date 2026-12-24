// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! One thing followed through a run of frames: where it went, how much
//! larger it got, how far it turned, and whether it is still there.
//!
//! The thing is a patch of the picture round a point. Two measurements
//! hold on to it, and each covers for the other:
//!
//! - **Flow.** Corners inside the patch are followed into the next frame
//!   and back ([`Pyramid::flow`]), and one similarity is fitted to those
//!   that agree. It copes with a face that turns or a sign that catches
//!   the light, but every step's small error is added to the last.
//! - **Likeness.** The patch as it was when following began is laid over
//!   the new frame and moved until it fits best. It has no memory and so
//!   no drift, but works only while the thing looks as it did. A second
//!   patch, taken again as the thing changes, carries on from there.
//!
//! Likeness is judged square by square: when something passes in front,
//! some squares stop fitting while the others fit as well as ever. Those
//! are left out, and neither the later patch nor new corners are taken
//! from them, so the follower stays with the thing and does not leave with
//! what crossed it. With too few squares left, or no flow that agrees, the
//! thing is lost. It is then looked for, further out the longer it is
//! gone, and only a clear and single match counts as found: saying "lost"
//! is worth more than a wrong place said surely.

use crate::stabilize::fit::{self, Pair, Similarity};
use crate::stabilize::track::{Gray, Pyramid};

/// Samples across a patch, and across the small one a search uses.
const FINE: usize = 32;
const COARSE: usize = 16;
/// Squares across a patch that likeness is judged in.
const SQUARES: usize = 4;
/// The least half-width a patch has, in pixels: under it there is nothing
/// in it to see.
pub const LEAST_HALF: f64 = 7.0;
/// A patch whose brightness varies less than this is a bare wall.
const PLAIN: f32 = 3.0;
/// Corners followed at once.
const CORNERS: usize = 48;
/// Fewer agreeing than this say nothing on their own.
const FEW: usize = 6;
/// A corner agrees when it lands this near where the fit sends it, pixels.
const AGREE: f64 = 1.2;
/// A corner that does not come back this near its start was lost, pixels.
const RETURN: f32 = 0.7;
/// This alike is the same thing, looking the same.
const ALIKE: f32 = 0.8;
/// This alike is still the thing, changed.
const RATHER: f32 = 0.62;
/// This alike is enough to say it is found again.
const FOUND: f32 = 0.84;
/// How much better than the next best place a find must be.
const CLEAR: f32 = 0.06;
/// The share of a patch's squares that must still be seen.
const SEEN: f32 = 0.4;
/// The most it grows or shrinks, and turns, from one frame to the next.
const GROWS: f64 = 1.25;
const TURNS: f64 = 0.45;
/// Looks kept besides the first and the latest, and the frames between two.
const LOOKS: usize = 5;
const APART: usize = 12;
/// How often, in frames, the first look is searched for close by while only
/// later ones fit.
const AGAIN: usize = 8;
/// Frames for which what no longer looks like the thing must have moved
/// with it to be a part of it that changed, and not something in front.
const WITH_IT: usize = 5;
/// The most places a search tries.
const PLACES: f64 = 9000.0;

/// Where the thing is in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// From the patch as it was when following began to this frame: a
    /// point `q` pixels from the patch's middle is at `pose.apply(q)`.
    pub pose: Similarity,
    /// How sure, above 0 to 1; 0 when it is not seen, and `pose` is where
    /// it last was.
    pub sure: f32,
    /// It looks as it did at an earlier time again, so what had been added
    /// up since is known to be off: this is where that alone would have put
    /// it, `pose` is where it is.
    pub slipped: Option<Similarity>,
    /// It looks as it did at an earlier time, and nothing has drifted.
    pub held: bool,
}

/// Samples of a picture over a patch, evened out to compare.
#[derive(Clone)]
struct Patch {
    side: usize,
    /// Half the patch, in pixels of the frame it was taken from.
    half: (f64, f64),
    values: Vec<f32>,
    /// Which samples count: those in the ellipse the patch holds.
    counts: Vec<bool>,
    /// Slopes across and down, a pixel of the patch's own.
    across: Vec<f32>,
    down: Vec<f32>,
    /// How much it varies.
    spread: f32,
}

impl Patch {
    /// The patch `half` pixels to each side of its middle, seen at `pose`.
    fn take(image: &Pyramid, pose: &Similarity, half: (f64, f64), side: usize) -> Patch {
        let values = read(image, pose, half, side);
        let counts: Vec<bool> = (0..side * side)
            .map(|k| {
                let (u, v) = place(k, side);
                u * u + v * v <= 1.1
            })
            .collect();
        let step = (2.0 * half.0 / side as f64, 2.0 * half.1 / side as f64);
        let at = |x: usize, y: usize| values[y * side + x];
        let mut across = vec![0.0; side * side];
        let mut down = vec![0.0; side * side];
        for y in 0..side {
            for x in 0..side {
                let (l, r) = (x.saturating_sub(1), (x + 1).min(side - 1));
                let (t, b) = (y.saturating_sub(1), (y + 1).min(side - 1));
                across[y * side + x] = (at(r, y) - at(l, y)) / ((r - l) as f32 * step.0 as f32);
                down[y * side + x] = (at(x, b) - at(x, t)) / ((b - t) as f32 * step.1 as f32);
            }
        }
        let (_, spread) = level(&values, |k| counts[k]);
        Patch {
            side,
            half,
            values,
            counts,
            across,
            down,
            spread,
        }
    }

    /// The square sample `k` is in.
    fn square(&self, k: usize) -> usize {
        let (x, y) = (k % self.side, k / self.side);
        (y * SQUARES / self.side) * SQUARES + x * SQUARES / self.side
    }

    /// How alike this and what is seen at `pose` are over the squares in
    /// `use_`, and which squares still show it.
    fn compare(&self, image: &Pyramid, pose: &Similarity) -> Likeness {
        let seen = read(image, pose, self.half, self.side);
        let mut shown = [true; SQUARES * SQUARES];
        // Judged against the light of all of it, then against that of the
        // squares that fitted, so what covers a part does not tint the rest.
        for _ in 0..3 {
            let used = |k: usize| self.counts[k] && shown[self.square(k)];
            let ((a, sa), (b, sb)) = (level(&self.values, used), level(&seen, used));
            if sa < 1e-3 || sb < 1e-3 {
                break;
            }
            // The light changes; a patch does not turn five times flatter.
            let gain = (sa / sb).clamp(0.4, 2.5);
            let mut off = [0.0f32; SQUARES * SQUARES];
            let mut of = [0usize; SQUARES * SQUARES];
            for k in (0..seen.len()).filter(|&k| self.counts[k]) {
                let square = self.square(k);
                let d = (self.values[k] - a) - gain * (seen[k] - b);
                off[square] += d * d;
                of[square] += 1;
            }
            let mut now = shown;
            for (square, now) in now.iter_mut().enumerate() {
                let rms = (off[square] / of[square].max(1) as f32).sqrt();
                *now = of[square] > 0 && rms < 0.75 * self.spread.max(PLAIN);
            }
            if now == shown || !now.iter().any(|&s| s) {
                shown = now;
                break;
            }
            shown = now;
        }
        let there: usize = (0..shown.len())
            .filter(|&s| (0..self.values.len()).any(|k| self.counts[k] && self.square(k) == s))
            .count();
        let left = shown.iter().filter(|&&s| s).count();
        let alike = |used: &dyn Fn(usize) -> bool| correlation(&self.values, &seen, used);
        Likeness {
            whole: alike(&|k| self.counts[k]),
            part: alike(&|k| self.counts[k] && shown[self.square(k)]),
            share: left as f32 / there.max(1) as f32,
            shown,
        }
    }

    /// `pose` moved until this fits what is seen there, or `None` when it
    /// runs away: the patch is slid, turned and sized under the picture,
    /// which leaves its slopes to be worked out once.
    fn fit(&self, image: &Pyramid, pose: &Similarity) -> Option<Similarity> {
        let mut pose = *pose;
        let first = pose;
        let reach = self.half.0.max(self.half.1);
        let mut shown = self.compare(image, &pose).shown;
        for turn in 0..14 {
            if turn % 4 == 3 {
                shown = self.compare(image, &pose).shown;
            }
            let used = |k: usize| self.counts[k] && shown[self.square(k)];
            let seen = read(image, &pose, self.half, self.side);
            let ((a, sa), (b, sb)) = (level(&self.values, used), level(&seen, used));
            if sa < 1e-3 || sb < 1e-3 {
                return None;
            }
            let gain = sa / sb;
            let mut m = [[0.0f64; 4]; 4];
            let mut v = [0.0f64; 4];
            for k in (0..seen.len()).filter(|&k| used(k)) {
                let (u, w) = place(k, self.side);
                let (x, y) = (u * self.half.0, w * self.half.1);
                let (gx, gy) = (f64::from(self.across[k]), f64::from(self.down[k]));
                // Growing, turning (each at the patch's rim), across, down.
                let j = [(gx * x + gy * y) / reach, (gy * x - gx * y) / reach, gx, gy];
                let miss = f64::from(gain * (seen[k] - b) - (self.values[k] - a));
                // A sample far off is something else in the way.
                let far = 0.6 * f64::from(self.spread.max(PLAIN));
                let weight = if miss.abs() > far {
                    far / miss.abs()
                } else {
                    1.0
                };
                for r in 0..4 {
                    v[r] += weight * j[r] * miss;
                    for c in 0..4 {
                        m[r][c] += weight * j[r] * j[c];
                    }
                }
            }
            let d = solve(m, v)?;
            // How the patch would have to move to look like what is seen:
            // the pose takes the step back.
            let step = Similarity {
                a: 1.0 + d[0] / reach,
                b: d[1] / reach,
                tx: d[2],
                ty: d[3],
            };
            pose = step.inverse().then(&pose);
            if !pose.is_finite() || pose.scale() < 0.02 {
                return None;
            }
            if d.iter().all(|d| d.abs() < 0.01) {
                break;
            }
        }
        let (dx, dy) = (pose.tx - first.tx, pose.ty - first.ty);
        let grown = pose.scale() / first.scale().max(1e-9);
        (dx.hypot(dy) < 0.7 * reach * first.scale()
            && (1.0 / 1.6..1.6).contains(&grown)
            && angle_between(&first, &pose).abs() < 0.7)
            .then_some(pose)
    }
}

/// How alike a patch and a place are.
struct Likeness {
    /// Over all of it, -1 to 1.
    whole: f32,
    /// Over the squares that still show it.
    part: f32,
    /// The share of squares that do.
    share: f32,
    shown: [bool; SQUARES * SQUARES],
}

impl Likeness {
    /// One number for it: what is seen fits, and enough is seen.
    fn sure(&self) -> f32 {
        if self.share < SEEN {
            return self.whole.max(0.0) * 0.5;
        }
        self.whole.max(self.part * (0.7 + 0.3 * self.share))
    }
}

/// Sample `k`'s place in a patch, -1 to 1 each way.
fn place(k: usize, side: usize) -> (f64, f64) {
    let at = |i: usize| (i as f64 + 0.5) / side as f64 * 2.0 - 1.0;
    (at(k % side), at(k / side))
}

/// A patch read off a picture, from the halving whose pixels are about as
/// large as its samples.
fn read(image: &Pyramid, pose: &Similarity, half: (f64, f64), side: usize) -> Vec<f32> {
    let step = 2.0 * half.0.max(half.1) / side as f64 * pose.scale();
    let halvings = (step.max(1.0).log2().round() as usize).min(image.sizes() - 1);
    let from = image.halved(halvings);
    let shrink = 1.0 / (1u32 << halvings) as f64;
    (0..side * side)
        .map(|k| {
            let (u, v) = place(k, side);
            let (x, y) = pose.apply((u * half.0, v * half.1));
            from.sample((x * shrink) as f32, (y * shrink) as f32)
        })
        .collect()
}

/// The mean of the values in use, and how far they stray from it.
fn level(values: &[f32], used: impl Fn(usize) -> bool) -> (f32, f32) {
    let (mut n, mut sum, mut squares) = (0.0f64, 0.0f64, 0.0f64);
    for (k, value) in values.iter().enumerate() {
        if used(k) {
            let value = f64::from(*value);
            n += 1.0;
            sum += value;
            squares += value * value;
        }
    }
    if n < 1.0 {
        return (0.0, 0.0);
    }
    let mean = sum / n;
    (
        mean as f32,
        (squares / n - mean * mean).max(0.0).sqrt() as f32,
    )
}

/// How two patches go together over the samples in use, -1 to 1.
fn correlation(a: &[f32], b: &[f32], used: &dyn Fn(usize) -> bool) -> f32 {
    let ((ma, sa), (mb, sb)) = (level(a, used), level(b, used));
    if sa < 1e-3 || sb < 1e-3 {
        return 0.0;
    }
    let (mut n, mut sum) = (0.0f64, 0.0f64);
    for k in (0..a.len()).filter(|&k| used(k)) {
        n += 1.0;
        sum += f64::from((a[k] - ma) * (b[k] - mb));
    }
    (sum / n.max(1.0)) as f32 / (sa * sb)
}

/// Four equations in four unknowns, or `None` when they do not settle it.
fn solve(mut m: [[f64; 4]; 4], mut v: [f64; 4]) -> Option<[f64; 4]> {
    let size = (0..4).map(|i| m[i][i]).fold(0.0, f64::max);
    if size <= 0.0 {
        return None;
    }
    for (i, row) in m.iter_mut().enumerate() {
        row[i] += size * 1e-6;
    }
    for i in 0..4 {
        let best = (i..4).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs()))?;
        m.swap(i, best);
        v.swap(i, best);
        if m[i][i].abs() < size * 1e-9 {
            return None;
        }
        let row = m[i];
        for r in i + 1..4 {
            let by = m[r][i] / row[i];
            for (cell, from) in m[r].iter_mut().zip(row) {
                *cell -= by * from;
            }
            v[r] -= by * v[i];
        }
    }
    for i in (0..4).rev() {
        for c in i + 1..4 {
            v[i] -= m[i][c] * v[c];
        }
        v[i] /= m[i][i];
    }
    v.iter().all(|x| x.is_finite()).then_some(v)
}

/// How far `b` is turned from `a`, the short way round.
fn angle_between(a: &Similarity, b: &Similarity) -> f64 {
    let turn = b.angle() - a.angle();
    turn - (turn / std::f64::consts::TAU).round() * std::f64::consts::TAU
}

/// Follows one thing through a run of frames, one frame at a time. It does
/// not know which way the frames run: a run read backwards is followed as
/// well as one read forwards.
pub struct Follower {
    /// The patch as it was when following began, or was last put right.
    first: [Patch; 2],
    /// Where that was, as a pose of `first`.
    at_first: Similarity,
    /// The patch as it looked lately, and the pose it was taken at.
    late: [Patch; 2],
    at_late: Similarity,
    /// How it looked in between, the oldest first: a head that turns and
    /// turns back is known again by these, and what drifted is put right.
    looks: Vec<[Patch; 2]>,
    /// Its size and turn when an old look last fitted.
    held: Similarity,
    /// Frames since then, and since a look was kept.
    adrift: usize,
    kept: usize,
    /// Something is in front of a good part of it.
    covered: bool,
    half: (f64, f64),
    before: Pyramid,
    points: Vec<(f32, f32)>,
    /// Corners where it no longer looks like itself, and the frames for
    /// which they have moved with it all the same.
    unlike: Vec<(f32, f32)>,
    with_it: usize,
    pose: Similarity,
    /// How it went from the last frame but one to the last.
    pace: (f64, f64),
    /// Frames since it was seen.
    gone: usize,
}

impl Follower {
    /// Begins with the thing `half` pixels to each side of `middle` in the
    /// picture. `None` when there is nothing there to hold on to: a bare
    /// wall, a patch of sky, a place outside the picture.
    pub fn new(image: Gray, middle: (f64, f64), half: (f64, f64)) -> Option<Follower> {
        let image = Pyramid::of(image);
        let pose = Similarity::new(0.0, 1.0, middle.0, middle.1);
        let half = (half.0.max(LEAST_HALF), half.1.max(LEAST_HALF));
        let first = both(&image, &pose, half);
        let (w, h) = (image.base().width as f64, image.base().height as f64);
        let inside = middle.0 >= 0.0 && middle.1 >= 0.0 && middle.0 < w && middle.1 < h;
        if !inside || first[0].spread < PLAIN {
            return None;
        }
        let mut follower = Follower {
            late: first.clone(),
            first,
            at_first: pose,
            at_late: pose,
            looks: Vec::new(),
            held: pose,
            adrift: 0,
            kept: 0,
            covered: false,
            half,
            before: image,
            points: Vec::new(),
            unlike: Vec::new(),
            with_it: 0,
            pose,
            pace: (0.0, 0.0),
            gone: 0,
        };
        follower.top_up(None);
        Some(follower)
    }

    /// Where it is, or last was.
    pub fn pose(&self) -> Similarity {
        self.pose
    }

    /// Puts the thing at `pose` in the frame last seen, whatever was found
    /// there, and takes how it looks there for how it looks. `false`, and
    /// nothing changed, when there is nothing there to hold on to.
    pub fn put(&mut self, pose: Similarity) -> bool {
        let first = both(&self.before, &pose, self.half);
        if first[0].spread < PLAIN {
            return false;
        }
        self.late = first.clone();
        self.first = first;
        self.at_first = pose;
        self.at_late = pose;
        self.looks.clear();
        self.held = pose;
        self.adrift = 0;
        self.kept = 0;
        self.covered = false;
        self.pose = pose;
        self.pace = (0.0, 0.0);
        self.gone = 0;
        self.points.clear();
        self.with_it = 0;
        self.top_up(None);
        true
    }

    /// The next frame: where the thing is in it.
    pub fn step(&mut self, image: Gray) -> Step {
        let next = Pyramid::of(image);
        let mut slipped = None;
        let found = if self.gone == 0 {
            match self.follow(&next) {
                Some((pose, likeness, sure, off)) => {
                    slipped = off;
                    Some((pose, likeness, sure))
                }
                // A move too quick for the flow: a look round where it was
                // going, before it is given up for lost.
                None => self.look(&next, &self.pose, 1.6),
            }
        } else {
            // Further out the longer it is gone, and not every frame once
            // the search is wide.
            let reach = 1.6 + 0.35 * self.gone as f64;
            (self.gone < 8 || self.gone.is_multiple_of(3))
                .then(|| {
                    // As large as when it was last surely itself.
                    let from = like(&self.pose, &self.held);
                    self.look(&next, &from, reach)
                })
                .flatten()
        };
        self.before = next;
        match found {
            Some((pose, likeness, sure)) => {
                self.pace = if self.gone == 0 {
                    (pose.tx - self.pose.tx, pose.ty - self.pose.ty)
                } else {
                    (0.0, 0.0)
                };
                if self.gone > 0 {
                    self.adrift = 0;
                    self.held = pose;
                }
                self.pose = pose;
                self.gone = 0;
                self.covered = likeness.as_ref().is_some_and(|l| l.share < 0.7);
                self.top_up(likeness.as_ref());
                Step {
                    pose,
                    sure,
                    slipped,
                    held: self.adrift == 0,
                }
            }
            None => {
                self.gone += 1;
                self.points.clear();
                self.unlike.clear();
                self.with_it = 0;
                Step {
                    pose: self.pose,
                    sure: 0.0,
                    slipped: None,
                    held: false,
                }
            }
        }
    }

    /// The thing followed into `next` from the frame before: its place, how
    /// it looks there, how sure, and [`Step::slipped`].
    #[allow(clippy::type_complexity)]
    fn follow(
        &mut self,
        next: &Pyramid,
    ) -> Option<(Similarity, Option<Likeness>, f32, Option<Similarity>)> {
        let (w, h) = (next.base().width as f64, next.base().height as f64);
        let flowed = |points: &[(f32, f32)]| -> Vec<Pair> {
            points
                .iter()
                .filter_map(|&from| {
                    let to = self.before.flow(next, from)?;
                    let back = next.flow(&self.before, to)?;
                    let off = (back.0 - from.0).hypot(back.1 - from.1);
                    let wide = |p: (f32, f32)| (f64::from(p.0), f64::from(p.1));
                    (off <= RETURN).then_some((wide(from), wide(to)))
                })
                .collect()
        };
        let pairs = flowed(&self.points);
        let agreed = fit::ransac(&pairs, AGREE, FEW).filter(|robust| {
            let s = robust.similarity;
            (1.0 / GROWS..GROWS).contains(&s.scale()) && s.angle().abs() < TURNS
        });
        // How many of the corners there were say so.
        let strong = agreed.as_ref().map_or(0.0, |robust| {
            robust.count() as f32 / self.points.len().max(FEW) as f32
        });
        // A face that turns stops looking like itself just as one that is
        // covered does. But it goes on moving as one, and a hand in front
        // goes its own way. While nothing moves there is no telling.
        if let Some(robust) = &agreed {
            let there = flowed(&self.unlike);
            let went = |(x, y): (f64, f64), to: (f64, f64)| {
                let at = robust.similarity.apply((x, y));
                (at.0 - to.0).hypot(at.1 - to.1)
            };
            let moved = pairs.iter().map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1));
            let moved = moved.sum::<f64>() / pairs.len().max(1) as f64;
            let with = there.iter().filter(|(a, b)| went(*a, *b) <= AGREE).count();
            if with * 10 < there.len().max(self.unlike.len() / 2) * 7 {
                self.with_it = 0;
            } else if with >= FEW / 2 && moved > 0.5 {
                self.with_it += 1;
            }
        }
        // Its size and turn are only as good as the number that agree: some
        // of the corners are on what is behind it.
        let trust = f64::from(((strong - 0.45) / 0.45).clamp(0.0, 1.0));
        let guess = match &agreed {
            Some(robust) => tempered(&self.pose, &self.pose.then(&robust.similarity), trust),
            None if !pairs.is_empty() => {
                let middle = |of: &dyn Fn(&Pair) -> f64| {
                    let mut all: Vec<f64> = pairs.iter().map(of).collect();
                    all.sort_by(f64::total_cmp);
                    all[all.len() / 2]
                };
                Similarity {
                    tx: self.pose.tx + middle(&|(a, b)| b.0 - a.0),
                    ty: self.pose.ty + middle(&|(a, b)| b.1 - a.1),
                    ..self.pose
                }
            }
            None => Similarity {
                tx: self.pose.tx + self.pace.0,
                ty: self.pose.ty + self.pace.1,
                ..self.pose
            },
        };
        // Mostly out of the picture is out of it.
        if guess.tx < 0.0 || guess.ty < 0.0 || guess.tx > w - 1.0 || guess.ty > h - 1.0 {
            return None;
        }
        self.adrift += 1;
        self.kept += 1;
        let fitted = |patch: &Patch| {
            let pose = patch.fit(next, &guess)?;
            let likeness = patch.compare(next, &pose);
            Some((pose, likeness))
        };
        // As it was at first, or at any time since, the earliest first: if
        // it looks so again, nothing drifts.
        let mut again = fitted(&self.first[0]).filter(|(_, l)| l.sure() >= ALIKE);
        if again.is_none() && self.adrift.is_multiple_of(AGAIN) {
            // Too far off by now for a fit to slide back.
            again = self
                .look_for(next, &self.first, &like(&guess, &self.held), 0.3)
                .filter(|(_, l)| l.whole >= FOUND);
        }
        let again = again.or_else(|| {
            self.looks.iter().find_map(|look| {
                // Not worth a fit when it looks like nothing of the kind.
                if look[1].compare(next, &guess).whole < 0.4 {
                    return None;
                }
                fitted(&look[0]).filter(|(_, l)| l.whole >= FOUND)
            })
        });
        if let Some((pose, likeness)) = again {
            let sure = likeness.sure().min(1.0);
            // The late patch keeps up, so it is there when this one fails.
            if likeness.share >= 0.9 {
                self.take_late(next, &pose);
            }
            let slipped = (self.adrift > 1).then_some(guess);
            self.adrift = 0;
            self.held = pose;
            return Some((pose, Some(likeness), sure, slipped));
        }
        // As it was lately.
        if let Some((pose, likeness)) = fitted(&self.late[0])
            && likeness.sure() >= RATHER
        {
            let sure = likeness.sure().min(1.0);
            let pose = tempered(&self.pose, &pose, trust);
            // Taken again as it changes, but not while something covers a
            // part of it; and with the corners' word that it is the thing.
            let its_own = likeness.share >= 0.8 || self.with_it >= WITH_IT;
            if its_own && likeness.whole < 0.93 && strong >= 0.4 {
                self.take_late(next, &pose);
                if self.kept >= APART {
                    self.kept = 0;
                    if self.looks.len() == LOOKS {
                        // The middle goes: what is old holds against drift,
                        // what is new is likelier to be seen again.
                        self.looks.remove(LOOKS / 2);
                    }
                    self.looks.push(self.late.clone());
                }
            }
            return Some((pose, Some(likeness), sure * 0.95, None));
        }
        // It looks like none of them, but its corners move as one: it
        // turned. Not when something was in front, which moves as one too.
        let covered = self.covered && self.with_it < WITH_IT;
        if strong >= 0.6 && !covered && self.points.len() >= 2 * FEW {
            self.take_late(next, &guess);
            return Some((guess, None, 0.5 + 0.3 * strong, None));
        }
        None
    }

    fn take_late(&mut self, image: &Pyramid, pose: &Similarity) {
        let late = both(image, pose, self.half);
        if late[0].spread >= PLAIN {
            self.late = late;
            self.at_late = *pose;
        }
    }

    /// One look searched for round `from`, a little smaller and larger too.
    fn look_for(
        &self,
        next: &Pyramid,
        look: &[Patch; 2],
        from: &Similarity,
        reach: f64,
    ) -> Option<(Similarity, Likeness)> {
        let rough = search(next, &look[1], from, reach)?;
        let pose = look[1].fit(next, &rough)?;
        let pose = look[0].fit(next, &pose)?;
        let likeness = look[0].compare(next, &pose);
        Some((pose, likeness))
    }

    /// The thing looked for within `reach` of its own sizes from `from`, by
    /// how it looked at first, in between and last.
    fn look(
        &self,
        next: &Pyramid,
        from: &Similarity,
        reach: f64,
    ) -> Option<(Similarity, Option<Likeness>, f32)> {
        let mut best: Option<(Similarity, Likeness, f32)> = None;
        let same =
            (self.at_late.tx - self.at_first.tx).hypot(self.at_late.ty - self.at_first.ty) < 1e-9;
        let late = (!same).then_some(&self.late);
        // One in between a frame, so a long search costs no more than that.
        let between = self.looks.get(self.gone % LOOKS);
        for look in [Some(&self.first), between, late].into_iter().flatten() {
            let Some((pose, likeness)) = self.look_for(next, look, from, reach) else {
                continue;
            };
            // All of it, and not a part that happens to fit.
            let sure = likeness.whole;
            if sure >= FOUND && best.as_ref().is_none_or(|(_, _, had)| sure > *had) {
                best = Some((pose, likeness, sure));
            }
        }
        best.map(|(pose, likeness, sure)| (pose, Some(likeness), sure))
    }

    /// Corners inside the thing where there are too few, but none where
    /// something is in front of it.
    fn top_up(&mut self, likeness: Option<&Likeness>) {
        let back = self.pose.inverse();
        let half = self.half;
        // Whether a corner is on it, and where it looks like itself.
        let on_it = |p: &(f32, f32)| {
            let (x, y) = back.apply((f64::from(p.0), f64::from(p.1)));
            let (u, v) = (x / half.0, y / half.1);
            if u * u + v * v > 1.0 {
                return None;
            }
            let square = |t: f64| (((t + 1.0) / 2.0 * SQUARES as f64) as usize).min(SQUARES - 1);
            Some(likeness.is_none_or(|l| l.shown[square(v) * SQUARES + square(u)]))
        };
        // Fresh ones each frame: a corner is only ever carried one step, so
        // none is left behind on what is not the thing.
        let reach = half.0.max(half.1) * self.pose.scale();
        let cell = ((reach / 3.0) as usize).clamp(6, 60);
        let near = |p: &(f32, f32)| {
            (f64::from(p.0) - self.pose.tx).abs() <= reach
                && (f64::from(p.1) - self.pose.ty).abs() <= reach
        };
        let (mut points, mut unlike) = (Vec::new(), Vec::new());
        for p in self
            .before
            .corners(cell, 3, (cell as f32 / 3.0).max(2.0), &[])
        {
            match near(&p).then(|| on_it(&p)).flatten() {
                Some(true) => points.push(p),
                Some(false) => unlike.push(p),
                None => {}
            }
        }
        for some in [&mut points, &mut unlike] {
            if some.len() > CORNERS {
                let every = some.len() as f64 / CORNERS as f64;
                *some = (0..CORNERS)
                    .map(|i| some[(i as f64 * every) as usize])
                    .collect();
            }
        }
        self.points = points;
        self.unlike = unlike;
    }
}

/// `pose` where it is, as large and as turned as `other`.
fn like(pose: &Similarity, other: &Similarity) -> Similarity {
    Similarity {
        tx: pose.tx,
        ty: pose.ty,
        ..*other
    }
}

/// `to` where it is, grown and turned from `from` by only `trust` of the
/// way.
fn tempered(from: &Similarity, to: &Similarity, trust: f64) -> Similarity {
    let grown = (to.scale() / from.scale().max(1e-9)).max(1e-9).powf(trust);
    let angle = from.angle() + trust * angle_between(from, to);
    Similarity::new(angle, from.scale() * grown, to.tx, to.ty)
}

/// A patch and its small copy.
fn both(image: &Pyramid, pose: &Similarity, half: (f64, f64)) -> [Patch; 2] {
    [
        Patch::take(image, pose, half, FINE),
        Patch::take(image, pose, half, COARSE),
    ]
}

/// The one place within `reach` of the patch's sizes round `from` that
/// looks like `patch`, or `None` when none does or two do.
fn search(image: &Pyramid, patch: &Patch, from: &Similarity, reach: f64) -> Option<Similarity> {
    let size = patch.half.0.max(patch.half.1);
    let (w, h) = (image.base().width as f64, image.base().height as f64);
    let mut tried: Vec<(f32, Similarity)> = Vec::new();
    for grown in [1.0, 0.8, 1.25] {
        let scale = from.scale() * grown;
        let span = reach * 2.0 * size * scale;
        let (left, right) = ((from.tx - span).max(0.0), (from.tx + span).min(w - 1.0));
        let (top, bottom) = ((from.ty - span).max(0.0), (from.ty + span).min(h - 1.0));
        let step = (2.0 * size * scale / patch.side as f64).max(
            ((right - left) * (bottom - top) / (PLACES / 3.0))
                .max(1.0)
                .sqrt(),
        );
        let halvings = (step.log2().round().max(0.0) as usize).min(image.sizes() - 1);
        let shrunk = image.halved(halvings);
        let shrink = 1.0 / (1u32 << halvings) as f64;
        let turned = Similarity {
            a: from.a * grown * shrink,
            b: from.b * grown * shrink,
            tx: 0.0,
            ty: 0.0,
        };
        // Where each sample is from the patch's middle, once.
        let used: Vec<(f64, f64, f32)> = (0..patch.values.len())
            .filter(|&k| patch.counts[k])
            .map(|k| {
                let (u, v) = place(k, patch.side);
                let (x, y) = turned.apply((u * patch.half.0, v * patch.half.1));
                (x, y, patch.values[k])
            })
            .collect();
        let n = used.len() as f32;
        let mean = used.iter().map(|s| s.2).sum::<f32>() / n;
        let (sw, sh) = (shrunk.width as f64 - 1.0, shrunk.height as f64 - 1.0);
        let mut y = top;
        while y <= bottom {
            let mut x = left;
            while x <= right {
                let (mut sum, mut squares, mut cross) = (0.0f32, 0.0f32, 0.0f32);
                for (dx, dy, value) in &used {
                    let px = (x * shrink + dx).round().clamp(0.0, sw) as usize;
                    let py = (y * shrink + dy).round().clamp(0.0, sh) as usize;
                    let seen = shrunk.data[py * shrunk.width + px];
                    sum += seen;
                    squares += seen * seen;
                    cross += seen * (value - mean);
                }
                let varies = (squares / n - (sum / n).powi(2)).max(0.0).sqrt();
                if varies > 0.3 * patch.spread {
                    let alike = cross / n / (varies * patch.spread.max(1e-3));
                    tried.push((
                        alike,
                        Similarity {
                            a: from.a * grown,
                            b: from.b * grown,
                            tx: x,
                            ty: y,
                        },
                    ));
                }
                x += step;
            }
            y += step;
        }
    }
    let (alike, best) = tried
        .iter()
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .copied()
        .filter(|(alike, _)| *alike > 0.55)?;
    let apart = size * best.scale();
    let next = tried
        .iter()
        .filter(|(_, pose)| (pose.tx - best.tx).hypot(pose.ty - best.ty) > apart)
        .map(|(alike, _)| *alike)
        .fold(-1.0f32, f32::max);
    (alike - next >= CLEAR).then_some(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texture at several sizes, never the same twice.
    fn noise(x: f64, y: f64, seed: u64) -> f64 {
        let lattice = |ix: i64, iy: i64, octave: u64| {
            let mut z = (ix as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
                ^ (iy as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
                ^ (seed * 31 + octave).wrapping_mul(0x1656_67b1_9e37_79f9);
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) >> 40) as f64 / (1u64 << 24) as f64
        };
        let mut sum = 0.0;
        for (octave, size) in [23.0, 9.0, 4.5].into_iter().enumerate() {
            let (u, v) = (x / size, y / size);
            let (ix, iy) = (u.floor(), v.floor());
            let soft = |t: f64| t * t * (3.0 - 2.0 * t);
            let (fx, fy) = (soft(u - ix), soft(v - iy));
            let at = |dx: i64, dy: i64| lattice(ix as i64 + dx, iy as i64 + dy, octave as u64);
            let top = at(0, 0) * (1.0 - fx) + at(1, 0) * fx;
            let bottom = at(0, 1) * (1.0 - fx) + at(1, 1) * fx;
            sum += (top * (1.0 - fy) + bottom * fy) * [110.0, 70.0, 40.0][octave];
        }
        sum
    }

    const W: usize = 320;
    const H: usize = 200;

    /// A round thing 26 pixels in radius with a texture of its own at
    /// `pose`, over a background that slides, and a bar in front.
    fn scene(pose: Option<Similarity>, slide: f64, bar: Option<f64>) -> Gray {
        let back = pose.map(|pose| pose.inverse());
        let mut data = Vec::with_capacity(W * H);
        for y in 0..H {
            for x in 0..W {
                let (px, py) = (x as f64, y as f64);
                let mut value = noise(px + slide, py, 1);
                if let Some(back) = back {
                    let (qx, qy) = back.apply((px, py));
                    if qx.hypot(qy) < 26.0 {
                        value = noise(qx + 500.0, qy + 500.0, 2);
                    }
                }
                if bar.is_some_and(|bar| (px - bar).abs() < 34.0) {
                    value = noise(px, py + 900.0, 3);
                }
                data.push(value as f32);
            }
        }
        Gray {
            width: W,
            height: H,
            data,
        }
    }

    /// Swings, grows by half and turns a third of the way round.
    fn path(t: f64) -> Similarity {
        Similarity::new(
            1.2 * t,
            1.0 + 0.5 * t,
            90.0 + 130.0 * t,
            100.0 + 30.0 * (t * 9.0).sin(),
        )
    }

    fn off(found: &Similarity, truth: &Similarity) -> f64 {
        (found.tx - truth.tx).hypot(found.ty - truth.ty)
    }

    #[test]
    fn a_thing_is_followed_as_it_moves_grows_and_turns() {
        let start = path(0.0);
        let image = scene(Some(start), 0.0, None);
        let mut follower =
            Follower::new(image, (start.tx, start.ty), (20.0, 20.0)).expect("holds on");
        for i in 1..=50 {
            let t = f64::from(i) / 50.0;
            let truth = path(t);
            // The background goes the other way, and the light changes.
            let mut image = scene(Some(truth), 60.0 * t, None);
            for value in &mut image.data {
                *value = *value * (1.0 - 0.3 * t as f32) + 12.0;
            }
            let step = follower.step(image);
            assert!(step.sure > 0.6, "frame {i}: {step:?}");
            assert!(
                off(&step.pose, &truth) < 0.8,
                "frame {i}: {step:?} {truth:?}"
            );
            assert!((step.pose.scale() / truth.scale() - 1.0).abs() < 0.03);
            assert!(angle_between(&step.pose, &truth).abs() < 0.03, "frame {i}");
        }
    }

    #[test]
    fn what_passes_in_front_does_not_take_it_along() {
        let still = Similarity::new(0.0, 1.0, 160.0, 100.0);
        let mut follower =
            Follower::new(scene(Some(still), 0.0, None), (160.0, 100.0), (20.0, 20.0))
                .expect("holds on");
        let mut lost = 0;
        for i in 0..60 {
            let bar = -20.0 + 6.0 * f64::from(i);
            let step = follower.step(scene(Some(still), 0.0, Some(bar)));
            if step.sure > 0.0 {
                assert!(off(&step.pose, &still) < 1.5, "frame {i}: {step:?}");
            } else {
                lost += 1;
            }
            let covered = (bar - 160.0).abs() < 6.0;
            assert!(!covered || step.sure == 0.0, "frame {i} shows none of it");
        }
        assert!(lost > 2 && lost < 26, "{lost} frames lost");
        assert!(follower.step(scene(Some(still), 0.0, None)).sure > 0.8);
    }

    #[test]
    fn gone_is_said_and_it_is_found_where_it_comes_back() {
        let still = Similarity::new(0.0, 1.0, 80.0, 90.0);
        let mut follower = Follower::new(scene(Some(still), 0.0, None), (80.0, 90.0), (20.0, 20.0))
            .expect("holds on");
        for i in 1..=20 {
            let step = follower.step(scene(None, f64::from(i), None));
            assert_eq!(step.sure, 0.0, "frame {i}: nothing is there");
        }
        let again = Similarity::new(0.1, 1.1, 210.0, 120.0);
        let found = (0..12)
            .map(|_| follower.step(scene(Some(again), 20.0, None)))
            .find(|step| step.sure > 0.0)
            .expect("found again");
        assert!(off(&found.pose, &again) < 1.0, "{found:?}");
        assert!((found.pose.scale() - 1.1).abs() < 0.04);
    }

    #[test]
    fn a_jump_too_far_for_the_flow_is_looked_for() {
        let a = Similarity::new(0.0, 1.0, 100.0, 100.0);
        let b = Similarity::new(0.0, 1.0, 152.0, 82.0);
        let mut follower = Follower::new(scene(Some(a), 0.0, None), (100.0, 100.0), (20.0, 20.0))
            .expect("holds on");
        let step = follower.step(scene(Some(b), 0.0, None));
        assert!(step.sure > 0.0 && off(&step.pose, &b) < 1.0, "{step:?}");
    }

    #[test]
    fn a_bare_wall_is_nothing_to_hold_on_to() {
        let wall = Gray::filled(W, H, 90.0);
        assert!(Follower::new(wall, (100.0, 100.0), (20.0, 20.0)).is_none());
        let outside = scene(None, 0.0, None);
        assert!(Follower::new(outside, (-5.0, 100.0), (20.0, 20.0)).is_none());
    }

    #[test]
    fn put_right_by_hand_it_goes_on_from_there() {
        let a = Similarity::new(0.0, 1.0, 100.0, 100.0);
        let mut follower = Follower::new(scene(Some(a), 0.0, None), (60.0, 60.0), (20.0, 20.0))
            .expect("the background");
        follower.step(scene(Some(a), 0.0, None));
        assert!(follower.put(a));
        let b = Similarity::new(0.0, 1.0, 106.0, 103.0);
        let step = follower.step(scene(Some(b), -9.0, None));
        assert!(off(&step.pose, &b) < 0.8, "{step:?}");
    }
}
