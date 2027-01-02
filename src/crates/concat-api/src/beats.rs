// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `beats.find` and `beats.lay`: a song heard once, and the pictures over
//! it edited to its beats. The listening is `concat_speech::beats`, and
//! where each piece goes is `concat_footage::beat_edit`; what is here is
//! the pace, the order, the speed curves and the hits, so every transport
//! makes the same edit.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use concat_doc::commands::{self, Command, Framing, ItemPatch, Piece, fit_curve};
use concat_doc::model::{self as dm, ItemId, LaneId, Model};
use concat_doc::{Document, Origin, Rate, Snap, Tick, TickDur, TickLen};
use concat_footage::action::Action;
use concat_footage::beat_edit::{Beat, lay, paced};
use concat_footage::hits::Hits;
use concat_footage::store::{Fact, Key, Store};
use serde::{Deserialize, Serialize};

use crate::message::{BeatInfo, BeatPlan, CurvePoint, Event, PlanEffect, Started};
use crate::{Api, ApiError, EditorView, facts};

/// A picture shorter than this is not given a speed curve: there is no
/// room in it to be fast and slow.
const LEAST_CURVE: f64 = 0.18;
/// How long a transition on a beat is, where the pieces have room.
const TRANSITION: f64 = 0.36;
/// How much of a transition is before its cut: it starts as the beat does.
const LEAD: f64 = 0.25;

/// What was heard in a file, kept so it is heard once.
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Song {
    pub(crate) beats: Vec<BeatInfo>,
    pub(crate) tempo: Option<f64>,
    pub(crate) drop: Option<f64>,
}

impl Fact for Song {
    const KIND: &'static str = "song";
    const VERSION: u32 = 1;
}

impl Api {
    /// [`crate::Request::BeatsFind`].
    pub(crate) fn find_beats(
        &mut self,
        path: &str,
        clip_id: &str,
        watch: bool,
    ) -> Result<Started, ApiError> {
        let (file, stream, project, videos) = {
            let session = self.session(path)?;
            let document = session.document();
            let clip = facts(&document, clip_id)?;
            let media = clip
                .media
                .ok_or_else(|| ApiError::invalid(format!("clip {clip_id} has no file to hear")))?;
            let videos = if watch {
                videos(&document, clip.id)
            } else {
                Vec::new()
            };
            (
                media.path,
                clip.stream.map(|stream| stream as usize),
                session.path().to_owned(),
                videos,
            )
        };
        let started = Started {
            job: self.jobs.mint(),
            path: project.clone(),
            output: String::new(),
        };
        let job = started.job.clone();
        let clip_id = clip_id.to_owned();
        let dirs = self.dirs.clone();
        let events = Arc::clone(&self.events);
        self.background(started, "listening for beats", move || {
            let mut last = -1.0_f32;
            let mut said = |stage: &str, fraction: f32| {
                if (fraction - last).abs() >= 0.02 {
                    last = fraction;
                    events(Event::BeatsProgress {
                        job: job.clone(),
                        path: project.clone(),
                        stage: stage.to_owned(),
                        fraction,
                    });
                }
            };
            let never = AtomicBool::new(false);
            let song = match hear(&dirs, Path::new(&file), stream, &never, &mut |fraction| {
                said("listening", fraction);
            }) {
                Ok(song) => song,
                Err(halt) => {
                    return Event::BeatsFailed {
                        job,
                        path: project,
                        error: crate::halt_error(halt, "The listening was cancelled"),
                    };
                }
            };
            if watch {
                // For an edit that cuts on them; without them it goes by
                // the beats alone.
                let drums = stream.map(|stream| stream as u32);
                let _ = Hits::of(&dirs, Path::new(&file), drums, &never, &mut |_| {});
            }
            let count = videos.len().max(1) as f32;
            for (index, video) in videos.iter().enumerate() {
                let mut on = |fraction: f32| said("watching", (index as f32 + fraction) / count);
                // One that cannot be looked through is edited blind.
                let _ = Action::of(&dirs, Path::new(video), 2, &never, &mut on);
            }
            Event::BeatsDone {
                job,
                path: project,
                clip_id,
                beats: song.beats,
                tempo: song.tempo,
                drop: song.drop,
            }
        })
    }

    /// [`crate::Request::BeatsLay`].
    pub(crate) fn lay_beats(
        &mut self,
        path: &str,
        clip_id: &str,
        beats: &[BeatInfo],
        plan: &BeatPlan,
    ) -> Result<EditorView, ApiError> {
        let document = self.session(path)?.document();
        let command = laid(&self.dirs, &document, clip_id, beats, plan)?;
        self.apply_doc(path, command)
    }
}

/// The edit to the beats as one command, looking up what is known of the
/// clips' action when the plan is smart.
pub(crate) fn laid(
    dirs: &concat_host::AppDirs,
    document: &Document<Model>,
    clip_id: &str,
    beats: &[BeatInfo],
    plan: &BeatPlan,
) -> Result<Command, ApiError> {
    let mut known: BTreeMap<String, Action> = BTreeMap::new();
    if plan.smart {
        let song = facts(document, clip_id)?.id;
        for video in videos(document, song) {
            if let Some(action) = Action::known(dirs, Path::new(&video)) {
                known.insert(video, action);
            }
        }
    }
    edit(document, clip_id, beats, plan, &known)
}

/// A sound to hear, and the videos to look through with it.
pub struct Listening {
    file: String,
    stream: Option<usize>,
    /// The song's drums are heard as well.
    drums: bool,
    videos: Vec<String>,
}

/// What was heard.
#[derive(Clone, Debug)]
pub struct HeardSong {
    /// Every beat of the file, in order.
    pub beats: Vec<BeatInfo>,
    /// Beats a minute, when there is a steady one.
    pub tempo: Option<f64>,
    /// Seconds into the file where it drops.
    pub drop: Option<f64>,
}

impl Listening {
    /// The clip's sound; with `watch`, the videos an edit under it would
    /// cut too.
    pub(crate) fn of(
        document: &Document<Model>,
        clip_id: &str,
        watch: bool,
    ) -> Result<Listening, ApiError> {
        let clip = facts(document, clip_id)?;
        let media = clip
            .media
            .ok_or_else(|| ApiError::invalid(format!("clip {clip_id} has no file to hear")))?;
        Ok(Listening {
            file: media.path,
            stream: clip.stream.map(|stream| stream as usize),
            drums: watch,
            videos: if watch {
                videos(document, clip.id)
            } else {
                Vec::new()
            },
        })
    }

    /// Hears it, then looks through the videos; on a thread that has the
    /// minutes. `said` is told "listening" or "watching", and how far.
    pub fn run(
        self,
        dirs: &concat_host::AppDirs,
        cancel: &AtomicBool,
        said: &mut dyn FnMut(&'static str, f32),
    ) -> Result<HeardSong, concat_core::Halt> {
        let song = hear(
            dirs,
            Path::new(&self.file),
            self.stream,
            cancel,
            &mut |fraction| said("listening", fraction),
        )?;
        if self.drums {
            // Without them an edit goes by the beats alone.
            let stream = self.stream.map(|stream| stream as u32);
            let _ = Hits::of(dirs, Path::new(&self.file), stream, cancel, &mut |_| {});
        }
        let count = self.videos.len().max(1) as f32;
        for (index, video) in self.videos.iter().enumerate() {
            let mut on = |fraction: f32| said("watching", (index as f32 + fraction) / count);
            // One that cannot be looked through is edited blind.
            let _ = Action::of(dirs, Path::new(video), 2, cancel, &mut on);
        }
        Ok(HeardSong {
            beats: song.beats,
            tempo: song.tempo,
            drop: song.drop,
        })
    }
}

/// What was heard in a clip's file before, if anybody listened.
pub(crate) fn known_song(
    dirs: &concat_host::AppDirs,
    document: &Model,
    item: &dm::Item,
) -> Option<Song> {
    let dm::Content::Media(cut) = &item.content else {
        return None;
    };
    let file = file_of(document, item)?;
    let key = Key::of(Path::new(file)).ok()?;
    let which = cut
        .stream
        .map_or_else(|| "first".to_owned(), |stream| stream.to_string());
    Store::open(dirs).get(&key, &which)
}

/// The song at `file`, from the store when it was heard before.
fn hear(
    dirs: &concat_host::AppDirs,
    file: &Path,
    stream: Option<usize>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<Song, concat_core::Halt> {
    let store = Store::open(dirs);
    let key = Key::of(file)?;
    let which = stream.map_or_else(|| "first".to_owned(), |stream| stream.to_string());
    if let Some(song) = store.get(&key, &which) {
        return Ok(song);
    }
    let (heard, force) = concat_speech::beats::analyse_force(file, stream, cancel, progress)?;
    let song = Song {
        beats: heard
            .beats
            .iter()
            .enumerate()
            .map(|(index, beat)| BeatInfo {
                time: beat.time,
                bar: beat.downbeat,
                force: f64::from(force.beats.get(index).copied().unwrap_or(0.0)),
            })
            .collect(),
        tempo: heard.tempo,
        drop: force.drop,
    };
    store.put(&key, &which, &song);
    Ok(song)
}

pub(crate) fn tick(seconds: f64) -> Tick {
    Tick::from_display_seconds(seconds).unwrap_or(Tick::ZERO)
}

pub(crate) fn seconds(len: TickDur) -> f64 {
    len.display_seconds()
}

/// A place in time a piece goes, and how hard the song hits as it starts.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Slot {
    pub(crate) start: Tick,
    pub(crate) len: TickLen,
    pub(crate) power: f64,
}

/// How hard a beat hits, 0 to 1: its force, and a bar's start over the
/// rest.
fn power(beat: &BeatInfo) -> f64 {
    beat.force.clamp(0.0, 1.0) * 0.65 + if beat.bar { 0.35 } else { 0.0 }
}

/// The whole edit as one command.
fn edit(
    document: &Document<Model>,
    song_id: &str,
    beats: &[BeatInfo],
    plan: &BeatPlan,
    known: &BTreeMap<String, Action>,
) -> Result<Command, ApiError> {
    let song = facts(document, song_id)?;
    let rate = rate_of(document, song.id);
    let on_frame = |at: Tick| rate.snap(at, Snap::Nearest).unwrap_or(at);
    let speed = song.speed.max(1e-6);
    let into = |time: f64| (time - song.source_start) / speed;

    // The stretch of the song used, from `skip` on for `whole` seconds.
    let length = plan
        .length
        .filter(|length| length.is_finite() && *length >= 0.5)
        .map(|length| length.min(song.duration));
    let whole = length.unwrap_or(song.duration);
    let drop = plan
        .drop
        .filter(|drop| drop.is_finite())
        .map(into)
        .filter(|at| *at > 0.0 && *at < song.duration);
    let mut skip = 0.0;
    if let (Some(_), true, Some(drop)) = (length, plan.lead_to_drop, drop)
        && drop > whole * 0.45
    {
        let wanted = (drop - whole * 0.35).clamp(0.0, (song.duration - whole).max(0.0));
        // From a bar's start, so the song comes in on its foot.
        skip = beats
            .iter()
            .filter(|beat| beat.bar)
            .map(|beat| into(beat.time))
            .filter(|at| *at >= 0.0 && *at <= wanted + 1e-6)
            .fold(0.0, f64::max);
    }
    let from = tick(song.start);
    let to = match length {
        Some(_) => on_frame(tick(song.start + whole)),
        None => tick(song.start + song.duration),
    };
    let mut heard: Vec<(Tick, BeatInfo)> = beats
        .iter()
        .filter(|beat| beat.time.is_finite())
        .map(|beat| (into(beat.time) - skip, *beat))
        .filter(|(at, _)| *at >= 0.0)
        .map(|(at, beat)| (tick(song.start + at), beat))
        .filter(|(at, _)| *at < to)
        .collect();
    heard.sort_by_key(|(at, _)| *at);
    heard.dedup_by_key(|(at, _)| *at);
    if heard.len() < 2 {
        return Err(ApiError::invalid("no beat was found in this sound"));
    }
    let drop = drop.map(|at| tick(song.start + at - skip)).and_then(|at| {
        heard
            .iter()
            .map(|(beat, _)| *beat)
            .min_by_key(|beat| (*beat - at).get().abs())
            .filter(|beat| *beat > from && *beat < to)
    });

    let mut placed: Vec<Beat> = heard.iter().map(|(at, beat)| (*at, beat.bar)).collect();
    let clips = pictures(document, song.id)?;
    let marks = marks(&mut placed, plan, clips.len(), drop)?;

    let mut first: Vec<Command> = Vec::new();
    let mut pieces = if plan.smart || length.is_some() {
        let slots = slots(&heard, &placed, &marks, (from, to), &clips, rate);
        let dealt = deal(document, &slots, &clips, known, plan);
        let used: Vec<ItemId> = dealt.iter().map(|piece| piece.item).collect();
        let mut out = dealt;
        let mut rest: Vec<ItemId> = Vec::new();
        let mut at = to;
        for (id, len) in &clips {
            if used.contains(id) {
                continue;
            }
            if length.is_some() {
                rest.push(*id);
            } else {
                out.push(Piece {
                    item: *id,
                    from: TickDur::ZERO,
                    start: at,
                    len: *len,
                });
                at += *len;
            }
        }
        if !rest.is_empty() {
            first.push(Command::RemoveClips {
                items: rest,
                ripple: false,
            });
        }
        out
    } else {
        lay(&clips, &placed, &marks, (from, to), rate)
    };
    if pieces.is_empty() {
        return Err(ApiError::invalid("no change would fall on a beat"));
    }
    if plan.shuffle > 0 && !plan.smart && length.is_none() {
        shuffle(&mut pieces, &clips, to, plan.shuffle);
    }
    let old = old_transitions(document, song.id, plan);
    if !old.is_empty() {
        first.push(Command::RemoveClips {
            items: old,
            ripple: false,
        });
    }
    if length.is_some()
        && let Some(len) = (to - from).to_len()
    {
        let most = document
            .items
            .get(song.id)
            .map_or(TickDur::ZERO, |item| item.len.dur() - len.dur());
        if most >= TickDur::ZERO {
            pieces.push(Piece {
                item: song.id,
                from: (tick(skip) - Tick::ZERO).min(most),
                start: from,
                len,
            });
        }
    }
    first.push(Command::LayPieces { pieces });
    let laid = if first.len() == 1 {
        first.remove(0)
    } else {
        Command::Batch { commands: first }
    };

    let dressed = Dressing::of(plan);
    if dressed.nothing() {
        return Ok(laid);
    }
    // What the pieces will be called: the ids come from the document's own
    // count, so laying them on a copy says what laying them here will.
    let trial = commands::run(document, &laid, Origin::default())
        .map_err(|error| ApiError::invalid(error.to_string()))?;
    let made = trial.applied.selection.unwrap_or_default();
    let after = trial
        .commit
        .map(|commit| commit.document().clone())
        .ok_or_else(|| ApiError::invalid("nothing would change"))?;
    let mut held: Vec<(ItemId, Arc<dm::Item>)> = made
        .into_iter()
        .filter(|id| *id != song.id)
        .filter_map(|id| Some((id, after.items.get(id).cloned()?)))
        .filter(|(_, item)| item.start < to && is_picture(&after, item))
        .collect();
    held.sort_by_key(|(_, item)| item.start);
    let near = |at: Tick| -> f64 {
        heard
            .iter()
            .min_by_key(|(beat, _)| (*beat - at).get().abs())
            .filter(|(beat, _)| seconds(*beat - at).abs() < 0.05)
            .map_or(0.0, |(_, beat)| power(beat))
    };
    let powers: Vec<f64> = held.iter().map(|(_, item)| near(item.start)).collect();
    let mut all = vec![laid];
    all.extend(dressed.commands(&after, &held, &powers, drop.map(on_frame)));
    Ok(Command::Batch { commands: all })
}

/// What a plan puts on the pieces.
struct Dressing<'a> {
    plan: &'a BeatPlan,
    velocity: f64,
    hits: Vec<PlanEffect>,
}

impl Dressing<'_> {
    fn of(plan: &BeatPlan) -> Dressing<'_> {
        let mut hits = plan.hits.clone();
        if hits.is_empty()
            && let Some(package) = &plan.hit
        {
            let amount = plan.hit_amount.filter(|amount| amount.is_finite());
            hits.push(PlanEffect {
                package: package.clone(),
                params: amount
                    .map(|amount| ("amount".to_owned(), amount))
                    .into_iter()
                    .collect(),
            });
        }
        Dressing {
            plan,
            velocity: if plan.velocity.is_finite() {
                plan.velocity.clamp(0.0, 100.0) / 100.0
            } else {
                0.0
            },
            hits,
        }
    }

    fn nothing(&self) -> bool {
        self.velocity <= 0.0
            && self.hits.is_empty()
            && self.plan.strong.is_empty()
            && self.plan.transitions.is_empty()
            && self.plan.look.is_empty()
            && self.plan.drop_hit.is_none()
            && self.plan.clear.is_empty()
            && !self.plan.fill
    }

    fn commands(
        &self,
        after: &Document<Model>,
        held: &[(ItemId, Arc<dm::Item>)],
        powers: &[f64],
        drop: Option<Tick>,
    ) -> Vec<Command> {
        let plan = self.plan;
        let mut roll = Roll::new(plan.shuffle.wrapping_add(17));
        let calm = |at: Tick| plan.build_up && drop.is_some_and(|drop| at < drop);
        let mut sorted = powers.to_vec();
        sorted.sort_by(f64::total_cmp);
        let at_share = |share: f64| -> f64 {
            let last = sorted.len().saturating_sub(1);
            sorted
                .get((last as f64 * share.clamp(0.0, 1.0)).round() as usize)
                .copied()
                .unwrap_or(0.0)
        };
        let hard = at_share(0.72).max(0.35);
        let density = plan
            .density
            .filter(|share| share.is_finite())
            .map_or(1.0, |share| share.clamp(0.0, 100.0) / 100.0);
        let any_strong = !plan.strong.is_empty() || !plan.transitions.is_empty();

        // The hardest of the ordinary beats, the calm part and the rest each
        // against its own.
        let share_of = |calmly: bool| -> Vec<f64> {
            let mut own: Vec<f64> = held
                .iter()
                .zip(powers)
                .filter(|((_, item), power)| {
                    calm(item.start) == calmly && (calmly || !any_strong || **power < hard)
                })
                .map(|(_, power)| *power)
                .collect();
            own.sort_by(|a, b| b.total_cmp(a));
            own
        };
        let (quiet, loud) = (share_of(true), share_of(false));
        let least = |asked: f64, calmly: bool| -> f64 {
            let own = if calmly { &quiet } else { &loud };
            let many = (own.len() as f64 * asked).round() as usize;
            many.checked_sub(1)
                .and_then(|last| own.get(last).copied())
                .unwrap_or(f64::MAX)
        };
        let mut out = Vec::new();
        let (mut last_hit, mut turn) = (usize::MAX, false);
        for (index, (id, item)) in held.iter().enumerate() {
            let calm = calm(item.start);
            let seen = if plan.fill && untouched(item) {
                out.push(Command::FrameClip {
                    item: *id,
                    framing: Framing::Fill,
                    at: item.offset,
                });
                seen_of(after, item)
            } else {
                None
            };
            let long = seconds(item.len.dur());
            let velocity = self.velocity * if calm { 0.6 } else { 1.0 };
            if velocity > 0.0
                && is_video(after, item)
                && long >= LEAST_CURVE
                && let Some(curve) = curve_for(item, &plan.curve, velocity)
            {
                out.push(Command::SetClipSpeedCurve {
                    item: *id,
                    curve: Some(curve),
                    ripple: false,
                });
            }
            let dropped = drop.is_some_and(|drop| seconds(item.start - drop).abs() < 0.02);
            let strong = any_strong && !calm && powers[index] >= hard;
            let mut hit: Option<&PlanEffect> = None;
            if dropped && plan.drop_hit.is_some() {
                hit = plan.drop_hit.as_ref();
            } else if strong {
                turn = !turn;
                let meets = index
                    .checked_sub(1)
                    .and_then(|before| held.get(before))
                    .filter(|(_, before)| before.start + before.len == item.start);
                let shifts = !plan.transitions.is_empty() && (turn || plan.strong.is_empty());
                if let (true, Some((_, before))) = (shifts, meets) {
                    let len = TRANSITION
                        .min(long * 0.9)
                        .min(seconds(before.len.dur()) * 0.9);
                    let which = &plan.transitions[roll.below(plan.transitions.len())];
                    if len >= 0.12
                        && let Some(len) = (tick(len) - Tick::ZERO).to_len()
                    {
                        let lead = TickDur::new((len.get() as f64 * LEAD) as i64);
                        out.push(Command::AddTransitionClip {
                            start: item.start - lead,
                            len: Some(len),
                            package: which.package.clone(),
                            name: String::new(),
                            lane: None,
                        });
                    }
                } else if !plan.strong.is_empty() {
                    hit = Some(&plan.strong[roll.below(plan.strong.len())]);
                }
            }
            let asked = density * if calm { 0.5 } else { 1.0 };
            if hit.is_none() && !strong && !self.hits.is_empty() {
                let enough = asked >= 1.0 || (powers[index] >= least(asked, calm));
                if enough {
                    let mut pick = roll.below(self.hits.len());
                    if pick == last_hit {
                        pick = (pick + 1) % self.hits.len();
                    }
                    last_hit = pick;
                    hit = Some(&self.hits[pick]);
                }
            }
            let put: Vec<&PlanEffect> = plan.look.iter().chain(hit).collect();
            let gone = |effect: &dm::Effect| {
                plan.clear.contains(&effect.package)
                    || put.iter().any(|put| put.package == effect.package)
            };
            let had: Vec<dm::Effect> = item
                .effects
                .iter()
                .filter_map(dm::Entry::known)
                .cloned()
                .collect();
            if put.is_empty() && !had.iter().any(gone) {
                continue;
            }
            let mut effects: Vec<dm::Effect> =
                had.into_iter().filter(|effect| !gone(effect)).collect();
            effects.extend(put.into_iter().map(|put| made_of(put, seen)));
            // The motion blur sees what the hits move only from after them.
            effects.sort_by_key(|effect| effect.package == crate::bridge::BLUR);
            out.push(Command::UpdateClip {
                item: *id,
                patch: ItemPatch {
                    effects: Some(effects),
                    ..ItemPatch::default()
                },
            });
        }
        out
    }
}

/// Whether a picture is as it was dropped in: whole, in the middle.
pub(crate) fn untouched(item: &dm::Item) -> bool {
    let at = |number: &dm::Animated<f64>, value: f64| {
        number.keys.is_empty() && (number.value - value).abs() < 1e-6
    };
    let p = &item.picture;
    at(&p.scale, 1.0) && at(&p.offset_x, 0.0) && at(&p.offset_y, 0.0) && at(&p.rotation, 0.0)
}

/// A picture's shape and the frame's, each its width over its height.
fn seen_of(document: &Model, item: &dm::Item) -> Option<(f64, f64)> {
    let dm::Content::Media(cut) = &item.content else {
        return None;
    };
    let size = document.media.get(cut.media)?.size?;
    let lane = document.lanes.get(item.lane)?;
    let frame = &document.sequences.get(lane.sequence)?.frame;
    let shape = |width: u32, height: u32| f64::from(width) / f64::from(height);
    Some((
        shape(size.width.get(), size.height.get()),
        shape(frame.width.get(), frame.height.get()),
    ))
}

/// A plan's effect as the document holds one. A card or a cube on a picture
/// that covers the frame is made to fit what of it is seen.
pub(crate) fn made_of(put: &PlanEffect, seen: Option<(f64, f64)>) -> dm::Effect {
    let mut effect = dm::Effect::new(commands::placeholder(), put.package.clone());
    for (key, value) in &put.params {
        if value.is_finite() {
            effect
                .params
                .insert(key.clone(), dm::Param::fixed(Some(*value)));
        }
    }
    let usual = match put.package.as_str() {
        "overflow.card" => 72.0,
        "overflow.cube" => 58.0,
        _ => return effect,
    };
    if let Some((clip, frame)) = seen {
        // The share of the picture's width or height left in the frame.
        let shown = (frame / clip).min(clip / frame).min(1.0);
        let part = if put.package == "overflow.card" {
            shown
        } else {
            let (wide, high) = if clip > frame {
                (frame, 1.0)
            } else {
                (clip, shown)
            };
            (wide.min(high) / clip.min(1.0)).min(1.0)
        };
        let size = put.params.get("size").copied().unwrap_or(usual);
        effect.params.insert(
            "size".to_owned(),
            dm::Param::fixed(Some((size * part).max(20.0))),
        );
    }
    effect
}

/// The transitions an earlier plan laid, which this one does over.
fn old_transitions(document: &Model, song: ItemId, plan: &BeatPlan) -> Vec<ItemId> {
    let sequence = |item: ItemId| {
        document
            .items
            .get(item)
            .and_then(|item| document.lanes.get(item.lane))
            .map(|lane| lane.sequence)
    };
    let here = sequence(song);
    document
        .items
        .iter()
        .filter(|(id, item)| {
            matches!(&item.content, dm::Content::Transition(effect)
                if plan.clear.contains(&effect.package))
                && sequence(*id) == here
        })
        .map(|(id, _)| id)
        .collect()
}

/// The beats to change on, by the plan's pace.
fn marks(
    placed: &mut Vec<Beat>,
    plan: &BeatPlan,
    clips: usize,
    drop: Option<Tick>,
) -> Result<Vec<Tick>, ApiError> {
    let pace = plan.pace.as_deref().unwrap_or("auto");
    if pace == "half" {
        *placed = halved(placed);
    }
    let bars = |beats: &[Beat]| -> Vec<Tick> {
        beats
            .iter()
            .filter(|(_, bar)| *bar)
            .map(|(at, _)| *at)
            .collect()
    };
    let mut marks: Vec<Tick> = match pace {
        "auto" => paced(placed, clips),
        "beat" | "half" => placed.iter().map(|(at, _)| *at).collect(),
        "second" => {
            let mut since = 0_usize;
            placed
                .iter()
                .filter(|(_, bar)| {
                    since = if *bar { 0 } else { since + 1 };
                    since.is_multiple_of(2)
                })
                .map(|(at, _)| *at)
                .collect()
        }
        "bar" => bars(placed),
        other => {
            return Err(ApiError::invalid(format!(
                "unknown pace {other:?}: auto, bar, second, beat or half"
            )));
        }
    };
    if let (true, Some(drop)) = (plan.build_up, drop) {
        // Half as many changes or fewer, but not so few that it drags; and
        // the last few beats run up to the drop at the full pace.
        let mut gaps: Vec<TickDur> = placed.windows(2).map(|two| two[1].0 - two[0].0).collect();
        gaps.sort();
        let gap = gaps.get(gaps.len() / 2).map_or(0.5, |gap| seconds(*gap));
        let step = [2_usize, 4, 8]
            .into_iter()
            .find(|step| gap * *step as f64 >= 0.6)
            .unwrap_or(8);
        let before: Vec<Tick> = placed
            .iter()
            .map(|(at, _)| *at)
            .filter(|at| *at < drop)
            .collect();
        let calm: Vec<Tick> = before
            .iter()
            .rev()
            .enumerate()
            .filter(|(back, _)| *back < 3 || (back + 1).is_multiple_of(step))
            .map(|(_, at)| *at)
            .collect();
        marks.retain(|at| *at >= drop || calm.contains(at));
    }
    if let Some(drop) = drop
        && let Err(place) = marks.binary_search(&drop)
    {
        marks.insert(place, drop);
    }
    Ok(marks)
}

/// The places the marks cut the time into, none longer than the longest
/// clip.
fn slots(
    heard: &[(Tick, BeatInfo)],
    placed: &[Beat],
    marks: &[Tick],
    (from, to): (Tick, Tick),
    clips: &[(ItemId, TickLen)],
    rate: Rate,
) -> Vec<Slot> {
    let on_frame = |at: Tick| rate.snap(at, Snap::Nearest).unwrap_or(at);
    let mut cuts: Vec<Tick> = marks
        .iter()
        .map(|at| on_frame(*at))
        .filter(|at| *at > from && *at < to)
        .collect();
    cuts.dedup();
    let mut gaps: Vec<TickDur> = cuts.windows(2).map(|two| two[1] - two[0]).collect();
    gaps.sort();
    // A flash before the first change or after the last is a mistake to
    // look at.
    let least = gaps
        .get(gaps.len() / 2)
        .map_or(TickDur::ZERO, |gap| TickDur::new(gap.get() / 2));
    if cuts.len() > 1 && cuts[0] - from < least {
        cuts.remove(0);
    }
    while cuts.len() > 1 && cuts.last().is_some_and(|at| to - *at < least) {
        cuts.pop();
    }
    cuts.push(to);
    let longest = clips
        .iter()
        .map(|(_, len)| len.dur())
        .max()
        .unwrap_or(TickDur::ZERO);
    let mut out = Vec::new();
    let mut at = from;
    for cut in cuts {
        while cut > at {
            let mut end = cut;
            if cut - at > longest {
                // To the last beat the longest clip reaches, or as far as
                // it goes.
                end = placed
                    .iter()
                    .map(|(beat, _)| on_frame(*beat))
                    .filter(|beat| *beat > at && *beat - at <= longest)
                    .max()
                    .unwrap_or(at + longest);
            }
            let Some(len) = (end - at).to_len() else {
                break;
            };
            let power = heard
                .iter()
                .min_by_key(|(beat, _)| (*beat - at).get().abs())
                .filter(|(beat, _)| seconds(*beat - at).abs() < 0.05)
                .map_or(0.0, |(_, beat)| power(beat));
            out.push(Slot {
                start: at,
                len,
                power,
            });
            at = end;
        }
    }
    out
}

/// Picks a moment for every slot: where most happens, the hardest beats
/// choosing first, every clip seen, none beside itself, and no moment
/// twice while there are others. Another `shuffle`, another choice among
/// the good ones.
pub(crate) fn deal(
    document: &Model,
    slots: &[Slot],
    clips: &[(ItemId, TickLen)],
    known: &BTreeMap<String, Action>,
    plan: &BeatPlan,
) -> Vec<Piece> {
    /// Moments are tried this far apart, or further in a long clip.
    const STRIDE: f64 = 0.1;
    const MOST: f64 = 240.0;
    let total: f64 = clips.iter().map(|(_, len)| seconds(len.dur())).sum();
    let mut roll = Roll::new(plan.shuffle);
    let noise = if plan.shuffle > 0 { 0.3 } else { 0.0 };
    // The slow part of the velocity is what is looked at.
    let peak = if plan.velocity <= 0.0 {
        0.2
    } else {
        plan.curve
            .iter()
            .filter(|point| point.at.is_finite() && point.speed.is_finite())
            .min_by(|a, b| a.speed.total_cmp(&b.speed))
            .map_or(0.5, |point| point.at.clamp(0.0, 1.0))
    };
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by(|a, b| slots[*b].power.total_cmp(&slots[*a].power).then(a.cmp(b)));
    let mut chosen: Vec<Option<(usize, TickDur)>> = vec![None; slots.len()];
    let mut taken: Vec<Vec<(f64, f64)>> = vec![Vec::new(); clips.len()];
    for at in order {
        let slot = slots[at];
        let len = seconds(slot.len.dur());
        let beside = [at.checked_sub(1), Some(at + 1)]
            .into_iter()
            .flatten()
            .filter_map(|other| chosen.get(other).copied().flatten())
            .map(|(clip, _)| clip)
            .collect::<Vec<_>>();
        let mut best: Option<(f64, usize, TickDur)> = None;
        for (index, (id, long)) in clips.iter().enumerate() {
            let spare = long.dur() - slot.len.dur();
            if spare < TickDur::ZERO {
                continue;
            }
            let Some(item) = document.items.get(*id) else {
                continue;
            };
            let share = seconds(long.dur()) / total.max(1e-6) * slots.len() as f64;
            let uses = taken[index].len() as f64;
            let mut base = if taken[index].is_empty() {
                0.35
            } else {
                -0.4 * uses / share.max(1.0)
            };
            if clips.len() > 1 && beside.contains(&index) {
                base -= 0.9;
            }
            let action = file_of(document, item).and_then(|file| known.get(file));
            let room = seconds(spare);
            let steps = (room / STRIDE).ceil().clamp(1.0, MOST) as usize;
            for step in 0..=steps {
                let begin = TickDur::new(spare.get() * step as i64 / steps as i64);
                let start = seconds(begin);
                let crowd: f64 = taken[index]
                    .iter()
                    .map(|(a, b)| ((start + len).min(*b) - start.max(*a)).max(0.0) / len.max(1e-6))
                    .fold(0.0, f64::max);
                let worth = action
                    .and_then(|action| {
                        let (a, b) = source_of(item, begin, slot.len)?;
                        let back = b < a;
                        let peak = if back { 1.0 - peak } else { peak };
                        Some(f64::from(action.worth(a.min(b), (b - a).abs(), peak)))
                    })
                    .unwrap_or(0.4);
                let score = base + worth - crowd - if crowd > 0.0 { 0.15 } else { 0.0 }
                    + noise * roll.share();
                if best.is_none_or(|(held, _, _)| score > held + 1e-9) {
                    best = Some((score, index, begin));
                }
            }
        }
        if let Some((_, index, begin)) = best {
            let start = seconds(begin);
            taken[index].push((start, start + len));
            chosen[at] = Some((index, begin));
        }
    }
    slots
        .iter()
        .zip(chosen)
        .filter_map(|(slot, chosen)| {
            let (index, from) = chosen?;
            Some(Piece {
                item: clips[index].0,
                from,
                start: slot.start,
                len: slot.len,
            })
        })
        .collect()
}

/// Seconds of the file shown at `from` into an item's window and `len`
/// after it.
pub(crate) fn source_of(item: &dm::Item, from: TickDur, len: TickLen) -> Option<(f64, f64)> {
    let dm::Content::Media(cut) = &item.content else {
        return None;
    };
    let at = item.offset + from;
    Some((
        cut.time.source_of(at)?.display_seconds(),
        cut.time.source_of(at + len)?.display_seconds(),
    ))
}

pub(crate) fn file_of<'a>(document: &'a Model, item: &dm::Item) -> Option<&'a str> {
    let dm::Content::Media(cut) = &item.content else {
        return None;
    };
    document
        .media
        .get(cut.media)
        .map(|media| media.path.as_str())
}

/// The files of the videos an edit under `song` would cut, each once.
pub(crate) fn videos(document: &Model, song: ItemId) -> Vec<String> {
    let mut out: Vec<String> = pictures(document, song)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, _)| document.items.get(id))
        .filter(|item| is_video(document, item))
        .filter_map(|item| file_of(document, item).map(str::to_owned))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The curve a piece runs on: `drawn`, or fast at both cuts and slow
/// between, `strength` of it, at the pace the piece already has, so it is
/// as long as it was and shows the same stretch of its clip.
pub(crate) fn curve_for(
    item: &dm::Item,
    drawn: &[CurvePoint],
    strength: f64,
) -> Option<Vec<dm::SpeedPoint>> {
    let (a, b) = source_of(item, TickDur::ZERO, item.len)?;
    let pace = (b - a).abs() / seconds(item.len.dur()).max(1e-6);
    let points = points_of(drawn);
    if points.is_empty() {
        let swing = 0.85 * strength;
        let shape: Vec<dm::SpeedPoint> =
            [(0.0, 1.0 + swing), (0.5, 1.0 - swing), (1.0, 1.0 + swing)]
                .into_iter()
                .map(|(at, speed)| dm::SpeedPoint {
                    at,
                    speed,
                    slope: Some(0.0),
                })
                .collect();
        return fit_curve(&shape, pace);
    }
    let whole = fit_curve(&points, 1.0)?;
    let part: Vec<dm::SpeedPoint> = whole
        .into_iter()
        .map(|p| dm::SpeedPoint {
            at: p.at,
            speed: 1.0 + (p.speed - 1.0) * strength,
            slope: p.slope.map(|slope| slope * strength),
        })
        .collect();
    fit_curve(&part, pace)
}

pub(crate) fn points_of(drawn: &[CurvePoint]) -> Vec<dm::SpeedPoint> {
    drawn
        .iter()
        .filter(|p| p.at.is_finite() && p.speed.is_finite())
        .map(|p| dm::SpeedPoint {
            at: p.at,
            speed: p.speed,
            slope: p.slope,
        })
        .collect()
}

/// Numbers that look like chance and are the same for the same seed.
pub(crate) struct Roll(u64);

impl Roll {
    pub(crate) fn new(seed: u32) -> Roll {
        Roll(u64::from(seed).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 >> 16
    }

    pub(crate) fn below(&mut self, count: usize) -> usize {
        self.next() as usize % count.max(1)
    }

    /// From 0 up to 1.
    pub(crate) fn share(&mut self) -> f64 {
        (self.next() % 4096) as f64 / 4096.0
    }
}

pub(crate) fn is_picture(document: &Model, item: &dm::Item) -> bool {
    match &item.content {
        dm::Content::Media(cut) => {
            !matches!(cut.take, dm::Take::Sound)
                && document.media.get(cut.media).is_some_and(|media| {
                    matches!(media.kind, dm::MediaKind::Video | dm::MediaKind::Image)
                })
        }
        _ => false,
    }
}

fn halved(beats: &[Beat]) -> Vec<Beat> {
    let mut out = Vec::with_capacity(beats.len() * 2);
    for (index, beat) in beats.iter().enumerate() {
        out.push(*beat);
        if let Some(next) = beats.get(index + 1) {
            out.push((beat.0 + TickDur::new((next.0 - beat.0).get() / 2), false));
        }
    }
    out
}

pub(crate) fn is_video(document: &Model, item: &dm::Item) -> bool {
    match &item.content {
        dm::Content::Media(cut) => document
            .media
            .get(cut.media)
            .is_some_and(|media| media.kind == dm::MediaKind::Video),
        _ => false,
    }
}

pub(crate) fn rate_of(document: &Model, song: ItemId) -> Rate {
    document
        .items
        .get(song)
        .and_then(|item| document.lanes.get(item.lane))
        .and_then(|lane| document.sequences.get(lane.sequence))
        .map_or(Rate::FPS_30, |sequence| sequence.frame.rate)
}

/// The pictures to edit: those of the lane with the most footage, in the
/// song's own sequence, in order.
pub(crate) fn pictures(document: &Model, song: ItemId) -> Result<Vec<(ItemId, TickLen)>, ApiError> {
    let song_lane = document.items.get(song).map(|item| item.lane);
    let sequence = song_lane
        .and_then(|lane| document.lanes.get(lane))
        .map(|lane| lane.sequence);
    let mut lanes: BTreeMap<LaneId, Vec<(ItemId, Tick, TickLen)>> = BTreeMap::new();
    for (id, item) in document.items.iter() {
        let picture = is_picture(document, item);
        let here = document.lanes.get(item.lane).map(|lane| lane.sequence) == sequence;
        if picture && here && id != song {
            lanes
                .entry(item.lane)
                .or_default()
                .push((id, item.start, item.len));
        }
    }
    let mut most = lanes
        .into_values()
        .max_by_key(|clips| {
            let whole: i64 = clips.iter().map(|(_, _, len)| len.get()).sum();
            (whole, clips.len())
        })
        .ok_or_else(|| ApiError::invalid("there are no videos or pictures to edit"))?;
    most.sort_by_key(|(_, start, _)| *start);
    Ok(most.into_iter().map(|(id, _, len)| (id, len)).collect())
}

/// Deals the moments out afresh over the same places in time, the same way
/// for the same `seed`. A moment goes only where its clip is long enough,
/// and a clip next to itself is avoided where there is another.
fn shuffle(pieces: &mut [Piece], clips: &[(ItemId, TickLen)], end: Tick, seed: u32) {
    let long: BTreeMap<ItemId, TickDur> = clips.iter().map(|(id, len)| (*id, len.dur())).collect();
    let mut dice = Roll::new(seed);
    let mut roll = |below: usize| dice.below(below);
    let count = pieces.iter().filter(|piece| piece.start < end).count();
    let mut deck: Vec<(ItemId, TickDur)> = pieces
        .iter()
        .take(count)
        .map(|piece| (piece.item, piece.from))
        .collect();
    let mut last = None;
    for piece in pieces.iter_mut().take(count) {
        let fits = |(item, _): &(ItemId, TickDur)| {
            long.get(item).is_some_and(|len| *len >= piece.len.dur())
        };
        let fresh: Vec<usize> = (0..deck.len())
            .filter(|at| fits(&deck[*at]) && Some(deck[*at].0) != last)
            .collect();
        let any: Vec<usize> = (0..deck.len()).filter(|at| fits(&deck[*at])).collect();
        let from = if fresh.is_empty() { &any } else { &fresh };
        // Nothing left is long enough: the place keeps what it had.
        if let Some(at) = from.get(roll(from.len())).copied() {
            let (item, begin) = deck.swap_remove(at);
            let most = long.get(&item).copied().unwrap_or(TickDur::ZERO) - piece.len.dur();
            piece.item = item;
            piece.from = begin.min(most);
        }
        last = Some(piece.item);
    }
}
