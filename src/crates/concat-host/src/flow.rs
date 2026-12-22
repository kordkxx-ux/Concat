// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The frames between two frames: where each part of a picture goes on
//! its way to the next, and the picture drawn part of the way there.
//!
//! The movement is found on a small grey copy, coarse to fine, a patch at
//! a time by inverse search (after Kroeger and others, "Fast Optical Flow
//! using Dense Inverse Search", 2016), both ways, so that a place seen in
//! one frame only is known by the two not agreeing. The frame between is
//! then the two moved to meet, each counting where it can be trusted, and
//! a plain dissolve where neither can.

use concat_core::Frame;

/// The grey copy's longer side, at most.
const SIDE: usize = 448;
/// A patch's side, and how far apart patches are.
const PATCH: usize = 8;
const STRIDE: usize = 4;
/// Two frames this unlike, after movement is allowed for, are two shots.
const CUT: f32 = 0.16;

/// A plane of numbers.
#[derive(Clone, Debug, Default)]
struct Plane {
    w: usize,
    h: usize,
    v: Vec<f32>,
}

impl Plane {
    fn new(w: usize, h: usize) -> Plane {
        Plane {
            w,
            h,
            v: vec![0.0; w * h],
        }
    }

    /// The value at a place between pixels, the edge held past it.
    #[inline]
    fn at(&self, x: f32, y: f32) -> f32 {
        let x = x.clamp(0.0, (self.w - 1) as f32);
        let y = y.clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let (top, low) = (y0 * self.w, y1 * self.w);
        let a = self.v[top + x0] + (self.v[top + x1] - self.v[top + x0]) * fx;
        let b = self.v[low + x0] + (self.v[low + x1] - self.v[low + x0]) * fx;
        a + (b - a) * fy
    }

    /// Half the size each way.
    fn half(&self) -> Plane {
        let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
        let mut out = Plane::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let (x0, y0) = (x * 2, y * 2);
                let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
                out.v[y * w + x] = (self.v[y0 * self.w + x0]
                    + self.v[y0 * self.w + x1]
                    + self.v[y1 * self.w + x0]
                    + self.v[y1 * self.w + x1])
                    / 4.0;
            }
        }
        out
    }
}

/// How far each pixel moves, across and down.
#[derive(Clone, Debug, Default)]
struct Field {
    x: Plane,
    y: Plane,
}

/// A frame, small and grey, at every size down to a thumbnail's.
pub struct Small {
    levels: Vec<Plane>,
}

impl Small {
    /// The grey copies of a frame, the largest first.
    pub fn of(frame: &Frame) -> Small {
        let (w, h) = (frame.width() as usize, frame.height() as usize);
        let step = (w.max(h) as f32 / SIDE as f32).max(1.0);
        let (sw, sh) = (
            ((w as f32 / step) as usize).max(1),
            ((h as f32 / step) as usize).max(1),
        );
        let pixels = frame.pixels();
        let mut first = Plane::new(sw, sh);
        for y in 0..sh {
            let (y0, y1) = (y * h / sh, ((y + 1) * h / sh).max(y * h / sh + 1));
            for x in 0..sw {
                let (x0, x1) = (x * w / sw, ((x + 1) * w / sw).max(x * w / sw + 1));
                let (mut sum, mut count) = (0_u32, 0_u32);
                for row in y0..y1 {
                    for column in x0..x1 {
                        let at = (row * w + column) * 4;
                        sum += u32::from(pixels[at]) * 77
                            + u32::from(pixels[at + 1]) * 150
                            + u32::from(pixels[at + 2]) * 29;
                        count += 1;
                    }
                }
                first.v[y * sw + x] = sum as f32 / count.max(1) as f32 / 256.0;
            }
        }
        let mut levels = vec![first];
        while let Some(last) = levels.last() {
            if last.w.min(last.h) < PATCH * 4 {
                break;
            }
            let half = last.half();
            levels.push(half);
        }
        Small { levels }
    }
}

/// The movement from `a` to `b`.
fn search(a: &Small, b: &Small) -> Field {
    let mut field: Option<Field> = None;
    for level in (0..a.levels.len().min(b.levels.len())).rev() {
        let (pa, pb) = (&a.levels[level], &b.levels[level]);
        let start = match field.take() {
            None => Field {
                x: Plane::new(pa.w, pa.h),
                y: Plane::new(pa.w, pa.h),
            },
            Some(coarse) => larger(&coarse, pa.w, pa.h),
        };
        field = Some(smoothed(&step(pa, pb, &start), pa));
    }
    field.unwrap_or_default()
}

fn larger(field: &Field, w: usize, h: usize) -> Field {
    let mut out = Field {
        x: Plane::new(w, h),
        y: Plane::new(w, h),
    };
    let (kx, ky) = (field.x.w as f32 / w as f32, field.x.h as f32 / h as f32);
    for y in 0..h {
        for x in 0..w {
            let (px, py) = ((x as f32 + 0.5) * kx - 0.5, (y as f32 + 0.5) * ky - 0.5);
            out.x.v[y * w + x] = field.x.at(px, py) / kx;
            out.y.v[y * w + x] = field.y.at(px, py) / ky;
        }
    }
    out
}

/// One size: each patch of `a` looked for in `b` from where `start` says,
/// then each pixel the patches over it, the better ones more.
fn step(a: &Plane, b: &Plane, start: &Field) -> Field {
    let (w, h) = (a.w, a.h);
    let mut out = Field {
        x: Plane::new(w, h),
        y: Plane::new(w, h),
    };
    let mut weight = vec![0.0_f32; w * h];
    let places = |size: usize| -> Vec<usize> {
        let last = size.saturating_sub(PATCH);
        let mut at: Vec<usize> = (0..=last).step_by(STRIDE).collect();
        if at.last() != Some(&last) {
            at.push(last);
        }
        at
    };
    if w < PATCH || h < PATCH {
        return start.clone();
    }
    let area = (PATCH * PATCH) as f32;
    let mut held = [0.0_f32; PATCH * PATCH];
    let mut slope_x = [0.0_f32; PATCH * PATCH];
    let mut slope_y = [0.0_f32; PATCH * PATCH];
    for &py in &places(h) {
        for &px in &places(w) {
            let (mut mean, mut hxx, mut hxy, mut hyy) = (0.0, 0.0, 0.0, 0.0);
            let (mut mx, mut my) = (0.0, 0.0);
            for y in 0..PATCH {
                for x in 0..PATCH {
                    let (gx, gy) = (px + x, py + y);
                    let value = a.v[gy * w + gx];
                    let dx = (a.v[gy * w + (gx + 1).min(w - 1)]
                        - a.v[gy * w + gx.saturating_sub(1)])
                        / 2.0;
                    let dy = (a.v[(gy + 1).min(h - 1) * w + gx]
                        - a.v[gy.saturating_sub(1) * w + gx])
                        / 2.0;
                    let at = y * PATCH + x;
                    held[at] = value;
                    slope_x[at] = dx;
                    slope_y[at] = dy;
                    mean += value;
                    mx += dx;
                    my += dy;
                }
            }
            mean /= area;
            mx /= area;
            my /= area;
            for at in 0..PATCH * PATCH {
                held[at] -= mean;
                slope_x[at] -= mx;
                slope_y[at] -= my;
                hxx += slope_x[at] * slope_x[at];
                hxy += slope_x[at] * slope_y[at];
                hyy += slope_y[at] * slope_y[at];
            }
            // A flat patch says nothing of where it went.
            hxx += 3.0;
            hyy += 3.0;
            let det = hxx * hyy - hxy * hxy;

            let look = |ux: f32, uy: f32, into: &mut [f32; PATCH * PATCH]| -> f32 {
                let mut sum = 0.0;
                for y in 0..PATCH {
                    for x in 0..PATCH {
                        let value = b.at((px + x) as f32 + ux, (py + y) as f32 + uy);
                        into[y * PATCH + x] = value;
                        sum += value;
                    }
                }
                let sum = sum / area;
                let mut off = 0.0;
                for (seen, held) in into.iter_mut().zip(&held) {
                    *seen -= sum + held;
                    off += *seen * *seen;
                }
                off
            };
            let mut off = [0.0_f32; PATCH * PATCH];
            // The best of what the coarser size says here and about here,
            // and of not moving.
            let (cx, cy) = (px + PATCH / 2, py + PATCH / 2);
            let mut best = (f32::MAX, 0.0, 0.0);
            let far = PATCH + PATCH / 2;
            for (nx, ny) in [
                (cx, cy),
                (cx.saturating_sub(far), cy),
                ((cx + far).min(w - 1), cy),
                (cx, cy.saturating_sub(far)),
                (cx, (cy + far).min(h - 1)),
            ] {
                let at = ny * w + nx;
                let (ux, uy) = (start.x.v[at], start.y.v[at]);
                let error = look(ux, uy, &mut off) * if (nx, ny) == (cx, cy) { 0.9 } else { 1.0 };
                if error < best.0 {
                    best = (error, ux, uy);
                }
            }
            if look(0.0, 0.0, &mut off) < best.0 * 0.9 {
                best = (0.0, 0.0, 0.0);
            }
            let (from_x, from_y) = (best.1, best.2);
            let (mut ux, mut uy) = (from_x, from_y);
            let mut error = look(ux, uy, &mut off);
            for _ in 0..12 {
                let (mut bx, mut by) = (0.0, 0.0);
                for at in 0..PATCH * PATCH {
                    bx += slope_x[at] * off[at];
                    by += slope_y[at] * off[at];
                }
                let dx = (hyy * bx - hxy * by) / det;
                let dy = (hxx * by - hxy * bx) / det;
                let now = look(ux - dx, uy - dy, &mut off);
                if now >= error {
                    break;
                }
                error = now;
                ux -= dx;
                uy -= dy;
                if dx.abs() + dy.abs() < 0.02 {
                    break;
                }
            }
            if (ux - from_x).hypot(uy - from_y) > PATCH as f32 {
                (ux, uy) = (from_x, from_y);
            }
            look(ux, uy, &mut off);
            for y in 0..PATCH {
                for x in 0..PATCH {
                    let at = (py + y) * w + px + x;
                    let share = 1.0 / off[y * PATCH + x].abs().max(1.0);
                    out.x.v[at] += ux * share;
                    out.y.v[at] += uy * share;
                    weight[at] += share;
                }
            }
        }
    }
    for (at, weight) in weight.iter().enumerate() {
        out.x.v[at] /= weight.max(1e-6);
        out.y.v[at] /= weight.max(1e-6);
    }
    out
}

/// The movement evened out inside things and kept sharp at their edges:
/// each pixel with those about it of its own shade.
fn smoothed(field: &Field, guide: &Plane) -> Field {
    let (w, h) = (guide.w, guide.h);
    let mut out = field.clone();
    for y in 0..h {
        for x in 0..w {
            let here = guide.v[y * w + x];
            let (mut sx, mut sy, mut all) = (0.0, 0.0, 0.0);
            for dy in -2_i32..=2 {
                for dx in -2_i32..=2 {
                    let nx = (x as i32 + dx * 2).clamp(0, w as i32 - 1) as usize;
                    let ny = (y as i32 + dy * 2).clamp(0, h as i32 - 1) as usize;
                    let at = ny * w + nx;
                    let off = (guide.v[at] - here) / 14.0;
                    let share = 1.0 / (1.0 + off * off) / (1.0 + (dx * dx + dy * dy) as f32 * 0.25);
                    sx += field.x.v[at] * share;
                    sy += field.y.v[at] * share;
                    all += share;
                }
            }
            out.x.v[y * w + x] = sx / all;
            out.y.v[y * w + x] = sy / all;
        }
    }
    out
}

/// Two frames' movement both ways, and how far it can be believed.
pub struct Between {
    there: Field,
    back: Field,
    sure_a: Plane,
    sure_b: Plane,
    /// The two are of different shots: there is nothing between them.
    pub cut: bool,
}

impl Between {
    /// Finds how `a` becomes `b`.
    pub fn of(a: &Small, b: &Small) -> Between {
        let (there, back) = std::thread::scope(|scope| {
            let other = scope.spawn(|| search(b, a));
            (search(a, b), other.join().unwrap_or_default())
        });
        let back = if back.x.v.is_empty() {
            Field {
                x: Plane::new(there.x.w, there.x.h),
                y: Plane::new(there.x.w, there.x.h),
            }
        } else {
            back
        };
        let (pa, pb) = (&a.levels[0], &b.levels[0]);
        let sure = |out: &Field, home: &Field, from: &Plane, to: &Plane| -> (Plane, f32) {
            let mut plane = Plane::new(from.w, from.h);
            let mut wrong = 0.0;
            for y in 0..from.h {
                for x in 0..from.w {
                    let at = y * from.w + x;
                    let (ux, uy) = (out.x.v[at], out.y.v[at]);
                    let (tx, ty) = (x as f32 + ux, y as f32 + uy);
                    let miss = (ux + home.x.at(tx, ty)).hypot(uy + home.y.at(tx, ty));
                    let off = (from.v[at] - to.at(tx, ty)).abs();
                    wrong += off;
                    let slack = 0.8 + 0.08 * ux.hypot(uy);
                    let outside =
                        tx < -1.0 || ty < -1.0 || tx > from.w as f32 || ty > from.h as f32;
                    plane.v[at] = if outside {
                        0.0
                    } else {
                        let miss = miss / slack;
                        1.0 / (1.0 + miss * miss + (off / 26.0).powi(2))
                    };
                }
            }
            (plane, wrong / (from.v.len().max(1)) as f32 / 255.0)
        };
        let (sure_a, wrong_a) = sure(&there, &back, pa, pb);
        let (sure_b, wrong_b) = sure(&back, &there, pb, pa);
        Between {
            there,
            back,
            sure_a,
            sure_b,
            cut: wrong_a.min(wrong_b) > CUT,
        }
    }

    /// The picture `t` of the way from `a` to `b`, 0 to 1.
    pub fn draw(&self, a: &Frame, b: &Frame, t: f32) -> Option<Frame> {
        let (w, h) = (a.width() as usize, a.height() as usize);
        if self.cut {
            return Some(if t < 0.5 { a.clone() } else { b.clone() });
        }
        // Worked out small: where each place comes from in either frame,
        // how much is the first's, and how much a dissolve.
        let (sw, sh) = (self.there.x.w, self.there.x.h);
        let mut plan = vec![[0.0_f32; 6]; sw * sh];
        for y in 0..sh {
            for x in 0..sw {
                // The movement of what is here at `t`, found from both
                // ends.
                let (mut ax, mut ay) = (x as f32, y as f32);
                let (mut bx, mut by) = (x as f32, y as f32);
                for _ in 0..3 {
                    let (ux, uy) = (self.there.x.at(ax, ay), self.there.y.at(ax, ay));
                    (ax, ay) = (x as f32 - ux * t, y as f32 - uy * t);
                    let (ux, uy) = (self.back.x.at(bx, by), self.back.y.at(bx, by));
                    (bx, by) = (x as f32 - ux * (1.0 - t), y as f32 - uy * (1.0 - t));
                }
                let there = (self.there.x.at(ax, ay), self.there.y.at(ax, ay));
                let back = (self.back.x.at(bx, by), self.back.y.at(bx, by));
                let (va, vb) = (self.sure_a.at(ax, ay), self.sure_b.at(bx, by));
                // One movement for both, by the surer end: a place drawn
                // from two movements at once is drawn double.
                let share = va / (va + vb).max(1e-4);
                let ux = there.0 * share - back.0 * (1.0 - share);
                let uy = there.1 * share - back.1 * (1.0 - share);
                let from_a = (-ux * t, -uy * t);
                let from_b = (ux * (1.0 - t), uy * (1.0 - t));
                let sa = self.sure_a.at(x as f32 + from_a.0, y as f32 + from_a.1);
                let sb = self.sure_b.at(x as f32 + from_b.0, y as f32 + from_b.1);
                let (wa, wb) = ((1.0 - t) * (sa + 0.02), t * (sb + 0.02));
                let doubt = 1.0 - (sa.max(sb) * 2.2).min(1.0);
                plan[y * sw + x] = [
                    from_a.0,
                    from_a.1,
                    from_b.0,
                    from_b.1,
                    wa / (wa + wb).max(1e-6),
                    doubt,
                ];
            }
        }
        let (kx, ky) = (sw as f32 / w as f32, sh as f32 / h as f32);
        let (from_a, from_b) = (a.pixels(), b.pixels());
        let mut out = vec![0_u8; w * h * 4];
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 6));
        let rows = h.div_ceil(threads);
        std::thread::scope(|scope| {
            for (part, chunk) in out.chunks_mut(rows * w * 4).enumerate() {
                let plan = &plan;
                scope.spawn(move || {
                    for (line, row) in chunk.chunks_exact_mut(w * 4).enumerate() {
                        let y = part * rows + line;
                        let gy = ((y as f32 + 0.5) * ky - 0.5).clamp(0.0, (sh - 1) as f32);
                        let (y0, fy) = (gy as usize, gy.fract());
                        let y1 = (y0 + 1).min(sh - 1);
                        for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
                            let gx = ((x as f32 + 0.5) * kx - 0.5).clamp(0.0, (sw - 1) as f32);
                            let (x0, fx) = (gx as usize, gx.fract());
                            let x1 = (x0 + 1).min(sw - 1);
                            let corners = [
                                (&plan[y0 * sw + x0], (1.0 - fx) * (1.0 - fy)),
                                (&plan[y0 * sw + x1], fx * (1.0 - fy)),
                                (&plan[y1 * sw + x0], (1.0 - fx) * fy),
                                (&plan[y1 * sw + x1], fx * fy),
                            ];
                            let mut p = [0.0_f32; 6];
                            for (corner, share) in corners {
                                for (sum, value) in p.iter_mut().zip(corner) {
                                    *sum += value * share;
                                }
                            }
                            let (px, py) = (x as f32, y as f32);
                            let ca = taken(from_a, w, h, px + p[0] / kx, py + p[1] / ky);
                            let cb = taken(from_b, w, h, px + p[2] / kx, py + p[3] / ky);
                            let at = (y * w + x) * 4;
                            for c in 0..3 {
                                let moved = ca[c] * p[4] + cb[c] * (1.0 - p[4]);
                                let value = if p[5] > 0.01 {
                                    let plain = f32::from(from_a[at + c]) * (1.0 - t)
                                        + f32::from(from_b[at + c]) * t;
                                    moved + (plain - moved) * p[5]
                                } else {
                                    moved
                                };
                                pixel[c] = (value + 0.5) as u8;
                            }
                            pixel[3] = 255;
                        }
                    }
                });
            }
        });
        Frame::from_rgba(w as u32, h as u32, out)
    }
}

/// The colour at a place between pixels.
#[inline]
fn taken(pixels: &[u8], w: usize, h: usize, x: f32, y: f32) -> [f32; 3] {
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let (a, b) = ((y0 * w + x0) * 4, (y0 * w + x1) * 4);
    let (c, d) = ((y1 * w + x0) * 4, (y1 * w + x1) * 4);
    let mut out = [0.0; 3];
    for (k, value) in out.iter_mut().enumerate() {
        let top = f32::from(pixels[a + k]) * (1.0 - fx) + f32::from(pixels[b + k]) * fx;
        let low = f32::from(pixels[c + k]) * (1.0 - fx) + f32::from(pixels[d + k]) * fx;
        *value = top * (1.0 - fy) + low * fy;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something with shapes at every size, moved by `shift`.
    fn picture(shift: (f32, f32)) -> Frame {
        let (w, h) = (320_u32, 240_u32);
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let (u, v) = (x as f32 - shift.0, y as f32 - shift.1);
                let value = 128.0
                    + 50.0 * (u * 0.07).sin() * (v * 0.05).cos()
                    + 35.0 * (u * 0.19 + v * 0.13).sin()
                    + 25.0 * (v * 0.23 - u * 0.04).cos();
                let value = value.clamp(0.0, 255.0) as u8;
                pixels.extend_from_slice(&[value, value / 2 + 60, 255 - value, 255]);
            }
        }
        Frame::from_rgba(w, h, pixels).expect("a frame")
    }

    fn off(a: &Frame, b: &Frame) -> f64 {
        // Not the edges, where what comes in was in neither frame.
        let (w, h) = (a.width() as usize, a.height() as usize);
        let (mut sum, mut count) = (0.0, 0.0);
        for y in 24..h - 24 {
            for x in 24..w - 24 {
                for c in 0..3 {
                    let at = (y * w + x) * 4 + c;
                    sum += f64::from(a.pixels()[at].abs_diff(b.pixels()[at]));
                    count += 1.0;
                }
            }
        }
        sum / count
    }

    #[test]
    fn a_frame_between_shows_things_part_of_the_way() {
        let (a, b, middle) = (
            picture((0.0, 0.0)),
            picture((11.0, -6.0)),
            picture((5.5, -3.0)),
        );
        let between = Between::of(&Small::of(&a), &Small::of(&b));
        assert!(!between.cut);
        let drawn = between.draw(&a, &b, 0.5).expect("drawn");
        let moved = off(&drawn, &middle);
        assert!(moved < 2.5, "{moved} out");
        assert!(moved * 6.0 < off(&a, &middle), "better than holding");
    }

    #[test]
    fn nothing_is_drawn_between_two_shots() {
        let a = picture((0.0, 0.0));
        let b = Frame::from_rgba(320, 240, [250, 250, 250, 255].repeat(320 * 240)).expect("frame");
        let between = Between::of(&Small::of(&a), &Small::of(&b));
        assert!(between.cut);
        assert_eq!(
            between.draw(&a, &b, 0.3).expect("held").pixels(),
            a.pixels()
        );
    }
}
