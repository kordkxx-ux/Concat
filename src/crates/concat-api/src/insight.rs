// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `project.look` and `project.check`: an edit read, and an edit judged.
//!
//! Both only read. The looks are what an agent asks one at a time instead
//! of being handed the whole document; the check is arithmetic over the
//! timeline and over what listening and watching found before, so it needs
//! no model, costs nothing and says the same thing twice. A suggestion's
//! `fix` is an ordinary edit, made only when somebody sends it.

use std::collections::BTreeMap;
use std::path::Path;

use concat_doc::model::{self as dm, ItemId, LaneId, Model};
use concat_doc::{Document, Rate, TickDur};
use concat_effects::Catalogue;
use concat_footage::action::{Action, STEP};
use concat_footage::hits::Hit;
use concat_host::AppDirs;
use serde_json::{Value, json};

use crate::beats::{Song, known_song, source_of};
use crate::message::{Event, LookTool, Started, Suggestion};
use crate::react::known_hits;
use crate::summary::{self, round};
use crate::{Api, ApiError, view_of};

/// Effects that throw the whole picture about.
pub(crate) const LOUD: [&str; 13] = [
    "overflow.mixtape-shake",
    "overflow.pro-shake",
    "overflow.edit-shake",
    "overflow.shake-in",
    "overflow.spin-in",
    "overflow.cut-hit",
    "overflow.colour-hit",
    "overflow.block-glitch",
    "overflow.negative-flash",
    "overflow.quake",
    "overflow.rage",
    "overflow.whip-shake",
    "overflow.frame-repeat",
];
/// How many of one kind are listed: past that it is how the edit is made.
const MOST: usize = 8;

fn seconds(len: TickDur) -> f64 {
    len.display_seconds()
}

fn fps_of(rate: Rate) -> f64 {
    f64::from(rate.num()) / f64::from(rate.den())
}

fn length(item: &dm::Item) -> f64 {
    seconds(item.len.dur())
}

fn start(item: &dm::Item) -> f64 {
    item.start.display_seconds()
}

fn media_of<'a>(document: &'a Model, item: &dm::Item) -> Option<&'a dm::Media> {
    let dm::Content::Media(cut) = &item.content else {
        return None;
    };
    document.media.get(cut.media).map(|media| &**media)
}

/// A picture of a file: not its sound alone.
fn is_picture(document: &Model, item: &dm::Item) -> bool {
    matches!(&item.content, dm::Content::Media(cut) if !matches!(cut.take, dm::Take::Sound))
        && media_of(document, item)
            .is_some_and(|m| matches!(m.kind, dm::MediaKind::Video | dm::MediaKind::Image))
}

fn is_sound(document: &Model, item: &dm::Item) -> bool {
    matches!(&item.content, dm::Content::Media(cut) if matches!(cut.take, dm::Take::Sound))
        || media_of(document, item).is_some_and(|m| m.kind == dm::MediaKind::Audio)
}

/// The seconds of its file a clip shows, first to last.
fn shown(item: &dm::Item) -> Option<(f64, f64)> {
    source_of(item, TickDur::ZERO, item.len)
}

/// Seconds of the file on screen `local` seconds into the clip.
fn source_at(item: &dm::Item, local: f64) -> Option<f64> {
    let dm::Content::Media(cut) = &item.content else {
        return None;
    };
    let into = crate::beats::tick(local) - crate::beats::tick(0.0);
    Some(cut.time.source_of(item.offset + into)?.display_seconds())
}

/// The clip a file's moment falls in: where on the timeline it is seen.
fn seen_at(item: &dm::Item, source: f64) -> Option<f64> {
    let whole = length(item);
    let steps = (whole / 0.02).ceil().max(1.0) as usize;
    let mut last = source_at(item, 0.0)?;
    for step in 1..=steps {
        let local = whole * step as f64 / steps as f64;
        // The window's own end is past what the clip shows.
        let now = source_at(item, local.min(whole - 1e-4).max(0.0))?;
        let (low, high) = (last.min(now), last.max(now));
        if source >= low && source < high {
            let share = (source - last) / (now - last);
            return Some(start(item) + whole * (step as f64 - 1.0 + share) / steps as f64);
        }
        last = now;
    }
    None
}

/// The clip's effects, the package's defaults filled in.
fn stack(item: &dm::Item) -> Vec<Value> {
    let catalogue = Catalogue::builtin();
    let known = |entry: &dm::Entry<dm::Effect>| match entry {
        dm::Entry::Known(effect) => {
            let package = catalogue.get(&effect.package);
            let mut values: BTreeMap<String, f64> = package
                .map(|package| package.resolve(&BTreeMap::new()))
                .unwrap_or_default();
            let mut keyed = Vec::new();
            for (knob, param) in &effect.params {
                if let Some(value) = param.value {
                    values.insert(knob.clone(), value);
                }
                if !param.keys.is_empty() {
                    keyed.push(json!({ "knob": knob, "keys": param.keys.len() }));
                }
            }
            let mut out = json!({
                "id": effect.package,
                "enabled": effect.enabled,
                "params": values,
            });
            if let Some(package) = package {
                out["name"] = json!(package.manifest.effect.name);
                out["does"] = json!(package.manifest.effect.description);
            }
            if !keyed.is_empty() {
                out["keyed"] = Value::Array(keyed);
            }
            Some(out)
        }
        dm::Entry::Unread(_) => None,
    };
    item.effects.iter().filter_map(known).collect()
}

/// A clip's keys by property, each in the timeline's seconds.
fn keyframes(item: &dm::Item) -> Value {
    let picture = &item.picture;
    let mut out = serde_json::Map::new();
    for (name, track) in [
        ("offsetX", &picture.offset_x),
        ("offsetY", &picture.offset_y),
        ("scale", &picture.scale),
        ("rotation", &picture.rotation),
        ("stretchX", &picture.stretch_x),
        ("stretchY", &picture.stretch_y),
        ("opacity", &picture.opacity),
        ("volume", &item.sound.volume),
    ] {
        if track.keys.is_empty() {
            continue;
        }
        let keys: Vec<Value> = track
            .keys
            .iter()
            .map(|key| {
                let at = start(item) + (key.at - item.offset).display_seconds();
                json!({ "time": round(at, 3), "value": round(key.value, 4) })
            })
            .collect();
        out.insert(name.to_owned(), Value::Array(keys));
    }
    Value::Object(out)
}

/// What somebody asked to look at does not say which clip or lane.
fn which(id: Option<&str>) -> Result<&str, ApiError> {
    id.ok_or_else(|| ApiError::invalid("say which one: `id` is missing"))
}

impl Api {
    /// [`crate::Request::ProjectLook`].
    pub(crate) fn look(
        &mut self,
        path: &str,
        tool: LookTool,
        id: Option<&str>,
    ) -> Result<Value, ApiError> {
        let dirs = self.dirs.clone();
        let session = self.session(path)?;
        let document = session.document();
        let item = |id: Option<&str>| -> Result<(ItemId, &dm::Item), ApiError> {
            let name = which(id)?;
            let no = || ApiError::invalid(format!("no clip {name} on the timeline"));
            let id: ItemId = name.parse().map_err(|_| no())?;
            Ok((id, document.items.get(id).ok_or_else(no)?))
        };
        let project = || crate::document_json(&document);
        Ok(match tool {
            LookTool::GetProjectTimeline => {
                let view = serde_json::to_value(view_of(session, None))
                    .map_err(|error| ApiError::invalid(error.to_string()))?;
                let mut whole = summary::view(&view);
                // Where the files are is nobody's business but the phone's.
                for media in whole["media"].as_array_mut().into_iter().flatten() {
                    if let Some(media) = media.as_object_mut() {
                        media.remove("path");
                    }
                }
                whole
            }
            LookTool::GetTrackDetails => {
                let name = which(id)?;
                let no = || ApiError::invalid(format!("no track {name} on the timeline"));
                let id: LaneId = name.parse().map_err(|_| no())?;
                let lane = document.lanes.get(id).ok_or_else(no)?;
                let project = project();
                json!({
                    "id": name,
                    "visible": lane.visible,
                    "muted": lane.muted,
                    "captions": lane.captions.is_some(),
                    "clips": document
                        .items
                        .index()
                        .on_lane(id)
                        .filter_map(|(id, _, _)| {
                            Some(summary::clip_of(&document, &project, id, document.items.get(id)?))
                        })
                        .collect::<Vec<_>>(),
                })
            }
            LookTool::GetClipProperties => {
                let (id, item) = item(id)?;
                let mut out = summary::clip_of(&document, &project(), id, item);
                if let Some((from, to)) = shown(item) {
                    out["sourceEnd"] = json!(round(to, 4));
                    out["sourceStart"] = json!(round(from, 4));
                }
                if let dm::Content::Media(cut) = &item.content
                    && let dm::TimeMap::Keyed { .. } = &cut.time
                {
                    out["speeds"] = speeds(item).into();
                }
                if let Some(media) = media_of(&document, item) {
                    out["footage"] = json!({
                        "name": media.name,
                        "seconds": media.length.map(|len| round(seconds(len.dur()), 3)),
                        "width": media.size.map(|size| size.width),
                        "height": media.size.map(|size| size.height),
                        "fps": media.rate.map(|rate| round(fps_of(rate), 3)),
                    });
                }
                let picture = &item.picture;
                if (picture.anchor_x, picture.anchor_y) != (0.0, 0.0) {
                    out["anchor"] = json!([picture.anchor_x, picture.anchor_y]);
                }
                out["masks"] = json!(item.masks.len());
                out["stabilized"] = json!(picture.stabilize.is_some());
                out["cropped"] = json!(picture.crop.is_some());
                out
            }
            LookTool::GetClipKeyframes => keyframes(item(id)?.1),
            LookTool::GetEffectStack => Value::Array(stack(item(id)?.1)),
            LookTool::GetAudioBeatMap => {
                let (_, item) = item(id)?;
                match known_song(&dirs, &document, item) {
                    None => json!({ "known": false, "why": "nobody has listened to it yet" }),
                    Some(song) => {
                        let beats: Vec<Value> = song
                            .beats
                            .iter()
                            .filter_map(|beat| {
                                Some(json!({
                                    "time": round(seen_at(item, beat.time)?, 3),
                                    "bar": beat.bar,
                                    "force": round(beat.force, 2),
                                }))
                            })
                            .collect();
                        let mut map = json!({
                            "known": true,
                            "tempo": song.tempo,
                            "drop": song.drop.and_then(|at| seen_at(item, at)).map(|at| round(at, 3)),
                            "beats": beats,
                        });
                        if let Some(hits) = known_hits(&dirs, &document, item) {
                            let on = |hits: &[Hit]| -> Vec<Value> {
                                hits.iter()
                                    .filter_map(|hit| {
                                        Some(json!({
                                            "time": round(seen_at(item, hit.time)?, 3),
                                            "force": round(f64::from(hit.force), 2),
                                        }))
                                    })
                                    .collect()
                            };
                            map["kicks"] = json!(on(&hits.kicks));
                            map["snares"] = json!(on(&hits.snares));
                        }
                        map
                    }
                }
            }
            LookTool::GetSceneAnalysis | LookTool::GetMotionAnalysis => {
                let (_, item) = item(id)?;
                let action = media_of(&document, item)
                    .and_then(|media| Action::known(&dirs, Path::new(&media.path)));
                match action {
                    None => json!({ "known": false, "why": "nobody has watched it yet" }),
                    Some(action) if tool == LookTool::GetSceneAnalysis => json!({
                        "known": true,
                        "cuts": action
                            .cuts
                            .iter()
                            .filter_map(|cut| seen_at(item, *cut))
                            .map(|at| round(at, 3))
                            .collect::<Vec<_>>(),
                    }),
                    Some(action) => {
                        let moves = motion_of(item, &action);
                        let peak = moves
                            .iter()
                            .copied()
                            .max_by(|a, b| a.1.total_cmp(&b.1))
                            .map(|(at, _)| round(at, 2));
                        json!({
                            "known": true,
                            "average": round(average(&moves), 3),
                            "peak": peak,
                            "moves": moves
                                .iter()
                                .map(|(at, level)| json!([round(*at, 2), round(*level, 2)]))
                                .collect::<Vec<_>>(),
                        })
                    }
                }
            }
        })
    }

    /// [`crate::Request::ClipsScenes`].
    pub(crate) fn find_scenes(&mut self, path: &str, clip_id: &str) -> Result<Started, ApiError> {
        let (shots, project) = {
            let session = self.session(path)?;
            (
                Shots::of(&session.document(), clip_id)?,
                session.path().to_owned(),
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
        let events = std::sync::Arc::clone(&self.events);
        self.background(started, "looking for changes of shot", move || {
            let never = std::sync::atomic::AtomicBool::new(false);
            let mut last = -1.0_f32;
            let mut said = |fraction: f32| {
                if fraction - last >= 0.02 {
                    last = fraction;
                    events(Event::ScenesProgress {
                        job: job.clone(),
                        path: project.clone(),
                        fraction,
                    });
                }
            };
            match shots.run(&dirs, &never, &mut said) {
                Ok(cuts) => Event::ScenesDone {
                    cuts,
                    job,
                    path: project,
                    clip_id,
                },
                Err(halt) => Event::ScenesFailed {
                    job,
                    path: project,
                    error: crate::halt_error(halt, "The search was cancelled"),
                },
            }
        })
    }

    /// [`crate::Request::ProjectCheck`].
    pub(crate) fn check(&mut self, path: &str) -> Result<Vec<Suggestion>, ApiError> {
        let dirs = self.dirs.clone();
        let document = self.session(path)?.document();
        Ok(judged(&dirs, &document))
    }
}

/// A clip to be looked through for changes of shot. See
/// [`crate::Request::ClipsScenes`].
pub struct Shots {
    item: dm::Item,
    file: String,
}

impl Shots {
    /// A video clip's.
    pub fn of(document: &Document<Model>, clip_id: &str) -> Result<Shots, ApiError> {
        let no = || ApiError::invalid(format!("no clip {clip_id} on the timeline"));
        let id: ItemId = clip_id.parse().map_err(|_| no())?;
        let item = document.items.get(id).ok_or_else(no)?;
        let file = media_of(document, item)
            .filter(|media| media.kind == dm::MediaKind::Video)
            .map(|media| media.path.clone())
            .ok_or_else(|| ApiError::invalid("only a video has shots to find"))?;
        Ok(Shots {
            item: dm::Item::clone(item),
            file,
        })
    }

    /// Looks, unless somebody has; the places on the timeline the clip can
    /// be cut at, in order.
    pub fn run(
        &self,
        dirs: &AppDirs,
        cancel: &std::sync::atomic::AtomicBool,
        said: &mut dyn FnMut(f32),
    ) -> Result<Vec<f64>, concat_core::Halt> {
        let action = Action::of(dirs, Path::new(&self.file), 2, cancel, said)?;
        Ok(shots_of(&self.item, &action, 0.15))
    }
}

/// Where a clip can be cut up by its footage's own changes of shot: on the
/// timeline, in order, each piece at least `least` seconds long.
pub(crate) fn shots_of(item: &dm::Item, action: &Action, least: f64) -> Vec<f64> {
    let mut at: Vec<f64> = action
        .cuts
        .iter()
        .filter_map(|cut| seen_at(item, *cut))
        .collect();
    at.sort_by(f64::total_cmp);
    let end = start(item) + length(item);
    let mut last = start(item);
    at.retain(|cut| {
        let keep = cut - last >= least && end - cut >= least;
        if keep {
            last = *cut;
        }
        keep
    });
    at
}

/// A clip's speed at nine places along it.
fn speeds(item: &dm::Item) -> Vec<Value> {
    let whole = length(item);
    let gap = (whole / 100.0).max(1e-3);
    (0..9)
        .filter_map(|step| {
            let local = (whole - gap) * f64::from(step) / 8.0;
            let speed = (source_at(item, local + gap)? - source_at(item, local)?).abs() / gap;
            Some(json!([round(f64::from(step) / 8.0, 3), round(speed, 2)]))
        })
        .collect()
}

/// How much moves in a clip as it is seen: a time and a level, a step apart.
fn motion_of(item: &dm::Item, action: &Action) -> Vec<(f64, f64)> {
    let whole = length(item);
    let steps = (whole / STEP).ceil().clamp(1.0, 400.0) as usize;
    (0..steps)
        .filter_map(|step| {
            let local = whole * (step as f64 + 0.5) / steps as f64;
            let place = (source_at(item, local)? / STEP) as usize;
            let level = action.moves.get(place).copied().unwrap_or(0.0);
            Some((start(item) + local, f64::from(level)))
        })
        .collect()
}

fn average(moves: &[(f64, f64)]) -> f64 {
    moves.iter().map(|(_, level)| level).sum::<f64>() / moves.len().max(1) as f64
}

// ----- The check -----

/// How far a clip could be lengthened at its end, or begun earlier, and
/// still have footage: seconds of the timeline. A still has no end of it.
pub(crate) fn spare(document: &Model, item: &dm::Item) -> (f64, f64) {
    let Some(media) = media_of(document, item) else {
        return (0.0, 0.0);
    };
    if media.kind == dm::MediaKind::Image {
        return (f64::MAX, f64::MAX);
    }
    let dm::Content::Media(cut) = &item.content else {
        return (0.0, 0.0);
    };
    // A speed curve is drawn over the clip as it is: lengthening it would
    // redraw every moment of it.
    let (dm::TimeMap::Linear { .. }, Some((from, to)), Some(len)) =
        (&cut.time, shown(item), media.length)
    else {
        return (0.0, 0.0);
    };
    let pace = ((to - from) / length(item).max(1e-6)).max(0.01);
    let end = seconds(len.dur());
    ((from / pace).max(0.0), ((end - to) / pace).max(0.0))
}

fn trim(id: ItemId, edge: &str, delta: f64) -> Value {
    json!({ "op": "trimClip", "clipId": id.to_string(), "edge": edge, "delta": round(delta, 5), "ripple": false })
}

/// The cut between two neighbours moved by `delta` seconds, when both have
/// the footage for it. What gives way goes first, so they never overlap.
fn roll(
    document: &Model,
    a: (ItemId, &dm::Item),
    b: (ItemId, &dm::Item),
    delta: f64,
) -> Option<Value> {
    let least = 0.1;
    let commands = if delta > 0.0 {
        if spare(document, a.1).1 < delta || length(b.1) - delta < least || keyed(b.1) {
            return None;
        }
        [trim(b.0, "start", delta), trim(a.0, "end", delta)]
    } else {
        if spare(document, b.1).0 < -delta || length(a.1) + delta < least || keyed(a.1) {
            return None;
        }
        [trim(a.0, "end", delta), trim(b.0, "start", delta)]
    };
    Some(json!({ "op": "batch", "commands": commands }))
}

/// Whether a clip runs on a speed curve.
fn keyed(item: &dm::Item) -> bool {
    matches!(&item.content, dm::Content::Media(cut) if !matches!(cut.time, dm::TimeMap::Linear { .. }))
}

struct Found(Vec<Suggestion>);

impl Found {
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        kind: &str,
        (time, end): (f64, f64),
        clips: &[ItemId],
        words: [&str; 3],
        confidence: f64,
        numbers: &[(&str, f64)],
        fix: Option<Value>,
    ) {
        if self.0.iter().filter(|one| one.kind == kind).count() >= MOST {
            return;
        }
        self.0.push(Suggestion {
            kind: kind.to_owned(),
            time: round(time.max(0.0), 3),
            end: round(end.max(time).max(0.0), 3),
            clip_ids: clips.iter().map(ToString::to_string).collect(),
            problem: words[0].to_owned(),
            explanation: words[1].to_owned(),
            suggestion: words[2].to_owned(),
            confidence: round(confidence.clamp(0.0, 1.0), 2),
            numbers: numbers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), round(*value, 3)))
                .collect(),
            fix,
        });
    }
}

/// What could be better in the edit; see [`crate::Request::ProjectCheck`].
pub(crate) fn judged(dirs: &concat_host::AppDirs, document: &Model) -> Vec<Suggestion> {
    let mut found = Found(Vec::new());
    let Some(sequence) = document.view.showing else {
        return found.0;
    };
    let Some(frame) = document.sequences.get(sequence).map(|one| &one.frame) else {
        return found.0;
    };
    let tick = 1.0 / fps_of(frame.rate).max(1.0);
    let lanes: Vec<LaneId> = document
        .lanes
        .index()
        .of(sequence)
        .map(|(id, _)| id)
        .collect();
    let on = |lane: LaneId| -> Vec<(ItemId, &dm::Item)> {
        document
            .items
            .index()
            .on_lane(lane)
            .filter_map(|(id, _, _)| Some((id, &**document.items.get(id)?)))
            .collect()
    };
    let seen: Vec<LaneId> = lanes
        .iter()
        .copied()
        .filter(|lane| document.lanes.get(*lane).is_some_and(|lane| lane.visible))
        .collect();
    let everything: Vec<(ItemId, &dm::Item)> = lanes.iter().flat_map(|lane| on(*lane)).collect();
    let pictures: Vec<(ItemId, &dm::Item)> = seen
        .iter()
        .flat_map(|lane| on(*lane))
        .filter(|(_, item)| is_picture(document, item))
        .collect();
    // The lane the edit is on: the one with the most picture.
    let main: Vec<(ItemId, &dm::Item)> = seen
        .iter()
        .map(|lane| {
            let mut clips = on(*lane);
            clips.retain(|(_, item)| is_picture(document, item));
            clips
        })
        .max_by(|a, b| {
            let whole =
                |clips: &[(ItemId, &dm::Item)]| clips.iter().map(|(_, i)| length(i)).sum::<f64>();
            whole(a).total_cmp(&whole(b))
        })
        .unwrap_or_default();
    let end_of = |item: &dm::Item| start(item) + length(item);
    let picture_end = pictures
        .iter()
        .map(|(_, item)| end_of(item))
        .fold(0.0, f64::max);

    // A file that is gone, before anything is made of what it shows.
    let mut gone: BTreeMap<String, Vec<ItemId>> = BTreeMap::new();
    for (id, item) in &everything {
        if let Some(media) = media_of(document, item)
            && !media.placeholder
            && !media.path.is_empty()
            && !Path::new(&media.path).exists()
        {
            gone.entry(media.path.clone()).or_default().push(*id);
        }
    }
    for clips in gone.values() {
        let at = clips
            .iter()
            .filter_map(|id| document.items.get(*id))
            .map(|item| start(item))
            .fold(f64::MAX, f64::min);
        found.add(
            "missing",
            (at, at),
            clips,
            [
                "The file of this clip is no longer where it was.",
                "It will be missing from the picture and from the export.",
                "Put the file back, or replace the clip.",
            ],
            1.0,
            &[("clips", clips.len() as f64)],
            None,
        );
    }

    // Black between pictures.
    let mut spans: Vec<(f64, f64)> = pictures
        .iter()
        .map(|(_, item)| (start(item), end_of(item)))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut reached = 0.0;
    for (from, to) in spans {
        if from - reached > tick * 0.5 {
            let gap = from - reached;
            // Drawing the clip before it out keeps everything else in time;
            // closing up would take the rest off the beat.
            let fix = main
                .iter()
                .find(|(_, item)| (end_of(item) - reached).abs() < tick * 0.5)
                .filter(|(_, item)| reached > 0.0 && !keyed(item) && spare(document, item).1 >= gap)
                .map(|(id, _)| trim(*id, "end", gap));
            found.add(
                "gap",
                (reached, from),
                &[],
                [
                    "There is no picture here.",
                    "The screen goes black between two clips.",
                    "Draw the clip before it out over the gap, or put a clip there.",
                ],
                if gap < 1.0 { 0.97 } else { 0.8 },
                &[("seconds", gap)],
                fix,
            );
        }
        reached = f64::max(reached, to);
    }

    // The song, when there is one: the longest sound.
    let song = everything
        .iter()
        .copied()
        .filter(|(_, item)| is_sound(document, item) && !item.sound.muted)
        .max_by(|a, b| length(a.1).total_cmp(&length(b.1)))
        .filter(|(_, item)| length(item) > 4.0);
    if let Some((id, item)) = song
        && picture_end > 0.0
    {
        let over = end_of(item) - picture_end;
        if over > 0.3 {
            found.add(
                "songOver",
                (picture_end, end_of(item)),
                &[id],
                [
                    "The song goes on after the last picture.",
                    "The video ends on a black screen with music.",
                    "End the song with the picture.",
                ],
                0.95,
                &[("seconds", over)],
                Some(trim(id, "end", -over)),
            );
        } else if over < -0.5 {
            found.add(
                "noSound",
                (end_of(item), picture_end),
                &[id],
                [
                    "The song ends before the picture does.",
                    "The end of the video is silent.",
                    "Draw the song out, or cut the picture where it ends.",
                ],
                0.75,
                &[("seconds", -over)],
                (spare(document, item).1 >= -over).then(|| trim(id, "end", -over)),
            );
        }
    }

    let heard: Option<(&dm::Item, Song)> =
        song.and_then(|(_, item)| Some((item, known_song(dirs, document, item)?)));
    let beats: Vec<(f64, bool, f64)> = heard
        .iter()
        .flat_map(|(item, song)| {
            song.beats
                .iter()
                .filter_map(|beat| Some((seen_at(item, beat.time)?, beat.bar, beat.force)))
        })
        .collect();
    let cuts: Vec<(usize, f64)> = main
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| (start(pair[1].1) - end_of(pair[0].1)).abs() < tick * 0.5)
        .map(|(index, pair)| (index, start(pair[1].1)))
        .collect();
    let nearest = |at: f64| {
        beats
            .iter()
            .map(|(beat, _, _)| beat - at)
            .min_by(|a, b| a.abs().total_cmp(&b.abs()))
    };
    if beats.len() > 4 {
        // Only an edit that follows the beat can miss it.
        let near = |at: f64, by: f64| nearest(at).is_some_and(|off| off.abs() <= by);
        let kept = cuts.iter().filter(|(_, at)| near(*at, tick * 1.6)).count();
        let follows = kept * 2 >= cuts.len();
        for (index, at) in &cuts {
            let Some(off) = nearest(*at) else { continue };
            if off.abs() <= tick * 1.6 || off.abs() > 0.2 || !follows {
                continue;
            }
            let (a, b) = (main[*index], main[*index + 1]);
            found.add(
                "offBeat",
                (*at, *at),
                &[a.0, b.0],
                [
                    "This cut misses the beat.",
                    "The other cuts land on the beat, so this one feels late or early.",
                    "Move the cut onto the beat.",
                ],
                0.65 + 0.3 * kept as f64 / cuts.len().max(1) as f64,
                &[("seconds", off)],
                roll(document, a, b, off),
            );
        }
    }

    // The drop, and nothing happening on it.
    if let Some(drop) = heard
        .as_ref()
        .and_then(|(item, song)| seen_at(item, song.drop?))
        && drop < picture_end - 0.3
    {
        let hits = cuts.iter().any(|(_, at)| (at - drop).abs() < 0.12)
            || everything.iter().any(|(_, item)| {
                matches!(
                    item.content,
                    dm::Content::Layer | dm::Content::Transition(_)
                ) && start(item) - 0.15 < drop
                    && end_of(item) > drop
                    && (start(item) - drop).abs() < 0.6
            });
        if !hits {
            found.add(
                "emptyDrop",
                (drop, drop),
                &[],
                [
                    "Nothing happens on the drop.",
                    "It is the strongest moment of the song, and the picture goes on as before.",
                    "Put a hit on it, or cut there.",
                ],
                0.8,
                &[],
                Some(json!({
                    "op": "addLayerClip",
                    "effectId": "overflow.pro-shake",
                    "name": "Pro Shake",
                    "start": round(drop, 4),
                    "duration": 0.6,
                })),
            );
        }
    }

    let mut watched: BTreeMap<&str, Option<Action>> = BTreeMap::new();
    let mut barred: Vec<(ItemId, f64)> = Vec::new();
    for (index, (id, item)) in main.iter().enumerate() {
        let (from, to, whole) = (start(item), end_of(item), length(item));
        let Some(media) = media_of(document, item) else {
            continue;
        };
        let joined = |a: usize| cuts.iter().any(|(cut, _)| *cut == a);

        if whole < tick * 2.5 {
            let fix = (index > 0 && joined(index - 1))
                .then(|| main[index - 1])
                .filter(|(_, before)| !keyed(before) && spare(document, before).1 >= whole)
                .map(|(before, _)| {
                    json!({ "op": "batch", "commands": [
                        { "op": "removeClips", "clipIds": [id.to_string()], "ripple": false },
                        trim(before, "end", whole),
                    ]})
                });
            found.add(
                "tooShort",
                (from, to),
                &[*id],
                [
                    "A clip of a frame or two.",
                    "It is too short to be seen and reads as a glitch, most often a leftover of a split.",
                    "Remove it and draw the clip before it over its place.",
                ],
                0.8,
                &[("frames", (whole / tick).round())],
                fix,
            );
            continue;
        }

        if media.kind == dm::MediaKind::Video {
            let action = watched
                .entry(media.path.as_str())
                .or_insert_with(|| Action::known(dirs, Path::new(&media.path)));
            if let Some(action) = action {
                for cut in action.cuts.iter().filter_map(|cut| seen_at(item, *cut)) {
                    let (after, left) = (cut - from, to - cut);
                    let (edge, fix) = if after > tick * 0.5 && after < 0.3 && whole > 0.6 {
                        let by = after + tick;
                        let fix = (index > 0 && joined(index - 1))
                            .then(|| roll(document, main[index - 1], (*id, item), by))
                            .flatten();
                        (after, fix)
                    } else if left > tick * 0.5 && left < 0.3 && whole > 0.6 {
                        let by = -(left + tick);
                        let fix = (index + 1 < main.len() && joined(index))
                            .then(|| roll(document, (*id, item), main[index + 1], by))
                            .flatten();
                        (left, fix)
                    } else {
                        continue;
                    };
                    found.add(
                        "otherShot",
                        (cut, cut),
                        &[*id],
                        [
                            "A flash of another shot at the edge of this clip.",
                            "The footage itself changes shot here, a moment from your cut.",
                            "Move the cut past it.",
                        ],
                        0.8,
                        &[("seconds", edge)],
                        fix,
                    );
                }
                let moves = motion_of(item, action);
                let strong = beats
                    .iter()
                    .filter(|(at, _, force)| *at >= from - tick && *at < to && *force > 0.75)
                    .count();
                let level = average(&moves);
                if strong > 0 && level < 0.12 && whole < 6.0 {
                    found.add(
                        "quiet",
                        (from, to),
                        &[*id],
                        [
                            "Little moves here while the song hits hard.",
                            "A still moment under a strong beat loses the energy.",
                            "Pick a busier moment of this clip, or add a shake or a zoom.",
                        ],
                        0.55,
                        &[("motion", level), ("beats", strong as f64)],
                        None,
                    );
                }
            }
            if let (Some(rate), Some((a, b))) = (media.rate, shown(item)) {
                let pace = (b - a).abs() / whole.max(1e-6);
                let fps = fps_of(rate) * pace;
                let smooth = Path::new(&media.path)
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("smooth-"));
                if pace < 0.6 && fps < 16.0 && whole > 0.4 && !smooth {
                    found.add(
                        "choppy",
                        (from, to),
                        &[*id],
                        [
                            "This slow motion is choppy.",
                            "The footage has too few frames for the speed it plays at.",
                            "Turn on Smooth slow motion for it.",
                        ],
                        0.85,
                        &[("fps", fps), ("speed", pace)],
                        None,
                    );
                }
            }
        }

        if let Some(size) = media.size {
            let (w, h) = (f64::from(size.width.get()), f64::from(size.height.get()));
            let (fw, fh) = (f64::from(frame.width.get()), f64::from(frame.height.get()));
            let fit = (fw / w).min(fh / h);
            let cover = (fw / w).max(fh / h) / fit;
            let scale = item.picture.scale.value;
            let plain = item.picture.scale.keys.is_empty()
                && item.picture.crop.is_none()
                && item.picture.cutout.is_none()
                && item.picture.rotation.value == 0.0;
            let grown = fit * scale;
            if grown > 2.0 {
                found.add(
                    "enlarged",
                    (from, to),
                    &[*id],
                    [
                        "This clip is enlarged a lot.",
                        "Its file is smaller than the frame, so it will look soft.",
                        "Use a bigger copy of it, or make it smaller in the frame.",
                    ],
                    0.7,
                    &[("times", grown)],
                    None,
                );
            }
            if plain
                && (scale - 1.0).abs() < 1e-3
                && cover > 1.03
                && item.picture.background.is_none()
            {
                barred.push((*id, cover));
            }
        }

        let ids: Vec<&str> = item
            .effects
            .iter()
            .filter_map(|entry| match entry {
                dm::Entry::Known(effect) if effect.enabled => Some(effect.package.as_str()),
                _ => None,
            })
            .collect();
        let twice = ids
            .iter()
            .enumerate()
            .filter(|(place, one)| ids[..*place].contains(one))
            .count();
        if twice > 0 {
            found.add(
                "repeated",
                (from, to),
                &[*id],
                [
                    "The same effect is on this clip twice.",
                    "It does its work over its own result, and takes twice as long.",
                    "Switch one of them off.",
                ],
                0.6,
                &[("times", twice as f64 + 1.0)],
                None,
            );
        } else if ids.len() > 6 {
            found.add(
                "crowded",
                (from, to),
                &[*id],
                [
                    "There are a lot of effects on this clip.",
                    "They hide each other, and the preview slows down.",
                    "Switch off those you cannot tell are there.",
                ],
                0.5,
                &[("effects", ids.len() as f64)],
                None,
            );
        }
    }
    // The same cut over and over, and a hit on everything: both are how an
    // edit goes flat.
    let mut cuts: Vec<(ItemId, &dm::Item, &str)> = document
        .items
        .iter()
        .filter(|(_, item)| {
            document.lanes.get(item.lane).map(|lane| lane.sequence) == Some(sequence)
        })
        .filter_map(|(id, item)| match &item.content {
            dm::Content::Transition(effect) => Some((id, &**item, effect.package.as_str())),
            _ => None,
        })
        .collect();
    cuts.sort_by_key(|(_, item, _)| item.start);
    for run in cuts
        .chunk_by(|a, b| a.2 == b.2)
        .filter(|run| run.len() >= 3)
    {
        let ids: Vec<ItemId> = run.iter().map(|(id, _, _)| *id).collect();
        let last = run[run.len() - 1].1;
        found.add(
            "sameCut",
            (start(run[0].1), start(last) + length(last)),
            &ids,
            [
                "The same transition comes several times in a row.",
                "The eye gets used to it, and it stops hitting.",
                "Put another one in place of every second.",
            ],
            0.6,
            &[("times", run.len() as f64)],
            None,
        );
    }
    let loud = |item: &dm::Item| {
        item.effects
            .iter()
            .filter_map(dm::Entry::known)
            .any(|effect| {
                LOUD.contains(&effect.package.as_str())
                    && effect.enabled
                    && effect
                        .params
                        .get("amount")
                        .and_then(|amount| amount.value)
                        .is_none_or(|amount| amount >= 75.0)
            })
    };
    let hard: Vec<ItemId> = main
        .iter()
        .filter(|(_, item)| loud(item))
        .map(|(id, _)| *id)
        .collect();
    if main.len() >= 10 && hard.len() * 10 >= main.len() * 9 {
        let from = main.first().map_or(0.0, |(_, item)| start(item));
        found.add(
            "allLoud",
            (from, from),
            &hard,
            [
                "Almost every shot has a hit at full strength.",
                "With nothing quiet between them, the drop does not stand out.",
                "Keep the hardest for the drop and the strong beats, and turn the rest down.",
            ],
            0.55,
            &[("clips", hard.len() as f64)],
            None,
        );
    }
    let blank = document
        .sequences
        .get(sequence)
        .is_some_and(|one| matches!(one.background, dm::Background::None));
    if let Some((first, _)) = barred.first()
        && blank
    {
        let at = document.items.get(*first).map_or(0.0, |item| start(item));
        let clips: Vec<ItemId> = barred.iter().map(|(id, _)| *id).collect();
        let commands: Vec<Value> = barred
            .iter()
            .map(|(id, cover)| {
                json!({ "op": "setClipTransform", "clipId": id.to_string(), "scale": round(*cover, 4) })
            })
            .collect();
        found.add(
            "bars",
            (at, at),
            &clips,
            [
                "There are black bars around the picture.",
                "The clip has another shape than the frame.",
                "Enlarge it until it fills the frame.",
            ],
            if barred.len() == main.len() {
                0.85
            } else {
                0.7
            },
            &[("clips", barred.len() as f64)],
            Some(json!({ "op": "batch", "commands": commands })),
        );
    }

    // Words gone before they are read.
    for lane in &seen {
        if document
            .lanes
            .get(*lane)
            .is_some_and(|lane| lane.captions.is_some())
        {
            continue;
        }
        let clips = on(*lane);
        for (index, (id, item)) in clips.iter().enumerate() {
            let dm::Content::Title(title) = &item.content else {
                continue;
            };
            if item.heard.is_some() {
                continue;
            }
            let letters = title.content.chars().filter(|c| !c.is_whitespace()).count() as f64;
            let needs = (letters / 22.0).max(0.4);
            let lasts = length(item);
            if letters < 6.0 || lasts >= needs * 0.75 {
                continue;
            }
            let room = clips
                .get(index + 1)
                .map_or(f64::MAX, |(_, next)| start(next) - end_of(item));
            let more = needs - lasts;
            found.add(
                "readFast",
                (start(item), end_of(item)),
                &[*id],
                [
                    "This text is gone before it can be read.",
                    "There are too many words for the time it is up.",
                    "Keep it up longer, or say it shorter.",
                ],
                0.65,
                &[("seconds", lasts), ("needs", needs)],
                (room >= more).then(|| trim(*id, "end", more)),
            );
        }
    }

    found.0.sort_by(|a, b| a.time.total_cmp(&b.time));
    found.0
}
