// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The OverFlow page's motion tracking: a spot or a head pointed at on the
//! monitor and followed through its clip, then something over it that goes
//! along, or an effect that works only where it is. The phone's panel of
//! the same name does the same; what is laid is the engine's own `attach`
//! and `attach_effect`.
//!
//! Places here are shares of the frame, which is what the monitor shows,
//! and times are the timeline's.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use concat_api::message::{TrackFix, TrackFound, TrackPoint, TrackTarget};
use concat_doc::Revision;
use serde_json::{Value, json};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::i18n::{t, tf};
use crate::studio::heads::HeadGrip;
use crate::studio::{Studio, sync};
use crate::ui::{App, FlowChip, FlowDial};

/// How large a thing pointed at may be, a share of the frame's shorter side.
const SIZES: (f64, f64) = (0.04, 0.8);
/// How much taller than wide a head is drawn.
const TALL: f64 = 1.25;
/// Two moments closer than this are the same frame's.
const EDGE: f64 = 1e-3;
/// Seconds of the way drawn before and after the playhead.
const TRAIL: f64 = 1.0;
/// How many of the stretches it is lost in are one click away.
const MOST_GAPS: usize = 12;
/// Words made over the thing: a height of it up from its middle.
const OVER: f64 = -1.0;

/// An effect offered for a place alone, and the knob its strength turns.
struct Spell {
    id: &'static str,
    /// The effect's own name, the same in every language.
    name: &'static str,
    knob: &'static str,
    low: f64,
    high: f64,
    rest: f64,
}

const SPELLS: [Spell; 5] = [
    Spell {
        id: "concat.pixelate",
        name: "Pixelate",
        knob: "size",
        low: 4.0,
        high: 64.0,
        rest: 28.0,
    },
    Spell {
        id: "concat.gaussian-blur",
        name: "Gaussian Blur",
        knob: "radius",
        low: 2.0,
        high: 50.0,
        rest: 24.0,
    },
    Spell {
        id: "concat.glow",
        name: "Glow",
        knob: "amount",
        low: 10.0,
        high: 100.0,
        rest: 60.0,
    },
    Spell {
        id: "concat.exposure",
        name: "Exposure",
        knob: "stops",
        low: -3.0,
        high: 3.0,
        rest: 1.0,
    },
    Spell {
        id: "concat.sharpen",
        name: "Sharpen",
        knob: "amount",
        low: 0.2,
        high: 3.0,
        rest: 1.5,
    },
];

/// What becomes of a rider or an effect while the thing is out of sight.
const LOST: [(&str, &str); 3] = [
    ("glide", "phoneTrack.glide"),
    ("hold", "phoneTrack.hold"),
    ("hide", "phoneTrack.hide"),
];

/// What is to be followed: a spot of some size, or a head.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    head: bool,
    x: f64,
    y: f64,
    size: f64,
    /// It was shown where; a head nobody pointed at is the largest one.
    placed: bool,
}

impl Default for Aim {
    fn default() -> Aim {
        Aim {
            head: false,
            x: 0.5,
            y: 0.5,
            size: 0.18,
            placed: false,
        }
    }
}

impl Aim {
    /// The mark is on the monitor.
    pub fn drawn(&self) -> bool {
        !self.head || self.placed
    }

    pub fn at(self, x: f64, y: f64) -> Aim {
        Aim {
            x: x.clamp(0.0, 1.0),
            y: y.clamp(0.0, 1.0),
            placed: true,
            ..self
        }
    }

    fn sized(self, size: f64) -> Aim {
        Aim {
            size: size.clamp(SIZES.0, SIZES.1),
            ..self
        }
    }

    /// Half its width and half its height, in shares of the frame.
    fn half(&self, frame: (u32, u32)) -> (f64, f64) {
        let (width, height) = (f64::from(frame.0.max(1)), f64::from(frame.1.max(1)));
        let half = self.size * width.min(height) / 2.0;
        let tall = if self.head { TALL } else { 1.0 };
        (half / width, half * tall / height)
    }

    /// The mark's middle and its side, where the grips are.
    pub fn grips(&self, frame: (u32, u32)) -> [(f32, f32); 2] {
        [
            (self.x as f32, self.y as f32),
            ((self.x + self.half(frame).0) as f32, self.y as f32),
        ]
    }

    pub fn outline(&self, frame: (u32, u32)) -> String {
        mark((self.x, self.y), self.half(frame), 0.0, self.head, frame)
    }

    /// Where it is after a grip is dragged from one place to another;
    /// `self` is as the press found it.
    pub fn dragged(
        self,
        grip: HeadGrip,
        from: (f64, f64),
        to: (f64, f64),
        frame: (u32, u32),
    ) -> Aim {
        match grip {
            HeadGrip::Size => {
                let half = self.half(frame).0;
                self.sized(self.size * ((half + to.0 - from.0) / half).max(0.0))
            }
            HeadGrip::Head | HeadGrip::Neck => {
                self.at(self.x + to.0 - from.0, self.y + to.1 - from.1)
            }
        }
    }

    fn target(&self) -> TrackTarget {
        if self.head {
            TrackTarget::Head {
                index: None,
                x: self.placed.then_some(self.x),
                y: self.placed.then_some(self.y),
            }
        } else {
            TrackTarget::Point {
                x: self.x,
                y: self.y,
                size: Some(self.size),
            }
        }
    }
}

/// An oval or a box as path commands on a thousand-unit box over the frame:
/// its middle and its half sides in shares of the frame, its turn in
/// clockwise degrees.
fn mark(at: (f64, f64), half: (f64, f64), turn: f64, round: bool, frame: (u32, u32)) -> String {
    let (width, height) = (f64::from(frame.0.max(1)), f64::from(frame.1.max(1)));
    let (sin, cos) = turn.to_radians().sin_cos();
    let write = |x: f64, y: f64| {
        let (x, y) = (x * half.0 * width, y * half.1 * height);
        format!(
            "{:.2} {:.2}",
            (at.0 + (x * cos - y * sin) / width) * 1000.0,
            (at.1 + (x * sin + y * cos) / height) * 1000.0,
        )
    };
    let around: Vec<String> = if round {
        (0..48)
            .map(|step| (f64::from(step) / 48.0 * std::f64::consts::TAU).sin_cos())
            .map(|(sin, cos)| write(cos, sin))
            .collect()
    } else {
        vec![
            write(-1.0, -1.0),
            write(1.0, -1.0),
            write(1.0, 1.0),
            write(-1.0, 1.0),
        ]
    };
    format!("M {} Z", around.join(" L "))
}

/// What a following found, and what it was asked, so that it can be asked
/// again put right.
struct Found {
    was: TrackFound,
    aim: Aim,
    at: f64,
    fixes: Vec<TrackFix>,
    /// How the clip's picture was placed then: a path is right on the
    /// monitor while that is the same.
    shape: String,
}

impl Found {
    /// Where it is at a moment, between the frames known; none while it is
    /// not seen.
    fn spot_at(&self, time: f64) -> Option<TrackPoint> {
        let lost =
            |gap: &concat_api::message::TrackGap| time >= gap.from - EDGE && time < gap.to - EDGE;
        if self.was.lost.iter().any(lost) {
            return None;
        }
        let path = &self.was.path;
        let next = path.partition_point(|spot| spot.time < time);
        let a = path.get(next.saturating_sub(1))?;
        let b = path.get(next).unwrap_or(a);
        let part = if b.time > a.time {
            ((time - a.time) / (b.time - a.time)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mix = |a: f64, b: f64| a + (b - a) * part;
        Some(TrackPoint {
            time,
            x: mix(a.x, b.x),
            y: mix(a.y, b.y),
            width: mix(a.width, b.width),
            height: mix(a.height, b.height),
            rotation: mix(a.rotation, b.rotation),
            sure: mix(a.sure, b.sure),
        })
    }

    /// The place seen nearest to a moment: where putting it right begins.
    fn nearest(&self, time: f64) -> Option<TrackPoint> {
        self.was
            .path
            .iter()
            .min_by(|a, b| (a.time - time).abs().total_cmp(&(b.time - time).abs()))
            .copied()
    }

    /// Where it is and the way it goes, as path commands on the overlay's
    /// box: a line for each stretch it is seen in.
    fn outline(&self, time: f64, frame: (u32, u32)) -> String {
        let mut out = String::new();
        let mut last: Option<&TrackPoint> = None;
        for spot in &self.was.path {
            if (spot.time - time).abs() > TRAIL {
                continue;
            }
            let cut = last.is_none_or(|before| {
                self.was
                    .lost
                    .iter()
                    .any(|gap| gap.from < spot.time && gap.to > before.time)
            });
            out.push_str(&format!(
                "{} {:.2} {:.2} ",
                if cut { "M" } else { "L" },
                spot.x * 1000.0,
                spot.y * 1000.0
            ));
            last = Some(spot);
        }
        if let Some(spot) = self.spot_at(time) {
            out.push_str(&mark(
                (spot.x, spot.y),
                (spot.width / 2.0, spot.height / 2.0),
                spot.rotation,
                self.aim.head,
                frame,
            ));
        }
        out
    }

    /// The places put right by hand with one more, which takes the place of
    /// any at the same moment.
    fn fixed(&self, fix: TrackFix) -> Vec<TrackFix> {
        let mut fixes: Vec<TrackFix> = self
            .fixes
            .iter()
            .filter(|one| (one.time - fix.time).abs() > EDGE)
            .copied()
            .collect();
        fixes.push(fix);
        fixes.sort_by(|a, b| a.time.total_cmp(&b.time));
        fixes
    }
}

/// How a clip goes along.
struct Ride {
    scale: bool,
    rotation: bool,
    snap: bool,
    lost: &'static str,
    /// The engine's own while none is asked for.
    smooth: Option<f64>,
}

impl Ride {
    fn action(&self, clip: &str, film: &str, track: &str, at: Option<f64>, over: bool) -> Value {
        let mut action = json!({
            "do": "attach", "clip": clip, "to": film, "track": track,
            "scale": self.scale, "rotation": self.rotation, "snap": self.snap || over,
            "lost": self.lost,
        });
        if over {
            action["dy"] = json!(OVER);
        }
        if let Some(smooth) = self.smooth {
            action["smooth"] = json!(smooth);
        }
        if let Some(at) = at {
            action["at"] = json!(at);
        }
        action
    }
}

/// How an effect works on the thing alone.
struct Cast {
    spell: &'static Spell,
    strength: f64,
    square: bool,
    outside: bool,
    grow: f64,
    lost: &'static str,
}

impl Cast {
    fn action(&self, film: &str, track: &str) -> Value {
        json!({
            "do": "attach_effect", "clip": film, "track": track, "effect": self.spell.id,
            "params": { self.spell.knob: self.strength },
            "shape": if self.square { "rectangle" } else { "circle" },
            "outside": self.outside, "grow": self.grow, "lost": self.lost,
        })
    }
}

/// What a press on the monitor does while the page is up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pointing {
    /// Shows what to follow.
    Aim,
    /// Shows where it is at the playhead.
    Fix,
    /// Nothing of the page's: it was found.
    Rest,
}

/// A following under way.
struct Running {
    film: String,
    aim: Aim,
    at: f64,
    fixes: Vec<TrackFix>,
    shape: String,
    done: f32,
    cancel: Arc<AtomicBool>,
}

/// The lists of the page, as the window holds them.
#[derive(Default)]
pub struct TrackModels {
    films: Rc<VecModel<FlowChip>>,
    gaps: Rc<VecModel<FlowChip>>,
    riders: Rc<VecModel<FlowChip>>,
    lost: Rc<VecModel<FlowChip>>,
    spells: Rc<VecModel<FlowChip>>,
    dials: Rc<VecModel<FlowDial>>,
}

/// The page's state.
pub struct TrackPane {
    epoch: u64,
    /// The clip picked to look at; the lowest video there is otherwise.
    film: String,
    aim: Aim,
    /// What the monitor is for, asked for on one clip.
    asked: Option<(String, Pointing)>,
    running: Option<Running>,
    /// What was found in each clip since the project was opened.
    found: HashMap<String, Found>,
    casting: bool,
    ride: Ride,
    cast: Option<Cast>,
    /// The page's last edit and the timeline as it left it: a choice made
    /// right after takes its place.
    made: Option<(Revision, Value)>,
    said: String,
    error: String,
}

impl Default for TrackPane {
    fn default() -> TrackPane {
        TrackPane {
            epoch: 0,
            film: String::new(),
            aim: Aim::default(),
            asked: None,
            running: None,
            found: HashMap::new(),
            casting: false,
            ride: Ride {
                scale: true,
                rotation: true,
                snap: false,
                lost: LOST[0].0,
                smooth: None,
            },
            cast: None,
            made: None,
            said: String::new(),
            error: String::new(),
        }
    }
}

impl TrackPane {
    /// Forgets what belonged to a project that is no longer open.
    pub fn settle(&mut self) {
        let epoch = crate::host::project_epoch();
        if self.epoch != epoch {
            self.stop();
            *self = TrackPane {
                epoch,
                ..TrackPane::default()
            };
        }
    }

    fn stop(&self) {
        if let Some(running) = &self.running {
            running.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The clip looked at: the one picked while it is on screen, else the
    /// lowest there; with none there, the one looked at last.
    fn film(&self, studio: &Studio) -> Option<String> {
        let here = studio.flow_films();
        if let Some(id) = here
            .iter()
            .find(|id| **id == self.film)
            .or_else(|| here.first())
        {
            return Some(id.clone());
        }
        studio
            .flow_known(&self.film)
            .then(|| self.film.clone())
            .filter(|film| !film.is_empty())
    }

    fn pointing(&self, film: &str) -> Pointing {
        match &self.asked {
            Some((of, pointing)) if of == film => *pointing,
            _ if self.found.contains_key(film) => Pointing::Rest,
            _ => Pointing::Aim,
        }
    }

    /// The clip a press on the monitor points at something in, and the mark
    /// as it is; none while a press means what it always does.
    pub fn aiming(&self, studio: &Studio) -> Option<(String, Aim)> {
        if self.running.is_some() {
            return None;
        }
        let film = self.film(studio)?;
        (self.pointing(&film) != Pointing::Rest && studio.flow_on(&film))
            .then_some((film, self.aim))
    }

    pub fn aim(&mut self, aim: Aim) {
        self.aim = aim;
    }

    /// Where what was followed is and goes, over the clip it is in.
    pub fn trace(&self, studio: &Studio) -> Option<(String, String)> {
        let film = self.film(studio)?;
        let found = self.found.get(&film)?;
        (self.pointing(&film) == Pointing::Rest
            && studio.flow_on(&film)
            && studio.flow_placed(&film) == found.shape)
            .then(|| (film, found.outline(studio.flow_now(), studio.output_size())))
    }

    /// Something done on the page; false for a name that is none of its.
    pub fn act(&mut self, what: &str, on: &str, studio: &mut Studio) -> bool {
        let Some(what) = what.strip_prefix("track-") else {
            return false;
        };
        let film = self.film(studio);
        match what {
            "film" => {
                self.film = on.to_owned();
                self.aim.placed = false;
                self.settled();
            }
            "head" => {
                self.aim.head = on == "head";
                self.aim.placed = false;
            }
            "go" => self.go(studio),
            "stop" => self.stop(),
            "afresh" => {
                self.aim.placed = false;
                self.asked = film.map(|film| (film, Pointing::Aim));
                self.settled();
            }
            "fix" => {
                if let Some(film) = film
                    && let Some(found) = self.found.get(&film)
                    && let time = studio.flow_now()
                    && let Some(spot) = found.spot_at(time).or_else(|| found.nearest(time))
                {
                    self.aim = found.aim.at(spot.x, spot.y);
                    self.asked = Some((film, Pointing::Fix));
                    self.settled();
                }
            }
            "back" => self.asked = None,
            "gap" => {
                if let Ok(time) = on.parse::<f64>() {
                    studio.flow_show(time + EDGE, &[]);
                }
            }
            "casting" => {
                self.casting = on == "effects";
                self.settled();
            }
            "another" => self.settled(),
            "rider" => {
                self.settled();
                studio.flow_choose(on);
            }
            "attach" => self.attach(studio),
            "words" => self.words(studio),
            "scale" => self.riding(studio, |ride| ride.scale = !ride.scale),
            "rotation" => self.riding(studio, |ride| ride.rotation = !ride.rotation),
            "snap" => self.riding(studio, |ride| ride.snap = !ride.snap),
            "lost" => {
                let Some((lost, _)) = LOST.iter().find(|(id, _)| *id == on) else {
                    return true;
                };
                if self.casting {
                    self.casts(studio, |cast| cast.lost = lost);
                } else {
                    self.riding(studio, |ride| ride.lost = lost);
                }
            }
            "spell" => {
                let Some(spell) = SPELLS.iter().find(|spell| spell.id == on) else {
                    return true;
                };
                let square = film
                    .and_then(|film| self.found.get(&film))
                    .is_some_and(|found| !found.aim.head);
                let cast = self.cast.get_or_insert(Cast {
                    spell,
                    strength: spell.rest,
                    square,
                    outside: false,
                    grow: 1.3,
                    lost: LOST[0].0,
                });
                cast.spell = spell;
                cast.strength = spell.rest;
                self.casts(studio, |_| {});
            }
            "square" => self.casts(studio, |cast| cast.square = on == "rectangle"),
            "outside" => self.casts(studio, |cast| cast.outside = !cast.outside),
            _ => return false,
        }
        true
    }

    /// A slider of the page; false for one that is none of its.
    pub fn set(&mut self, what: &str, value: f64, studio: &mut Studio) -> bool {
        match what {
            "track-size" => self.aim = self.aim.sized(value / 100.0),
            "track-smooth" => self.riding(studio, |ride| ride.smooth = Some(value)),
            "track-strength" => self.casts(studio, |cast| cast.strength = value),
            "track-grow" => self.casts(studio, |cast| cast.grow = value / 100.0),
            _ => return false,
        }
        true
    }

    /// The next edit stands by itself instead of taking the last one's
    /// place.
    fn settled(&mut self) {
        self.made = None;
        self.cast = None;
        self.said.clear();
        self.error.clear();
    }

    // ── following ──

    fn go(&mut self, studio: &mut Studio) {
        let Some((film, aim)) = self.aiming(studio) else {
            return;
        };
        self.said.clear();
        self.error.clear();
        studio.flush_commit();
        let now = studio.flow_now();
        let before = (self.pointing(&film) == Pointing::Fix)
            .then(|| self.found.get(&film))
            .flatten();
        // Put right, it is asked for as it was at first, with the place
        // shown now kept in mind.
        let (aim, at, fixes) = match before {
            Some(found) => (
                found.aim,
                found.at,
                found.fixed(TrackFix {
                    time: now,
                    x: aim.x,
                    y: aim.y,
                }),
            ),
            None => (aim, now, Vec::new()),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        match studio.flow_follow(&film, &aim.target(), at, &fixes, Arc::clone(&cancel)) {
            Ok(()) => {
                self.running = Some(Running {
                    shape: studio.flow_placed(&film),
                    film,
                    aim,
                    at,
                    fixes,
                    done: 0.0,
                    cancel,
                });
            }
            Err(error) => self.error = told(error),
        }
    }

    pub fn following(&mut self, done: f32) {
        if let Some(running) = &mut self.running {
            running.done = done;
        }
    }

    pub fn followed(&mut self, went: Result<TrackFound, String>) {
        let Some(running) = self.running.take() else {
            return;
        };
        match went {
            _ if running.cancel.load(Ordering::Relaxed) => {}
            Err(error) => self.error = told(error),
            Ok(found) if found.path.is_empty() => self.error = t("phoneTrack.never"),
            Ok(was) => {
                self.asked = None;
                self.film.clone_from(&running.film);
                self.found.insert(
                    running.film,
                    Found {
                        was,
                        aim: running.aim,
                        at: running.at,
                        fixes: running.fixes,
                        shape: running.shape,
                    },
                );
            }
        }
    }

    // ── what goes along ──

    /// The clip looked at and the name of what was found in it.
    fn track(&self, studio: &Studio) -> Option<(String, String)> {
        let film = self.film(studio)?;
        let id = self.found.get(&film)?.was.id.clone();
        Some((film, id))
    }

    /// The chosen clip goes along, from where it is at the playhead.
    fn attach(&mut self, studio: &mut Studio) {
        let (Some((film, track)), Some(rider)) = (self.track(studio), self.rider(studio)) else {
            return;
        };
        let at = (studio.flow_on(&film) && studio.flow_on(&rider)).then(|| studio.flow_now());
        let action = self.ride.action(&rider, &film, &track, at, false);
        self.put(action, "phoneTrack.attached", studio);
    }

    /// The rider chosen on the timeline.
    fn rider(&self, studio: &Studio) -> Option<String> {
        let film = self.film(studio)?;
        studio
            .flow_riders(&film)
            .into_iter()
            .map(|(id, _)| id)
            .find(|id| studio.flow_chosen(id))
    }

    /// Words made over the thing, going along with it.
    fn words(&mut self, studio: &mut Studio) {
        let Some((film, track)) = self.track(studio) else {
            return;
        };
        let Some((start, end)) = studio.flow_span(&film) else {
            return;
        };
        self.settled();
        let words = json!({
            "do": "add_text", "text": t("phoneTrack.words"), "start": start, "end": end,
        });
        let made = one(studio, &words).and_then(|clips| {
            clips
                .into_iter()
                .next()
                .ok_or_else(|| t("phoneJobs.didNotWork"))
        });
        match made {
            Ok(clip) => {
                studio.flow_choose(&clip);
                let action = self.ride.action(&clip, &film, &track, None, true);
                self.put(action, "phoneTrack.attached", studio);
            }
            Err(error) => self.error = error,
        }
    }

    /// How a clip goes along, changed; the one that began to with the last
    /// edit goes the new way at once.
    fn riding(&mut self, studio: &mut Studio, change: impl FnOnce(&mut Ride)) {
        change(&mut self.ride);
        let Some((_, last)) = self.held(studio).filter(|(_, last)| last["do"] == "attach") else {
            return;
        };
        let text = |name: &str| last[name].as_str().unwrap_or_default().to_owned();
        let over = last.get("dy").is_some();
        let action = self.ride.action(
            &text("clip"),
            &text("to"),
            &text("track"),
            last["at"].as_f64(),
            over,
        );
        self.put(action, "phoneTrack.attached", studio);
    }

    fn casts(&mut self, studio: &mut Studio, change: impl FnOnce(&mut Cast)) {
        let Some((film, track)) = self.track(studio) else {
            return;
        };
        let Some(cast) = &mut self.cast else {
            return;
        };
        change(cast);
        let action = cast.action(&film, &track);
        self.put(action, "phoneTrack.cast", studio);
    }

    /// The page's last edit, while nothing was done since.
    fn held(&self, studio: &Studio) -> Option<(Revision, Value)> {
        self.made
            .clone()
            .filter(|(left, _)| *left == studio.flow_revision())
    }

    /// Does it, in the place of the last one when that was the same thing
    /// and nothing was done since: that one comes back when this cannot be
    /// done.
    fn put(&mut self, action: Value, done: &str, studio: &mut Studio) {
        self.said.clear();
        self.error.clear();
        studio.flush_commit();
        let again = self
            .held(studio)
            .is_some_and(|(_, last)| last["do"] == action["do"] && last["clip"] == action["clip"]);
        if again {
            studio.undo();
        }
        match one(studio, &action) {
            Ok(_) => {
                self.said = t(done);
                self.made = Some((studio.flow_revision(), action));
            }
            Err(error) => {
                self.error = error;
                self.made = None;
                if again {
                    studio.redo();
                }
            }
        }
    }

    // ── what the page shows ──

    pub fn publish(&self, studio: &Studio, app: &App, models: &TrackModels) {
        let page = app.global::<crate::ui::Flow>();
        let chip = |id: &str, label: &str, on: bool| FlowChip {
            id: id.into(),
            label: label.into(),
            on,
        };
        page.set_track_working(self.running.is_some());
        if let Some(running) = &self.running {
            let along = format!("{:.0}", running.done * 100.0);
            page.set_track_note(tf("phoneTrack.looking", &[&along]).into());
            page.set_track_done(running.done);
        }
        let film = self.film(studio);
        let here = studio.flow_films();
        sync(
            &models.films,
            if here.len() > 1 {
                here.iter()
                    .map(|id| chip(id, &studio.flow_called(id), film.as_ref() == Some(id)))
                    .collect()
            } else {
                Vec::new()
            },
        );
        page.set_track_error(self.error.as_str().into());
        page.set_track_said(self.said.as_str().into());
        page.set_track_head(self.aim.head);
        page.set_track_on(film.as_deref().is_some_and(|film| studio.flow_on(film)));
        let found = film.as_deref().and_then(|film| self.found.get(film));
        let mode = match film.as_deref().map(|film| self.pointing(film)) {
            None => "none",
            Some(Pointing::Aim) => "aim",
            Some(Pointing::Fix) => "fix",
            Some(Pointing::Rest) => "found",
        };
        page.set_track_mode(mode.into());
        page.set_track_again(found.is_some());
        page.set_track_casting(self.casting);

        let mut dials = Vec::new();
        let dial = |id: &str, key: &str, value: f64, (low, high): (f64, f64), rest: f64| FlowDial {
            id: id.into(),
            label: t(key).into(),
            value: value as f32,
            low: low as f32,
            high: high as f32,
            rest: rest as f32,
            unit: "%".into(),
            step: 1.0,
        };
        if mode == "aim" && !self.aim.head {
            let range = (SIZES.0 * 100.0, SIZES.1 * 100.0);
            let held = self.aim.size * 100.0;
            dials.push(dial("track-size", "common.size", held, range, 18.0));
        }
        if let (Some(found), Some(film), "found") = (found, &film, mode) {
            let seen = format!("{:.0}", found.was.seen * 100.0);
            page.set_track_seen(tf("phoneTrack.seen", &[&seen]).into());
            let same = studio.flow_placed(film) == found.shape;
            page.set_track_moved(!same);
            let now = studio.flow_now();
            let gaps = found.was.lost.iter().take(if same { MOST_GAPS } else { 0 });
            sync(
                &models.gaps,
                gaps.map(|gap| {
                    let (from, to) = (format!("{:.1}", gap.from), format!("{:.1}", gap.to));
                    chip(
                        &gap.from.to_string(),
                        &tf("phoneTrack.lostAt", &[&from, &to]),
                        now >= gap.from && now < gap.to,
                    )
                })
                .collect(),
            );
            let riders = studio.flow_riders(film);
            let chosen = self.rider(studio);
            page.set_track_rider(chosen.is_some());
            sync(
                &models.riders,
                riders
                    .iter()
                    .map(|(id, name)| chip(id, name, chosen.as_ref() == Some(id)))
                    .collect(),
            );
            page.set_track_scale(self.ride.scale);
            page.set_track_rotation(self.ride.rotation);
            page.set_track_snap(self.ride.snap);
            let mut lost = self.ride.lost;
            if self.casting {
                page.set_track_cast(self.cast.is_some());
                sync(
                    &models.spells,
                    SPELLS
                        .iter()
                        .map(|spell| {
                            let on = self
                                .cast
                                .as_ref()
                                .is_some_and(|cast| cast.spell.id == spell.id);
                            chip(spell.id, spell.name, on)
                        })
                        .collect(),
                );
                if let Some(cast) = &self.cast {
                    lost = cast.lost;
                    page.set_track_square(cast.square);
                    page.set_track_outside(cast.outside);
                    let spell = cast.spell;
                    dials.push(FlowDial {
                        unit: "".into(),
                        step: if spell.high <= 3.0 { 0.1 } else { 1.0 },
                        ..dial(
                            "track-strength",
                            "phoneHead.strength",
                            cast.strength,
                            (spell.low, spell.high),
                            spell.rest,
                        )
                    });
                    let grow = cast.grow * 100.0;
                    dials.push(dial(
                        "track-grow",
                        "common.size",
                        grow,
                        (50.0, 400.0),
                        130.0,
                    ));
                }
            } else if chosen.is_some() {
                let rest = if found.aim.head { 10.0 } else { 0.0 };
                let held = self.ride.smooth.unwrap_or(rest);
                dials.push(dial(
                    "track-smooth",
                    "phoneHead.smooth",
                    held,
                    (0.0, 100.0),
                    rest,
                ));
            }
            sync(
                &models.lost,
                if found.was.lost.is_empty() {
                    Vec::new()
                } else {
                    LOST.iter()
                        .map(|(id, key)| chip(id, &t(key), lost == *id))
                        .collect()
                },
            );
        }
        sync(&models.dials, dials);
    }
}

impl TrackModels {
    /// Hands the lists to the page's global, once per window.
    pub fn bind(&self, app: &App) {
        fn of<T: Clone + 'static>(model: &Rc<VecModel<T>>) -> ModelRc<T> {
            ModelRc::from(model.clone())
        }
        let page = app.global::<crate::ui::Flow>();
        page.set_track_films(of(&self.films));
        page.set_track_gaps(of(&self.gaps));
        page.set_track_riders(of(&self.riders));
        page.set_track_lost(of(&self.lost));
        page.set_track_spells(of(&self.spells));
        page.set_track_dials(of(&self.dials));
    }
}

/// Does one of the engine's named actions; the clips it made, or why it
/// was not done.
fn one(studio: &mut Studio, action: &Value) -> Result<Vec<String>, String> {
    let went = studio.flow_bridge(std::slice::from_ref(action), None)?;
    match went.into_iter().next() {
        Some(went) => went.error.map_or(Ok(went.clips), Err),
        None => Err(t("phoneJobs.didNotWork")),
    }
}

/// What the engine says of a place that will not do, in the person's words.
fn told(error: String) -> String {
    if error.contains("no head") {
        t("phoneTrack.noHead")
    } else if error.contains("nothing to hold on to") {
        t("phoneTrack.bare")
    } else {
        error
    }
}

#[cfg(test)]
mod tests {
    use concat_api::bridge::Action;
    use concat_api::message::TrackGap;

    use super::*;

    const FRAME: (u32, u32) = (200, 100);

    fn spot(time: f64, x: f64) -> TrackPoint {
        TrackPoint {
            time,
            x,
            y: 0.5,
            width: 0.1,
            height: 0.2,
            rotation: 0.0,
            sure: 1.0,
        }
    }

    fn found() -> Found {
        Found {
            was: TrackFound {
                id: "t".to_owned(),
                seen: 0.8,
                lost: vec![TrackGap { from: 1.5, to: 2.5 }],
                path: vec![spot(0.0, 0.2), spot(1.0, 0.4), spot(3.0, 0.8)],
            },
            aim: Aim::default(),
            at: 0.0,
            fixes: Vec::new(),
            shape: String::new(),
        }
    }

    #[test]
    fn a_mark_is_dragged_and_sized_by_its_grips() {
        let aim = Aim::default().at(0.5, 0.5);
        // 0.18 of the shorter side is 18 pixels, 9 to the side of 200.
        assert_eq!(aim.grips(FRAME)[1], (0.545, 0.5));
        let moved = aim.dragged(HeadGrip::Head, (0.5, 0.5), (0.7, 0.4), FRAME);
        assert!((moved.x - 0.7).abs() < 1e-9 && (moved.y - 0.4).abs() < 1e-9);
        let grown = aim.dragged(HeadGrip::Size, (0.545, 0.5), (0.59, 0.5), FRAME);
        assert!((grown.size - 0.36).abs() < 1e-9);
        // It never turns inside out, and never leaves the frame.
        let shut = aim.dragged(HeadGrip::Size, (0.545, 0.5), (0.1, 0.5), FRAME);
        assert_eq!(shut.size, SIZES.0);
        assert_eq!(aim.at(3.0, -1.0).grips(FRAME)[0], (1.0, 0.0));
    }

    #[test]
    fn a_head_nobody_pointed_at_is_left_to_the_engine() {
        let head = Aim {
            head: true,
            ..Aim::default()
        };
        assert!(!head.drawn());
        assert!(matches!(
            head.target(),
            TrackTarget::Head {
                x: None,
                y: None,
                ..
            }
        ));
        let placed = head.at(0.3, 0.2);
        assert!(placed.drawn());
        assert!(matches!(
            placed.target(),
            TrackTarget::Head { x: Some(x), .. } if x == 0.3
        ));
    }

    #[test]
    fn a_place_is_known_between_frames_and_not_while_it_is_lost() {
        let found = found();
        assert!((found.spot_at(0.5).expect("seen").x - 0.3).abs() < 1e-9);
        assert!(found.spot_at(2.0).is_none());
        assert_eq!(found.nearest(2.9).expect("seen").time, 3.0);
        // The way is drawn as far as it is near, and not over the gap.
        assert_eq!(found.outline(2.0, FRAME).matches('M').count(), 2);
        assert_eq!(found.outline(0.5, FRAME).matches('M').count(), 2);
    }

    #[test]
    fn a_place_put_right_takes_the_place_of_the_same_moments() {
        let fix = |time, x| TrackFix { time, x, y: 0.5 };
        let mut found = found();
        found.fixes = found.fixed(fix(2.0, 0.1));
        found.fixes = found.fixed(fix(1.0, 0.2));
        found.fixes = found.fixed(fix(2.0, 0.3));
        assert_eq!(found.fixes, vec![fix(1.0, 0.2), fix(2.0, 0.3)]);
    }

    #[test]
    fn what_is_asked_for_is_what_the_engine_takes() {
        let ride = TrackPane::default().ride;
        let action = ride.action("a", "b", "t", Some(1.0), true);
        assert!(matches!(
            serde_json::from_value(action),
            Ok(Action::Attach { .. })
        ));
        let catalogue = concat_effects::Catalogue::builtin();
        for spell in &SPELLS {
            let param = catalogue
                .get(spell.id)
                .expect(spell.id)
                .manifest
                .params
                .iter()
                .find(|param| param.key == spell.knob)
                .expect(spell.knob);
            assert!(spell.low >= param.min && spell.high <= param.max);
            let cast = Cast {
                spell,
                strength: spell.rest,
                square: true,
                outside: false,
                grow: 1.3,
                lost: LOST[2].0,
            };
            assert!(matches!(
                serde_json::from_value(cast.action("a", "t")),
                Ok(Action::AttachEffect { .. })
            ));
        }
    }
}
