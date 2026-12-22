// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Where something happens in a file's picture: how much moves from one
//! moment to the next, and where one shot gives way to another. It is what
//! an edit to a beat picks its moments by - the kick rather than the walk
//! up to it - and never across a cut that is already in the footage.
//!
//! It is one cheap look at each frame, small, so a phone gets through a
//! clip many times faster than it plays.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use concat_core::{Frame, Halt};
use concat_host::dirs::AppDirs;
use serde::{Deserialize, Serialize};

use crate::picture::{self, Reading, Stretch, Watch};
use crate::store::{Fact, Key, Store};

/// Frames are looked at this wide on their longer side.
const SIDE: u32 = 96;
/// How long one step of [`Action::moves`] is, in seconds.
pub const STEP: f64 = 0.1;

/// What moves in a file, and when.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Action {
    /// How long the picture runs, in seconds.
    pub seconds: f64,
    /// For each [`STEP`] of the file, how much moves, 0 to 1 against the
    /// file's own busiest.
    pub moves: Vec<f32>,
    /// How much each step shows, 0 to 1: how far its shades are apart. A
    /// black, white or fading one shows nothing.
    pub shows: Vec<f32>,
    /// Where a new shot starts, in seconds.
    pub cuts: Vec<f64>,
}

impl Fact for Action {
    const KIND: &'static str = "action";
    const VERSION: u32 = 2;
}

/// One frame against the one before.
#[derive(Clone, Copy)]
struct Seen {
    at: f64,
    change: f32,
    shows: f32,
}

struct Mover {
    stretch: Stretch,
    last: Vec<u8>,
    now: Vec<u8>,
    seen: Vec<Seen>,
}

impl Watch for Mover {
    type Part = Vec<Seen>;

    fn see(&mut self, at: f64, frame: &Frame) {
        self.now.clear();
        let (mut total, mut squares) = (0_u64, 0_u64);
        for pixel in frame.pixels().chunks_exact(4) {
            let y =
                (u32::from(pixel[0]) * 54 + u32::from(pixel[1]) * 183 + u32::from(pixel[2]) * 19)
                    >> 8;
            total += u64::from(y);
            squares += u64::from(y * y);
            self.now.push(y as u8);
        }
        let count = self.now.len().max(1) as f32;
        let change = if self.last.len() == self.now.len() {
            let sum: u64 = self
                .now
                .iter()
                .zip(&self.last)
                .map(|(a, b)| u64::from(a.abs_diff(*b)))
                .sum();
            sum as f32 / count / 255.0
        } else {
            0.0
        };
        if self.stretch.owns(at) {
            self.seen.push(Seen {
                at,
                change,
                shows: (squares as f32 / count - (total as f32 / count).powi(2))
                    .max(0.0)
                    .sqrt()
                    / 255.0,
            });
        }
        std::mem::swap(&mut self.last, &mut self.now);
    }

    fn part(self) -> Self::Part {
        self.seen
    }
}

impl Action {
    /// What was found in a file before, if anything was.
    pub fn known(dirs: &AppDirs, path: &Path) -> Option<Action> {
        let key = Key::of(path).ok()?;
        Store::open(dirs).get(&key, "0")
    }

    /// The action of a file's picture, from the store when it was found
    /// before.
    pub fn of(
        dirs: &AppDirs,
        path: &Path,
        threads: usize,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<Action, Halt> {
        let store = Store::open(dirs);
        let key = Key::of(path)?;
        if let Some(known) = store.get(&key, "0") {
            return Ok(known);
        }
        let (reading, seconds) = Reading::of(path, SIDE, threads)?;
        let parts = picture::read(
            path,
            reading,
            &[Stretch::WHOLE],
            seconds,
            &|stretch| Mover {
                stretch,
                last: Vec::new(),
                now: Vec::new(),
                seen: Vec::new(),
            },
            cancel,
            progress,
        )?;
        let seen: Vec<Seen> = parts.into_iter().flatten().collect();
        let found = Action::from_seen(&seen, seconds);
        store.put(&key, "0", &found);
        Ok(found)
    }

    fn from_seen(seen: &[Seen], seconds: f64) -> Action {
        // A cut is a change that towers over the ones about it.
        let mut cuts = Vec::new();
        let mut is_cut = vec![false; seen.len()];
        for index in 1..seen.len() {
            let from = index.saturating_sub(8).max(1);
            let to = (index + 9).min(seen.len());
            let mut about: Vec<f32> = (from..to)
                .filter(|other| *other != index)
                .map(|other| seen[other].change)
                .collect();
            about.sort_by(f32::total_cmp);
            let usual = about.get(about.len() * 3 / 4).copied().unwrap_or(0.0);
            if seen[index].change > 0.09 && seen[index].change > usual * 3.2 {
                is_cut[index] = true;
                cuts.push(seen[index].at);
            }
        }
        let seconds = seen.last().map_or(seconds, |last| last.at.max(seconds));
        let steps = ((seconds / STEP).ceil() as usize).max(1);
        let mut moves = vec![(0.0_f32, 0_u32); steps];
        let mut shows = vec![(0.0_f32, 0_u32); steps];
        for (index, frame) in seen.iter().enumerate() {
            let step = ((frame.at / STEP) as usize).min(steps - 1);
            shows[step].0 += frame.shows;
            shows[step].1 += 1;
            if !is_cut[index] {
                // By time, not by frame, so 60 a second is not half of 30.
                let gap = index
                    .checked_sub(1)
                    .map_or(1.0 / 30.0, |before| frame.at - seen[before].at)
                    .clamp(1.0 / 240.0, 0.2);
                moves[step].0 += frame.change / (gap * 30.0) as f32;
                moves[step].1 += 1;
            }
        }
        let mean = |cells: Vec<(f32, u32)>| -> Vec<f32> {
            cells
                .into_iter()
                .map(|(sum, count)| if count > 0 { sum / count as f32 } else { 0.0 })
                .collect()
        };
        let mut moves = mean(moves);
        let mut sorted = moves.clone();
        sorted.sort_by(f32::total_cmp);
        let busiest = sorted
            .get(sorted.len() * 95 / 100)
            .copied()
            .unwrap_or(0.0)
            .max(0.004);
        for level in &mut moves {
            *level = (*level / busiest).clamp(0.0, 1.0);
        }
        Action {
            seconds,
            moves,
            shows: mean(shows),
            cuts,
        }
    }

    /// How good a moment `len` seconds from `from` is, about 0 to 1: how
    /// much moves in it, most of all at `peak` (0 its start, 1 its end),
    /// far less when a cut of the footage falls inside or there is nothing to see.
    pub fn worth(&self, from: f64, len: f64, peak: f64) -> f32 {
        let first = (from / STEP).floor().max(0.0) as usize;
        let last = (((from + len) / STEP).ceil() as usize).min(self.moves.len());
        if first >= last {
            return 0.0;
        }
        let (mut sum, mut weight, mut blank) = (0.0_f32, 0.0_f32, 0_usize);
        for step in first..last {
            let place = ((step as f64 + 0.5) * STEP - from) / len.max(1e-6);
            let near = 1.0 - ((place - peak).abs() as f32).min(1.0);
            let share = 0.35 + near * near;
            sum += self.moves[step] * share;
            weight += share;
            if self.shows.get(step).is_some_and(|shows| *shows < 0.05) {
                blank += 1;
            }
        }
        let mut worth = sum / weight.max(1e-6);
        // A flash or a fade is all change and nothing to look at.
        if blank * 4 >= last - first {
            worth *= 0.12;
        }
        let inside = |cut: &&f64| **cut > from + 0.05 && **cut < from + len - 0.05;
        if self.cuts.iter().any(|cut| inside(&cut)) {
            worth *= 0.25;
        }
        worth
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(change: impl Fn(f64) -> f32) -> Vec<Seen> {
        (0..300)
            .map(|index| {
                let at = f64::from(index) / 30.0;
                Seen {
                    at,
                    change: change(at),
                    shows: 0.2,
                }
            })
            .collect()
    }

    #[test]
    fn the_busy_second_is_worth_more_than_the_still_ones() {
        let seen = frames(|at| {
            if (4.0..5.0).contains(&at) {
                0.06
            } else {
                0.004
            }
        });
        let action = Action::from_seen(&seen, 10.0);
        assert!(action.cuts.is_empty(), "{:?}", action.cuts);
        assert!(action.worth(4.2, 0.6, 0.5) > 3.0 * action.worth(1.0, 0.6, 0.5));
    }

    #[test]
    fn a_cut_in_the_footage_is_found_and_kept_out_of() {
        let seen = frames(|at| if (at - 6.0).abs() < 0.01 { 0.4 } else { 0.02 });
        let action = Action::from_seen(&seen, 10.0);
        assert_eq!(action.cuts.len(), 1);
        assert!((action.cuts[0] - 6.0).abs() < 0.02);
        assert!(action.worth(5.7, 0.6, 0.5) < 0.5 * action.worth(3.0, 0.6, 0.5));
    }

    /// Says what is found in a real file: `ACTION_IN`.
    #[test]
    #[ignore = "wants a file of one's own"]
    fn a_real_file() {
        let dir = std::env::temp_dir().join(format!("action-{}", std::process::id()));
        let started = std::time::Instant::now();
        let action = Action::of(
            &AppDirs::under(&dir),
            Path::new(&std::env::var("ACTION_IN").expect("a file")),
            2,
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .expect("read");
        println!(
            "{:.1} s for {:.1} s; cuts {:.2?}; moves {:.1?}",
            started.elapsed().as_secs_f64(),
            action.seconds,
            action.cuts,
            action.moves
        );
    }
}
