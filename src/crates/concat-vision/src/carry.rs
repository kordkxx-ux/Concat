// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! A mask moved with the picture under it, from one frame to the next.
//!
//! Reading a frame with the brush model takes a second or more of every
//! core a phone has; seeing where its pixels went takes a few hundredths.
//! So a region is read now and then and carried in between: places on a
//! grid round it are followed from the new frame back into the old one,
//! there and back again, and the mask is fetched from where they came.
//!
//! What is carried is also the better question to ask the model with. A
//! thing that moved by half its size is no longer under where it was, and
//! the model, asked there, answers with whatever is there now.

use concat_core::frame::Frame;

use crate::Mask;
use crate::stabilize::track::{Gray, Pyramid};

/// A frame is followed at about this many pixels along its longer side.
const LONG: usize = 384;
/// Pixels between two places followed.
const GRID: usize = 8;
/// A place that does not come back this near its start was lost, pixels.
const RETURN: f32 = 1.0;
/// How far round the region places are followed, as a share of the picture:
/// further than a thing moves from one instant to the next.
const ROUND: f32 = 0.12;
/// Grey levels the picture under a carried mask may differ by, on average,
/// from the picture it was carried from. More, and the mask is only about
/// where the thing is: it moved fast, or something passed in front.
const DIFFERS: f32 = 16.0;
/// With fewer of the places found again than this, and the picture different,
/// it is another shot. Measured on eighteen real ones: at least 0.5 of them
/// are found in the next frame, and under 0.1 across a cut.
const FOUND: f32 = 0.15;

/// A frame as carrying needs it: small, grey, at several sizes.
pub struct Seen {
    pyramid: Pyramid,
}

/// A mask carried into the next frame.
pub struct Carried {
    /// The mask, where the picture under it went.
    pub mask: Mask,
    /// The picture there is what it was; when not, `mask` is a guess.
    pub sure: bool,
    /// The thing may still be there: it was not carried out of the picture,
    /// and the shot has not changed. A thing that walks out over a still
    /// background does count as there, since the background is found again;
    /// only the model can tell that it is gone.
    pub there: bool,
}

impl Seen {
    /// Looks at `frame`.
    pub fn of(frame: &Frame) -> Seen {
        Seen::of_gray(small(Gray::of_frame(frame)))
    }

    fn of_gray(gray: Gray) -> Seen {
        Seen {
            pyramid: Pyramid::of(gray),
        }
    }

    /// `mask`, which lies over this frame, moved to lie over `next`.
    pub fn carry(&self, next: &Seen, mask: &Mask) -> Carried {
        let (here, there) = (self.pyramid.base(), next.pyramid.base());
        let guess = || Carried {
            mask: mask.clone(),
            sure: false,
            there: false,
        };
        let Some(around) = bounds(mask) else {
            return guess();
        };
        if (here.width, here.height) != (there.width, there.height) {
            return guess();
        }
        // Only round the region: nothing further off can come into it.
        let (width, height) = (there.width, there.height);
        let (across, down) = (width.div_ceil(GRID), height.div_ceil(GRID));
        let cells = |from: f32, to: f32, size: usize, count: usize| {
            let first = ((from - ROUND) * size as f32 / GRID as f32)
                .floor()
                .max(0.0) as usize;
            let last = ((to + ROUND) * size as f32 / GRID as f32).ceil() as usize;
            first..last.min(count)
        };
        let columns = cells(around.0, around.2, width, across);
        let rows = cells(around.1, around.3, height, down);
        let mut moves: Vec<Option<(f32, f32)>> = vec![None; across * down];
        for row in rows.clone() {
            for column in columns.clone() {
                let from = (
                    (column * GRID + GRID / 2).min(width - 1) as f32,
                    (row * GRID + GRID / 2).min(height - 1) as f32,
                );
                moves[row * across + column] = next
                    .pyramid
                    .flow(&self.pyramid, from)
                    .filter(|&came| {
                        self.pyramid
                            .flow(&next.pyramid, came)
                            .is_some_and(|back| (back.0 - from.0).hypot(back.1 - from.1) < RETURN)
                    })
                    .map(|came| (came.0 - from.0, came.1 - from.1));
            }
        }
        let places = rows.len() * columns.len();
        let found = moves.iter().flatten().count() as f32 / places.max(1) as f32;
        let Some(moves) = filled(moves, across) else {
            return guess();
        };
        let moves = evened(&moves, across);

        let (mw, mh) = (mask.width() as usize, mask.height() as usize);
        let mut bytes = Vec::with_capacity(mw * mh);
        let (mut differs, mut counted) = (0.0f32, 0.0f32);
        for y in 0..mh {
            let v = (y as f32 + 0.5) / mh as f32;
            for x in 0..mw {
                let u = (x as f32 + 0.5) / mw as f32;
                let (px, py) = (u * width as f32 - 0.5, v * height as f32 - 0.5);
                let (dx, dy) = between(&moves, across, down, px, py);
                let (cu, cv) = (u + dx / width as f32, v + dy / height as f32);
                // What comes in from beside the picture was not the thing.
                let value = if (0.0..=1.0).contains(&cu) && (0.0..=1.0).contains(&cv) {
                    mask.sample(cu, cv)
                } else {
                    0.0
                };
                if value >= 0.5 {
                    differs += (there.sample(px, py) - here.sample(px + dx, py + dy)).abs();
                    counted += 1.0;
                }
                bytes.push((value * 255.0 + 0.5) as u8);
            }
        }
        match Mask::from_bytes(mask.width(), mask.height(), bytes) {
            Some(mask) => {
                let sure = counted > 0.0 && differs / counted < DIFFERS;
                Carried {
                    mask,
                    sure,
                    there: sure || counted > 0.0 && found >= FOUND,
                }
            }
            None => guess(),
        }
    }
}

/// The picture at about [`LONG`] along its longer side, each pixel the mean
/// of those it stands for.
fn small(gray: Gray) -> Gray {
    let by = (gray.width.max(gray.height) as f32 / LONG as f32).max(1.0);
    if by == 1.0 {
        return gray;
    }
    let width = ((gray.width as f32 / by).round() as usize).max(1);
    let height = ((gray.height as f32 / by).round() as usize).max(1);
    let mut data = Vec::with_capacity(width * height);
    for y in 0..height {
        let rows = y * gray.height / height..((y + 1) * gray.height / height).max(1);
        for x in 0..width {
            let columns = x * gray.width / width..((x + 1) * gray.width / width).max(1);
            let count = (rows.len() * columns.len()).max(1);
            let sum: f32 = rows
                .clone()
                .flat_map(|row| &gray.data[row * gray.width..][columns.clone()])
                .sum();
            data.push(sum / count as f32);
        }
    }
    Gray {
        width,
        height,
        data,
    }
}

/// The box round the mask's sure half, as fractions: left, top, right,
/// bottom. `None` when there is nothing in it.
fn bounds(mask: &Mask) -> Option<(f32, f32, f32, f32)> {
    let (width, height) = (mask.width() as usize, mask.height() as usize);
    let (mut x0, mut y0, mut x1, mut y1) = (width, height, 0, 0);
    for (at, _) in mask.bytes().iter().enumerate().filter(|(_, v)| **v >= 128) {
        let (x, y) = (at % width, at / width);
        (x0, y0) = (x0.min(x), y0.min(y));
        (x1, y1) = (x1.max(x + 1), y1.max(y + 1));
    }
    (x1 > x0).then(|| {
        (
            x0 as f32 / width as f32,
            y0 as f32 / height as f32,
            x1 as f32 / width as f32,
            y1 as f32 / height as f32,
        )
    })
}

/// Every place given a movement, the lost ones their neighbours' mean, from
/// the edge of each gap inward. `None` when nothing was followed at all.
fn filled(mut moves: Vec<Option<(f32, f32)>>, across: usize) -> Option<Vec<(f32, f32)>> {
    if moves.iter().all(Option::is_none) {
        return None;
    }
    while moves.iter().any(Option::is_none) {
        let before = moves.clone();
        for at in 0..moves.len() {
            if before[at].is_some() {
                continue;
            }
            let (mut sum, mut count) = ((0.0, 0.0), 0.0);
            for (dx, dy) in neighbours(&before, across, at).flatten() {
                sum = (sum.0 + dx, sum.1 + dy);
                count += 1.0;
            }
            if count > 0.0 {
                moves[at] = Some((sum.0 / count, sum.1 / count));
            }
        }
    }
    moves.into_iter().collect()
}

/// Each movement the middle one of those round it, so that one place that
/// went astray does not tear the mask.
fn evened(moves: &[(f32, f32)], across: usize) -> Vec<(f32, f32)> {
    let mut xs = Vec::with_capacity(9);
    let mut ys = Vec::with_capacity(9);
    (0..moves.len())
        .map(|at| {
            xs.clear();
            ys.clear();
            for (dx, dy) in neighbours(moves, across, at) {
                xs.push(dx);
                ys.push(dy);
            }
            xs.sort_by(f32::total_cmp);
            ys.sort_by(f32::total_cmp);
            (xs[xs.len() / 2], ys[ys.len() / 2])
        })
        .collect()
}

/// What is at `at` on a grid `across` wide, and at the eight places round it.
fn neighbours<T: Copy>(grid: &[T], across: usize, at: usize) -> impl Iterator<Item = T> + '_ {
    let down = grid.len() / across;
    let (x, y) = (at % across, at / across);
    (y.saturating_sub(1)..(y + 2).min(down)).flat_map(move |row| {
        (x.saturating_sub(1)..(x + 2).min(across)).map(move |column| grid[row * across + column])
    })
}

/// The movement at a pixel, between the four places nearest it.
fn between(moves: &[(f32, f32)], across: usize, down: usize, x: f32, y: f32) -> (f32, f32) {
    let place = |at: f32, count: usize| {
        let at = ((at - (GRID / 2) as f32) / GRID as f32).clamp(0.0, count as f32 - 1.0);
        let low = at.floor() as usize;
        (low, (low + 1).min(count - 1), at - low as f32)
    };
    let (x0, x1, fx) = place(x, across);
    let (y0, y1, fy) = place(y, down);
    let mix = |a: (f32, f32), b: (f32, f32), f: f32| (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
    mix(
        mix(moves[y0 * across + x0], moves[y0 * across + x1], fx),
        mix(moves[y1 * across + x0], moves[y1 * across + x1], fx),
        fy,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A textured picture with a brighter textured square whose corner is
    /// at `(x, y)`.
    fn scene(x: f32, y: f32) -> Seen {
        let grain = |x: f32, y: f32| {
            ((x * 0.55).sin() + (y * 0.47).cos() + (x * 0.21 + y * 0.33).sin()) * 22.0
        };
        let mut gray = Gray::filled(240, 160, 0.0);
        for row in 0..160 {
            for column in 0..240 {
                let (px, py) = (column as f32, row as f32);
                let inside = (x..x + 60.0).contains(&px) && (y..y + 60.0).contains(&py);
                gray.data[row * 240 + column] = if inside {
                    170.0 + grain((px - x) * 1.3, (py - y) * 1.3)
                } else {
                    80.0 + grain(px, py)
                };
            }
        }
        Seen::of_gray(gray)
    }

    fn square(x: f32, y: f32) -> Mask {
        let mut mask = Mask::filled(120, 80, 0);
        for row in 0..80 {
            for column in 0..120 {
                let (px, py) = (column as f32 * 2.0, row as f32 * 2.0);
                if (x..x + 60.0).contains(&px) && (y..y + 60.0).contains(&py) {
                    mask.bytes_mut()[row * 120 + column] = 255;
                }
            }
        }
        mask
    }

    fn alike(a: &Mask, b: &Mask) -> f32 {
        let pairs = || a.bytes().iter().zip(b.bytes());
        let both = pairs().filter(|(a, b)| **a >= 128 && **b >= 128).count();
        let either = pairs().filter(|(a, b)| **a >= 128 || **b >= 128).count();
        both as f32 / either.max(1) as f32
    }

    #[test]
    fn a_mask_goes_where_its_thing_went_and_the_rest_stays() {
        let (first, next) = (scene(60.0, 40.0), scene(69.0, 46.0));
        let carried = first.carry(&next, &square(60.0, 40.0));
        assert!(carried.sure);
        let (moved, stayed) = (square(69.0, 46.0), square(60.0, 40.0));
        assert!(alike(&carried.mask, &moved) > 0.9);
        assert!(alike(&carried.mask, &moved) > alike(&carried.mask, &stayed));
    }

    #[test]
    fn another_shot_is_not_carried_into() {
        let first = scene(60.0, 40.0);
        let mut other = Gray::filled(240, 160, 0.0);
        for (at, value) in other.data.iter_mut().enumerate() {
            *value = ((at * 7919) % 251) as f32;
        }
        let carried = first.carry(&Seen::of_gray(other), &square(60.0, 40.0));
        assert!(!carried.sure && !carried.there);
    }

    #[test]
    fn what_changed_its_look_may_still_be_there_and_what_left_is_not() {
        let first = scene(60.0, 40.0);
        let mut lit = scene(63.0, 40.0).pyramid.base().clone();
        let (before, after) = (lit.data.clone(), &mut lit.data);
        // A lamp goes on: brighter than the limit, and the same thing.
        let bright = before.iter().map(|value| value + 30.0);
        after
            .iter_mut()
            .zip(bright)
            .for_each(|(to, from)| *to = from);
        let carried = first.carry(&Seen::of_gray(lit), &square(60.0, 40.0));
        assert!(!carried.sure);

        assert!(carried.there);

        // The camera turns right, and what was at the left edge is gone.
        // By less than half the grain's own repeat, which would fit as well.
        let view = |from: f32| {
            let mut gray = Gray::filled(240, 160, 0.0);
            for (at, value) in gray.data.iter_mut().enumerate() {
                let (x, y) = ((at % 240) as f32 + from, (at / 240) as f32);
                let grain = (x * 0.55).sin() + (y * 0.47).cos() + (x * 0.21 + y * 0.33).sin();
                *value = 120.0 + grain * 22.0;
            }
            Seen::of_gray(gray)
        };
        let edge = view(0.0).carry(&view(5.0), &square(-56.0, 40.0));
        assert!(!edge.there, "it went out at the left");
    }

    #[test]
    fn an_empty_mask_and_a_bare_picture_are_guesses() {
        let first = scene(60.0, 40.0);
        assert!(!first.carry(&first, &Mask::filled(8, 8, 0)).sure);
        let bare = || Seen::of_gray(Gray::filled(240, 160, 90.0));
        let kept = bare().carry(&bare(), &square(60.0, 40.0));
        assert!(!kept.sure);
        assert_eq!(kept.mask, square(60.0, 40.0));
    }

    #[test]
    fn a_large_picture_is_looked_at_small() {
        let gray = small(Gray::filled(1024, 576, 50.0));
        assert_eq!((gray.width, gray.height), (384, 216));
        assert!(gray.data.iter().all(|v| (v - 50.0).abs() < 1e-3));
        let tiny = small(Gray::filled(30, 20, 1.0));
        assert_eq!((tiny.width, tiny.height), (30, 20));
    }
}
