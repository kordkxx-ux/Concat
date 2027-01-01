// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! A drawing made by hand, as it is being drawn: the lines a finger left,
//! each growing from where it began, one after another, and then living on
//! with the small tremble of a picture redrawn by hand for every frame.

use tiny_skia::{
    Color, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke as Pen, Transform,
};

use crate::{Error, straight_rgba};

/// What a line is drawn with.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Ink {
    /// A flat line, as a felt pen leaves it.
    #[default]
    Marker,
    /// A white-hot line in a glow of its colour.
    Neon,
    /// A line with a white edge, like a sticker cut out of paper.
    Sticker,
}

/// One line of the drawing.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    /// Where the finger went, in shares of the frame, from its top left.
    pub points: Vec<(f32, f32)>,
    /// Its colour, straight RGBA.
    pub color: [u8; 4],
    /// How thick it is, a share of the frame's shorter side.
    pub width: f32,
    /// What it is drawn with.
    pub ink: Ink,
}

/// The whole drawing and how it comes, trembles and goes.
#[derive(Clone, PartialEq, Debug)]
pub struct Doodle {
    /// The lines, in the order they were drawn.
    pub lines: Vec<Line>,
    /// How long it is there, in seconds.
    pub seconds: f32,
    /// How long it takes to be drawn, in seconds.
    pub draw: f32,
    /// How long it takes to go at the end, line by line, in seconds.
    pub wipe: f32,
    /// Whether it trembles.
    pub alive: bool,
}

/// How many times a second a trembling line is drawn anew, as on paper: on
/// threes of a film's 24.
const REDRAWN: f32 = 8.0;
/// How many drawings take turns.
const DRAWINGS: u32 = 4;
/// How far a line strays from where the finger went, in its own widths.
const STRAY: f32 = 0.22;

/// A line ready to draw: rounded, in pixels, with how far along each of its
/// points is.
struct Ready<'a> {
    line: &'a Line,
    points: Vec<(f32, f32)>,
    along: Vec<f32>,
    width: f32,
}

impl Ready<'_> {
    fn length(&self) -> f32 {
        self.along.last().copied().unwrap_or(0.0)
    }
}

/// A doodle measured for one size of frame, so that each of its frames costs
/// only its drawing.
pub struct Sketch<'a> {
    doodle: &'a Doodle,
    lines: Vec<Ready<'a>>,
    width: u32,
    height: u32,
}

/// The corners of a finger's path cut off twice: round, and through where
/// the finger was to within less than its line's width.
fn rounded(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut points = points.to_vec();
    for _ in 0..2 {
        if points.len() < 3 {
            break;
        }
        let mut next = Vec::with_capacity(points.len() * 2);
        next.push(points[0]);
        for pair in points.windows(2) {
            let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
            next.push((ax * 0.75 + bx * 0.25, ay * 0.75 + by * 0.25));
            next.push((ax * 0.25 + bx * 0.75, ay * 0.25 + by * 0.75));
        }
        next.push(points[points.len() - 1]);
        points = next;
    }
    points
}

/// The path with a point at least every `step`, so a straight line trembles
/// along its length too, and how far along each point is.
fn measured(points: &[(f32, f32)], step: f32) -> (Vec<(f32, f32)>, Vec<f32>) {
    let (mut out, mut along) = (vec![points[0]], vec![0.0f32]);
    let mut gone = 0.0;
    for pair in points.windows(2) {
        let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
        let long = (bx - ax).hypot(by - ay);
        if long < 0.01 {
            continue;
        }
        let pieces = (long / step).ceil().clamp(1.0, 512.0) as usize;
        for piece in 1..=pieces {
            let share = piece as f32 / pieces as f32;
            out.push((ax + (bx - ax) * share, ay + (by - ay) * share));
            along.push(gone + long * share);
        }
        gone += long;
    }
    (out, along)
}

impl<'a> Sketch<'a> {
    /// The doodle measured for a frame of `width` by `height`.
    pub fn new(doodle: &'a Doodle, width: u32, height: u32) -> Sketch<'a> {
        let (w, h) = (width as f32, height as f32);
        let lines = doodle
            .lines
            .iter()
            .filter(|line| !line.points.is_empty())
            .map(|line| {
                let thick = (line.width * w.min(h)).max(1.0);
                let pixels: Vec<(f32, f32)> =
                    line.points.iter().map(|(x, y)| (x * w, y * h)).collect();
                let (points, along) = measured(&rounded(&pixels), (thick * 0.8).max(3.0));
                Ready {
                    line,
                    points,
                    along,
                    width: thick,
                }
            })
            .collect();
        Sketch {
            doodle,
            lines,
            width,
            height,
        }
    }

    /// The frame at `time` seconds, RGBA with straight alpha.
    pub fn frame(&self, time: f32) -> Result<Vec<u8>, Error> {
        let mut canvas =
            Pixmap::new(self.width, self.height).ok_or(Error::Canvas(self.width, self.height))?;
        // A dot takes as long as a short line, or it would be there at once.
        let costs: Vec<f32> = self
            .lines
            .iter()
            .map(|line| line.length().max(line.width * 2.0))
            .collect();
        let whole: f32 = costs.iter().sum();
        let come = share(time, self.doodle.draw) * whole;
        let left = self.doodle.seconds - time;
        let go = if self.doodle.wipe > 0.0 && left < self.doodle.wipe {
            (1.0 - left.max(0.0) / self.doodle.wipe) * whole
        } else {
            0.0
        };
        let drawing = if self.doodle.alive {
            (time * REDRAWN) as u32 % DRAWINGS
        } else {
            0
        };
        let mut before = 0.0;
        for (index, (line, cost)) in self.lines.iter().zip(&costs).enumerate() {
            let from = ((go - before) / cost).clamp(0.0, 1.0);
            let to = ((come - before) / cost).clamp(0.0, 1.0);
            before += cost;
            if to > from {
                let seed = index as u32 * 31 + drawing * 7;
                self.draw(&mut canvas, line, (from, to), seed);
            }
        }
        Ok(straight_rgba(&canvas))
    }

    fn draw(&self, canvas: &mut Pixmap, line: &Ready<'_>, part: (f32, f32), seed: u32) {
        let Some(path) = path(
            line,
            part,
            if self.doodle.alive { Some(seed) } else { None },
        ) else {
            return;
        };
        let [r, g, b, a] = line.line.color;
        let mut pen = |thick: f32, color: [u8; 3], alpha: f32| {
            let mut paint = Paint::default();
            paint.set_color(Color::from_rgba8(
                color[0],
                color[1],
                color[2],
                (f32::from(a) * alpha).round() as u8,
            ));
            paint.anti_alias = true;
            canvas.stroke_path(
                &path,
                &paint,
                &Pen {
                    width: line.width * thick,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Pen::default()
                },
                Transform::identity(),
                None,
            );
        };
        let white = [255, 255, 255];
        match line.line.ink {
            Ink::Marker => pen(1.0, [r, g, b], 1.0),
            Ink::Neon => {
                // Many faint lines over each other fall off as a glow does,
                // without a blur of the whole frame.
                for ring in 0..9 {
                    pen(4.2 - ring as f32 * 0.36, [r, g, b], 0.055);
                }
                pen(1.0, [r, g, b], 0.95);
                pen(0.45, white, 0.95);
            }
            Ink::Sticker => {
                pen(1.9, white, 1.0);
                pen(1.0, [r, g, b], 1.0);
            }
        }
    }
}

fn share(time: f32, whole: f32) -> f32 {
    if whole <= 0.0 {
        1.0
    } else {
        (time / whole).clamp(0.0, 1.0)
    }
}

/// How far a line strays at `along` its length, -1 to 1: two slow waves
/// that are different ones for each seed.
fn stray(along: f32, seed: f32) -> f32 {
    ((along * 0.9 + seed * 2.4).sin() + (along * 0.37 + seed * 5.1).sin()) * 0.5
}

/// The piece of a line from one share of its length to another.
fn path(line: &Ready<'_>, (from, to): (f32, f32), seed: Option<u32>) -> Option<Path> {
    let long = line.length();
    let (start, end) = (from * long, to * long);
    let at = |index: usize| {
        let (x, y) = line.points[index];
        let Some(seed) = seed else { return (x, y) };
        let along = line.along[index] / line.width;
        let far = line.width * STRAY;
        (
            x + stray(along, seed as f32) * far,
            y + stray(along, seed as f32 + 17.0) * far,
        )
    };
    let between = |index: usize, wanted: f32| {
        let (a, b) = (at(index - 1), at(index));
        let (low, high) = (line.along[index - 1], line.along[index]);
        let share = ((wanted - low) / (high - low).max(1e-3)).clamp(0.0, 1.0);
        (a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share)
    };
    let mut builder = PathBuilder::new();
    if line.points.len() < 2 {
        // A tap: a line of no length with round ends is a dot.
        let (x, y) = at(0);
        builder.move_to(x, y);
        builder.line_to(x + 0.01, y);
        return builder.finish();
    }
    let first = line.along.partition_point(|along| *along <= start).max(1);
    if first >= line.points.len() {
        return None;
    }
    let (x, y) = between(first, start);
    builder.move_to(x, y);
    for index in first..line.points.len() {
        if line.along[index] >= end {
            let (x, y) = between(index, end);
            builder.line_to(x, y);
            break;
        }
        let (x, y) = at(index);
        builder.line_to(x, y);
    }
    builder.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doodle(alive: bool, ink: Ink) -> Doodle {
        Doodle {
            lines: vec![
                Line {
                    points: vec![(0.1, 0.2), (0.5, 0.2), (0.9, 0.2)],
                    color: [255, 0, 0, 255],
                    width: 0.05,
                    ink,
                },
                Line {
                    points: vec![(0.5, 0.8)],
                    color: [0, 0, 255, 255],
                    width: 0.1,
                    ink,
                },
            ],
            seconds: 3.0,
            draw: 1.0,
            wipe: 0.5,
            alive,
        }
    }

    fn inked(frame: &[u8]) -> usize {
        frame.chunks_exact(4).filter(|pixel| pixel[3] > 100).count()
    }

    fn alpha(frame: &[u8], x: usize, y: usize) -> u8 {
        frame[(y * 100 + x) * 4 + 3]
    }

    #[test]
    fn a_drawing_is_drawn_stays_and_goes() {
        for ink in [Ink::Marker, Ink::Neon, Ink::Sticker] {
            let doodle = doodle(false, ink);
            let sketch = Sketch::new(&doodle, 100, 100);
            let at = |time: f32| sketch.frame(time).expect("drawn");
            assert_eq!(inked(&at(0.0)), 0, "nothing yet");
            let half = at(0.4);
            assert!(alpha(&half, 15, 20) > 200 && alpha(&half, 88, 20) == 0);
            assert_eq!(alpha(&half, 50, 80), 0, "the dot comes after the line");
            let whole = at(1.0);
            assert!(alpha(&whole, 88, 20) > 200 && alpha(&whole, 50, 80) > 200);
            assert_eq!(whole, at(2.0), "it stays as it is");
            let going = at(2.7);
            assert!(alpha(&going, 12, 20) < 100, "the line goes from its start");
            assert!(alpha(&going, 50, 80) > 200);
            assert_eq!(inked(&at(3.0)), 0);
        }
    }

    #[test]
    fn a_living_drawing_trembles_about_where_it_was_drawn() {
        let doodle = doodle(true, Ink::Marker);
        let sketch = Sketch::new(&doodle, 100, 100);
        let (one, two) = (
            sketch.frame(1.1).expect("drawn"),
            sketch.frame(1.3).expect("drawn"),
        );
        assert_ne!(one, two);
        assert!(alpha(&one, 50, 20) > 200 && alpha(&two, 50, 20) > 200);
    }
}
