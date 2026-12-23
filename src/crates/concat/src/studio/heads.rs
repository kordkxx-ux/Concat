// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The head bump's ring on the monitor: where the head and the neck of a
//! clip are in the frame, and what a drag on one of the grips does to
//! them. The same arithmetic as [`super::masking`], in frame pixels.
//!
//! The effect holds both as shares of the picture as it is shown, after
//! its crop and its mirroring, which is the box the stage draws.

use concat_api::message::HeadPlace;
use concat_doc::Tick;
use concat_doc::model::{Effect, Param};

use super::Footprint;
use crate::doc_view;

/// The effect that nods a head.
pub(crate) const BUMP: &str = "overflow.head-bump";
/// How wide a head is drawn for its height.
const WIDE: f64 = 0.82;

/// Which grip of the ring a press landed on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HeadGrip {
    /// The ring's middle: the head, and its neck with it.
    Head,
    /// The point on the neck, alone.
    Neck,
    /// The ring's side: how large the head is.
    Size,
}

impl HeadGrip {
    /// The grip the overlay's number names, if it is the ring's: 30 on,
    /// between a mask's and a crop's.
    pub fn of(number: i32) -> Option<HeadGrip> {
        Some(match number {
            30 => HeadGrip::Head,
            31 => HeadGrip::Neck,
            32 => HeadGrip::Size,
            _ => return None,
        })
    }
}

/// A head and its neck, in shares of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadSpot {
    pub x: f64,
    pub y: f64,
    /// Crown to chin, a share of the picture's height.
    pub size: f64,
    pub neck_x: f64,
    pub neck_y: f64,
}

impl HeadSpot {
    /// Where a head bump has them at a tick of its clip's content.
    pub fn of(effect: &Effect, at: Tick) -> HeadSpot {
        let share = |key, rest| doc_view::param_at(effect, key, at, rest) / 100.0;
        HeadSpot {
            x: share("head_x", 50.0),
            y: share("head_y", 30.0),
            size: share("size", 34.0),
            neck_x: share("neck_x", 50.0),
            neck_y: share("neck_y", 50.0),
        }
    }

    /// Puts them there for the whole clip: a place given by hand stands
    /// still, and takes the ride of a found one with it.
    pub fn write(&self, effect: &mut Effect) {
        for (key, value) in [
            ("head_x", self.x),
            ("head_y", self.y),
            ("size", self.size),
            ("neck_x", self.neck_x),
            ("neck_y", self.neck_y),
        ] {
            effect
                .params
                .insert(key.to_owned(), Param::fixed(Some(value * 100.0)));
        }
    }

    /// The same, as the engine takes a place given by hand.
    pub fn place(&self) -> HeadPlace {
        HeadPlace {
            x: self.x,
            y: self.y,
            size: self.size,
            neck_x: Some(self.neck_x),
            neck_y: Some(self.neck_y),
        }
    }

    fn tidy(self) -> HeadSpot {
        HeadSpot {
            x: self.x.clamp(0.0, 1.0),
            y: self.y.clamp(0.0, 1.0),
            size: self.size.clamp(0.04, 1.0),
            neck_x: self.neck_x.clamp(0.0, 1.0),
            neck_y: self.neck_y.clamp(0.0, 1.3),
        }
    }
}

/// A head placed in the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadFrame {
    spot: HeadSpot,
    /// The picture's centre, turn in radians and size, in frame pixels.
    centre: (f64, f64),
    turn: f64,
    size: (f64, f64),
    frame: (f64, f64),
}

impl HeadFrame {
    pub fn new(spot: HeadSpot, footprint: &Footprint, frame: (u32, u32)) -> HeadFrame {
        let (width, height) = (f64::from(frame.0.max(1)), f64::from(frame.1.max(1)));
        HeadFrame {
            spot,
            centre: (footprint.cx * width, footprint.cy * height),
            turn: footprint.rotation.to_radians(),
            size: (
                (footprint.w * width).max(1.0),
                (footprint.h * height).max(1.0),
            ),
            frame: (width, height),
        }
    }

    /// A share of the picture, and pixels along its own axes from there, as
    /// a fraction of the frame.
    fn point(&self, share: (f64, f64), off: (f64, f64)) -> (f64, f64) {
        let across = (share.0 - 0.5) * self.size.0 + off.0;
        let down = (share.1 - 0.5) * self.size.1 + off.1;
        let (sin, cos) = self.turn.sin_cos();
        (
            (self.centre.0 + across * cos - down * sin) / self.frame.0,
            (self.centre.1 + across * sin + down * cos) / self.frame.1,
        )
    }

    /// The ring's half width and half height, in pixels.
    fn half(&self) -> (f64, f64) {
        let tall = self.spot.size * self.size.1 / 2.0;
        (tall * WIDE, tall)
    }

    /// The grips in fractions of the frame, in [`HeadGrip`] order.
    pub fn grips(&self) -> [(f32, f32); 3] {
        let spot = &self.spot;
        [
            self.point((spot.x, spot.y), (0.0, 0.0)),
            self.point((spot.neck_x, spot.neck_y), (0.0, 0.0)),
            self.point((spot.x, spot.y), (self.half().0, 0.0)),
        ]
        .map(|(x, y)| (x as f32, y as f32))
    }

    /// The ring, and the line from it down to the neck, as path commands on
    /// the overlay's thousand-unit box.
    pub fn outline(&self) -> String {
        let spot = &self.spot;
        let (wide, tall) = self.half();
        let write = |(x, y): (f64, f64)| format!("{:.2} {:.2}", x * 1000.0, y * 1000.0);
        let mut out = String::new();
        for step in 0..48 {
            let (sin, cos) = (f64::from(step) / 48.0 * std::f64::consts::TAU).sin_cos();
            let at = self.point((spot.x, spot.y), (cos * wide, sin * tall));
            out.push_str(if step == 0 { "M " } else { "L " });
            out.push_str(&write(at));
            out.push(' ');
        }
        let along = |part: f64| {
            (
                spot.x + (spot.neck_x - spot.x) * part,
                spot.y + (spot.neck_y - spot.y) * part,
            )
        };
        out.push_str(&format!(
            "Z M {} L {}",
            write(self.point(along(0.75), (0.0, 0.0))),
            write(self.point(along(1.0), (0.0, 0.0)))
        ));
        out
    }

    /// Where the head is after `grip` is dragged from one point of the
    /// frame to another, both in fractions of it; `self` is as the press
    /// found it.
    pub fn dragged(&self, grip: HeadGrip, from: (f64, f64), to: (f64, f64)) -> HeadSpot {
        let (sin, cos) = self.turn.sin_cos();
        let own = |(x, y): (f64, f64)| {
            let (x, y) = (x * self.frame.0, y * self.frame.1);
            (x * cos + y * sin, -x * sin + y * cos)
        };
        let (from, to) = (own(from), own(to));
        let dx = (to.0 - from.0) / self.size.0;
        let dy = (to.1 - from.1) / self.size.1;
        let mut next = self.spot;
        match grip {
            HeadGrip::Head => {
                next.x += dx;
                next.y += dy;
                next.neck_x += dx;
                next.neck_y += dy;
            }
            HeadGrip::Neck => {
                next.neck_x += dx;
                next.neck_y += dy;
            }
            HeadGrip::Size => {
                let half = self.half().0.max(1.0);
                let size = self.spot.size * ((half + to.0 - from.0) / half);
                next.size = size.clamp(0.04, 1.0);
                // The neck stays as far under the chin as it was.
                next.neck_y =
                    next.y + (next.neck_y - next.y) * (next.size / self.spot.size.max(0.01));
            }
        }
        next.tidy()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(rotation: f64) -> HeadFrame {
        let spot = HeadSpot {
            x: 0.5,
            y: 0.4,
            size: 0.4,
            neck_x: 0.5,
            neck_y: 0.65,
        };
        let footprint = Footprint {
            cx: 0.5,
            cy: 0.5,
            w: 0.5,
            h: 1.0,
            rotation,
        };
        HeadFrame::new(spot, &footprint, (200, 100))
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn each_grip_moves_its_own_part() {
        let frame = placed(0.0);
        assert_eq!(frame.grips()[0], (0.5, 0.4));
        assert_eq!(frame.grips()[1], (0.5, 0.65));
        // The picture is half as wide as the frame: a tenth of the frame is
        // a fifth of it.
        let head = frame.dragged(HeadGrip::Head, (0.5, 0.4), (0.6, 0.5));
        assert!(close(head.x, 0.7) && close(head.y, 0.5));
        assert!(close(head.neck_x, 0.7) && close(head.neck_y, 0.75));
        let neck = frame.dragged(HeadGrip::Neck, (0.5, 0.65), (0.5, 0.75));
        assert!(close(neck.neck_y, 0.75) && close(neck.y, 0.4));
        // Pulled out by the ring's half width, it is twice the size.
        let side = f64::from(frame.grips()[2].0);
        let grown = frame.dragged(HeadGrip::Size, (side, 0.4), (side * 2.0 - 0.5, 0.4));
        assert!((grown.size - 0.8).abs() < 1e-4, "{}", grown.size);
        assert!((grown.neck_y - 0.9).abs() < 1e-4, "{}", grown.neck_y);
        // Never out of the picture, however far it is pulled.
        let far = frame.dragged(HeadGrip::Head, (0.5, 0.4), (9.0, 9.0));
        assert_eq!((far.x, far.y, far.neck_y), (1.0, 1.0, 1.3));
    }

    #[test]
    fn a_turned_picture_turns_its_drags() {
        // A quarter clockwise: the picture's down is the frame's left.
        let head = placed(90.0).dragged(HeadGrip::Head, (0.5, 0.5), (0.45, 0.5));
        assert!(close(head.x, 0.5), "{}", head.x);
        assert!(close(head.y, 0.5), "{}", head.y);
    }
}
