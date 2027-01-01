// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `clips.heads` and the head bump: whose head is where in a clip, and the
//! `overflow.head-bump` effect set on it - the ring on the head, the neck
//! under it, its rides on a moving picture and its beats from the song.
//!
//! What is found is kept beside the file ([`People`]), so a changed knob
//! never looks through a video again. Faces are found surely, drawn and
//! covered heads only by their outline, which is why a place given by hand
//! always wins over a place found.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use concat_doc::commands::placeholder;
use concat_doc::model::{self as dm, ItemId, Model};
use concat_doc::{Tick, TickDur};
use concat_footage::people::{Area, People, Seen};
use serde::{Deserialize, Serialize};

use crate::beats::{known_song, source_of, tick};
use crate::message::{BumpAsk, Event, HeadAt, HeadFound, HeadPlace, Started};
use crate::{Api, ApiError};

/// The effect.
pub(crate) const BUMP: &str = "overflow.head-bump";
/// How far under the chin the neck bends, in heights of the head.
const NECK: f64 = 0.1;
/// Heads found this many at most: past that it is a crowd.
const MOST: usize = 4;
/// Of two heads, the smaller is a part of the picture too from this much of
/// the larger on; under it, it is somebody behind.
const PAIR: f64 = 0.6;
/// See [`footage`].
const WHOLE: f64 = 150.0;
/// A tempo past this is felt at half of it.
const FAST: f64 = 145.0;

/// A named set of the effect's knobs.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BumpPreset {
    /// Both ways, a little, slowly.
    SoftHeadBob,
    /// Down hard on every beat and slowly up.
    HardHeadBump,
    /// Left on one beat, right on the next: the mixtape's own.
    SideToSide,
    /// A nod the harder the song hits.
    BassImpact,
    /// Side to side, far, with a dip and a smear.
    AggressiveMixtape,
    /// An even nod, one a beat.
    SmoothBounce,
    /// Far and springy, for a drawn head.
    AnimeHeadBump,
}

impl BumpPreset {
    /// The knobs it sets, and how much the song's force tells, 0 to 100.
    pub fn knobs(self) -> (&'static [(&'static str, f64)], f64) {
        match self {
            BumpPreset::SoftHeadBob => (
                &[
                    ("style", 3.0),
                    ("tilt", 3.0),
                    ("down", 6.0),
                    ("sway", 1.0),
                    ("ease", 80.0),
                    ("blur", 20.0),
                    ("vary", 10.0),
                ],
                0.0,
            ),
            BumpPreset::HardHeadBump => (
                &[
                    ("style", 3.0),
                    ("tilt", 7.0),
                    ("down", 12.0),
                    ("sway", 2.0),
                    ("ease", 35.0),
                    ("blur", 40.0),
                    ("vary", 15.0),
                ],
                20.0,
            ),
            BumpPreset::SideToSide => (
                &[
                    ("style", 0.0),
                    ("tilt", 8.0),
                    ("down", 10.0),
                    ("sway", 4.0),
                    ("ease", 50.0),
                    ("blur", 35.0),
                    ("vary", 12.0),
                ],
                0.0,
            ),
            BumpPreset::BassImpact => (
                &[
                    ("style", 2.0),
                    ("tilt", 5.5),
                    ("down", 9.0),
                    ("sway", 2.0),
                    ("grow", 4.0),
                    ("ease", 40.0),
                    ("blur", 40.0),
                    ("vary", 10.0),
                ],
                80.0,
            ),
            BumpPreset::AggressiveMixtape => (
                &[
                    ("style", 0.0),
                    ("tilt", 12.0),
                    ("down", 15.0),
                    ("sway", 6.0),
                    ("grow", 3.0),
                    ("ease", 25.0),
                    ("blur", 55.0),
                    ("vary", 20.0),
                ],
                35.0,
            ),
            BumpPreset::SmoothBounce => (
                &[
                    ("style", 1.0),
                    ("tilt", 4.5),
                    ("down", 5.0),
                    ("sway", 2.0),
                    ("ease", 70.0),
                    ("blur", 20.0),
                    ("vary", 5.0),
                ],
                0.0,
            ),
            BumpPreset::AnimeHeadBump => (
                &[
                    ("style", 0.0),
                    ("tilt", 14.0),
                    ("down", 11.0),
                    ("sway", 7.0),
                    ("ease", 60.0),
                    ("blur", 25.0),
                    ("vary", 15.0),
                    ("soft", 65.0),
                ],
                20.0,
            ),
        }
    }
}

pub(crate) fn long(item: &dm::Item) -> f64 {
    item.len.dur().display_seconds()
}

/// The file a clip's picture is of, whether it moves, and the seconds of it
/// the clip shows.
/// What has to be looked through before the heads in a clip are known.
#[derive(Clone, PartialEq, Debug)]
pub struct Looking {
    file: String,
    moves: bool,
    span: (f64, f64),
}

impl Looking {
    pub(crate) fn of(document: &Model, item: &dm::Item) -> Result<Looking, ApiError> {
        let (file, moves, span) = footage(document, item)
            .ok_or_else(|| ApiError::invalid("only a video or a picture has a head to find"))?;
        Ok(Looking { file, moves, span })
    }

    /// Looks, or reads what an earlier look kept; on a thread that has the
    /// minutes. `said` is told how far.
    pub fn run(
        &self,
        dirs: &concat_host::AppDirs,
        cancel: &AtomicBool,
        said: &mut dyn FnMut(f32),
    ) -> Result<(), concat_core::Halt> {
        self.people(dirs, cancel, said).map(|_| ())
    }

    fn people(
        &self,
        dirs: &concat_host::AppDirs,
        cancel: &AtomicBool,
        said: &mut dyn FnMut(f32),
    ) -> Result<People, concat_core::Halt> {
        let file = Path::new(&self.file);
        let looked = if self.moves {
            People::within(dirs, file, self.span, 2, cancel, said)
        } else {
            People::of(dirs, file, 1, cancel, said)
        };
        looked.map(|(people, _)| people)
    }
}

/// A video no longer than [`WHOLE`] seconds counts as shown whole: it is
/// looked through once, and every piece an edit cuts of it is known.
pub(crate) fn footage(document: &Model, item: &dm::Item) -> Option<(String, bool, (f64, f64))> {
    let dm::Content::Media(cut) = &item.content else {
        return None;
    };
    let media = document.media.get(cut.media)?;
    let moves = match media.kind {
        dm::MediaKind::Video => true,
        dm::MediaKind::Image => false,
        _ => return None,
    };
    let whole = media.length.map(|len| len.dur().display_seconds());
    if let Some(whole) = whole.filter(|whole| moves && *whole <= WHOLE) {
        return Some((media.path.clone(), moves, (0.0, whole)));
    }
    let (a, b) = source_of(item, TickDur::ZERO, item.len).unwrap_or((0.0, 0.0));
    Some((media.path.clone(), moves, (a.min(b), a.max(b))))
}

/// Where in a clip, in seconds from its start, a moment of its file is seen.
/// Good for a clip that runs one way.
pub(crate) fn within(item: &dm::Item, source: f64) -> Option<f64> {
    let whole = long(item);
    let at = |local: f64| -> Option<f64> {
        let dm::Content::Media(cut) = &item.content else {
            return None;
        };
        let into = tick(local.clamp(0.0, (whole - 1e-4).max(0.0))) - Tick::ZERO;
        Some(cut.time.source_of(item.offset + into)?.display_seconds())
    };
    let (first, last) = (at(0.0)?, at(whole)?);
    let up = last >= first;
    if (source < first.min(last) - 0.26) || (source > first.max(last) + 0.26) {
        return None;
    }
    let (mut low, mut high) = (0.0, whole);
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if (at(middle)? < source) == up {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some((low + high) / 2.0)
}

/// A head as the effect holds one: shares of the picture as the clip shows
/// it, which is after its crop and its mirroring.
fn placed(item: &dm::Item, head: &Area) -> HeadAt {
    let (x, y) = head.centre();
    let (mut x, mut y, mut tall) = (f64::from(x), f64::from(y), f64::from(head.height()));
    if let Some(crop) = &item.picture.crop {
        let wide = (1.0 - crop.left - crop.right).max(0.01);
        let high = (1.0 - crop.top - crop.bottom).max(0.01);
        x = (x - crop.left) / wide;
        y = (y - crop.top) / high;
        tall /= high;
    }
    if item.picture.flip_h {
        x = 1.0 - x;
    }
    // Upside down, the neck is over the head.
    let mut under = tall * (0.5 + NECK);
    if item.picture.flip_v {
        y = 1.0 - y;
        under = -under;
    }
    HeadAt {
        x,
        y,
        size: tall.min(1.0),
        neck_x: x,
        neck_y: (y + under).clamp(0.0, 1.3),
    }
}

/// One head through a clip: seconds into the clip, and where it is then.
type Track = Vec<(f64, HeadAt)>;

/// The heads in a clip, the largest first.
fn followed(item: &dm::Item, people: &People, moves: bool) -> Vec<(HeadFound, Track)> {
    numbered(item, people, moves)
        .into_iter()
        .map(|(_, found, path)| (found, path))
        .collect()
}

/// Who is in a clip's file and its shots, looked for when that is not
/// known, and the number each head of the clip has there, in the order
/// [`crate::Request::ClipsHeads`] counts them. A still has no shots.
#[allow(clippy::type_complexity)]
pub(crate) fn ranked(
    dirs: &concat_host::AppDirs,
    document: &Model,
    item: &dm::Item,
    stop: &AtomicBool,
    said: &mut dyn FnMut(f32),
) -> Result<((People, Option<concat_footage::shots::Shots>), Vec<u32>), concat_core::Halt> {
    let (file, moves, span) = footage(document, item)
        .ok_or_else(|| concat_core::Halt::from("only a video or a picture has a head to find"))?;
    let (people, shots) = if moves {
        People::within(dirs, Path::new(&file), span, 2, stop, said)?
    } else {
        People::of(dirs, Path::new(&file), 1, stop, said)?
    };
    let order = numbered(item, &people, moves)
        .into_iter()
        .map(|(who, _, _)| who)
        .collect();
    Ok(((people, moves.then_some(shots)), order))
}

/// [`followed`], with the number each has among the file's people.
fn numbered(item: &dm::Item, people: &People, moves: bool) -> Vec<(u32, HeadFound, Track)> {
    let whole = long(item);
    let mut out: Vec<(u32, f32, Track)> = Vec::new();
    for sample in &people.samples {
        let local = if moves {
            match within(item, sample.at) {
                Some(local) => local,
                None => continue,
            }
        } else {
            0.0
        };
        for Seen {
            who, head, sure, ..
        } in &sample.people
        {
            if head.height() < 0.03 {
                continue;
            }
            match out.iter_mut().find(|(known, _, _)| known == who) {
                Some((_, most, path)) => {
                    *most = most.max(*sure);
                    path.push((local, placed(item, head)));
                }
                None => out.push((*who, *sure, vec![(local, placed(item, head))])),
            }
        }
    }
    let mut heads: Vec<(u32, HeadFound, Track)> = out
        .into_iter()
        .map(|(who, sure, mut path)| {
            path.sort_by(|a, b| a.0.total_cmp(&b.0));
            path.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-3);
            let middle = path[path.len() / 2].1;
            let seen = if moves {
                (path.len() as f64 / concat_footage::people::RATE / whole.max(1e-6)).min(1.0)
            } else {
                1.0
            };
            let found = HeadFound {
                index: 0,
                head: middle,
                sure: f64::from(sure),
                from: path.first().map_or(0.0, |(at, _)| *at),
                to: if moves {
                    path.last().map_or(whole, |(at, _)| *at)
                } else {
                    whole
                },
                seen,
            };
            (who, found, path)
        })
        .collect();
    let weight =
        |found: &HeadFound| found.head.size * (0.3 + 0.7 * found.seen) * (0.4 + found.sure);
    heads.sort_by(|a, b| weight(&b.1).total_cmp(&weight(&a.1)));
    if !moves {
        // One head seen twice, as a face and as an outline, would be nodded
        // both ways at once.
        let mut kept: Vec<HeadAt> = Vec::new();
        heads.retain(|(_, found, _)| {
            let head = found.head;
            let again = kept.iter().any(|other| {
                let near = 0.4 * other.size.max(head.size);
                (other.x - head.x).abs() < near && (other.y - head.y).abs() < near
            });
            if !again {
                kept.push(head);
            }
            !again
        });
    }
    heads.truncate(MOST);
    for (index, (_, found, _)) in heads.iter_mut().enumerate() {
        found.index = index;
    }
    heads
}

/// The heads known of a clip. A still is looked at here and now, in the
/// time it takes to open it; a video has to have been looked through.
fn known_heads(
    dirs: &concat_host::AppDirs,
    document: &Model,
    item: &dm::Item,
) -> Result<Vec<(HeadFound, Track)>, ApiError> {
    let (file, moves, span) = footage(document, item)
        .ok_or_else(|| ApiError::invalid("only a video or a picture has a head to find"))?;
    let path = Path::new(&file);
    let people = if moves {
        People::known(dirs, path, span).ok_or_else(|| {
            ApiError::invalid("nobody has looked for heads in this video yet: clips.heads first")
        })?
    } else {
        People::of(dirs, path, 1, &AtomicBool::new(false), &mut |_| {})
            .map_err(|halt| crate::halt_error(halt, "The search was cancelled"))?
            .0
    };
    Ok(followed(item, &people, moves))
}

/// Keys on the head's place where it goes anywhere, evened out.
fn ride(item: &dm::Item, path: &Track, of: impl Fn(&HeadAt) -> f64) -> dm::Param {
    let raw: Vec<f64> = path.iter().map(|(_, head)| of(head) * 100.0).collect();
    let even: Vec<f64> = (0..raw.len())
        .map(|at| {
            let near = &raw[at.saturating_sub(1)..(at + 2).min(raw.len())];
            near.iter().sum::<f64>() / near.len() as f64
        })
        .collect();
    let (low, high) = even.iter().fold((f64::MAX, f64::MIN), |(low, high), v| {
        (low.min(*v), high.max(*v))
    });
    let mut param = dm::Param::fixed(Some(even.get(even.len() / 2).copied().unwrap_or(50.0)));
    if high - low > 0.6 {
        param.keys = path
            .iter()
            .zip(&even)
            .map(|((at, _), value)| dm::Key::linear(item.offset + (tick(*at) - Tick::ZERO), *value))
            .collect();
        param.keys.dedup_by_key(|key| key.at);
    }
    param
}

/// The beats a clip plays under, and the tempo felt there; see
/// [`beats_under`].
type Pulse = (Vec<(f64, f64, f64)>, f64);

/// The clips whose sound a clip plays under, sounds before videos and its
/// own sound last.
pub(crate) fn songs_over<'a>(
    document: &'a Model,
    id: ItemId,
    item: &'a dm::Item,
) -> Vec<(ItemId, &'a dm::Item)> {
    let on = |item: &dm::Item| document.lanes.get(item.lane).map(|lane| lane.sequence);
    let (from, to) = (item.start, item.start + item.len);
    let mut songs: Vec<(bool, ItemId, &dm::Item)> = document
        .items
        .iter()
        .filter(|(other, song)| {
            *other != id && song.start < to && song.start + song.len > from && on(song) == on(item)
        })
        .filter_map(|(other, song)| {
            let dm::Content::Media(cut) = &song.content else {
                return None;
            };
            let sound = document.media.get(cut.media)?.kind == dm::MediaKind::Audio;
            Some((sound, other, &**song))
        })
        .collect();
    songs.push((false, id, item));
    songs.sort_by_key(|(sound, _, _)| !*sound);
    songs.into_iter().map(|(_, id, song)| (id, song)).collect()
}

/// The beats a clip plays under: seconds into the clip, counted from the
/// song's first bar, and how hard each hits. Also the tempo felt there.
fn beats_under(
    dirs: &concat_host::AppDirs,
    document: &Model,
    id: ItemId,
    item: &dm::Item,
) -> Option<Pulse> {
    let (song, heard) = songs_over(document, id, item)
        .into_iter()
        .find_map(|(_, song)| Some((song, known_song(dirs, document, song)?)))?;
    let bar = heard.beats.iter().position(|beat| beat.bar).unwrap_or(0) as f64;
    let shift = (song.start - item.start).display_seconds();
    let (a, b) = source_of(song, TickDur::ZERO, song.len)?;
    let pace = (b - a) / long(song).max(1e-6);
    let mut gaps: Vec<f64> = heard
        .beats
        .windows(2)
        .map(|two| two[1].time - two[0].time)
        .collect();
    gaps.sort_by(f64::total_cmp);
    let gap = gaps.get(gaps.len() / 2).copied()? / pace.abs().max(1e-6);
    let beats: Vec<(f64, f64, f64)> = heard
        .beats
        .iter()
        .enumerate()
        .map(|(index, beat)| {
            let local = shift + (beat.time - a) / pace;
            (local, index as f64 - bar, beat.force.clamp(0.0, 1.0))
        })
        .filter(|(local, _, _)| *local > -2.0 * gap && *local < long(item) + 2.0 * gap)
        .collect();
    (beats.len() >= 2 && gap > 0.05).then(|| (beats, 60.0 / gap))
}

/// The number of the beat at `at`, a share of one between two.
fn count_at(beats: &[(f64, f64, f64)], at: f64, of: impl Fn(&(f64, f64, f64)) -> f64) -> f64 {
    let next = beats
        .partition_point(|beat| beat.0 <= at)
        .clamp(1, beats.len() - 1);
    let (a, b) = (&beats[next - 1], &beats[next]);
    let share = (at - a.0) / (b.0 - a.0).max(1e-6);
    of(a) + (of(b) - of(a)) * share
}

/// The effect's links for a clip, one for each head asked for, and what is
/// worth saying about them.
pub(crate) fn bumped(
    dirs: &concat_host::AppDirs,
    document: &Model,
    id: ItemId,
    ask: &BumpAsk,
) -> Result<(Vec<dm::Effect>, Option<String>), ApiError> {
    let item = document
        .items
        .get(id)
        .ok_or_else(|| ApiError::invalid("no such clip"))?;
    footage(document, item)
        .ok_or_else(|| ApiError::invalid("a head bump goes on a video or a picture"))?;
    let mut notes: Vec<&str> = Vec::new();
    let still = |head: HeadAt| vec![(0.0, head)];
    let paths: Vec<Track> = match &ask.place {
        Some(HeadPlace {
            x,
            y,
            size,
            neck_x,
            neck_y,
        }) => {
            for (name, value, low, high) in [
                ("x", *x, 0.0, 1.0),
                ("y", *y, 0.0, 1.0),
                ("size", *size, 0.04, 1.0),
            ] {
                if !value.is_finite() || !(low..=high).contains(&value) {
                    return Err(ApiError::invalid(format!(
                        "the head's {name} is a share of the picture, {low} to {high}"
                    )));
                }
            }
            vec![still(HeadAt {
                x: *x,
                y: *y,
                size: *size,
                neck_x: neck_x.filter(|v| v.is_finite()).unwrap_or(*x),
                neck_y: neck_y
                    .filter(|v| v.is_finite())
                    .unwrap_or(y + size * (0.5 + NECK)),
            })]
        }
        None => {
            let heads = known_heads(dirs, document, item)?;
            if heads.is_empty() {
                return Err(ApiError::invalid(
                    "no head was found in this clip: give its place by hand (`place`: x, y and size as shares of the picture)",
                ));
            }
            if heads[0].0.sure < 0.5 {
                notes.push("the head was found by its outline and not by a face: look at it, and set its place by hand if the ring is off");
            }
            let chosen: Vec<Track> = if ask.everyone {
                heads
                    .into_iter()
                    .filter(|(found, _)| found.seen > 0.3)
                    .map(|(_, path)| path)
                    .collect()
            } else {
                let which = ask.head.unwrap_or(0);
                let count = heads.len();
                vec![
                    heads
                        .into_iter()
                        .nth(which)
                        .map(|(_, path)| path)
                        .ok_or_else(|| {
                            ApiError::invalid(format!(
                                "there is no head {which}: {count} were found, counted from 0"
                            ))
                        })?,
                ]
            };
            chosen
        }
    };
    let (knobs, tells) = ask.preset.unwrap_or(BumpPreset::SideToSide).knobs();
    let tells = ask
        .bass
        .filter(|v| v.is_finite())
        .unwrap_or(tells)
        .clamp(0.0, 100.0)
        / 100.0;
    let under = if ask.free {
        None
    } else {
        beats_under(dirs, document, id, item)
    };
    if under.is_none() && !ask.free {
        notes.push("no song was listened to here, so it moves at the tempo set in it: beats.find on the song, then again");
    }
    let key = |at: f64, value: f64| dm::Key::linear(item.offset + (tick(at) - Tick::ZERO), value);
    let mut out = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let mut effect = dm::Effect::new(placeholder(), BUMP);
        let mut set = |name: &str, param: dm::Param| {
            effect.params.insert(name.to_owned(), param);
        };
        for (name, value) in knobs {
            set(name, dm::Param::fixed(Some(*value)));
        }
        set("head_x", ride(item, path, |head| head.x));
        set("head_y", ride(item, path, |head| head.y));
        set("size", ride(item, path, |head| head.size));
        set("neck_x", ride(item, path, |head| head.neck_x));
        set("neck_y", ride(item, path, |head| head.neck_y));
        if let Some((beats, tempo)) = &under {
            let whole = long(item);
            let inside: Vec<f64> = std::iter::once(0.0)
                .chain(
                    beats
                        .iter()
                        .map(|beat| beat.0)
                        .filter(|at| *at > 0.01 && *at < whole - 0.01),
                )
                .chain(std::iter::once(whole))
                .collect();
            let count = |at: f64| count_at(beats, at, |beat| beat.1);
            // Never under nothing: the effect reads that as "no song".
            let lowest = count(0.0).floor().min(0.0);
            let lift = if lowest < 0.0 {
                (-lowest / 4.0).ceil() * 4.0
            } else {
                0.0
            };
            let mut beat = dm::Param::fixed(Some(count(0.0) + lift));
            beat.keys = inside
                .iter()
                .map(|at| key(*at, count(*at) + lift))
                .collect();
            beat.keys.dedup_by_key(|key| key.at);
            set("beat", beat);
            set("bpm", dm::Param::fixed(Some(tempo.clamp(40.0, 240.0))));
            set(
                "every",
                dm::Param::fixed(Some(if *tempo > FAST { 2.0 } else { 1.0 })),
            );
            if tells > 0.0 {
                let most = beats.iter().map(|beat| beat.2).fold(0.05, f64::max);
                let force = |at: f64| {
                    let hard = count_at(beats, at, |beat| beat.2).clamp(0.0, most) / most;
                    100.0 * (1.0 - tells + tells * hard)
                };
                let mut param = dm::Param::fixed(Some(100.0));
                param.keys = inside.iter().map(|at| key(*at, force(*at))).collect();
                param.keys.dedup_by_key(|key| key.at);
                set("force", param);
            }
        }
        for (name, value) in &ask.params {
            set(name, dm::Param::fixed(Some(*value)));
        }
        if index % 2 == 1 {
            // The second head goes the other way, as the two of a pair do.
            for name in ["tilt", "sway"] {
                if let Some(value) = effect.params.get(name).and_then(|param| param.value) {
                    effect
                        .params
                        .insert(name.to_owned(), dm::Param::fixed(Some(-value)));
                }
            }
        }
        out.push(effect);
    }
    Ok((out, (!notes.is_empty()).then(|| notes.join("; "))))
}

/// A number of a clip's at a moment, straight from key to key.
fn number(track: &dm::Animated<f64>, at: Tick) -> f64 {
    let next = track.keys.partition_point(|key| key.at < at);
    match (
        next.checked_sub(1).map(|i| &track.keys[i]),
        track.keys.get(next),
    ) {
        (Some(a), Some(b)) => {
            let share = (at - a.at).display_seconds() / (b.at - a.at).display_seconds().max(1e-9);
            a.value + (b.value - a.value) * share
        }
        (Some(a), None) => a.value,
        (None, Some(b)) => b.value,
        (None, None) => track.value,
    }
}

/// Where the largest head of a clip is on the frame, `at` seconds into the
/// clip, and how tall it is there: shares of the frame. None where nobody is
/// known, or the picture is turned, so that it would only be a guess.
pub(crate) fn on_frame(
    dirs: &concat_host::AppDirs,
    document: &Model,
    item: &dm::Item,
    at: f64,
) -> Option<(f64, f64, f64)> {
    staged(dirs, document, item, at)?.heads.first().copied()
}

/// Whether anybody's head is known in a clip, by a face or an outline.
pub(crate) fn has_head(dirs: &concat_host::AppDirs, document: &Model, item: &dm::Item) -> bool {
    known_heads(dirs, document, item).is_ok_and(|heads| !heads.is_empty())
}

/// Who a picture is about, and how much of the frame it covers.
pub(crate) struct Staged {
    /// The largest head and those near it in size, each as [`on_frame`]
    /// gives one; never none.
    pub(crate) heads: Vec<(f64, f64, f64)>,
    /// The whole picture's width and height, in frames.
    pub(crate) size: (f64, f64),
    /// The frame's height over its width.
    pub(crate) upright: f64,
}

impl Staged {
    /// How far to move the picture, across and down, for its heads to stand
    /// in the middle and a little over it, as far as it goes without
    /// baring the frame. Two that do not fit side by side: the larger.
    pub(crate) fn shift(&self) -> (f64, f64) {
        // A head is about as wide as four fifths of its height.
        let edge = |way: f64| {
            self.heads
                .iter()
                .map(|(x, _, tall)| way * x + tall * 0.4 * self.upright)
                .fold(f64::MIN, f64::max)
        };
        let (left, right) = (-edge(-1.0), edge(1.0));
        let (first_x, first_y, _) = self.heads[0];
        let x = if right - left <= 1.0 {
            (left + right) / 2.0
        } else {
            first_x
        };
        let held = |wanted: f64, size: f64| {
            let spare = ((size - 1.0) / 2.0).max(0.0);
            wanted.clamp(-spare, spare)
        };
        (
            held(0.5 - x, self.size.0),
            held(0.38 - first_y, self.size.1),
        )
    }
}

/// [`on_frame`], for everybody a picture is about.
pub(crate) fn staged(
    dirs: &concat_host::AppDirs,
    document: &Model,
    item: &dm::Item,
    at: f64,
) -> Option<Staged> {
    let heads = known_heads(dirs, document, item).ok()?;
    let mut seen: Vec<HeadAt> = heads
        .iter()
        .filter(|(found, _)| found.sure >= 0.5)
        .filter_map(|(_, path)| {
            path.iter()
                .min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs()))
                .map(|(_, head)| *head)
        })
        .collect();
    let most = seen.first()?.size;
    seen.retain(|head| head.size >= PAIR * most);
    let dm::Content::Media(cut) = &item.content else {
        return None;
    };
    let size = document.media.get(cut.media)?.size?;
    let lane = document.lanes.get(item.lane)?;
    let frame = &document.sequences.get(lane.sequence)?.frame;
    let picture = &item.picture;
    let when = item.offset + (tick(at) - Tick::ZERO);
    if number(&picture.rotation, when).abs() > 0.5 {
        return None;
    }
    let (left, top) = picture.crop.as_ref().map_or((1.0, 1.0), |crop| {
        (1.0 - crop.left - crop.right, 1.0 - crop.top - crop.bottom)
    });
    let shape = f64::from(size.width.get()) * left / (f64::from(size.height.get()) * top).max(1.0);
    let of = shape * f64::from(frame.height.get()) / f64::from(frame.width.get());
    let scale = number(&picture.scale, when);
    let wide = of.min(1.0) * scale * number(&picture.stretch_x, when);
    let high = (1.0 / of).min(1.0) * scale * number(&picture.stretch_y, when);
    Some(Staged {
        heads: seen
            .iter()
            .map(|head| {
                (
                    0.5 + number(&picture.offset_x, when) + (head.x - 0.5) * wide,
                    0.5 + number(&picture.offset_y, when) + (head.y - 0.5) * high,
                    head.size * high,
                )
            })
            .collect(),
        size: (wide, high),
        upright: f64::from(frame.height.get()) / f64::from(frame.width.get()),
    })
}

impl Api {
    /// [`crate::Request::ClipsHeads`].
    pub(crate) fn find_heads(&mut self, path: &str, clip_id: &str) -> Result<Started, ApiError> {
        let (item, looking, project) = {
            let session = self.session(path)?;
            let document = session.document();
            let no = || ApiError::invalid(format!("no clip {clip_id} on the timeline"));
            let id: ItemId = clip_id.parse().map_err(|_| no())?;
            let item = document.items.get(id).ok_or_else(no)?;
            (
                dm::Item::clone(item),
                Looking::of(&document, item)?,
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
        let events = Arc::clone(&self.events);
        let stop = Arc::new(AtomicBool::new(false));
        self.looking.retain(|_, stop| Arc::strong_count(stop) > 1);
        self.looking.insert(started.job.clone(), Arc::clone(&stop));
        self.background(started, "looking for heads", move || {
            let mut last = -1.0_f32;
            let mut said = |fraction: f32| {
                if fraction - last >= 0.02 {
                    last = fraction;
                    events(Event::HeadsProgress {
                        job: job.clone(),
                        path: project.clone(),
                        fraction,
                    });
                }
            };
            match looking.people(&dirs, &stop, &mut said) {
                Ok(people) => Event::HeadsDone {
                    heads: followed(&item, &people, looking.moves)
                        .into_iter()
                        .map(|(found, _)| found)
                        .collect(),
                    job,
                    path: project,
                    clip_id,
                },
                Err(halt) => Event::HeadsFailed {
                    job,
                    path: project,
                    error: crate::halt_error(halt, "The search was cancelled"),
                },
            }
        })
    }

    /// [`crate::Request::HeadsCancel`].
    pub(crate) fn cancel_heads(&mut self, job: &str) -> Result<(), ApiError> {
        let stop = self.looking.remove(job).ok_or_else(|| {
            ApiError::new(
                crate::ErrorCode::NotFound,
                format!("no job {job} is running"),
            )
        })?;
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn staged(heads: &[(f64, f64, f64)], size: (f64, f64)) -> (f64, f64) {
        Staged {
            heads: heads.to_vec(),
            size,
            upright: 16.0 / 9.0,
        }
        .shift()
    }

    #[test]
    fn heads_are_moved_into_the_frame_and_no_further_than_the_picture_goes() {
        let near = |a: (f64, f64), b: (f64, f64)| {
            assert!(
                (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9,
                "{a:?}"
            );
        };
        // A wide picture in an upright frame, somebody off to the right.
        near(staged(&[(1.2, 0.4, 0.3)], (3.2, 1.0)), (-0.7, 0.0));
        // At its very edge: as far as there is picture.
        near(staged(&[(1.9, 0.4, 0.3)], (3.2, 1.0)), (-1.1, 0.0));
        // A pair is put in the middle together while both fit.
        near(
            staged(&[(0.9, 0.4, 0.2), (0.3, 0.4, 0.2)], (3.2, 1.0)),
            (-0.1, 0.0),
        );
        near(
            staged(&[(1.3, 0.4, 0.3), (0.1, 0.4, 0.3)], (3.2, 1.0)),
            (-0.8, 0.0),
        );
        // An upright picture in a wide frame: the face, and not the belt.
        near(staged(&[(0.5, -0.4, 0.5)], (1.0, 3.2)), (0.0, 0.78));
        // It fills the frame as it is: nowhere to go.
        near(staged(&[(0.2, 0.2, 0.3)], (1.0, 1.0)), (0.0, 0.0));
    }
}
