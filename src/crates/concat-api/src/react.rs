// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `hits.find` and `effects.react`: a song's drums and bands heard once,
//! and a knob of an effect tied to them. The listening is
//! `concat_footage::hits` and the shape of the ride
//! `concat_footage::react`; what is here is which sound a clip plays under
//! and where in it, and the keys.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use concat_doc::commands::Command as Doc;
use concat_doc::model::{self as dm, ItemId, Model};
use concat_doc::{Document, Tick, TickDur};
use concat_effects::Catalogue;
use concat_effects::manifest::{Kind, ParamType};
use concat_footage::hits::{Band, Hit, Hits, LEVELS};
use concat_footage::react::{Point, Shape, on_hits, on_level};
use concat_host::AppDirs;

use crate::beats::{file_of, source_of, tick};
use crate::bridge::{Property, Run, check, finite, nth};
use crate::heads::{long, songs_over, within};
use crate::message::{Event, HitInfo, ReactAsk, SoundLevels, SoundPart, Started};
use crate::wire;
use crate::{Api, ApiError, EditorView, facts};

/// Levels a second a caller is given to draw.
const DRAWN: usize = 25;

/// What was heard in a clip's file before, if anybody listened.
pub(crate) fn known_hits(dirs: &AppDirs, document: &Model, item: &dm::Item) -> Option<Hits> {
    let dm::Content::Media(cut) = &item.content else {
        return None;
    };
    Hits::known(dirs, Path::new(file_of(document, item)?), cut.stream)
}

/// A clip of the song that is heard over another, and where in time it is
/// from the other's start.
pub(crate) struct Piece<'a> {
    song: &'a dm::Item,
    shift: f64,
    /// The seconds of its file it plays, the first the lower.
    plays: (f64, f64),
}

impl<'a> Piece<'a> {
    pub(crate) fn of(item: &dm::Item, song: &'a dm::Item) -> Option<Piece<'a>> {
        let (a, b) = source_of(song, TickDur::ZERO, song.len)?;
        Some(Piece {
            song,
            shift: (song.start - item.start).display_seconds(),
            plays: (a.min(b), a.max(b)),
        })
    }

    /// When a moment of the file is heard, from the other clip's start.
    pub(crate) fn heard(&self, source: f64) -> Option<f64> {
        (source >= self.plays.0 && source < self.plays.1)
            .then(|| within(self.song, source))
            .flatten()
            .map(|local| self.shift + local)
    }

    /// What moment of the file is heard then.
    fn source(&self, at: f64) -> Option<f64> {
        let local = at - self.shift;
        if local < 0.0 || local >= long(self.song) {
            return None;
        }
        let dm::Content::Media(cut) = &self.song.content else {
            return None;
        };
        let into = self.song.offset + (tick(local) - Tick::ZERO);
        Some(cut.time.source_of(into)?.display_seconds())
    }
}

/// The sound a clip plays under, or `asked`, every clip of it there is:
/// an edit may have cut it up.
fn heard_over<'a>(
    dirs: &AppDirs,
    document: &'a Document<Model>,
    (id, item): (ItemId, &'a dm::Item),
    asked: Option<(ItemId, &'a dm::Item)>,
) -> Result<(Vec<Piece<'a>>, Hits), ApiError> {
    let over = songs_over(document, id, item);
    let (song, hits) = match asked {
        Some((_, song)) => (song, known_hits(dirs, document, song)),
        None => over
            .iter()
            .find_map(|(_, song)| Some((*song, Some(known_hits(dirs, document, song)?))))
            .unwrap_or((item, None)),
    };
    let hits = hits.ok_or_else(|| {
        ApiError::invalid("nobody has listened for the drums here yet: hits.find on the song first")
    })?;
    let same = |other: &dm::Item| match (&other.content, &song.content) {
        (dm::Content::Media(a), dm::Content::Media(b)) => {
            a.media == b.media && a.stream == b.stream
        }
        _ => false,
    };
    let pieces: Vec<Piece> = over
        .into_iter()
        .filter(|(_, other)| same(other))
        .filter_map(|(_, other)| Piece::of(item, other))
        .collect();
    if pieces.is_empty() {
        return Err(ApiError::invalid("that song is not heard over this clip"));
    }
    Ok((pieces, hits))
}

/// How far a clip's knob is from rest, moment by moment.
fn ride(pieces: &[Piece], hits: &Hits, part: SoundPart, long: f64, shape: &Shape) -> Vec<Point> {
    let drum = |hits: &[Hit]| {
        let mut heard: Vec<(f64, f64)> = pieces
            .iter()
            .flat_map(|piece| {
                hits.iter()
                    .filter_map(|hit| Some((piece.heard(hit.time)?, f64::from(hit.force))))
            })
            .collect();
        heard.sort_by(|a, b| a.0.total_cmp(&b.0));
        on_hits(&heard, long, shape)
    };
    let band = |band: Band| {
        let loud = |at: f64| {
            pieces
                .iter()
                .filter_map(|piece| Some(hits.level(band, piece.source(at)?)))
                .fold(0.0, f64::max)
        };
        on_level(loud, long, shape)
    };
    match part {
        SoundPart::Kick => drum(&hits.kicks),
        SoundPart::Snare => drum(&hits.snares),
        SoundPart::Low => band(Band::Low),
        SoundPart::Mid => band(Band::Mid),
        SoundPart::High => band(Band::High),
    }
}

/// A knob's range, and where it rests when nobody turned it.
struct Knob {
    low: f64,
    high: f64,
    rest: f64,
    whole: bool,
}

/// The knob, when it is one that can ride.
fn knob_of(package: &str, name: &str) -> Result<Knob, ApiError> {
    // Whether there is such an effect, said as everywhere.
    check(package, Kind::Effect, &std::collections::BTreeMap::new())?;
    let catalogue = Catalogue::builtin();
    let knobs = catalogue
        .get(package)
        .map(|found| found.manifest.params.as_slice())
        .unwrap_or_default();
    let rides = |kind: ParamType| matches!(kind, ParamType::Float | ParamType::Int);
    knobs
        .iter()
        .find(|knob| knob.key == name && rides(knob.kind))
        .map(|knob| Knob {
            low: knob.min,
            high: knob.max,
            rest: knob.default,
            whole: knob.kind == ParamType::Int,
        })
        .ok_or_else(|| {
            let known: Vec<&str> = knobs
                .iter()
                .filter(|knob| rides(knob.kind))
                .map(|knob| knob.key.as_str())
                .collect();
            ApiError::invalid(format!(
                "{package} has no {name} that can follow a sound: it has {}",
                known.join(", ")
            ))
        })
}

impl Run<'_> {
    /// The moments a number of the clip goes by when it follows the sound
    /// over it, and the share of its way that the strength leaves it.
    fn followed(&self, id: ItemId, ask: &ReactAsk) -> Result<(Vec<Point>, f64), ApiError> {
        let number = |name: &str, asked: Option<f64>, usual: f64, most: f64| {
            let value = asked.unwrap_or(usual);
            finite(name, value, 0.0, most).map(|()| value)
        };
        let strength = number("strength", ask.strength, 70.0, 100.0)? / 100.0;
        let shape = Shape {
            threshold: number("threshold", ask.threshold, 15.0, 100.0)? / 100.0,
            attack: number("attack", ask.attack, 0.0, 5.0)?,
            release: number("release", ask.release, 0.3, 10.0)?,
        };
        let item = self
            .document
            .items
            .get(id)
            .ok_or_else(|| ApiError::invalid("no such clip"))?;
        let asked = ask
            .song
            .as_deref()
            .map(|song| self.item(song))
            .transpose()?;
        let (pieces, hits) = heard_over(self.dirs, &self.document, (id, item), asked)?;
        let points = ride(&pieces, &hits, ask.part, long(item), &shape);
        if points.is_empty() {
            return Err(ApiError::invalid(match ask.part {
                SoundPart::Kick => "no kick over the threshold is heard over this clip",
                SoundPart::Snare => "no snare over the threshold is heard over this clip",
                _ => "nothing over the threshold is heard over this clip",
            }));
        }
        Ok((points, strength))
    }

    /// Ties a knob of the clip's effect at `index` to the sound over it.
    pub(crate) fn react(
        &mut self,
        id: ItemId,
        index: usize,
        param: &str,
        ask: &ReactAsk,
    ) -> Result<(), ApiError> {
        let (points, strength) = self.followed(id, ask)?;
        let offset = self
            .document
            .items
            .get(id)
            .map_or(Tick::ZERO, |item| item.offset);
        self.chain(id, |effects| {
            let effect = nth(effects, index)?;
            let knob = knob_of(&effect.package, param)?;
            let own = effect.params.get(param).and_then(|held| held.value);
            let within = |name: &str, value: f64| finite(name, value, knob.low, knob.high);
            let from = ask.from.or(own).unwrap_or(knob.rest);
            // From a knob turned most of the way up, down is further.
            let up = knob.high - from >= from - knob.low;
            let to = ask.to.unwrap_or(if up { knob.high } else { knob.low });
            within("from", from)?;
            within("to", to)?;
            let mut track = dm::Param::fixed(Some(from));
            track.keys = keys(&points, offset, (from, to), strength);
            if knob.whole {
                for key in &mut track.keys {
                    key.value = key.value.round();
                }
            }
            effect.params.insert(param.to_owned(), track);
            Ok(())
        })
    }

    /// Ties one of the clip's own numbers to the sound over it. The value it
    /// has without keys stays, so taking the keys off leaves it as it was.
    pub(crate) fn react_clip(
        &mut self,
        id: ItemId,
        property: Property,
        ask: &ReactAsk,
    ) -> Result<(), ApiError> {
        let (points, strength) = self.followed(id, ask)?;
        let item = self
            .document
            .items
            .get(id)
            .ok_or_else(|| ApiError::invalid("no such clip"))?;
        let (low, high) = property.range();
        let from = ask.from.unwrap_or(property.track(item).value);
        let to = ask.to.unwrap_or(match property {
            Property::X | Property::Y => from + 0.05,
            Property::Scale | Property::ScaleX | Property::ScaleY => (from * 1.25).min(high),
            Property::Rotation => from + 6.0,
            Property::Opacity | Property::Volume => 0.0,
        });
        finite("from", from, low, high)?;
        finite("to", to, low, high)?;
        let laid = keys(&points, item.offset, (from, to), strength);
        let property = property.wire().doc();
        let mut commands = vec![Doc::ClearClipKeys { item: id, property }];
        commands.extend(laid.into_iter().map(|key| Doc::SetClipKey {
            item: id,
            property,
            at: key.at,
            value: key.value,
            ease: key.ease,
        }));
        self.put(Doc::Batch { commands })?;
        Ok(())
    }
}

/// The keys that take a number as far from `from` to `to` as the points
/// say, no two at one tick.
fn keys(
    points: &[Point],
    offset: Tick,
    (from, to): (f64, f64),
    strength: f64,
) -> Vec<dm::Key<f64>> {
    let mut keys: Vec<dm::Key<f64>> = points
        .iter()
        .map(|point| dm::Key {
            at: offset + (tick(point.at) - Tick::ZERO),
            value: from + (to - from) * strength * point.level,
            ease: wire::ease(point.ease),
        })
        .collect();
    keys.dedup_by_key(|key| key.at);
    keys
}

impl Api {
    /// [`crate::Request::EffectsReact`].
    pub(crate) fn react(
        &mut self,
        path: &str,
        clip_id: &str,
        entry: usize,
        key: &str,
        ask: &ReactAsk,
    ) -> Result<EditorView, ApiError> {
        let dirs = self.dirs.clone();
        let session = self.session(path)?;
        let project = std::path::PathBuf::from(session.path());
        let mut run = Run::new(&dirs, project, Document::clone(&session.document()));
        let id = run.item(clip_id)?.0;
        run.react(id, entry, key, ask)?;
        match run.whole() {
            Some(command) => self.apply_doc(path, command),
            // The very keys that are there.
            None => Ok(crate::view_of(self.session(path)?, None)),
        }
    }

    /// [`crate::Request::HitsFind`].
    pub(crate) fn find_hits(&mut self, path: &str, clip_id: &str) -> Result<Started, ApiError> {
        let (file, stream, project) = {
            let session = self.session(path)?;
            let clip = facts(&session.document(), clip_id)?;
            let media = clip
                .media
                .ok_or_else(|| ApiError::invalid(format!("clip {clip_id} has no file to hear")))?;
            (media.path, clip.stream, session.path().to_owned())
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
        let cancel = Arc::new(AtomicBool::new(false));
        let heard = Arc::clone(&cancel);
        self.stoppable(started, "listening for drums", cancel, move || {
            let mut last = -1.0_f32;
            let mut said = |fraction: f32| {
                if fraction - last >= 0.02 {
                    last = fraction;
                    events(Event::HitsProgress {
                        job: job.clone(),
                        path: project.clone(),
                        fraction,
                    });
                }
            };
            match Hits::of(&dirs, Path::new(&file), stream, &heard, &mut said) {
                Ok(hits) => Event::HitsDone {
                    job,
                    path: project,
                    clip_id,
                    kicks: told(&hits.kicks),
                    snares: told(&hits.snares),
                    levels: drawn(&hits),
                },
                Err(halt) => Event::HitsFailed {
                    job,
                    path: project,
                    error: crate::halt_error(halt, "The listening was cancelled"),
                },
            }
        })
    }
}

fn told(hits: &[Hit]) -> Vec<HitInfo> {
    hits.iter()
        .map(|hit| HitInfo {
            time: hit.time,
            force: f64::from(hit.force),
        })
        .collect()
}

/// The bands with few enough levels to draw, the loudest of each few.
fn drawn(hits: &Hits) -> SoundLevels {
    let [low, mid, high] = [0, 1, 2].map(|band| {
        hits.levels[band]
            .chunks(LEVELS / DRAWN)
            .map(|few| few.iter().copied().max().unwrap_or(0))
            .collect()
    });
    SoundLevels {
        rate: DRAWN as f64,
        low,
        mid,
        high,
    }
}
