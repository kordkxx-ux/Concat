// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The library's OverFlow page: presets, an edit to the beat, the cutout,
//! Time Remap, and asking for an edit in words. What it knows without a
//! window is `crate::flow`; what it does to the timeline is
//! `studio::flow`.
//!
//! The page has many small lists of choices, so it speaks in four
//! callbacks: a thing done to a named choice, a value set, a text typed,
//! and the page shown.

mod bridge;
mod duck;
mod hits;
mod layers;
mod react;
mod track;

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use concat_api::hands::HeardSong;
use concat_api::message::{CurvePoint, TrackFound};
use concat_api::wire::Subject;
use concat_core::Halt;
use concat_doc::Revision;
use serde_json::Value;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::flow::ai::{self, Answer, Provider};
use crate::flow::{self, Kept, Link, List, Preset, Style};
use crate::host::{spawn_long, spawn_long_in_project};
use crate::i18n::{t, tf};
use crate::studio::{Studio, sync};
use crate::ui::{App, FlowCard, FlowChip};

pub use track::Aim;

/// The category of the person's own presets.
const OWN: &str = "own";
/// Kelvins a step of warmth is.
const WARMTH: f64 = 35.0;

/// Everything that can happen to the page.
#[derive(Debug)]
pub enum FlowMsg {
    /// A library is showing the page, or not.
    Shown(bool),
    /// Something done to a choice, both by name.
    Act(String, String),
    /// A slider.
    Set(String, f64),
    /// A field typed in.
    Typed(String, String),
    /// The song being heard, or the videos looked through: how far.
    Hearing(&'static str, f32),
    Heard(Result<HeardSong, Halt>),
    Smoothing(f32),
    Smoothed,
    /// A picture picked to take the colour of.
    Match(PathBuf),
    /// Which services have a key.
    Connected([bool; 4]),
    /// A key tried: the models it may use, or why not.
    Checked(Provider, Result<Vec<String>, String>),
    Answered(Result<Answer, String>),
    /// What Mixtape, Head Bump or Check needs first: what, and how far.
    Working(&'static str, f32),
    Worked(Result<(), Halt>),
    /// Something followed through its clip: how far, and what was found.
    Following(f32),
    Followed(Result<TrackFound, String>),
    /// A song heard for its drums: how far, and how it went.
    Drumming(f32),
    Drummed(Result<(), Halt>),
    /// What is heard with the music listened to for speech, the same way.
    Speaking(f32),
    Spoken(Result<(), Halt>),
}

/// The page's lists, as the window holds them.
#[derive(Default)]
pub struct FlowModels {
    categories: Rc<VecModel<FlowChip>>,
    presets: Rc<VecModel<FlowCard>>,
    songs: Rc<VecModel<FlowChip>>,
    styles: Rc<VecModel<FlowCard>>,
    lengths: Rc<VecModel<FlowChip>>,
    paces: Rc<VecModel<FlowChip>>,
    lists: [Rc<VecModel<FlowChip>>; 4],
    looks: Rc<VecModel<FlowCard>>,
    behind: Rc<VecModel<FlowChip>>,
    providers: Rc<VecModel<FlowChip>>,
    models: Rc<VecModel<FlowChip>>,
    bridge: bridge::BridgeModels,
    track: track::TrackModels,
    hits: hits::HitModels,
    react: react::ReactModels,
    layers: layers::LayerModels,
    duck: duck::DuckModels,
}

/// A beat edit's hearing under way.
struct Hearing {
    key: String,
    song: String,
    stage: &'static str,
    done: f32,
    cancel: Arc<AtomicBool>,
}

/// The page's state.
#[derive(Default)]
pub struct FlowPane {
    pub shown: bool,
    /// Mixtape, Head Bump and Check.
    pub bridge: bridge::BridgePane,
    pub track: track::TrackPane,
    hits: hits::HitPane,
    pub react: react::ReactPane,
    duck: duck::DuckPane,
    dirs: Option<concat_host::AppDirs>,
    kept: Kept,
    /// Cards already decoded, by name.
    art: RefCell<HashMap<String, slint::Image>>,

    // ── presets ──
    category: String,
    query: String,
    /// Where a preset goes: "clip", "all" or "layer".
    to: String,
    name: String,
    pasted: String,
    /// The own preset picked, to send or to remove.
    picked: String,

    // ── the beat edit ──
    style: Style,
    strength: f64,
    song: String,
    length: Option<f64>,
    smart: bool,
    fill: bool,
    lead: bool,
    drop: Option<f64>,
    drop_by_hand: bool,
    heard: HashMap<String, HeardSong>,
    hearing: Option<Hearing>,
    seed: u32,
    /// The document as the last edit here left it: another go replaces it.
    last: Option<Revision>,

    // ── the cutout ──
    object: bool,
    look: String,
    behind: String,
    everywhere: bool,

    // ── Time Remap ──
    smoothing: Option<f32>,

    // ── in words ──
    provider: Provider,
    connected: [bool; 4],
    asked_who: bool,
    connecting: Option<Provider>,
    key: String,
    checking: bool,
    offered: HashMap<&'static str, Vec<String>>,
    request: String,
    busy: bool,
    said: String,
    error: String,
    /// What the answer asked for and is not done yet: the edit to the beat
    /// takes a while, and what comes after it waits.
    todo: VecDeque<Value>,
}

impl FlowPane {
    pub fn open(dirs: &concat_host::AppDirs) -> FlowPane {
        let kept = Kept::load(dirs);
        let provider = Provider::ALL
            .into_iter()
            .find(|one| one.id() == kept.provider)
            .unwrap_or_default();
        FlowPane {
            dirs: Some(dirs.clone()),
            kept,
            category: flow::CATEGORIES[0].0.to_owned(),
            to: "clip".to_owned(),
            style: flow::styles().first().cloned().unwrap_or_default(),
            strength: 100.0,
            smart: true,
            fill: true,
            lead: true,
            look: "cutout-white-outline".to_owned(),
            behind: "none".to_owned(),
            provider,
            ..FlowPane::default()
        }
    }

    fn save(&self) {
        if let Some(dirs) = &self.dirs {
            self.kept.save(dirs);
        }
    }

    fn preset(&self, id: &str) -> Option<&Preset> {
        self.kept
            .presets
            .iter()
            .chain(flow::presets())
            .find(|preset| preset.id == id)
    }

    fn style_named(&self, name: &str) -> Option<Style> {
        flow::styles()
            .iter()
            .chain(&self.kept.styles)
            .find(|style| style.name.eq_ignore_ascii_case(name))
            .cloned()
    }

    /// The song the edit goes to: the one picked while it is there, else
    /// the longest.
    fn song(&self, studio: &Studio) -> Option<String> {
        let songs = studio.flow_songs();
        songs
            .iter()
            .find(|(id, _)| *id == self.song)
            .or_else(|| songs.first())
            .map(|(id, _)| id.clone())
    }

    fn model(&self, of: Provider) -> String {
        self.kept
            .models
            .get(of.id())
            .filter(|name| !name.is_empty())
            .cloned()
            .or_else(|| of.models().first().map(|name| (*name).to_owned()))
            .unwrap_or_default()
    }

    fn address(&self) -> String {
        if self.kept.address.is_empty() {
            ai::ADDRESS.to_owned()
        } else {
            self.kept.address.clone()
        }
    }

    pub fn update(&mut self, msg: FlowMsg, studio: &mut Studio) {
        self.bridge.settle();
        self.track.settle();
        self.react.settle();
        self.duck.settle();
        match msg {
            FlowMsg::Shown(on) => {
                self.shown = on;
                // A pane of its own may still have the page up.
                if on || !studio.dock.contains(crate::ui::PaneKind::Flow) {
                    self.bridge.shown(on);
                }
            }
            FlowMsg::Act(what, on) => self.act(&what, &on, studio),
            FlowMsg::Working(stage, done) => self.bridge.working(stage, done),
            FlowMsg::Worked(went) => self.bridge.worked(went, studio),
            FlowMsg::Following(done) => self.track.following(done),
            FlowMsg::Followed(went) => self.track.followed(went),
            FlowMsg::Drumming(done) => self.react.drumming(done),
            FlowMsg::Drummed(went) => self.react.drummed(went, studio),
            FlowMsg::Speaking(done) => self.duck.speaking(done),
            FlowMsg::Spoken(went) => self.duck.spoken(went, studio),
            FlowMsg::Set(what, value) => match what.as_str() {
                _ if self.bridge.set(&what, value, studio) => {}
                _ if self.track.set(&what, value, studio) => {}
                _ if self.react.set(&what, value, studio) => {}
                _ if self.duck.set(&what, value, studio) => {}
                _ if layers::set(&what, value, studio) => {}
                "velocity" => self.style.velocity = value,
                "density" => self.style.density = value,
                "strength" => self.strength = value,
                _ => {}
            },
            FlowMsg::Typed(what, text) => match what.as_str() {
                _ if self.bridge.typed(&what, &text) => {}
                "query" => self.query = text,
                "name" => self.name = text,
                "pasted" => self.pasted = text,
                "request" => self.request = text,
                "key" => self.key = text,
                "address" => {
                    self.kept.address = text.trim().trim_end_matches('/').to_owned();
                    self.save();
                }
                "model" => {
                    self.kept
                        .models
                        .insert(self.provider.id().to_owned(), text.trim().to_owned());
                    self.save();
                }
                _ => {}
            },
            FlowMsg::Hearing(stage, done) => {
                if let Some(hearing) = &mut self.hearing {
                    hearing.stage = stage;
                    hearing.done = done;
                }
            }
            FlowMsg::Heard(heard) => self.take_heard(heard, studio),
            FlowMsg::Smoothing(done) => self.smoothing = Some(done),
            FlowMsg::Smoothed => self.smoothing = None,
            FlowMsg::Match(file) => studio.flow_match(file),
            FlowMsg::Connected(which) => {
                self.connected = which;
                let has = |of: Provider| Provider::ALL.iter().position(|one| *one == of);
                if !has(self.provider).is_some_and(|at| which[at])
                    && let Some(at) = which.iter().position(|on| *on)
                {
                    self.provider = Provider::ALL[at];
                }
            }
            FlowMsg::Checked(of, found) => {
                self.checking = false;
                match found {
                    Ok(names) => {
                        if of == Provider::Other
                            && self.model(of).is_empty()
                            && let Some(first) = names.first()
                        {
                            self.kept.models.insert(of.id().to_owned(), first.clone());
                        }
                        self.offered.insert(of.id(), names);
                        self.error.clear();
                        self.connecting = None;
                        self.choose(of);
                    }
                    Err(error) => self.error = error,
                }
                self.ask_who();
            }
            FlowMsg::Answered(answer) => {
                self.busy = false;
                match answer {
                    Ok(answer) => self.take_answer(answer, studio),
                    Err(error) => self.error = error,
                }
            }
        }
    }

    fn act(&mut self, what: &str, on: &str, studio: &mut Studio) {
        if what == "page" && !self.asked_who {
            self.asked_who = true;
            self.ask_who();
        }
        match what {
            "category" => {
                self.category = on.to_owned();
                self.picked.clear();
            }
            "to" => self.to = on.to_owned(),
            "preset" => {
                let Some(preset) = self.preset(on).cloned() else {
                    return;
                };
                self.picked = on.to_owned();
                if self.to == "layer" {
                    studio.flow_layer(&preset.name, &preset.chain);
                } else {
                    studio.flow_put(&preset.chain, self.to == "all");
                }
            }
            "clear" => {
                studio.flow_clear(self.to == "all");
            }
            "save-preset" => {
                let preset = Preset {
                    id: String::new(),
                    name: self.name.clone(),
                    category: "Own".to_owned(),
                    chain: studio.flow_chain(),
                };
                if preset.chain.is_empty() {
                    studio.notify(&t("studio.selectClipTimelineFirst"), true);
                    return;
                }
                self.keep_preset(preset);
                self.name.clear();
            }
            "take-preset" => match Preset::from_text(&self.pasted) {
                Some(preset) => {
                    self.keep_preset(preset);
                    self.pasted.clear();
                }
                None => studio.notify(&t("phoneLibrary.noPresetInText"), true),
            },
            "remove-preset" => {
                self.kept.presets.retain(|preset| preset.id != self.picked);
                self.picked.clear();
                self.save();
            }

            "song" => {
                if self.song != on {
                    self.song = on.to_owned();
                    self.drop = None;
                    self.drop_by_hand = false;
                }
            }
            "style" => {
                if let Some(style) = self.style_named(on) {
                    self.style = style;
                }
            }
            "length" => self.length = on.parse().ok(),
            "pace" => self.style.pace = on.to_owned(),
            "smart" => self.smart = !self.smart,
            "fill" => self.fill = !self.fill,
            "lead" => self.lead = !self.lead,
            "calm" => self.style.build_up = !self.style.build_up,
            "hits" => self.style.toggle(List::Hits, on),
            "strong" => self.style.toggle(List::Strong, on),
            "transitions" => self.style.toggle(List::Transitions, on),
            "look" => self.style.toggle(List::Look, on),
            "drop-here" => {
                let at = self
                    .song(studio)
                    .and_then(|song| studio.flow_in_song(&song));
                match at {
                    Some(at) => {
                        self.drop = Some(at);
                        self.drop_by_hand = true;
                    }
                    None => studio.notify(&t("phoneBeats.needSong"), true),
                }
            }
            "drop-auto" => {
                self.drop_by_hand = false;
                self.drop = None;
            }
            "make" => self.make(false, studio),
            "shuffle" => self.make(true, studio),
            "stop-hearing" => {
                if let Some(hearing) = &self.hearing {
                    hearing.cancel.store(true, Ordering::Relaxed);
                }
            }
            "save-style" => {
                let name: String = self.name.trim().chars().take(40).collect();
                if name.is_empty() {
                    return;
                }
                self.style.name = name.clone();
                self.kept.styles.retain(|style| style.name != name);
                self.kept.styles.push(self.style.clone());
                self.name.clear();
                self.save();
            }
            "remove-style" => {
                self.kept
                    .styles
                    .retain(|style| style.name != self.style.name);
                self.save();
            }

            "subject" => self.object = on == "object",
            "everywhere" => self.everywhere = !self.everywhere,
            "cutout-look" => self.look = on.to_owned(),
            "behind" => self.behind = on.to_owned(),
            "cut-out" => {
                let subject = if self.object {
                    Subject::Object
                } else {
                    Subject::Person
                };
                studio.flow_separate(
                    subject,
                    &flow::cutout_look(&self.look),
                    &flow::behind(&self.behind),
                    self.everywhere,
                );
            }
            "only-remove" => studio.flow_only_remove(self.object, self.everywhere),
            "stop-cutting" => studio.flow_stop_cutting(),

            "graph" => {
                if let Some(curve) = on.parse::<usize>().ok().and_then(|at| {
                    let graphs = flow::graphs();
                    graphs.get(at).cloned()
                }) {
                    studio.flow_shape(&curve, self.everywhere);
                }
            }
            "reverse-remap" => {
                studio.flow_reverse(true);
            }
            "reverse" => {
                studio.flow_reverse(false);
            }
            "smooth" => self.smooth(studio),
            "stop-smoothing" => studio.flow_stop_smoothing(),

            "provider" => {
                if let Some((at, of)) = named(on) {
                    self.error.clear();
                    if self.connected[at] {
                        self.choose(of);
                    } else {
                        self.connecting = Some(of);
                        self.key.clear();
                    }
                }
            }
            "connect" => {
                self.error.clear();
                self.key.clear();
                self.connecting = match self.connecting {
                    Some(_) => None,
                    None => Some(self.provider),
                };
            }
            "site" => {
                let site = self.connecting.unwrap_or(self.provider).site();
                if !site.is_empty()
                    && let Err(error) = crate::platform::open_link(site)
                {
                    studio.notify(&error, true);
                }
            }
            "keep-key" => self.keep_key(),
            "disconnect" => {
                let (Some(dirs), of) = (self.dirs.clone(), self.provider) else {
                    return;
                };
                self.connecting = None;
                spawn_long(
                    move || {
                        ai::forget(&dirs, of);
                        ai::connected(&dirs)
                    },
                    |studio, _, _, which| {
                        studio.handle(crate::panes::Msg::Flow(FlowMsg::Connected(which)))
                    },
                );
            }
            "model" => {
                self.kept
                    .models
                    .insert(self.provider.id().to_owned(), on.to_owned());
                self.save();
            }
            "ask" => self.ask(studio),
            "check-smooth" => {
                if self.bridge.choose_choppy(on, studio) {
                    self.smooth(studio);
                }
            }
            _ if self.react.act(what, on, studio) => {}
            _ if self.bridge.act(what, on, studio) => {}
            _ if self.track.act(what, on, studio) => {}
            _ if self.hits.act(what, on, studio) => {}
            _ if self.duck.act(what, on, studio) => {}
            _ if layers::act(what, on, studio) => {}
            _ => log::warn!("overflow: nothing is done by {what:?}"),
        }
    }

    // ── presets ──

    fn keep_preset(&mut self, preset: Preset) {
        let Some(mut preset) = preset.checked() else {
            return;
        };
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        preset.name.to_lowercase().hash(&mut hash);
        preset.id = format!("own-{:x}", hash.finish());
        preset.category = "Own".to_owned();
        self.kept.presets.retain(|held| held.id != preset.id);
        self.picked = preset.id.clone();
        self.kept.presets.insert(0, preset);
        self.category = OWN.to_owned();
        self.query.clear();
        self.save();
    }

    // ── the edit to the beat ──

    /// Makes the edit, hearing the song first when it has not been.
    fn make(&mut self, shuffle: bool, studio: &mut Studio) {
        if self.hearing.is_some() {
            return;
        }
        let Some(song) = self.song(studio) else {
            studio.notify(&t("phoneBeats.needSong"), true);
            self.todo.clear();
            return;
        };
        if shuffle {
            self.seed += 1;
        }
        let Some(key) = studio.flow_heard_as(&song, self.smart) else {
            return;
        };
        if self.heard.contains_key(&key) {
            self.lay(&key, &song, studio);
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        match studio.flow_listen(&song, self.smart, Arc::clone(&cancel)) {
            Ok(()) => {
                self.hearing = Some(Hearing {
                    key,
                    song,
                    stage: "listening",
                    done: 0.0,
                    cancel,
                });
            }
            Err(error) => studio.notify(&error, true),
        }
    }

    fn take_heard(&mut self, heard: Result<HeardSong, Halt>, studio: &mut Studio) {
        let Some(hearing) = self.hearing.take() else {
            return;
        };
        match heard {
            Ok(song) if song.beats.len() >= 2 => {
                self.heard.insert(hearing.key.clone(), song);
                self.lay(&hearing.key, &hearing.song, studio);
                self.perform(studio);
            }
            Ok(_) => {
                studio.notify(&t("beats.none"), true);
                self.todo.clear();
            }
            Err(Halt::Cancelled) => self.todo.clear(),
            Err(Halt::Failed(error)) => {
                studio.notify(&error, true);
                self.todo.clear();
            }
        }
    }

    fn lay(&mut self, key: &str, song: &str, studio: &mut Studio) {
        let Some(heard) = self.heard.get(key) else {
            return;
        };
        if !self.drop_by_hand {
            self.drop = heard.drop;
        }
        let mut plan = self.style.plan(self.strength / 100.0);
        plan.shuffle = self.seed;
        plan.smart = self.smart;
        plan.fill = self.fill;
        plan.lead_to_drop = self.lead;
        plan.length = self.length;
        plan.drop = self.drop;
        self.last = studio
            .flow_lay(song, &heard.beats, &plan, self.last.take())
            .then(|| studio.flow_revision());
    }

    // ── Time Remap ──

    fn smooth(&mut self, studio: &mut Studio) {
        if self.smoothing.is_some() {
            return;
        }
        if let Some(id) = studio.flow_video()
            && studio.flow_smooth(&id)
        {
            self.smoothing = Some(0.0);
        }
    }

    // ── in words ──

    /// Asks the system's store which services have a key, off this thread.
    fn ask_who(&self) {
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        spawn_long(
            move || ai::connected(&dirs),
            |studio, _, _, which| {
                studio.handle(crate::panes::Msg::Flow(FlowMsg::Connected(which)));
            },
        );
    }

    fn choose(&mut self, of: Provider) {
        self.provider = of;
        self.kept.provider = of.id().to_owned();
        self.save();
    }

    /// Keeps the key typed, and tries it.
    fn keep_key(&mut self) {
        let (Some(dirs), Some(of)) = (self.dirs.clone(), self.connecting) else {
            return;
        };
        let key = std::mem::take(&mut self.key);
        if key.trim().is_empty() || self.checking {
            return;
        }
        self.checking = true;
        self.error.clear();
        let address = self.address();
        spawn_long(
            move || {
                let found = ai::keep(&dirs, of, &key).and_then(|()| ai::check(&dirs, of, &address));
                // A key that does not work is not kept.
                if found.is_err() {
                    ai::forget(&dirs, of);
                }
                (of, found)
            },
            |studio, _, _, (of, found)| {
                studio.handle(crate::panes::Msg::Flow(FlowMsg::Checked(of, found)));
            },
        );
    }

    fn ask(&mut self, studio: &mut Studio) {
        let request: String = self.request.trim().chars().take(2000).collect();
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        if self.busy || request.is_empty() {
            return;
        }
        let mut state = studio.flow_state();
        state["lastBeatEdit"] = serde_json::json!({
            "style": self.style.name, "pace": self.style.pace,
            "velocity": self.style.velocity, "density": self.style.density,
            "strength": self.strength, "length": self.length,
            "hits": names(&self.style, List::Hits), "strong_hits": names(&self.style, List::Strong),
            "transitions": names(&self.style, List::Transitions), "look": names(&self.style, List::Look),
        });
        let asked = format!(
            "The project now: {state}\n\nThe request, to be carried out with the edit tool: {request}"
        );
        let (of, model, address) = (self.provider, self.model(self.provider), self.address());
        self.busy = true;
        self.said.clear();
        self.error.clear();
        spawn_long_in_project(
            move || ai::ask(&dirs, of, &model, &address, &ai::system(), &asked),
            |studio, _, _, answer| {
                studio.handle(crate::panes::Msg::Flow(FlowMsg::Answered(answer)));
            },
        );
    }

    fn take_answer(&mut self, answer: Answer, studio: &mut Studio) {
        let Some(call) = answer.call else {
            self.said = if answer.words.is_empty() {
                t("phoneAi.nothing")
            } else {
                answer.words
            };
            return;
        };
        let actions = call["actions"].as_array().cloned().unwrap_or_default();
        let none = actions.is_empty();
        self.todo = actions.into_iter().take(24).collect();
        self.perform(studio);
        let said = call["say"].as_str().unwrap_or_default().trim();
        self.said = match (said.is_empty(), answer.words.is_empty()) {
            (false, _) => said.to_owned(),
            (true, false) => answer.words,
            (true, true) if none => t("phoneAi.nothing"),
            (true, true) => t("phoneAi.done"),
        };
    }

    /// Does what was asked for in order, until a song has to be heard: the
    /// rest is done when it has been.
    fn perform(&mut self, studio: &mut Studio) {
        while self.hearing.is_none()
            && let Some(action) = self.todo.pop_front()
        {
            self.perform_one(&action, studio);
        }
    }

    fn perform_one(&mut self, action: &Value, studio: &mut Studio) {
        let text = |name: &str| action[name].as_str().unwrap_or_default();
        let number = |name: &str| action[name].as_f64().filter(|value| value.is_finite());
        let all = text("scope") != "selected";
        let is = |id: &str, kind: concat_effects::manifest::Kind| {
            concat_effects::Catalogue::builtin()
                .get(id)
                .filter(|package| package.kind() == kind)
        };
        match text("do") {
            "beat_edit" => {
                if let Some(style) = self.style_named(text("style")) {
                    self.style = style;
                }
                self.change_style(action);
                if let Some(strength) = number("strength") {
                    self.strength = strength.clamp(0.0, 150.0);
                }
                if action.get("length").is_some() {
                    self.length = number("length")
                        .filter(|long| *long >= 1.0)
                        .map(|long| long.min(600.0));
                }
                if let Some(lead) = action["start_near_drop"].as_bool() {
                    self.lead = lead;
                }
                self.make(action["shuffle"] == true, studio);
            }
            "add_effect" => {
                let Some(package) = is(text("id"), concat_effects::manifest::Kind::Effect) else {
                    return;
                };
                let mut link = Link {
                    id: package.id().to_owned(),
                    params: Default::default(),
                };
                if let Some(amount) = number("amount")
                    && package
                        .manifest
                        .params
                        .iter()
                        .any(|knob| knob.key == "amount")
                {
                    link.params
                        .insert("amount".to_owned(), amount.clamp(0.0, 200.0));
                }
                studio.flow_put(&[link], all);
            }
            "add_transition"
                if is(text("id"), concat_effects::manifest::Kind::Transition).is_some() =>
            {
                let long = number("seconds").unwrap_or(0.36).clamp(0.1, 2.0);
                studio.flow_transitions(text("id"), long, all);
            }
            "add_preset" => {
                if let Some(preset) = self.preset(text("id")).cloned() {
                    if action["layer"] == true {
                        studio.flow_layer(&preset.name, &preset.chain);
                    } else {
                        studio.flow_put(&preset.chain, all);
                    }
                }
            }
            "colour" => {
                let mut link = Link {
                    id: "concat.adjust".to_owned(),
                    params: Default::default(),
                };
                for name in [
                    "exposure",
                    "contrast",
                    "saturation",
                    "highlights",
                    "shadows",
                    "sharpen",
                    "fade",
                    "vignette",
                ] {
                    if let Some(value) = number(name) {
                        let most = if name == "exposure" { 3.0 } else { 100.0 };
                        link.params
                            .insert(name.to_owned(), value.clamp(-most, most));
                    }
                }
                if let Some(warmth) = number("warmth") {
                    link.params.insert(
                        "temperature".to_owned(),
                        6500.0 - warmth.clamp(-100.0, 100.0) * WARMTH,
                    );
                }
                studio.flow_put(&[link], all);
            }
            "cutout" => {
                let subject = if text("subject") == "object" {
                    Subject::Object
                } else {
                    Subject::Person
                };
                studio.flow_separate(
                    subject,
                    &flow::cutout_look(text("cutout_look")),
                    &flow::behind(text("behind")),
                    all,
                );
            }
            "clear_effects" => {
                studio.flow_clear(all);
            }
            "speed" => {
                if let Some(value) = number("value") {
                    studio.flow_speed(value, all);
                }
            }
            "time_remap" => {
                let drawn: Vec<CurvePoint> = action["points"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|point| {
                        Some(CurvePoint {
                            at: point["at"].as_f64()?.clamp(0.0, 1.0),
                            speed: point["speed"].as_f64()?.clamp(0.1, 10.0),
                            slope: Some(0.0),
                        })
                    })
                    .take(9)
                    .collect();
                let ready = action["graph"].as_u64().unwrap_or(3).clamp(1, 5) as usize - 1;
                let curve = if drawn.len() >= 2 {
                    drawn
                } else {
                    flow::graphs()[ready].clone()
                };
                studio.flow_shape(&curve, all);
            }
            "reverse_remap" => {
                studio.flow_reverse(true);
            }
            "reverse" => {
                studio.flow_reverse(false);
            }
            "smooth_slow_motion" => self.smooth(studio),
            _ => {}
        }
    }

    fn change_style(&mut self, action: &Value) {
        let style = &mut self.style;
        let share = |name: &str| action[name].as_f64().map(|value| value.clamp(0.0, 100.0));
        if let Some(pace) = action["pace"].as_str()
            && flow::PACES.iter().any(|(name, _)| *name == pace)
        {
            style.pace = pace.to_owned();
        }
        if let Some(velocity) = share("velocity") {
            style.velocity = velocity;
        }
        if let Some(density) = share("density") {
            style.density = density;
        }
        for (name, list) in [
            ("hits", List::Hits),
            ("strong_hits", List::Strong),
            ("transitions", List::Transitions),
            ("look", List::Look),
        ] {
            if let Some(asked) = action[name].as_array() {
                let asked: Vec<String> = asked
                    .iter()
                    .filter_map(|one| Some(one.as_str()?.to_owned()))
                    .collect();
                style.set(list, &asked);
            }
        }
        if let Some(calm) = action["calm_before_drop"].as_bool() {
            style.build_up = calm;
        }
    }

    // ── what the page shows ──

    fn card(&self, name: &str) -> slint::Image {
        self.art
            .borrow_mut()
            .entry(name.to_owned())
            .or_insert_with(|| {
                flow::reel(name)
                    .map(|reel| {
                        slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(
                            reel.as_raw(),
                            reel.width(),
                            reel.height(),
                        ))
                    })
                    .unwrap_or_default()
            })
            .clone()
    }

    fn preset_card(&self, preset: &Preset, on: bool) -> FlowCard {
        let own = preset.category == "Own";
        // One of the person's own has no picture: its first effect's.
        let art = if own {
            preset.chain.first().map(|link| link.id.clone())
        } else {
            Some(preset.card())
        };
        FlowCard {
            id: preset.id.as_str().into(),
            name: preset.name.as_str().into(),
            art: self.card(&art.unwrap_or_default()),
            on,
        }
    }

    pub fn publish(&self, studio: &Studio, app: &App, models: &FlowModels) {
        if !studio.flow_up() {
            return;
        }
        self.bridge.publish(studio, app, &models.bridge);
        self.track.publish(studio, app, &models.track);
        self.hits
            .publish(studio, app, &models.hits, |name| self.card(name));
        self.react
            .publish(studio, app, &models.react, |name| self.card(name));
        self.duck.publish(studio, app, &models.duck);
        layers::publish(studio, app, &models.layers);
        let page = app.global::<crate::ui::Flow>();
        let chip = |id: &str, label: String, on: bool| FlowChip {
            id: id.into(),
            label: label.into(),
            on,
        };

        // ── presets ──
        let query = self.query.trim().to_lowercase();
        let mut categories: Vec<FlowChip> = flow::CATEGORIES
            .iter()
            .map(|(name, key)| chip(name, t(key), query.is_empty() && self.category == *name))
            .collect();
        categories.push(chip(
            OWN,
            t("phoneLibrary.own"),
            query.is_empty() && self.category == OWN,
        ));
        sync(&models.categories, categories);
        let shown = |preset: &&Preset| {
            if !query.is_empty() {
                preset.name.to_lowercase().contains(&query)
            } else if self.category == OWN {
                preset.category == "Own"
            } else {
                preset.category == self.category
            }
        };
        sync(
            &models.presets,
            self.kept
                .presets
                .iter()
                .chain(flow::presets())
                .filter(shown)
                .map(|preset| self.preset_card(preset, preset.id == self.picked))
                .collect(),
        );
        page.set_to(self.to.as_str().into());
        page.set_own_shelf(query.is_empty() && self.category == OWN);
        page.set_name(self.name.as_str().into());
        page.set_pasted(self.pasted.as_str().into());
        page.set_query(self.query.as_str().into());
        let sent = self
            .kept
            .presets
            .iter()
            .find(|preset| preset.id == self.picked)
            .map(Preset::as_text)
            .unwrap_or_default();
        page.set_sent(sent.into());

        // ── the edit to the beat ──
        let songs = studio.flow_songs();
        let song = self.song(studio);
        sync(
            &models.songs,
            songs
                .into_iter()
                .take(6)
                .map(|(id, name)| {
                    let on = song.as_deref() == Some(id.as_str());
                    chip(&id, name, on)
                })
                .collect(),
        );
        sync(
            &models.styles,
            flow::styles()
                .iter()
                .chain(&self.kept.styles)
                .map(|style| FlowCard {
                    id: style.name.as_str().into(),
                    name: style.name.as_str().into(),
                    art: self.card(&style.card),
                    on: style.name == self.style.name,
                })
                .collect(),
        );
        let mut lengths = vec![chip("", t("phoneBeats.wholeSong"), self.length.is_none())];
        lengths.extend(flow::LENGTHS.iter().map(|seconds| {
            chip(
                &seconds.to_string(),
                format!("{seconds} s"),
                self.length == Some(*seconds),
            )
        }));
        sync(&models.lengths, lengths);
        sync(
            &models.paces,
            flow::PACES
                .iter()
                .map(|(name, key)| chip(name, t(key), self.style.pace == *name))
                .collect(),
        );
        for (list, model) in List::ALL.into_iter().zip(&models.lists) {
            let held = self.style.list(list);
            sync(
                model,
                list.known()
                    .iter()
                    .map(|short| {
                        let on = held
                            .iter()
                            .any(|one| one.package.strip_prefix("overflow.") == Some(*short));
                        chip(short, flow::short_name(short), on)
                    })
                    .collect(),
            );
        }
        page.set_velocity(self.style.velocity as f32);
        page.set_density(self.style.density as f32);
        page.set_strength(self.strength as f32);
        page.set_smart(self.smart);
        page.set_fill(self.fill);
        page.set_lead(self.lead);
        page.set_calm(self.style.build_up);
        page.set_own_style(
            self.kept
                .styles
                .iter()
                .any(|style| style.name == self.style.name),
        );
        page.set_drop_by_hand(self.drop_by_hand);
        page.set_drop_note(match self.drop {
            Some(at) => tf("phoneBeats.dropAt", &[&clock(at)]).into(),
            None => t("phoneBeats.noDrop").into(),
        });
        page.set_hearing(self.hearing.is_some());
        if let Some(hearing) = &self.hearing {
            let words = if hearing.stage == "watching" {
                t("phoneBeats.watching")
            } else {
                t("beats.listening")
            };
            page.set_hearing_note(words.into());
            page.set_hearing_done(hearing.done);
        }

        // ── the cutout ──
        page.set_object(self.object);
        page.set_everywhere(self.everywhere);
        let mut looks = vec![FlowCard {
            id: "plain".into(),
            name: t("phoneCutout.plain").into(),
            art: self.card("overflow.edit-sharp"),
            on: self.look == "plain",
        }];
        looks.extend(
            flow::presets()
                .iter()
                .filter(|preset| preset.category == "Cutout")
                .map(|preset| self.preset_card(preset, preset.id == self.look)),
        );
        sync(&models.looks, looks);
        sync(
            &models.behind,
            flow::BEHIND
                .iter()
                .map(|(name, key)| chip(name, t(key), self.behind == *name))
                .collect(),
        );
        let cutting = studio.flow_cutting();
        page.set_cutting(cutting.is_some());
        if let Some((fetching, done)) = cutting {
            let key = if fetching {
                "phoneCutout.fetching"
            } else {
                "phoneCutout.working"
            };
            page.set_cutting_note(tf(key, &[&percent(done)]).into());
            page.set_cutting_done(done);
        }
        let first = studio.flow_pictures(false).into_iter().next();
        let first = first.as_deref();
        page.set_background_off(
            first
                .and_then(|id| studio.clip(id))
                .is_some_and(|clip| clip.picture.cutout.is_some()),
        );

        // ── Time Remap ──
        page.set_smooth(first.is_some_and(|id| studio.flow_is_smooth(id)));
        page.set_smoothing(self.smoothing.is_some());
        let done = self.smoothing.unwrap_or_default();
        page.set_smoothing_done(done);
        page.set_smoothing_note(tf("phoneRemap.smoothing", &[&percent(done)]).into());
        let reversing = studio.flow_reversing();
        page.set_reversing(reversing.is_some());
        page.set_reversing_done(reversing.unwrap_or_default());

        // ── in words ──
        let answering = Provider::ALL
            .iter()
            .position(|one| *one == self.provider)
            .is_some_and(|at| self.connected[at]);
        page.set_answering(answering);
        page.set_who(self.provider.title().into());
        sync(
            &models.providers,
            Provider::ALL
                .iter()
                .zip(self.connected)
                .map(|(one, on)| FlowChip {
                    id: one.id().into(),
                    label: if on {
                        format!("{} ✓", one.title()).into()
                    } else {
                        one.title().into()
                    },
                    on: self.connecting.unwrap_or(self.provider) == *one
                        && (on || self.connecting.is_some()),
                })
                .collect(),
        );
        let model = self.model(self.provider);
        let mut held: Vec<String> = self
            .offered
            .get(self.provider.id())
            .cloned()
            .unwrap_or_else(|| {
                self.provider
                    .models()
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect()
            });
        if !model.is_empty() && !held.contains(&model) {
            held.insert(0, model.clone());
        }
        held.truncate(24);
        sync(
            &models.models,
            held.into_iter()
                .map(|name| {
                    let on = name == model;
                    chip(&name.clone(), name, on)
                })
                .collect(),
        );
        let connecting = self.connecting;
        page.set_connecting(connecting.is_some());
        page.set_connecting_who(connecting.map_or("", Provider::title).into());
        page.set_connecting_other(connecting == Some(Provider::Other));
        page.set_has_site(connecting.is_some_and(|one| !one.site().is_empty()));
        page.set_key(self.key.as_str().into());
        page.set_address(self.address().into());
        page.set_checking(self.checking);
        page.set_request(self.request.as_str().into());
        page.set_busy(self.busy);
        page.set_thinking(tf("phoneAi.thinking", &[&self.provider.title()]).into());
        page.set_said(self.said.as_str().into());
        page.set_error(self.error.as_str().into());
    }
}

impl FlowModels {
    /// Hands the lists to the page's global, once per window.
    pub fn bind(&self, app: &App) {
        fn of<T: Clone + 'static>(model: &Rc<VecModel<T>>) -> ModelRc<T> {
            ModelRc::from(model.clone())
        }
        let page = app.global::<crate::ui::Flow>();
        page.set_categories(of(&self.categories));
        page.set_presets(of(&self.presets));
        page.set_songs(of(&self.songs));
        page.set_styles(of(&self.styles));
        page.set_lengths(of(&self.lengths));
        page.set_paces(of(&self.paces));
        page.set_hits(of(&self.lists[0]));
        page.set_strong(of(&self.lists[1]));
        page.set_transitions(of(&self.lists[2]));
        page.set_looks_on(of(&self.lists[3]));
        page.set_looks(of(&self.looks));
        page.set_behind(of(&self.behind));
        page.set_providers(of(&self.providers));
        page.set_models(of(&self.models));
        self.bridge.bind(app);
        self.track.bind(app);
        self.hits.bind(app);
        self.react.bind(app);
        self.layers.bind(app);
        self.duck.bind(app);
    }
}

fn named(id: &str) -> Option<(usize, Provider)> {
    Provider::ALL
        .into_iter()
        .enumerate()
        .find(|(_, one)| one.id() == id)
}

fn names(style: &Style, list: List) -> Vec<String> {
    style
        .list(list)
        .iter()
        .map(|one| one.package.trim_start_matches("overflow.").to_owned())
        .collect()
}

fn percent(done: f32) -> String {
    format!("{:.0}", done.clamp(0.0, 1.0) * 100.0)
}

fn clock(seconds: f64) -> SharedString {
    let whole = seconds.max(0.0) as u64;
    format!("{}:{:02}", whole / 60, whole % 60).into()
}
