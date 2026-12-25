// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! What moves a clip from outside it: the clips it is tied to, and the
//! cameras it is seen through.
//!
//! A clip's own [`Transform`] puts its picture in the frame. A [`Rig`] then
//! carries the picture, as it stands, through a list of steps, nearest
//! first. A parent's step moves it as the parent has moved since the two
//! were tied, so tying moves nothing and what the parent does afterwards
//! the child does with it. A camera's step looks at it: the camera's place,
//! zoom and turn, told apart by how far the picture is from it.
//!
//! Every step is a turn, one size both ways and a shift, so what comes out
//! is a [`Transform`] again and nothing after this knows of a rig. A
//! parent's stretch stays the parent's own: a child pulled along the axis
//! of a turned parent would shear, which no transform says.

use crate::animate::Track;
use crate::motion::Motion;
use crate::time::Rational;
use crate::timeline::Transform;

/// The most a step may enlarge a picture: past it a camera is through it.
const MOST: f64 = 50.0;
/// The least it may shrink it to.
const LEAST: f64 = 1e-4;

/// Where a picture stands: its centre from the frame's in frame widths and
/// heights, its size over the fitted one, and its turn in degrees
/// clockwise.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stand {
    /// Across from the frame's centre, in frame widths.
    pub x: f64,
    /// Down from it, in frame heights.
    pub y: f64,
    /// The size over the fitted one.
    pub scale: f64,
    /// Degrees clockwise.
    pub rotation: f64,
}

impl Stand {
    /// In the middle, as it fits, unturned.
    pub const REST: Stand = Stand {
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        rotation: 0.0,
    };

    /// Where `transform` stands a picture `size` frames wide and high once
    /// fitted, in a frame `aspect` times wider than it is high.
    pub fn of(transform: &Transform, size: (f64, f64), aspect: f64) -> Stand {
        // The shift is worked out in one unit both ways, the frame's height.
        let (dx, dy) = transform.pivot_shift(size.0 * aspect, size.1);
        Stand {
            x: transform.offset_x + dx / aspect,
            y: transform.offset_y + dy,
            scale: transform.scale,
            rotation: transform.rotation,
        }
    }

    /// `transform` made to stand here, its stretch and its anchor as they
    /// are: the other way round from [`Stand::of`].
    pub fn put(&self, transform: &Transform, size: (f64, f64), aspect: f64) -> Transform {
        let mut out = Transform {
            scale: self.scale,
            rotation: self.rotation,
            ..*transform
        };
        let (dx, dy) = out.pivot_shift(size.0 * aspect, size.1);
        out.offset_x = self.x - dx / aspect;
        out.offset_y = self.y - dy;
        out
    }

    /// This stand moved as something else moved from `from` to `to`.
    pub fn carried(&self, from: &Stand, to: &Stand, aspect: f64) -> Stand {
        let scale = (to.scale / from.scale.max(LEAST)).clamp(LEAST, MOST);
        let turn = to.rotation - from.rotation;
        let (sin, cos) = turn.to_radians().sin_cos();
        let (x, y) = ((self.x - from.x) * aspect, self.y - from.y);
        Stand {
            x: to.x + scale * (x * cos - y * sin) / aspect,
            y: to.y + scale * (x * sin + y * cos),
            scale: self.scale * scale,
            rotation: self.rotation + turn,
        }
    }

    /// The stand this one was carried to, taken back: `from` and `to` as
    /// they were given to [`Stand::carried`].
    pub fn uncarried(&self, from: &Stand, to: &Stand, aspect: f64) -> Stand {
        self.carried(to, from, aspect)
    }

    /// This stand as a camera standing at `camera` sees it, `depth` behind
    /// the plane the camera's own numbers are of. The camera's scale is its
    /// zoom. At rest a camera changes nothing at any depth; as it moves, a
    /// picture further off moves less, and grows less as it closes in.
    pub fn seen(&self, camera: &Stand, depth: f64, aspect: f64) -> Stand {
        let away = (1.0 + depth).max(0.05);
        let near = 1.0 / camera.scale.max(LEAST) + away - 1.0;
        let scale = if near > away / MOST {
            (away / near).max(LEAST)
        } else {
            MOST
        };
        let (sin, cos) = (-camera.rotation).to_radians().sin_cos();
        let (x, y) = (
            (self.x - camera.x / away) * aspect * scale,
            (self.y - camera.y / away) * scale,
        );
        Stand {
            x: (x * cos - y * sin) / aspect,
            y: x * sin + y * cos,
            scale: self.scale * scale,
            rotation: self.rotation - camera.rotation,
        }
    }
}

/// How a step's mover stands along the timeline.
#[derive(Clone, PartialEq, Debug)]
pub struct Mover {
    /// Where it starts, in seconds of the timeline the clip is on.
    pub start: f64,
    /// How long it runs.
    pub duration: f64,
    /// How it is placed, under its keys.
    pub transform: Transform,
    /// Its fitted size in frames, for its anchor.
    pub size: (f64, f64),
    /// Its keys by share of its length, kept past either end: a clip cut
    /// in two moves what is tied to it as the whole did. As in
    /// [`crate::animate::Animation`]: a factor for the scale, added for the
    /// rest.
    pub scale: Track,
    /// Across.
    pub offset_x: Track,
    /// Down.
    pub offset_y: Track,
    /// The turn.
    pub rotation: Track,
    /// Its entrance, exit and loop, which count only while it runs.
    pub motion: Option<Motion>,
}

impl Mover {
    /// A mover with no keys and no moves.
    pub fn still(start: f64, duration: f64, transform: Transform) -> Mover {
        Mover {
            start,
            duration,
            transform,
            size: (1.0, 1.0),
            scale: Track::default(),
            offset_x: Track::default(),
            offset_y: Track::default(),
            rotation: Track::default(),
            motion: None,
        }
    }

    /// Whether it runs at `time`.
    pub fn runs(&self, time: f64) -> bool {
        time >= self.start && time < self.start + self.duration
    }

    /// Where it stands at `time`.
    pub fn stand_at(&self, time: f64, aspect: f64) -> Stand {
        let local = time - self.start;
        let share = if self.duration > 0.0 {
            local / self.duration
        } else {
            0.0
        };
        let mut transform = Transform {
            scale: (self.transform.scale * self.scale.value_at(share, 1.0)).max(LEAST),
            offset_x: self.transform.offset_x + self.offset_x.value_at(share, 0.0),
            offset_y: self.transform.offset_y + self.offset_y.value_at(share, 0.0),
            rotation: self.transform.rotation + self.rotation.value_at(share, 0.0),
            ..self.transform
        };
        if let Some(motion) = self.motion.as_ref().filter(|_| self.runs(time)) {
            let pose = motion.pose_at(local, self.duration);
            transform.scale = (transform.scale * pose.scale).max(LEAST);
            transform.offset_x += pose.dx;
            transform.offset_y += pose.dy;
            transform.rotation += pose.rotation;
        }
        Stand::of(&transform, self.size, aspect)
    }

    /// The largest it is ever drawn over its fitted size.
    fn most(&self) -> f64 {
        self.scale
            .keys()
            .iter()
            .fold(1.0_f64, |most, key| most.max(key.value.abs()))
            * self.transform.scale.abs()
    }
}

/// One thing that moves a clip from outside it.
#[derive(Clone, PartialEq, Debug)]
pub enum Step {
    /// What it is tied to, and where that stood when they were tied.
    Parent {
        /// What it is tied to.
        mover: Mover,
        /// Where that stood then.
        rest: Stand,
    },
    /// A camera over it, for as long as the camera runs.
    Camera {
        /// The camera: its offsets where it looks, its scale its zoom.
        mover: Mover,
        /// How far behind the camera's plane the clip is.
        depth: f64,
    },
}

/// Everything that moves a clip from outside it, nearest first.
#[derive(Clone, PartialEq, Debug)]
pub struct Rig {
    /// The frame's width over its height.
    pub aspect: f64,
    /// The steps, in the order they are taken.
    pub steps: Vec<Step>,
    /// For a clip carried past its cut by a transition, the moment of the
    /// cut on the side the clip is on. A camera that ran then and has ended
    /// since, or has not begun yet, stands where it does at its own end, so
    /// a cut from one camera to the next moves neither shot. None for a clip
    /// in its own time.
    pub edge: Option<f64>,
}

impl Rig {
    /// `stand` through every step at `time`.
    pub fn stand_at(&self, stand: Stand, time: f64) -> Stand {
        self.steps.iter().fold(stand, |stand, step| match step {
            Step::Parent { mover, rest } => {
                stand.carried(rest, &mover.stand_at(time, self.aspect), self.aspect)
            }
            Step::Camera { mover, depth } if mover.runs(self.edge.unwrap_or(time)) => {
                let time = match self.edge {
                    Some(_) => time.clamp(mover.start, mover.start + mover.duration - 1e-6),
                    None => time,
                };
                stand.seen(&mover.stand_at(time, self.aspect), *depth, self.aspect)
            }
            Step::Camera { .. } => stand,
        })
    }

    /// `transform` through every step at `time`, for a picture `size`
    /// frames wide and high once fitted.
    pub fn apply(&self, transform: Transform, size: (f64, f64), time: Rational) -> Transform {
        let stand = Stand::of(&transform, size, self.aspect);
        self.stand_at(stand, time.as_f64())
            .put(&transform, size, self.aspect)
    }

    /// The most the steps ever enlarge a picture, near enough to decode it
    /// at: never under one.
    pub fn most(&self) -> f64 {
        let most = self.steps.iter().fold(1.0, |most, step| {
            most * match step {
                Step::Parent { mover, rest } => mover.most() / rest.scale.max(LEAST),
                Step::Camera { mover, .. } => mover.most(),
            }
            .clamp(LEAST, MOST)
        });
        if most.is_finite() {
            most.clamp(1.0, MOST)
        } else {
            1.0
        }
    }

    /// Every mover, to be placed on another clock.
    pub fn movers_mut(&mut self) -> impl Iterator<Item = &mut Mover> {
        self.steps.iter_mut().map(|step| match step {
            Step::Parent { mover, .. } | Step::Camera { mover, .. } => mover,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animate::{Ease, Key};

    const WIDE: f64 = 16.0 / 9.0;

    fn close(a: &Stand, b: &Stand) -> bool {
        (a.x - b.x).abs() < 1e-9
            && (a.y - b.y).abs() < 1e-9
            && (a.scale - b.scale).abs() < 1e-9
            && (a.rotation - b.rotation).abs() < 1e-9
    }

    fn placed(x: f64, y: f64, scale: f64, rotation: f64) -> Transform {
        Transform {
            offset_x: x,
            offset_y: y,
            scale,
            rotation,
            ..Transform::IDENTITY
        }
    }

    #[test]
    fn a_stand_put_back_is_the_transform_it_came_from() {
        let transform = Transform {
            anchor_x: 0.3,
            anchor_y: -0.4,
            stretch_x: 1.4,
            ..placed(0.1, -0.2, 1.7, 33.0)
        };
        let size = (0.4, 1.0);
        let back = Stand::of(&transform, size, WIDE).put(&transform, size, WIDE);
        assert!((back.offset_x - transform.offset_x).abs() < 1e-12);
        assert!((back.offset_y - transform.offset_y).abs() < 1e-12);
        assert_eq!((back.scale, back.rotation), (1.7, 33.0));
    }

    #[test]
    fn a_child_stays_where_it_was_tied_and_follows_a_turn_about_its_parent() {
        let rest = Stand::of(&placed(0.25, 0.0, 1.0, 0.0), (1.0, 1.0), WIDE);
        let child = Stand {
            x: 0.5,
            y: 0.0,
            ..Stand::REST
        };
        assert!(close(&child.carried(&rest, &rest, WIDE), &child));
        // A quarter of the width to its right, turned a quarter clockwise,
        // is as far below it, in pixels.
        let turned = Stand {
            rotation: 90.0,
            scale: 2.0,
            ..rest
        };
        let moved = child.carried(&rest, &turned, WIDE);
        assert!((moved.x - 0.25).abs() < 1e-9, "{moved:?}");
        assert!((moved.y - 0.25 * WIDE * 2.0).abs() < 1e-9, "{moved:?}");
        assert_eq!((moved.scale, moved.rotation), (2.0, 90.0));
        assert!(close(&moved.uncarried(&rest, &turned, WIDE), &child));
    }

    #[test]
    fn a_camera_at_rest_changes_nothing_and_moves_what_is_far_less() {
        let stand = Stand {
            x: 0.2,
            y: -0.1,
            scale: 0.7,
            rotation: 12.0,
        };
        for depth in [-0.5, 0.0, 1.0, 4.0] {
            assert!(close(&stand.seen(&Stand::REST, depth, WIDE), &stand));
        }
        let panned = Stand {
            x: 0.3,
            ..Stand::REST
        };
        let middle = Stand::REST;
        assert!((middle.seen(&panned, 0.0, WIDE).x + 0.3).abs() < 1e-9);
        assert!((middle.seen(&panned, 1.0, WIDE).x + 0.15).abs() < 1e-9);
        let closer = Stand {
            scale: 2.0,
            ..Stand::REST
        };
        assert!((middle.seen(&closer, 0.0, WIDE).scale - 2.0).abs() < 1e-9);
        assert!((middle.seen(&closer, 1.0, WIDE).scale - 4.0 / 3.0).abs() < 1e-9);
        // Through something nearer than the plane it closes in on.
        assert_eq!(middle.seen(&closer, -0.5, WIDE).scale, MOST);
    }

    #[test]
    fn a_rig_reads_its_movers_keys_past_their_ends_and_a_camera_only_while_it_runs() {
        let key = |at, value| Key {
            at,
            value,
            ease: Ease::LINEAR,
        };
        // The second half of a clip cut in two: its keys start before it.
        let mover = Mover {
            offset_x: Track::unclipped(vec![key(-1.0, 0.0), key(1.0, 0.4)]),
            ..Mover::still(2.0, 2.0, Transform::IDENTITY)
        };
        let rig = Rig {
            aspect: WIDE,
            steps: vec![
                Step::Parent {
                    mover,
                    rest: Stand::REST,
                },
                Step::Camera {
                    mover: Mover::still(3.0, 1.0, placed(0.0, 0.0, 2.0, 0.0)),
                    depth: 0.0,
                },
            ],
            edge: None,
        };
        let at = |time| rig.stand_at(Stand::REST, time);
        assert!((at(1.0).x - 0.1).abs() < 1e-9);
        assert!((at(2.0).x - 0.2).abs() < 1e-9);
        assert_eq!(at(2.0).scale, 1.0);
        assert!((at(3.0).x - 0.6).abs() < 1e-9);
        assert_eq!(at(3.5).scale, 2.0);
        assert_eq!(rig.most(), 2.0);
        // Run on past the camera's end, it is still seen through it; the
        // shot after the cut, never through a camera that came before.
        let past = |edge| Rig {
            edge: Some(edge),
            ..rig.clone()
        };
        assert_eq!(past(3.9).stand_at(Stand::REST, 4.5).scale, 2.0);
        assert_eq!(past(4.0).stand_at(Stand::REST, 3.5).scale, 1.0);
    }

    /// The phone works the same sum out for the box it draws round a clip:
    /// `RigTest.kt` holds it to these very numbers.
    #[test]
    fn a_child_seen_through_a_camera_stands_where_the_phone_draws_its_box() {
        let key = |at, value| Key {
            at,
            value,
            ease: Ease::LINEAR,
        };
        let mut parent = Mover::still(
            0.0,
            4.0,
            Transform {
                anchor_x: 0.3,
                anchor_y: -0.2,
                ..placed(0.1, 0.0, 1.0, 30.0)
            },
        );
        parent.size = (1.0, 0.31640625);
        parent.scale = Track::unclipped(vec![key(0.0, 1.0), key(1.0, 2.0)]);
        let mut camera = Mover::still(1.0, 2.0, placed(0.0, 0.0, 1.5, -12.0));
        camera.offset_x = Track::unclipped(vec![key(0.0, -0.1), key(1.0, 0.2)]);
        let rig = Rig {
            aspect: 9.0 / 16.0,
            steps: vec![
                Step::Parent {
                    mover: parent,
                    rest: Stand {
                        x: 0.05,
                        y: -0.1,
                        scale: 0.8,
                        rotation: 10.0,
                    },
                },
                Step::Camera {
                    mover: camera,
                    depth: 1.5,
                },
            ],
            edge: None,
        };
        let own = Stand {
            x: 0.2,
            y: 0.1,
            scale: 0.5,
            rotation: 5.0,
        };
        let seen = rig.stand_at(own, 2.2);
        let phone = Stand {
            x: -0.22786745335,
            y: 0.33953067323,
            scale: 1.11778846154,
            rotation: 37.0,
        };
        assert!(close(&seen, &phone), "{seen:?}");
    }
}
