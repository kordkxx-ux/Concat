// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The OverFlow page's Mixtape, Football, Head Bump, Smart Reframe and Check: the engine's named
//! actions and its look over the edit, as the phone's panels of the same
//! names have them. What each needs first - the song heard, the videos
//! looked through for heads - is done on a worker and can be stopped; what
//! is then done to the timeline is one undo step.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use concat_api::heads::BumpPreset;
use concat_api::message::{BridgeResult, HeadPlace, Suggestion};
use concat_core::Halt;
use concat_doc::model::Model;
use concat_doc::{Document, Revision};
use serde_json::{Value, json};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::i18n::{t, tf};
use crate::studio::{Studio, sync};
use crate::ui::{App, FlowChip, FlowDial, FlowFinding};

/// The engine's head bumps by the names it takes; what they are called is
/// the same in every language.
const PRESETS: [(&str, &str); 7] = [
    ("side_to_side", "Side to Side"),
    ("aggressive_mixtape", "Aggressive Mixtape"),
    ("bass_impact", "Bass Impact"),
    ("hard_head_bump", "Hard Head Bump"),
    ("soft_head_bob", "Soft Head Bob"),
    ("smooth_bounce", "Smooth Bounce"),
    ("anime_head_bump", "Anime Head Bump"),
];

/// A head bump's knobs on the page: the knob, its key, its range, where it
/// rests and its unit.
const DIALS: [(&str, &str, f32, f32, f64, &str); 8] = [
    ("amount", "phoneHead.strength", 0.0, 150.0, 100.0, "%"),
    ("tilt", "phoneHead.tilt", 0.0, 30.0, 9.0, "°"),
    ("down", "phoneHead.dip", 0.0, 40.0, 11.0, "%"),
    ("sway", "phoneHead.sway", 0.0, 40.0, 4.0, "%"),
    ("ease", "phoneHead.smooth", 0.0, 100.0, 50.0, "%"),
    ("offset", "phoneHead.offset", -300.0, 300.0, 0.0, "ms"),
    ("soft", "phoneHead.neck", 0.0, 100.0, 50.0, "%"),
    ("blur", "phoneLibrary.blur", 0.0, 100.0, 35.0, "%"),
];
/// How much the song's force tells: no knob of the effect, but asked for
/// with it.
const BASS: &str = "bass";
/// How many beats a move takes.
const EVERY: [(&str, &str); 4] = [("0.5", "½"), ("1", "1"), ("2", "2"), ("4", "4")];

/// How often a mixtape's picture changes after its drop.
const PACES: [(&str, &str); 3] = [
    ("song", "phoneMixtape.paceSong"),
    ("beat", "phoneMixtape.paceBeat"),
    ("two_beats", "phoneMixtape.paceTwo"),
];
/// Lengths of a mixtape one click away; nought is the engine's own.
const LENGTHS: [u32; 5] = [0, 10, 15, 20, 30];
/// How many beats from one white cut to the next.
const FLASHES: [u32; 3] = [2, 4, 8];

/// Which way a football edit's shots zoom.
const ZOOMS: [(&str, &str); 3] = [
    ("in_turn", "phoneFootball.inTurn"),
    ("in", "phoneFootball.zoomIn"),
    ("out", "phoneFootball.zoomOut"),
];

/// The shapes a project is reframed to.
const SHAPES: [(&str, u32, u32); 5] = [
    ("9:16", 1080, 1920),
    ("4:5", 1080, 1350),
    ("1:1", 1080, 1080),
    ("4:3", 1440, 1080),
    ("16:9", 1920, 1080),
];

/// What the check has words for in every language; anything newer is said
/// in the engine's own.
const KINDS: [&str; 17] = [
    "gap",
    "offBeat",
    "otherShot",
    "tooShort",
    "songOver",
    "noSound",
    "bars",
    "enlarged",
    "choppy",
    "emptyDrop",
    "quiet",
    "repeated",
    "crowded",
    "sameCut",
    "allLoud",
    "missing",
    "readFast",
];

/// The lists of the three pages, as the window holds them.
#[derive(Default)]
pub struct BridgeModels {
    bumps: Rc<VecModel<FlowChip>>,
    every: Rc<VecModel<FlowChip>>,
    dials: Rc<VecModel<FlowDial>>,
    songs: Rc<VecModel<FlowChip>>,
    lengths: Rc<VecModel<FlowChip>>,
    flashes: Rc<VecModel<FlowChip>>,
    paces: Rc<VecModel<FlowChip>>,
    mix_bumps: Rc<VecModel<FlowChip>>,
    foot_zooms: Rc<VecModel<FlowChip>>,
    foot_lengths: Rc<VecModel<FlowChip>>,
    shapes: Rc<VecModel<FlowChip>>,
    findings: Rc<VecModel<FlowFinding>>,
}

/// What is done once the song and the videos are known.
#[derive(Clone, Debug, PartialEq)]
enum Job {
    Bump(Vec<Value>),
    Mixtape(Value),
    /// The shots' ways back are written between the listening and this.
    Football(Value),
    Reframe(Vec<String>, u32, u32),
    Check,
}

/// The football style as it is asked for: the phone's own page and what it
/// starts from.
struct Football {
    caption: String,
    tag: String,
    power: f64,
    zoom: String,
    length: u32,
    intro: bool,
    back: bool,
    smear: bool,
    light: bool,
    look: bool,
    strobe: bool,
    doubles: bool,
    seed: u32,
}

impl Default for Football {
    fn default() -> Football {
        Football {
            caption: String::new(),
            tag: String::new(),
            power: 50.0,
            zoom: ZOOMS[0].0.to_owned(),
            length: 0,
            intro: true,
            back: true,
            smear: true,
            light: true,
            look: true,
            strobe: false,
            doubles: false,
            seed: 0,
        }
    }
}

impl Football {
    fn asked(&self, song: &str) -> Value {
        let mut ask = json!({
            "do": "football", "song": song, "intensity": self.power, "zoom": self.zoom,
            "shuffle": self.seed, "no_intro": !self.intro, "no_reverse": !self.back,
            "motion_blur": if self.smear { 150 } else { 0 },
            "light": if self.light { 30 } else { 0 },
            "no_look": !self.look, "strobe": self.strobe, "doubles": self.doubles,
        });
        write_words(&mut ask, &[("caption", &self.caption), ("tag", &self.tag)]);
        if self.length > 0 {
            ask["length"] = json!(self.length);
        }
        ask
    }
}

/// The words that say something, into an ask.
fn write_words(ask: &mut Value, words: &[(&str, &String)]) {
    for (name, text) in words {
        let text = text.trim();
        if !text.is_empty() {
            ask[*name] = json!(text);
        }
    }
}

/// The work under way for a job.
struct Work {
    job: Job,
    stage: &'static str,
    done: f32,
    cancel: Arc<AtomicBool>,
    /// The timeline the job was begun on.
    on: Document<Model>,
    /// The shots' ways back are written, or none is needed.
    reversed: bool,
}

/// The five pages' state.
pub struct BridgePane {
    /// The page of the library's OverFlow that is up; none while it is not.
    page: String,
    /// The project all this is about.
    epoch: u64,
    work: Option<Work>,
    said: String,
    /// The timeline it was said of: what is done next makes it old news.
    told: Option<Revision>,
    error: String,

    // ── the head bump ──
    preset: String,
    everyone: bool,
    /// The preset's own while none is asked for.
    bass: Option<f64>,
    everywhere: bool,
    /// Heads put in their place by hand, by clip: that place is kept when
    /// anything else changes.
    placed: HashMap<String, HeadPlace>,

    // ── the mixtape ──
    song: String,
    question: String,
    answer: String,
    tag: String,
    power: f64,
    length: u32,
    flash: u32,
    /// How often the picture changes after the drop.
    pace: &'static str,
    cutouts: bool,
    dark: bool,
    smear: bool,
    /// A second question and drop after the first.
    wave: bool,
    /// The pictures turn round on every beat.
    mirror: bool,
    /// The head bump before the drop; empty for none.
    bump: String,
    seed: u32,
    /// The timeline as the last whole edit, a mixtape or a football one,
    /// left it, and as it was before: the next one takes its place rather than cutting its pieces up again.
    made: Option<(Revision, Document<Model>)>,

    // ── football ──
    football: Football,

    // ── smart reframe ──
    /// The shape picked; none is the shape the project has.
    shape: Option<usize>,
    /// The clips chosen alone, rather than every video.
    reframe_one: bool,

    // ── the check ──
    found: Option<Vec<Suggestion>>,
    checked: Option<Revision>,
}

impl Default for BridgePane {
    fn default() -> BridgePane {
        BridgePane {
            page: String::new(),
            epoch: 0,
            work: None,
            said: String::new(),
            told: None,
            error: String::new(),
            preset: String::new(),
            everyone: false,
            bass: None,
            everywhere: false,
            placed: HashMap::new(),
            song: String::new(),
            question: String::new(),
            answer: String::new(),
            tag: String::new(),
            power: 60.0,
            length: 0,
            flash: 4,
            pace: PACES[0].0,
            cutouts: true,
            dark: false,
            smear: true,
            wave: false,
            mirror: false,
            bump: PRESETS[0].0.to_owned(),
            seed: 0,
            made: None,
            football: Football::default(),
            shape: None,
            reframe_one: false,
            found: None,
            checked: None,
        }
    }
}

impl BridgePane {
    /// Whether the ring is drawn over the monitor.
    pub fn rings(&self) -> bool {
        self.page == "head"
    }

    /// Whether the monitor is for showing what to follow.
    pub fn tracks(&self) -> bool {
        self.page == "track"
    }

    /// The clip's head was put there by hand.
    pub fn place(&mut self, clip: &str, place: HeadPlace) {
        self.placed.insert(clip.to_owned(), place);
    }

    /// Forgets what belonged to a project that is no longer open.
    pub fn settle(&mut self) {
        let epoch = crate::host::project_epoch();
        if self.epoch == epoch {
            return;
        }
        self.epoch = epoch;
        if let Some(work) = self.work.take() {
            work.cancel.store(true, Ordering::Relaxed);
        }
        self.said.clear();
        self.error.clear();
        self.placed.clear();
        self.song.clear();
        self.made = None;
        self.found = None;
        self.checked = None;
    }

    pub fn shown(&mut self, on: bool) {
        self.page = if on { "presets" } else { "" }.to_owned();
    }

    /// Something done on one of the three pages; false for a name that is
    /// none of theirs.
    pub fn act(&mut self, what: &str, on: &str, studio: &mut Studio) -> bool {
        match what {
            "page" => {
                self.page = on.to_owned();
                if self.work.is_none() {
                    self.said.clear();
                    self.error.clear();
                }
                match on {
                    "head" => studio.flow_choose_picture(),
                    "check" => self.look(studio),
                    _ => {}
                }
            }
            "stop-work" => {
                if let Some(work) = &self.work {
                    work.cancel.store(true, Ordering::Relaxed);
                }
            }

            "head-preset" => {
                self.preset = on.to_owned();
                self.bass = None;
                self.nod(studio);
            }
            "head-everywhere" => self.everywhere = !self.everywhere,
            "head-everyone" => {
                self.everyone = !self.everyone;
                self.nod(studio);
            }
            "head-every" => {
                if let Ok(beats) = on.parse() {
                    studio.flow_turn_heads("every", beats, self.everywhere);
                }
            }
            "head-by-hand" => {
                if let Some(clip) = studio.flow_head_clip() {
                    let place = HeadPlace {
                        x: 0.5,
                        y: 0.35,
                        size: 0.35,
                        neck_x: Some(0.5),
                        neck_y: Some(0.56),
                    };
                    self.place(&clip, place);
                    let action = self.nodding(&clip, Some(place));
                    self.start(Job::Bump(vec![action]), Vec::new(), studio);
                }
            }
            "head-again" => {
                for clip in studio.flow_bump_clips(self.everywhere) {
                    self.placed.remove(&clip);
                }
                self.nod(studio);
            }
            "head-off" => {
                let actions: Vec<Value> = studio
                    .flow_bump_clips(self.everywhere)
                    .iter()
                    .filter(|clip| studio.flow_bump(clip).is_some())
                    .map(|clip| json!({ "do": "remove_head_bump", "clip": clip }))
                    .collect();
                if !actions.is_empty()
                    && let Err(error) = studio.flow_bridge(&actions, None)
                {
                    self.error = error;
                }
            }

            "mix-song" => self.song = on.to_owned(),
            "mix-length" => self.length = on.parse().unwrap_or(0),
            "mix-flash" => self.flash = on.parse().unwrap_or(4),
            "mix-cutouts" => self.cutouts = !self.cutouts,
            "mix-dark" => self.dark = !self.dark,
            "mix-smear" => self.smear = !self.smear,
            "mix-pace" => {
                if let Some((id, _)) = PACES.iter().find(|(id, _)| *id == on) {
                    self.pace = id;
                }
            }
            "mix-wave" => self.wave = !self.wave,
            "mix-mirror" => self.mirror = !self.mirror,
            "mix-bump" => self.bump = on.to_owned(),
            "mix-make" => self.mix(studio),
            "mix-other" => {
                if self.work.is_none() {
                    self.seed = self.seed.wrapping_add(1);
                    self.mix(studio);
                }
            }

            "foot-length" => self.football.length = on.parse().unwrap_or(0),
            "foot-zoom" => self.football.zoom = on.to_owned(),
            "foot-intro" => self.football.intro = !self.football.intro,
            "foot-back" => self.football.back = !self.football.back,
            "foot-smear" => self.football.smear = !self.football.smear,
            "foot-light" => self.football.light = !self.football.light,
            "foot-look" => self.football.look = !self.football.look,
            "foot-strobe" => self.football.strobe = !self.football.strobe,
            "foot-doubles" => self.football.doubles = !self.football.doubles,
            "foot-make" => self.kick_off(studio),
            "foot-other" => {
                if self.work.is_none() {
                    self.football.seed = self.football.seed.wrapping_add(1);
                    self.kick_off(studio);
                }
            }

            "shape" => self.shape = SHAPES.iter().position(|(name, ..)| *name == on),
            "reframe-everywhere" => self.reframe_one = !self.reframe_one,
            "reframe" => self.reframe(studio),

            "check-again" => self.look(studio),
            "check-show" => {
                if let Some(one) = self.finding(on) {
                    studio.flow_show(one.time, &one.clip_ids);
                }
            }
            "check-fix" => self.fix(on, studio),
            _ => return false,
        }
        true
    }

    /// A slider of the three pages; false for one that is none of theirs.
    pub fn set(&mut self, what: &str, value: f64, studio: &mut Studio) -> bool {
        if what == "mix-power" {
            self.power = value;
            return true;
        }
        if what == "foot-power" {
            self.football.power = value;
            return true;
        }
        let Some(knob) = what.strip_prefix("head-") else {
            return false;
        };
        if knob != BASS {
            studio.flow_turn_heads(knob, value, self.everywhere);
            return true;
        }
        // Everything it needs is known by now, so it follows the pointer;
        // the whole drag is one step.
        self.bass = Some(value);
        let clips: Vec<String> = studio
            .flow_bump_clips(self.everywhere)
            .into_iter()
            .filter(|clip| studio.flow_bump(clip).is_some())
            .collect();
        if self.work.is_none() && !clips.is_empty() {
            let actions = self.nods(&clips, studio);
            if let Err(error) = studio.flow_bridge(&actions, Some("head bump to the bass")) {
                self.error = error;
            }
        }
        true
    }

    pub fn typed(&mut self, what: &str, text: &str) -> bool {
        match what {
            "mix-question" => self.question = text.to_owned(),
            "mix-answer" => self.answer = text.to_owned(),
            "mix-tag" => self.tag = text.to_owned(),
            "foot-caption" => self.football.caption = text.to_owned(),
            "foot-tag" => self.football.tag = text.to_owned(),
            _ => return false,
        }
        true
    }

    // ── what comes first ──

    /// Hears the song and looks through `heads` first, then does the job.
    fn start(&mut self, job: Job, heads: Vec<String>, studio: &mut Studio) {
        if self.work.is_some() {
            return;
        }
        self.said.clear();
        self.error.clear();
        // A whole edit in the place of the last one is made of what was
        // there before it.
        let on = match &job {
            Job::Mixtape(_) | Job::Football(_) => self.ground(studio),
            _ => studio.flow_document(),
        };
        let song = match &job {
            Job::Mixtape(ask) | Job::Football(ask) => ask["song"].as_str().map(str::to_owned),
            Job::Reframe(..) => None,
            _ => studio.flow_music().into_iter().next().map(|(id, _)| id),
        };
        let watch = !matches!(job, Job::Bump(_));
        let cancel = Arc::new(AtomicBool::new(false));
        let song = song.as_deref().map(|song| (song, watch));
        match studio.flow_prepare(&on, song, &heads, Arc::clone(&cancel)) {
            Ok(()) => {
                self.work = Some(Work {
                    job,
                    stage: if song.is_some() { "listening" } else { "heads" },
                    done: 0.0,
                    cancel,
                    on,
                    reversed: false,
                });
            }
            Err(error) => self.error = error,
        }
    }

    pub fn working(&mut self, stage: &'static str, done: f32) {
        if let Some(work) = &mut self.work {
            work.stage = stage;
            work.done = done;
        }
    }

    pub fn worked(&mut self, went: Result<(), Halt>, studio: &mut Studio) {
        let Some(mut work) = self.work.take() else {
            return;
        };
        // The song is heard, so which shots there will be is known: their
        // ways back are written before they are laid.
        if let (Ok(()), Job::Football(ask)) = (&went, &work.job)
            && !work.reversed
            && ask["no_reverse"] != json!(true)
        {
            work.reversed = true;
            match studio.flow_ways_back(&work.on, ask, Arc::clone(&work.cancel)) {
                Ok(false) => {}
                Ok(true) => {
                    work.stage = "reversing";
                    work.done = 0.0;
                    self.work = Some(work);
                    return;
                }
                Err(error) => {
                    self.error = error;
                    return;
                }
            }
        }
        match (went, work.job) {
            (Err(Halt::Failed(error)), job) => {
                self.error = error;
                if job == Job::Check {
                    self.check(studio);
                }
            }
            (_, Job::Check) => self.check(studio),
            (Err(Halt::Cancelled), _) => {}
            (Ok(()), Job::Bump(actions)) => match studio.flow_bridge(&actions, None) {
                Ok(went) => self.tell_nods(&went, studio),
                Err(error) => self.error = error,
            },
            (Ok(()), Job::Mixtape(ask) | Job::Football(ask)) => self.lay(&ask, studio),
            (Ok(()), Job::Reframe(clips, width, height)) => {
                self.reframed(&clips, width, height, studio);
            }
        }
        self.told = Some(studio.flow_revision());
    }

    // ── the head bump ──

    /// The head bump asked for, on one clip.
    fn nodding(&self, clip: &str, place: Option<HeadPlace>) -> Value {
        let preset = if self.preset.is_empty() {
            PRESETS[0].0
        } else {
            &self.preset
        };
        let mut action = json!({
            "do": "head_bump", "clip": clip, "preset": preset, "everyone": self.everyone,
        });
        if let Some(bass) = self.bass {
            action[BASS] = json!(bass);
        }
        if let Some(place) = place {
            action["place"] = json!(place);
        }
        action
    }

    /// The place given to a clip's head by hand, while it still stands: an
    /// undo takes it back.
    fn by_hand(&self, clip: &str, studio: &Studio) -> Option<HeadPlace> {
        let place = *self.placed.get(clip)?;
        let bump = studio.flow_bump(clip)?;
        let held = |key: &str, value: f64| {
            !crate::doc_view::param_keyed(&bump, key)
                && crate::doc_view::param(&bump, key)
                    .is_some_and(|now| (now - value * 100.0).abs() < 1e-3)
        };
        (held("head_x", place.x) && held("head_y", place.y) && held("size", place.size))
            .then_some(place)
    }

    fn nods(&self, clips: &[String], studio: &Studio) -> Vec<Value> {
        clips
            .iter()
            .map(|clip| self.nodding(clip, self.by_hand(clip, studio)))
            .collect()
    }

    fn nod(&mut self, studio: &mut Studio) {
        let clips = studio.flow_bump_clips(self.everywhere);
        if clips.is_empty() {
            self.error = t("phoneCatalogue.selectToApply");
            return;
        }
        let heads = clips
            .iter()
            .filter(|clip| self.by_hand(clip, studio).is_none())
            .cloned()
            .collect();
        let actions = self.nods(&clips, studio);
        self.start(Job::Bump(actions), heads, studio);
    }

    fn tell_nods(&mut self, went: &[BridgeResult], studio: &Studio) {
        let failed: Vec<&str> = went.iter().filter_map(|one| one.error.as_deref()).collect();
        if failed.len() == went.len() {
            self.error = if failed
                .iter()
                .any(|error| error.contains("no head was found"))
            {
                t("phoneHead.none")
            } else {
                failed.first().copied().unwrap_or_default().to_owned()
            };
        } else if !failed.is_empty() {
            let done = went.len() - failed.len();
            self.said = tf(
                "phoneHead.some",
                &[&done.to_string(), &went.len().to_string()],
            );
        } else if studio.flow_music().is_empty() {
            self.said = t("phoneHead.noSong");
        }
    }

    // ── the mixtape ──

    /// The song the edit goes to: the one picked while it is there, else
    /// the longest.
    fn music(&self, studio: &Studio) -> Option<String> {
        let songs = studio.flow_music();
        songs
            .iter()
            .find(|(id, _)| *id == self.song)
            .or_else(|| songs.first())
            .map(|(id, _)| id.clone())
    }

    fn asked(&self, song: &str) -> Value {
        let mut ask = json!({
            "do": "mixtape", "song": song, "intensity": self.power, "flash_every": self.flash,
            "shuffle": self.seed, "cutouts": self.cutouts, "pace": self.pace, "dark_look": self.dark,
            "second_wave": self.wave, "mirror": self.mirror,
            "motion_blur": if self.smear { 55 } else { 0 },
        });
        write_words(
            &mut ask,
            &[
                ("question", &self.question),
                ("answer", &self.answer),
                ("tag", &self.tag),
            ],
        );
        if self.length > 0 {
            ask["length"] = json!(self.length);
        }
        if self.bump.is_empty() {
            ask["no_head_bump"] = json!(true);
        } else {
            ask["head_bump"] = json!(self.bump);
        }
        ask
    }

    fn mix(&mut self, studio: &mut Studio) {
        let Some(song) = self.music(studio) else {
            self.error = t("phoneBeats.needSong");
            return;
        };
        studio.flush_commit();
        let on = self.ground(studio);
        let heads = crate::studio::mixtape_heads(&on, self.cutouts, !self.bump.is_empty());
        self.start(Job::Mixtape(self.asked(&song)), heads, studio);
    }

    /// What a whole edit is made of: the clips as they were before the last
    /// one while nothing was done since, else as they are.
    fn ground(&self, studio: &Studio) -> Document<Model> {
        match &self.made {
            Some((left, before)) if *left == studio.flow_revision() => before.clone(),
            _ => studio.flow_document(),
        }
    }

    fn kick_off(&mut self, studio: &mut Studio) {
        let Some(song) = self.music(studio) else {
            self.error = t("phoneBeats.needSong");
            return;
        };
        studio.flush_commit();
        self.start(
            Job::Football(self.football.asked(&song)),
            Vec::new(),
            studio,
        );
    }

    /// Lays the edit, in the place of the last one when nothing was done
    /// since: that one comes back when this one cannot be made.
    fn lay(&mut self, ask: &Value, studio: &mut Studio) {
        studio.flush_commit();
        let again = self
            .made
            .take()
            .filter(|(left, _)| *left == studio.flow_revision());
        if again.is_some() {
            studio.undo();
        }
        let before = studio.flow_document();
        let went = studio
            .flow_bridge(std::slice::from_ref(ask), None)
            .and_then(|went| match went.into_iter().next() {
                Some(BridgeResult {
                    error: Some(error), ..
                }) => Err(error),
                Some(one) => Ok(one.note.unwrap_or_default()),
                None => Err(t("phoneAi.nothing")),
            });
        match went {
            Ok(note) => {
                studio.flow_let_go();
                // A football edit counts its own shots: a goal played up to
                // the drop is none of them.
                let shots = (ask["do"] == "football")
                    .then(|| note.split_once(" shots")?.0.parse().ok())
                    .flatten()
                    .unwrap_or_else(|| studio.flow_shots());
                self.said = tf("phoneMixtape.done", &[&shots.to_string()]);
                if note.contains("no head was found") {
                    self.said.push(' ');
                    self.said.push_str(&t("phoneMixtape.headless"));
                }
                if note.contains("no room for a second wave") {
                    self.said.push(' ');
                    self.said.push_str(&t("phoneMixtape.noWave"));
                }
                if note.contains("nothing is shown before the drop") {
                    self.said.push(' ');
                    self.said.push_str(&t("phoneFootball.early"));
                }
                self.made = Some((studio.flow_revision(), before));
            }
            Err(error) => {
                self.error = error;
                if again.is_some() {
                    studio.redo();
                    self.made = Some((studio.flow_revision(), before));
                }
            }
        }
    }

    // ── smart reframe ──

    /// The shape asked for: the one picked, or the project's own.
    fn shape(&self, studio: &Studio) -> (u32, u32) {
        self.shape
            .map_or_else(|| studio.output_size(), |at| (SHAPES[at].1, SHAPES[at].2))
    }

    /// Finds the people in the clips, then moves the crop after them.
    fn reframe(&mut self, studio: &mut Studio) {
        let clips = studio.flow_reframes(!self.reframe_one);
        if clips.is_empty() {
            self.error = t("phoneCatalogue.selectToApply");
            return;
        }
        let (width, height) = self.shape(studio);
        self.start(Job::Reframe(clips.clone(), width, height), clips, studio);
    }

    fn reframed(&mut self, clips: &[String], width: u32, height: u32, studio: &mut Studio) {
        let upright: Vec<&String> = clips.iter().filter(|id| !studio.flow_turned(id)).collect();
        if upright.is_empty() {
            self.error = t("phoneReframe.turned");
            return;
        }
        let action = json!({
            "do": "reframe", "clips": upright, "width": width, "height": height,
        });
        let before = studio.flow_revision();
        let went = studio.flow_bridge(std::slice::from_ref(&action), None);
        match went.map(|went| went.into_iter().find_map(|one| one.error)) {
            Err(error) | Ok(Some(error)) => self.error = error,
            Ok(None) if before == studio.flow_revision() => {
                self.said = t("phoneReframe.already");
            }
            Ok(None) if upright.len() < clips.len() => {
                self.said = tf(
                    "phoneReframe.some",
                    &[&upright.len().to_string(), &clips.len().to_string()],
                );
            }
            Ok(None) => self.said = tf("phoneReframe.done", &[&clips.len().to_string()]),
        }
    }

    // ── the check ──

    /// Looks the edit over as it is, then again with the song heard and the
    /// videos watched.
    fn look(&mut self, studio: &mut Studio) {
        if self.work.is_some() {
            return;
        }
        self.check(studio);
        if !studio.flow_music().is_empty() {
            self.start(Job::Check, Vec::new(), studio);
        }
    }

    fn check(&mut self, studio: &mut Studio) {
        self.found = Some(studio.flow_check());
        self.checked = Some(studio.flow_revision());
    }

    fn finding(&self, at: &str) -> Option<Suggestion> {
        self.found.as_ref()?.get(at.parse::<usize>().ok()?).cloned()
    }

    /// Puts one right, and looks again at what is left. The timeline may
    /// have changed since the look: only what is still wrong is touched.
    fn fix(&mut self, at: &str, studio: &mut Studio) {
        studio.flush_commit();
        let Some(asked) = self.finding(at) else {
            return;
        };
        if self.checked != Some(studio.flow_revision()) {
            self.check(studio);
        }
        let now = self.found.iter().flatten().find(|one| {
            one.kind == asked.kind
                && one.clip_ids == asked.clip_ids
                && (one.time - asked.time).abs() < 1e-3
        });
        if let Some(fix) = now.and_then(|one| one.fix.clone())
            && studio.flow_fix(&fix)
        {
            self.check(studio);
        }
    }

    /// The clip a choppy slow motion was found on, chosen: smoothing it is
    /// Time Remap's.
    pub fn choose_choppy(&self, at: &str, studio: &mut Studio) -> bool {
        self.finding(at).is_some_and(|one| {
            studio.flow_show(one.time, &one.clip_ids);
            one.kind == "choppy" && one.clip_ids.len() == 1
        })
    }

    // ── what the pages show ──

    pub fn publish(&self, studio: &Studio, app: &App, models: &BridgeModels) {
        let page = app.global::<crate::ui::Flow>();
        let chip = |id: &str, label: &str, on: bool| FlowChip {
            id: id.into(),
            label: label.into(),
            on,
        };
        page.set_working(self.work.is_some());
        if let Some(work) = &self.work {
            let words = match work.stage {
                "watching" => t("phoneBeats.watching"),
                "heads" => t("phoneHead.looking"),
                "reversing" => t("phoneFootball.reversing"),
                _ => t("beats.listening"),
            };
            page.set_work_note(words.into());
            page.set_work_done(work.done);
        }
        let said = if self.told == Some(studio.flow_revision()) {
            self.said.as_str()
        } else {
            ""
        };
        page.set_work_said(said.into());
        page.set_work_error(self.error.as_str().into());

        // ── the head bump ──
        let clip = studio.flow_head_clip();
        let bump = clip.as_deref().and_then(|clip| studio.flow_bump(clip));
        page.set_head_clip(clip.is_some());
        page.set_head_on(bump.is_some());
        page.set_head_everywhere(self.everywhere);
        page.set_head_everyone(self.everyone);
        sync(
            &models.bumps,
            PRESETS
                .iter()
                .map(|(id, name)| chip(id, name, bump.is_some() && self.preset == *id))
                .collect(),
        );
        if let Some(bump) = &bump {
            let held = |knob: &str, rest: f64| crate::doc_view::param_or(bump, knob, rest);
            let every = held("every", 1.0);
            sync(
                &models.every,
                EVERY
                    .iter()
                    .map(|(beats, name)| {
                        let on = beats
                            .parse::<f64>()
                            .is_ok_and(|beats| (beats - every).abs() < 0.01);
                        chip(beats, &tf("phoneHead.everyBeats", &[name]), on)
                    })
                    .collect(),
            );
            let mut dials: Vec<FlowDial> = DIALS
                .iter()
                .map(|(knob, key, low, high, rest, unit)| {
                    let value = held(knob, *rest);
                    FlowDial {
                        id: format!("head-{knob}").into(),
                        label: t(key).into(),
                        // One that leans the other way is as strong.
                        value: if *low < 0.0 { value } else { value.abs() } as f32,
                        low: *low,
                        high: *high,
                        rest: *rest as f32,
                        unit: (*unit).into(),
                        step: 1.0,
                    }
                })
                .collect();
            let own = serde_json::from_value::<BumpPreset>(json!(self.preset))
                .map_or(0.0, |preset| preset.knobs().1);
            dials.push(FlowDial {
                id: format!("head-{BASS}").into(),
                label: t("phoneHead.bass").into(),
                value: self.bass.unwrap_or(own) as f32,
                low: 0.0,
                high: 100.0,
                rest: own as f32,
                unit: "%".into(),
                step: 1.0,
            });
            sync(&models.dials, dials);
        }

        // ── the mixtape ──
        let song = self.music(studio);
        sync(
            &models.songs,
            studio
                .flow_music()
                .iter()
                .take(6)
                .map(|(id, name)| chip(id, name, song.as_deref() == Some(id.as_str())))
                .collect(),
        );
        page.set_mix_ready(song.is_some() && studio.flow_shots() > 0);
        page.set_mix_made(
            self.made
                .as_ref()
                .is_some_and(|(left, _)| *left == studio.flow_revision()),
        );
        page.set_mix_question(self.question.as_str().into());
        page.set_mix_answer(self.answer.as_str().into());
        page.set_mix_tag(self.tag.as_str().into());
        page.set_mix_power(self.power as f32);
        page.set_mix_cutouts(self.cutouts);
        page.set_mix_dark(self.dark);
        page.set_mix_smear(self.smear);
        page.set_mix_wave(self.wave);
        page.set_mix_mirror(self.mirror);
        let lengths = |held: u32| -> Vec<FlowChip> {
            LENGTHS
                .iter()
                .map(|seconds| {
                    let seconds_text = seconds.to_string();
                    let label = if *seconds == 0 {
                        t("phoneBeats.auto")
                    } else {
                        tf("phoneMixtape.seconds", &[&seconds_text])
                    };
                    chip(&seconds_text, &label, held == *seconds)
                })
                .collect()
        };
        sync(&models.lengths, lengths(self.length));
        sync(
            &models.flashes,
            FLASHES
                .iter()
                .map(|beats| {
                    let beats_text = beats.to_string();
                    let label = tf("phoneMixtape.flash", &[&beats_text]);
                    chip(&beats_text, &label, self.flash == *beats)
                })
                .collect(),
        );
        sync(
            &models.paces,
            PACES
                .iter()
                .map(|(id, key)| chip(id, &t(key), self.pace == *id))
                .collect(),
        );
        let mut bumps = vec![chip("", &t("phoneMixtape.without"), self.bump.is_empty())];
        bumps.extend(
            PRESETS
                .iter()
                .map(|(id, name)| chip(id, name, self.bump == *id)),
        );
        sync(&models.mix_bumps, bumps);

        // ── football ──
        let football = &self.football;
        page.set_foot_caption(football.caption.as_str().into());
        page.set_foot_tag(football.tag.as_str().into());
        page.set_foot_power(football.power as f32);
        page.set_foot_intro(football.intro);
        page.set_foot_back(football.back);
        page.set_foot_smear(football.smear);
        page.set_foot_light(football.light);
        page.set_foot_look(football.look);
        page.set_foot_strobe(football.strobe);
        page.set_foot_doubles(football.doubles);
        sync(&models.foot_lengths, lengths(football.length));
        sync(
            &models.foot_zooms,
            ZOOMS
                .iter()
                .map(|(id, key)| chip(id, &t(key), football.zoom == *id))
                .collect(),
        );

        // ── smart reframe ──
        let (width, height) = self.shape(studio);
        page.set_reframe_everywhere(!self.reframe_one);
        page.set_reframe_ready(!studio.flow_reframes(!self.reframe_one).is_empty());
        sync(
            &models.shapes,
            SHAPES
                .iter()
                .map(|(name, wide, high)| chip(name, name, width * high == height * wide))
                .collect(),
        );

        // ── the check ──
        page.set_checked(self.found.is_some());
        sync(
            &models.findings,
            self.found
                .iter()
                .flatten()
                .enumerate()
                .map(|(at, one)| finding(at, one))
                .collect(),
        );
    }
}

impl BridgeModels {
    /// Hands the lists to the page's global, once per window.
    pub fn bind(&self, app: &App) {
        fn of<T: Clone + 'static>(model: &Rc<VecModel<T>>) -> ModelRc<T> {
            ModelRc::from(model.clone())
        }
        let page = app.global::<crate::ui::Flow>();
        page.set_head_presets(of(&self.bumps));
        page.set_head_every(of(&self.every));
        page.set_head_dials(of(&self.dials));
        page.set_mix_songs(of(&self.songs));
        page.set_mix_lengths(of(&self.lengths));
        page.set_mix_flashes(of(&self.flashes));
        page.set_mix_paces(of(&self.paces));
        page.set_mix_bumps(of(&self.mix_bumps));
        page.set_foot_zooms(of(&self.foot_zooms));
        page.set_foot_lengths(of(&self.foot_lengths));
        page.set_shapes(of(&self.shapes));
        page.set_findings(of(&self.findings));
    }
}

/// A suggestion as a card: the words in the person's language where there
/// are any.
fn finding(at: usize, one: &Suggestion) -> FlowFinding {
    let known = KINDS.contains(&one.kind.as_str());
    let words = |part: &str, own: &str| {
        if known {
            t(&format!("phoneCheck.{}{part}", one.kind))
        } else {
            own.to_owned()
        }
    };
    let sure = format!("{:.0}%", one.confidence * 100.0);
    FlowFinding {
        id: at.to_string().into(),
        time: moment(one.time).into(),
        sure: tf("phoneCheck.sure", &[&sure]).into(),
        problem: words("", &one.problem).into(),
        why: words("Why", &one.explanation).into(),
        advice: words("Fix", &one.suggestion).into(),
        fixable: one.fix.is_some(),
        choppy: one.fix.is_none() && one.kind == "choppy" && one.clip_ids.len() == 1,
    }
}

/// `1:04.2`.
fn moment(seconds: f64) -> String {
    let tenths = (seconds.max(0.0) * 10.0).floor() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_one_the_engine_takes() {
        for (id, _) in PRESETS {
            assert!(
                serde_json::from_value::<BumpPreset>(json!(id)).is_ok(),
                "{id}"
            );
        }
        let package = concat_effects::Catalogue::builtin()
            .get("overflow.head-bump")
            .expect("it ships");
        for (knob, _, low, high, rest, _) in DIALS {
            let param = package
                .manifest
                .params
                .iter()
                .find(|param| param.key == knob)
                .unwrap_or_else(|| panic!("{knob}"));
            assert!(f64::from(low) >= param.min && f64::from(high) <= param.max);
            assert_eq!(param.default, rest, "{knob}");
        }
    }

    #[test]
    fn what_is_asked_for_is_what_the_engine_takes() {
        let mut pane = BridgePane {
            question: " WHO? ".to_owned(),
            length: 15,
            ..BridgePane::default()
        };
        let read = |ask: Value| {
            serde_json::from_value::<concat_api::bridge::Action>(ask).expect("an action")
        };
        let concat_api::bridge::Action::Mixtape(ask) = read(pane.asked("song")) else {
            panic!("not a mixtape");
        };
        assert_eq!(ask.question.as_deref(), Some("WHO?"));
        assert_eq!((ask.answer, ask.length), (None, Some(15.0)));
        assert_eq!(ask.head_bump, Some(BumpPreset::SideToSide));
        assert_eq!(ask.motion_blur, Some(55.0));
        assert!(ask.cutouts && !ask.no_head_bump);
        pane.bump.clear();
        let concat_api::bridge::Action::Mixtape(ask) = read(pane.asked("song")) else {
            panic!("not a mixtape");
        };
        assert!(ask.no_head_bump && ask.head_bump.is_none());

        pane.preset = "bass_impact".to_owned();
        pane.bass = Some(30.0);
        let place = HeadPlace {
            x: 0.5,
            y: 0.3,
            size: 0.2,
            neck_x: None,
            neck_y: Some(0.5),
        };
        let concat_api::bridge::Action::HeadBump { ask, .. } =
            read(pane.nodding("clip", Some(place)))
        else {
            panic!("not a head bump");
        };
        assert_eq!(ask.preset, Some(BumpPreset::BassImpact));
        assert_eq!((ask.bass, ask.place), (Some(30.0), Some(place)));
    }

    #[test]
    fn a_football_edit_is_asked_for_as_the_engine_takes_it() {
        let football = Football {
            tag: " @me ".to_owned(),
            length: 20,
            back: false,
            ..Football::default()
        };
        let ask = serde_json::from_value(football.asked("song")).expect("an action");
        let concat_api::bridge::Action::Football(ask) = ask else {
            panic!("not a football edit");
        };
        assert_eq!((ask.caption, ask.tag.as_deref()), (None, Some("@me")));
        assert_eq!((ask.length, ask.no_reverse), (Some(20.0), true));
        for (zoom, _) in ZOOMS {
            let ask = Football {
                zoom: zoom.to_owned(),
                ..Football::default()
            };
            let ask = serde_json::from_value::<concat_api::bridge::Action>(ask.asked("song"));
            assert!(ask.is_ok(), "{zoom}");
        }
        for (name, wide, high) in SHAPES {
            let ask = json!({ "do": "reframe", "clips": ["a"], "width": wide, "height": high });
            let ask = serde_json::from_value::<concat_api::bridge::Action>(ask);
            assert!(ask.is_ok(), "{name}");
        }
    }

    #[test]
    fn everything_the_check_finds_has_words() {
        for kind in KINDS {
            for part in ["", "Why", "Fix"] {
                let key = format!("phoneCheck.{kind}{part}");
                assert_ne!(t(&key), key);
            }
        }
        assert_eq!(moment(64.27), "1:04.2");
        assert_eq!(moment(59.99), "0:59.9");
    }
}
