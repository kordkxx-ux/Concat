// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The OverFlow page's To the drums: a knob of an effect, or the clip's own
//! size, place or turn, tied to the kicks, the snares or a band of the song
//! heard over the clip. The phone's panel of the same name does the same;
//! what is laid is the engine's own `react`, which lays ordinary keys.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use concat_api::message::SoundPart;
use concat_core::Halt;
use concat_doc::Revision;
use concat_doc::commands::KeyProperty;
use concat_doc::model::Item;
use concat_effects::Catalogue;
use concat_effects::manifest::{Param, ParamType};
use serde_json::{Value, json};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::doc_view::{self, Kind};
use crate::i18n::t;
use crate::studio::drums::LAST;
use crate::studio::{Studio, sync};
use crate::ui::{App, FlowCard, FlowChip, FlowDial};

/// What in a sound a number follows, by the engine's names for it.
const PARTS: [(SoundPart, &str, &str); 5] = [
    (SoundPart::Kick, "kick", "phoneReact.kick"),
    (SoundPart::Snare, "snare", "phoneReact.snare"),
    (SoundPart::Low, "low", "phoneReact.bass"),
    (SoundPart::Mid, "mid", "phoneReact.mid"),
    (SoundPart::High, "high", "phoneReact.high"),
];
/// How many places along a clip a band's loudness is drawn at.
const DRAWN: usize = 240;

/// A number of the clip itself that can be tied: what the page and the
/// engine's actions call it, its words, a slider's range, and how far from
/// where it is it goes unless told otherwise.
struct Own {
    id: &'static str,
    property: KeyProperty,
    words: &'static str,
    low: f64,
    high: f64,
    reach: f64,
}

const OWN: [Own; 5] = [
    Own {
        id: "scale",
        property: KeyProperty::Scale,
        words: "common.scale",
        low: 0.2,
        high: 3.0,
        reach: 0.3,
    },
    Own {
        id: "rotation",
        property: KeyProperty::Rotation,
        words: "common.rotation",
        low: -45.0,
        high: 45.0,
        reach: 6.0,
    },
    Own {
        id: "x",
        property: KeyProperty::OffsetX,
        words: "phoneReact.across",
        low: -0.5,
        high: 0.5,
        reach: 0.06,
    },
    Own {
        id: "y",
        property: KeyProperty::OffsetY,
        words: "phoneReact.down",
        low: -0.5,
        high: 0.5,
        reach: 0.06,
    },
    Own {
        id: "opacity",
        property: KeyProperty::Opacity,
        words: "common.opacity",
        low: 0.0,
        high: 1.0,
        reach: -1.0,
    },
];

/// What is tied: a knob of an effect, or a number of the clip itself.
#[derive(Clone, Debug, PartialEq)]
enum Tied {
    Own(&'static str),
    Knob { package: String, key: String },
}

/// How it follows: shares are 0 to 100, times seconds, `from` and `to` the
/// number at rest and on the hardest hit.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ask {
    part: SoundPart,
    strength: f64,
    threshold: f64,
    attack: f64,
    release: f64,
    from: f64,
    to: f64,
}

const USUAL: Ask = Ask {
    part: SoundPart::Kick,
    strength: 70.0,
    threshold: 15.0,
    attack: 0.0,
    release: 0.3,
    from: 0.0,
    to: 100.0,
};

/// One click: an effect, or the clip's own size, already set to follow a
/// part of the sound.
struct Trick {
    /// The same in every language.
    name: &'static str,
    card: &'static str,
    /// The effect and its knob; the clip's size when none, and then `from`
    /// and `to` are factors on what it is.
    knob: Option<(&'static str, &'static str)>,
    ask: Ask,
    with: &'static [(&'static str, f64)],
}

const TRICKS: [Trick; 8] = [
    Trick {
        name: "Zoom",
        card: "concat.zoom-pulse",
        knob: None,
        ask: Ask {
            from: 1.0,
            to: 1.3,
            ..USUAL
        },
        with: &[],
    },
    Trick {
        name: "Shake",
        card: "overflow.edit-shake",
        knob: Some(("overflow.edit-shake", "amount")),
        ask: Ask {
            release: 0.35,
            ..USUAL
        },
        with: &[],
    },
    Trick {
        name: "Lens",
        card: "overflow.bulge",
        knob: Some(("overflow.bulge", "amount")),
        ask: Ask {
            release: 0.35,
            to: 60.0,
            ..USUAL
        },
        with: &[("radius", 100.0)],
    },
    Trick {
        name: "Rush",
        card: "concat.zoom-blur",
        knob: Some(("concat.zoom-blur", "amount")),
        ask: Ask {
            release: 0.25,
            to: 60.0,
            ..USUAL
        },
        with: &[],
    },
    Trick {
        name: "Flash",
        card: "concat.exposure",
        knob: Some(("concat.exposure", "stops")),
        ask: Ask {
            part: SoundPart::Snare,
            release: 0.2,
            to: 3.0,
            ..USUAL
        },
        with: &[],
    },
    Trick {
        name: "RGB",
        card: "overflow.colour-hit",
        knob: Some(("overflow.colour-hit", "amount")),
        ask: Ask {
            part: SoundPart::Snare,
            release: 0.25,
            ..USUAL
        },
        with: &[("settle", 0.0)],
    },
    Trick {
        name: "Glitch",
        card: "overflow.block-glitch",
        knob: Some(("overflow.block-glitch", "amount")),
        ask: Ask {
            part: SoundPart::Snare,
            release: 0.2,
            ..USUAL
        },
        with: &[("settle", 0.0)],
    },
    Trick {
        name: "Glow",
        card: "overflow.deep-glow",
        knob: Some(("overflow.deep-glow", "amount")),
        ask: Ask {
            part: SoundPart::Low,
            threshold: 25.0,
            ..USUAL
        },
        with: &[],
    },
];

impl Trick {
    fn tied(&self) -> Tied {
        match self.knob {
            None => Tied::Own("scale"),
            Some((package, key)) => Tied::Knob {
                package: package.to_owned(),
                key: key.to_owned(),
            },
        }
    }
}

fn own(id: &str) -> Option<&'static Own> {
    OWN.iter().find(|one| one.id == id)
}

/// The knobs of an effect that can follow a sound.
fn knobs(package: &str) -> Vec<&'static Param> {
    Catalogue::builtin()
        .get(package)
        .map(|found| found.manifest.params.iter())
        .into_iter()
        .flatten()
        .filter(|knob| matches!(knob.kind, ParamType::Float | ParamType::Int))
        .collect()
}

/// Where in the clip's chain the effect is, the last when there are several.
fn place(clip: &Item, package: &str) -> Option<usize> {
    doc_view::chain(&clip.effects)
        .iter()
        .rposition(|effect| effect.package == package)
}

/// Whether what is tied has keys on the clip.
fn rides(clip: &Item, tied: &Tied) -> bool {
    match tied {
        Tied::Own(id) => {
            own(id).is_some_and(|one| doc_view::animated(clip, one.property).is_keyed())
        }
        Tied::Knob { package, key } => {
            let chain = doc_view::chain(&clip.effects);
            place(clip, package).is_some_and(|at| !doc_view::param_keys(chain[at], key).is_empty())
        }
    }
}

/// The two ends for `clip` when they were set on `lead`: every clip goes as
/// far, from where it is itself.
fn ends(one: &Own, lead: &Item, clip: &Item, ask: &Ask) -> (f64, f64) {
    let value = |item: &Item| doc_view::animated(item, one.property).value;
    match one.property {
        KeyProperty::Opacity => (ask.from, ask.to),
        KeyProperty::Scale => {
            let by = value(clip) / value(lead).max(1e-3);
            (ask.from * by, ask.to * by)
        }
        _ => {
            let by = value(clip) - value(lead);
            (ask.from + by, ask.to + by)
        }
    }
}

/// The engine's actions that tie it on `clips`, the effect put on first
/// where it is missing, at rest.
fn actions(
    clips: &[(&str, &Item)],
    lead: &Item,
    tied: &Tied,
    song: &str,
    ask: &Ask,
    with: &[(&str, f64)],
) -> Vec<Value> {
    let part = PARTS
        .iter()
        .find(|(part, ..)| *part == ask.part)
        .map_or("kick", |(_, name, _)| name);
    let mut out = Vec::new();
    for (id, clip) in clips {
        let mut react = json!({
            "do": "react", "clip": id, "song": song, "part": part,
            "strength": ask.strength, "threshold": ask.threshold,
            "attack": ask.attack, "release": ask.release,
            "from": ask.from, "to": ask.to,
        });
        match tied {
            Tied::Own(name) => {
                let Some(one) = own(name) else {
                    continue;
                };
                let (from, to) = ends(one, lead, clip, ask);
                react["from"] = json!(from);
                react["to"] = json!(to);
                react["property"] = json!(one.id);
            }
            Tied::Knob { package, key } => {
                let index = place(clip, package).unwrap_or_else(|| {
                    let chain = doc_view::chain(&clip.effects);
                    let at = chain
                        .iter()
                        .position(|effect| effect.package == LAST)
                        .unwrap_or(chain.len());
                    let mut params = json!({ key.as_str(): ask.from });
                    for (knob, value) in with {
                        params[*knob] = json!(value);
                    }
                    out.push(json!({
                        "do": "add_effect", "clip": id, "effect": package,
                        "params": params, "index": at,
                    }));
                    at
                });
                react["index"] = json!(index);
                react["param"] = json!(key);
            }
        }
        out.push(react);
    }
    out
}

/// What takes a tie off again: the keys, and the effect too where at rest it
/// does nothing.
fn undone(clips: &[(&str, &Item)], tied: &Tied) -> Vec<Value> {
    clips
        .iter()
        .filter(|(_, clip)| rides(clip, tied))
        .filter_map(|(id, clip)| match tied {
            Tied::Own(name) => Some(json!({
                "do": "remove_keys", "clip": id, "property": name,
            })),
            Tied::Knob { package, key } => {
                let index = place(clip, package)?;
                let effect = doc_view::chain(&clip.effects)[index];
                let rest = doc_view::param(effect, key).or_else(|| {
                    Some(knobs(package).iter().find(|knob| knob.key == *key)?.default)
                })?;
                let trick = TRICKS
                    .iter()
                    .any(|trick| trick.tied() == *tied && trick.ask.from == rest);
                Some(if trick {
                    json!({ "do": "remove_effect", "clip": id, "index": index })
                } else {
                    // Setting a knob takes its keys off.
                    json!({
                        "do": "set_effect", "clip": id, "index": index,
                        "params": { key.as_str(): rest },
                    })
                })
            }
        })
        .collect()
}

#[derive(Default)]
pub struct ReactModels {
    songs: Rc<VecModel<FlowChip>>,
    tricks: Rc<VecModel<FlowCard>>,
    targets: Rc<VecModel<FlowChip>>,
    knobs: Rc<VecModel<FlowChip>>,
    parts: Rc<VecModel<FlowChip>>,
    dials: Rc<VecModel<FlowDial>>,
    ends: Rc<VecModel<FlowDial>>,
}

/// The listening under way.
struct Work {
    done: f32,
    cancel: Arc<AtomicBool>,
    /// Something is to be tied once the song has been heard.
    then: bool,
}

/// The page's state.
pub struct ReactPane {
    epoch: u64,
    up: bool,
    song: String,
    everywhere: bool,
    /// Nothing is picked to follow the sound at first.
    tied: Option<Tied>,
    ask: Ask,
    with: &'static [(&'static str, f64)],
    /// The kicks and snares are drawn on the song's clip.
    marks: bool,
    work: Option<Work>,
    /// The timeline as the page's last edit left it, and the clips it was
    /// of: a slider moved right after has it done again in its place.
    made: Option<(Revision, Vec<String>)>,
    error: String,
}

impl Default for ReactPane {
    fn default() -> ReactPane {
        ReactPane {
            epoch: 0,
            up: false,
            song: String::new(),
            everywhere: false,
            tied: None,
            ask: USUAL,
            with: &[],
            marks: true,
            work: None,
            made: None,
            error: String::new(),
        }
    }
}

impl ReactPane {
    /// Forgets what belonged to a project that is no longer open.
    pub fn settle(&mut self) {
        let epoch = crate::host::project_epoch();
        if self.epoch != epoch {
            self.stop();
            *self = ReactPane {
                epoch,
                up: self.up,
                marks: self.marks,
                ..ReactPane::default()
            };
        }
    }

    /// Whether what was heard is drawn on the timeline.
    pub fn marks(&self) -> bool {
        self.marks
    }

    fn stop(&self) {
        if let Some(work) = &self.work {
            work.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The song picked while it is heard over the clip, else the first.
    fn song(&self, clip: &str, studio: &Studio) -> Option<String> {
        let songs = studio.drums_songs(clip);
        let held = songs.iter().find(|(id, _)| *id == self.song);
        held.or_else(|| songs.first()).map(|(id, _)| id.clone())
    }

    /// Something done on the page; false for a name that is none of its.
    pub fn act(&mut self, what: &str, on: &str, studio: &mut Studio) -> bool {
        match what {
            // Every page is told of each turn to another.
            "page" => {
                self.up = on == "react";
                self.recall(studio);
                return false;
            }
            "react-song" => {
                self.song = on.to_owned();
                self.made = None;
                self.recall(studio);
            }
            "react-listen" => self.listen(false, studio),
            "react-stop" => self.stop(),
            "react-marks" => self.marks = !self.marks,
            "react-everywhere" => {
                self.everywhere = !self.everywhere;
                self.made = None;
            }
            "react-trick" => {
                let Some(trick) = TRICKS.iter().find(|trick| trick.name == on) else {
                    return true;
                };
                self.made = None;
                self.tied = Some(trick.tied());
                self.ask = trick.ask;
                self.with = trick.with;
                if trick.knob.is_none()
                    && let Some(size) = self.lead(studio).map(|clip| clip.picture.scale.value)
                {
                    self.ask.from *= size;
                    self.ask.to *= size;
                }
                self.go(studio);
            }
            "react-target" => {
                self.made = None;
                self.error.clear();
                self.with = &[];
                self.tied = match own(on) {
                    Some(one) => Some(Tied::Own(one.id)),
                    None => knobs(on)
                        .iter()
                        .find(|knob| knob.key == "amount")
                        .or(knobs(on).first())
                        .map(|knob| Tied::Knob {
                            package: on.to_owned(),
                            key: knob.key.clone(),
                        }),
                };
                self.rest(studio);
            }
            "react-knob" => {
                if let Some(Tied::Knob { key, .. }) = &mut self.tied {
                    on.clone_into(key);
                    self.made = None;
                    self.rest(studio);
                }
            }
            "react-part" => {
                if let Some((part, ..)) = PARTS.iter().find(|(_, name, _)| *name == on) {
                    self.ask.part = *part;
                    self.again(studio);
                }
            }
            "react-tie" => self.go(studio),
            "react-untie" => {
                let clips = self.clips(studio);
                let Some(tied) = &self.tied else {
                    return true;
                };
                let off = undone(&items(&clips, studio), tied);
                self.made = None;
                self.error = match studio.flow_bridge(&off, None) {
                    Ok(_) => String::new(),
                    Err(error) => error,
                };
            }
            _ => return false,
        }
        true
    }

    /// A slider of the page; false for one that is none of its.
    pub fn set(&mut self, what: &str, value: f64, studio: &mut Studio) -> bool {
        let ask = &mut self.ask;
        match what {
            "react-strength" => ask.strength = value.clamp(0.0, 100.0),
            "react-threshold" => ask.threshold = value.clamp(0.0, 95.0),
            "react-attack" => ask.attack = value.clamp(0.0, 1.0),
            "react-release" => ask.release = value.clamp(0.02, 2.0),
            "react-from" => ask.from = value,
            "react-to" => ask.to = value,
            _ => return false,
        }
        self.again(studio);
        true
    }

    /// Reads what was heard in the song on another day.
    fn recall(&self, studio: &Studio) {
        if self.up
            && let Some(clip) = self.clips(studio).first()
            && let Some(song) = self.song(clip, studio)
        {
            studio.drums_recall(&song);
        }
    }

    fn clips(&self, studio: &Studio) -> Vec<String> {
        let mut clips = studio.drums_clips(self.everywhere);
        // A layer over the others has no place or size of its own.
        if matches!(self.tied, Some(Tied::Own(_))) {
            clips.retain(|id| studio.kind_by(id) != Kind::Layer);
        }
        clips
    }

    fn lead<'a>(&self, studio: &'a Studio) -> Option<&'a Item> {
        studio.clip(self.clips(studio).first()?)
    }

    /// The two ends, for what was just picked: from where it is now.
    fn rest(&mut self, studio: &Studio) {
        let Some(lead) = self.lead(studio) else {
            return;
        };
        match &self.tied {
            Some(Tied::Own(id)) => {
                if let Some(one) = own(id) {
                    let value = doc_view::animated(lead, one.property).value;
                    self.ask.from = value;
                    self.ask.to = (value + one.reach).clamp(one.low, one.high);
                }
            }
            Some(Tied::Knob { package, key }) => {
                let Some(knob) = knobs(package).into_iter().find(|knob| knob.key == *key) else {
                    return;
                };
                let held = place(lead, package)
                    .and_then(|at| doc_view::param(doc_view::chain(&lead.effects)[at], key))
                    .unwrap_or(knob.default);
                self.ask.from = held;
                // From a knob turned most of the way up, down is further.
                let up = knob.max - held >= held - knob.min;
                self.ask.to = if up { knob.max } else { knob.min };
            }
            None => {}
        }
    }

    // ── listening ──

    fn listen(&mut self, then: bool, studio: &mut Studio) {
        if self.work.is_some() {
            return;
        }
        self.error.clear();
        let Some(song) = self
            .clips(studio)
            .first()
            .and_then(|clip| self.song(clip, studio))
        else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        match studio.drums_listen(&song, Arc::clone(&cancel)) {
            Ok(()) => {
                self.work = Some(Work {
                    done: 0.0,
                    cancel,
                    then,
                });
            }
            Err(error) => self.error = error,
        }
    }

    pub fn drumming(&mut self, done: f32) {
        if let Some(work) = &mut self.work {
            work.done = done;
        }
    }

    pub fn drummed(&mut self, went: Result<(), Halt>, studio: &mut Studio) {
        let Some(work) = self.work.take() else {
            return;
        };
        match went {
            Ok(()) if work.then => self.go(studio),
            Ok(()) | Err(Halt::Cancelled) => {}
            Err(Halt::Failed(error)) => self.error = error,
        }
    }

    // ── tying ──

    /// Ties it, hearing the song first when nobody has.
    fn go(&mut self, studio: &mut Studio) {
        self.error.clear();
        let clips = self.clips(studio);
        let Some(first) = clips.first() else {
            self.error = t("phoneCatalogue.selectToApply");
            return;
        };
        let Some(song) = self.song(first, studio) else {
            self.error = t("phoneReact.noSong");
            return;
        };
        studio.drums_recall(&song);
        if studio.drums_of(&song).is_none() {
            self.listen(true, studio);
            return;
        }
        self.lay(&clips, &song, studio);
    }

    fn lay(&mut self, clips: &[String], song: &str, studio: &mut Studio) {
        let Some(tied) = self.tied.clone() else {
            return;
        };
        let (ask, with) = (self.ask, self.with);
        let held: Vec<(String, Item)> = clips
            .iter()
            .filter_map(|id| Some((id.clone(), studio.clip(id)?.clone())))
            .collect();
        let Some((_, lead)) = held.first() else {
            return;
        };
        let went = studio.drums_tie(clips, &|some| {
            let some: Vec<(&str, &Item)> = held
                .iter()
                .filter(|(id, _)| some.contains(id))
                .map(|(id, item)| (id.as_str(), item))
                .collect();
            actions(&some, lead, &tied, song, &ask, with)
        });
        match went {
            Ok(()) => self.made = Some((studio.flow_revision(), clips.to_vec())),
            Err(error) => {
                log::info!("overflow: nothing was tied: {error}");
                self.made = None;
                self.error = t("phoneReact.nothing");
            }
        }
    }

    /// Does the last one again, set as it is now, in its place: while
    /// nothing else was done since.
    fn again(&mut self, studio: &mut Studio) {
        self.error.clear();
        let held = self
            .made
            .take()
            .filter(|(left, _)| *left == studio.flow_revision());
        let Some((left, clips)) = held else {
            return;
        };
        let song = clips.first().and_then(|clip| self.song(clip, studio));
        let Some(song) = song else {
            return;
        };
        studio.undo();
        self.lay(&clips, &song, studio);
        if self.made.is_none() {
            // Nothing is that loud: what was there is better than nothing,
            // and the next move of the slider has something to change.
            studio.redo();
            if studio.flow_revision() == left {
                self.made = Some((left, clips));
            }
        }
    }

    // ── what the page shows ──

    pub fn publish(
        &self,
        studio: &Studio,
        app: &App,
        models: &ReactModels,
        card: impl Fn(&str) -> slint::Image,
    ) {
        if !self.up {
            return;
        }
        // Another clip may have been chosen since.
        self.recall(studio);
        let page = app.global::<crate::ui::Flow>();
        let chip = |id: &str, label: &str, on: bool| FlowChip {
            id: id.into(),
            label: label.into(),
            on,
        };
        let clips = self.clips(studio);
        let clip = clips.first();
        let songs = clip.map_or_else(Vec::new, |clip| studio.drums_songs(clip));
        let song = clip.and_then(|clip| self.song(clip, studio));
        let heard = song
            .as_deref()
            .is_some_and(|song| studio.drums_of(song).is_some());
        page.set_react_clip(clip.is_some());
        page.set_react_song(song.is_some());
        page.set_react_heard(heard);
        page.set_react_everywhere(self.everywhere);
        page.set_react_marks(self.marks);
        page.set_react_working(self.work.is_some());
        page.set_react_done(self.work.as_ref().map_or(0.0, |work| work.done));
        page.set_react_error(self.error.as_str().into());
        sync(
            &models.songs,
            if songs.len() > 1 {
                songs
                    .iter()
                    .map(|(id, name)| chip(id, name, song.as_ref() == Some(id)))
                    .collect()
            } else {
                Vec::new()
            },
        );
        let item = clip.and_then(|id| studio.clip(id));
        sync(
            &models.tricks,
            TRICKS
                .iter()
                .map(|trick| FlowCard {
                    id: trick.name.into(),
                    name: trick.name.into(),
                    art: card(trick.card),
                    on: item.is_some_and(|item| rides(item, &trick.tied())),
                })
                .collect(),
        );

        // ── what moves ──
        let mut targets = Vec::new();
        if let Some(item) = item {
            if studio.kind(item) != Kind::Layer {
                targets.extend(OWN.iter().map(|one| {
                    let on = self.tied == Some(Tied::Own(one.id));
                    chip(one.id, &t(one.words), on)
                }));
            }
            let mut seen: Vec<&str> = Vec::new();
            for effect in doc_view::chain(&item.effects) {
                let id = effect.package.as_str();
                if seen.contains(&id) || knobs(id).is_empty() {
                    continue;
                }
                seen.push(id);
                let name = Catalogue::builtin()
                    .get(id)
                    .map_or(id, |found| found.manifest.effect.name.as_str());
                let on = matches!(&self.tied, Some(Tied::Knob { package, .. }) if package == id);
                targets.push(chip(id, name, on));
            }
        }
        sync(&models.targets, targets);
        let knob = match &self.tied {
            Some(Tied::Knob { package, key }) => {
                let all = knobs(package);
                sync(
                    &models.knobs,
                    if all.len() > 1 {
                        all.iter()
                            .map(|knob| chip(&knob.key, &knob.label, knob.key == *key))
                            .collect()
                    } else {
                        Vec::new()
                    },
                );
                all.into_iter().find(|knob| knob.key == *key)
            }
            _ => {
                sync(&models.knobs, Vec::new());
                None
            }
        };
        page.set_react_tied(self.tied.is_some());
        page.set_react_rides(
            item.zip(self.tied.as_ref())
                .is_some_and(|(item, tied)| rides(item, tied)),
        );

        // ── what it follows ──
        let over = |part: SoundPart| match (clip, &song) {
            (Some(clip), Some(song)) => studio.drums_over(clip, song, part),
            _ => Vec::new(),
        };
        sync(
            &models.parts,
            PARTS
                .iter()
                .map(|(part, name, words)| {
                    let count = match part {
                        SoundPart::Kick | SoundPart::Snare if heard => {
                            format!(" · {}", over(*part).len())
                        }
                        _ => String::new(),
                    };
                    chip(
                        name,
                        &format!("{}{count}", t(words)),
                        self.ask.part == *part,
                    )
                })
                .collect(),
        );
        let mut graph = String::new();
        let mut now = -1.0;
        if let (Some(clip), Some(song)) = (clip, &song) {
            let (start, end) = studio.flow_span(clip).unwrap_or_default();
            let long = (end - start).max(1e-6);
            now = (studio.flow_now() - start) / long;
            for (at, force) in over(self.ask.part) {
                let x = (at - start) / long * 1000.0;
                graph.push_str(&format!(
                    "M {x:.1} 100 L {x:.1} {:.1} ",
                    100.0 - force * 100.0
                ));
            }
            let levels = studio.drums_levels(clip, song, self.ask.part, DRAWN);
            for (at, level) in levels.iter().enumerate() {
                let x = (at as f64 + 0.5) / DRAWN as f64 * 1000.0;
                graph.push_str(&format!(
                    "M {x:.1} 100 L {x:.1} {:.1} ",
                    99.0 - level * 99.0
                ));
            }
        }
        page.set_react_graph(graph.into());
        page.set_react_now(now as f32);
        page.set_react_low(1.0 - (self.ask.threshold / 100.0) as f32);
        let trick = TRICKS
            .iter()
            .find(|trick| Some(trick.tied()) == self.tied)
            .map_or(USUAL, |trick| trick.ask);
        let dial = |id: &str, words: &str, value: f64, (low, high): (f64, f64), rest: f64| {
            let seconds = high <= 2.0;
            FlowDial {
                id: id.into(),
                label: t(words).into(),
                value: value as f32,
                low: low as f32,
                high: high as f32,
                rest: rest as f32,
                unit: if seconds { "s" } else { "%" }.into(),
                step: if seconds { 0.01 } else { 1.0 },
            }
        };
        let ask = &self.ask;
        sync(
            &models.dials,
            vec![
                dial(
                    "react-strength",
                    "phoneHits.strength",
                    ask.strength,
                    (0.0, 100.0),
                    trick.strength,
                ),
                dial(
                    "react-threshold",
                    "phoneReact.threshold",
                    ask.threshold,
                    (0.0, 95.0),
                    trick.threshold,
                ),
                dial(
                    "react-attack",
                    "phoneReact.attack",
                    ask.attack,
                    (0.0, 1.0),
                    trick.attack,
                ),
                dial(
                    "react-release",
                    "phoneReact.release",
                    ask.release,
                    (0.02, 2.0),
                    trick.release,
                ),
            ],
        );
        let range = match &self.tied {
            Some(Tied::Own(id)) => own(id).map(|one| (one.low, one.high)),
            _ => knob.map(|knob| (knob.min, knob.max)),
        };
        sync(
            &models.ends,
            range.map_or_else(Vec::new, |(low, high)| {
                let fine = if high - low <= 10.0 { 0.01 } else { 1.0 };
                let end = |id: &str, words: &str, value: f64| FlowDial {
                    unit: "".into(),
                    step: fine,
                    ..dial(id, words, value, (low, high), value)
                };
                vec![
                    end("react-from", "phoneReact.rest", ask.from),
                    end("react-to", "phoneReact.peak", ask.to),
                ]
            }),
        );
    }
}

fn items<'a>(clips: &'a [String], studio: &'a Studio) -> Vec<(&'a str, &'a Item)> {
    clips
        .iter()
        .filter_map(|id| Some((id.as_str(), studio.clip(id)?)))
        .collect()
}

impl ReactModels {
    pub fn bind(&self, app: &App) {
        let page = app.global::<crate::ui::Flow>();
        page.set_react_songs(ModelRc::from(self.songs.clone()));
        page.set_react_tricks(ModelRc::from(self.tricks.clone()));
        page.set_react_targets(ModelRc::from(self.targets.clone()));
        page.set_react_knobs(ModelRc::from(self.knobs.clone()));
        page.set_react_parts(ModelRc::from(self.parts.clone()));
        page.set_react_dials(ModelRc::from(self.dials.clone()));
        page.set_react_ends(ModelRc::from(self.ends.clone()));
    }
}

#[cfg(test)]
mod tests {
    use concat_doc::commands::{Command, ItemPatch};
    use concat_doc::model::MediaKind;

    use super::*;
    use crate::doc_view::bench::Bench;

    #[test]
    fn every_trick_turns_a_knob_that_ships_within_its_range() {
        for trick in &TRICKS {
            assert!(
                crate::flow::reel(trick.card).is_some(),
                "{} has no picture",
                trick.name
            );
            let Some((package, key)) = trick.knob else {
                continue;
            };
            let all = knobs(package);
            let knob = |name: &str| {
                let found = all.iter().find(|knob| knob.key == name);
                *found.unwrap_or_else(|| panic!("{package} has no {name}"))
            };
            let tied = knob(key);
            for end in [trick.ask.from, trick.ask.to] {
                assert!(tied.min <= end && end <= tied.max, "{}", trick.name);
            }
            for (name, value) in trick.with {
                assert!(
                    knob(name).min <= *value && *value <= knob(name).max,
                    "{package}"
                );
            }
        }
    }

    #[test]
    fn an_effect_is_put_on_once_and_before_motion_blur() {
        let mut bench = Bench::new();
        let lane = bench.main_lane();
        let media = bench.add_media("a.mov", MediaKind::Video, 4.0);
        let id = bench.add_clip(media, lane, 0.0);
        bench.apply(&Command::UpdateClip {
            item: id,
            patch: ItemPatch {
                effects: Some(vec![doc_view::new_effect(LAST)]),
                ..ItemPatch::default()
            },
        });
        let shake = &TRICKS[1];
        let clip = doc_view::item(bench.doc(), id).expect("there").clone();
        let made = |clip: &Item| {
            actions(
                &[("c1", clip)],
                clip,
                &shake.tied(),
                "c9",
                &shake.ask,
                shake.with,
            )
        };
        let first = made(&clip);
        assert_eq!(first.len(), 2);
        assert_eq!(
            (&first[0]["do"], &first[0]["index"]),
            (&json!("add_effect"), &json!(0))
        );
        assert_eq!(
            (&first[1]["do"], &first[1]["index"]),
            (&json!("react"), &json!(0))
        );
        // There already: only its keys are laid.
        bench.apply(&Command::UpdateClip {
            item: id,
            patch: ItemPatch {
                effects: Some(vec![
                    doc_view::new_effect("overflow.edit-shake"),
                    doc_view::new_effect(LAST),
                ]),
                ..ItemPatch::default()
            },
        });
        let clip = doc_view::item(bench.doc(), id).expect("there").clone();
        let second = made(&clip);
        assert_eq!(second.len(), 1);
        assert_eq!(second[0]["index"], json!(0));
    }

    #[test]
    fn every_clip_goes_as_far_from_where_it_is_itself() {
        let mut bench = Bench::new();
        let lane = bench.main_lane();
        let media = bench.add_media("a.mov", MediaKind::Video, 4.0);
        let id = bench.add_clip(media, lane, 0.0);
        let lead = doc_view::item(bench.doc(), id).expect("there").clone();
        let mut twice = lead.clone();
        twice.picture.scale.value = 2.0;
        twice.picture.rotation.value = 10.0;
        let ask = Ask {
            from: 1.0,
            to: 1.5,
            ..USUAL
        };
        assert_eq!(ends(&OWN[0], &lead, &twice, &ask), (2.0, 3.0));
        assert_eq!(ends(&OWN[1], &lead, &twice, &ask), (11.0, 11.5));
        assert_eq!(ends(&OWN[4], &lead, &twice, &ask), (1.0, 1.5));
    }
}
