// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `beats.find` and `beats.lay`: a song heard once, and the pictures over
//! it edited to its beats. The listening is `concat_speech::beats`, and
//! where each piece goes is `concat_footage::beat_edit`; what is here is
//! the pace, the order, the speed curves and the hits, so every transport
//! makes the same edit.

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use concat_doc::commands::{self, Command, ItemPatch, Piece};
use concat_doc::model::{self as dm, ItemId, LaneId, Model};
use concat_doc::{Document, Origin, Rate, Tick, TickDur, TickLen};
use concat_footage::beat_edit::{Beat, lay, paced};

use crate::message::{BeatInfo, BeatPlan, Event, Started};
use crate::{Api, ApiError, EditorView, facts};

/// A picture shorter than this is not given a speed curve: there is no
/// room in it to be fast and slow.
const LEAST_CURVE: f64 = 0.18;

impl Api {
    /// [`crate::Request::BeatsFind`].
    pub(crate) fn find_beats(&mut self, path: &str, clip_id: &str) -> Result<Started, ApiError> {
        let (file, stream, project) = {
            let session = self.session(path)?;
            let clip = facts(&session.document(), clip_id)?;
            let media = clip
                .media
                .ok_or_else(|| ApiError::invalid(format!("clip {clip_id} has no file to hear")))?;
            (
                media.path,
                clip.stream.map(|stream| stream as usize),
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
        self.background(started, "listening for beats", move || {
            let heard = concat_speech::beats::analyse_file(
                std::path::Path::new(&file),
                stream,
                &AtomicBool::new(false),
                |_| {},
            );
            match heard {
                Ok(heard) => Event::BeatsDone {
                    job,
                    path: project,
                    clip_id,
                    beats: heard
                        .beats
                        .iter()
                        .map(|beat| BeatInfo {
                            time: beat.time,
                            bar: beat.downbeat,
                        })
                        .collect(),
                    tempo: heard.tempo,
                },
                Err(halt) => Event::BeatsFailed {
                    job,
                    path: project,
                    error: crate::halt_error(halt, "The listening was cancelled"),
                },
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
        let command = edit(&document, clip_id, beats, plan)?;
        self.apply_doc(path, command)
    }
}

fn tick(seconds: f64) -> Tick {
    Tick::from_display_seconds(seconds).unwrap_or(Tick::ZERO)
}

fn seconds(len: TickDur) -> f64 {
    len.display_seconds()
}

/// The whole edit as one command.
fn edit(
    document: &Document<Model>,
    song_id: &str,
    beats: &[BeatInfo],
    plan: &BeatPlan,
) -> Result<Command, ApiError> {
    let song = facts(document, song_id)?;
    let speed = song.speed.max(1e-6);
    let to = song.source_start + song.duration * speed;
    let mut placed: Vec<Beat> = beats
        .iter()
        .filter(|beat| beat.time.is_finite() && beat.time >= song.source_start && beat.time < to)
        .map(|beat| {
            let at = song.start + (beat.time - song.source_start) / speed;
            (tick(at), beat.bar)
        })
        .collect();
    placed.sort_by_key(|(at, _)| *at);
    placed.dedup_by_key(|(at, _)| *at);
    if placed.len() < 2 {
        return Err(ApiError::invalid("no beat was found in this sound"));
    }

    let clips = pictures(document, song.id)?;
    let pace = plan.pace.as_deref().unwrap_or("auto");
    if pace == "half" {
        placed = halved(&placed);
    }
    let marks: Vec<Tick> = match pace {
        "auto" => paced(&placed, clips.len()),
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
        "bar" => placed
            .iter()
            .filter(|(_, bar)| *bar)
            .map(|(at, _)| *at)
            .collect(),
        other => {
            return Err(ApiError::invalid(format!(
                "unknown pace {other:?}: auto, bar, second, beat or half"
            )));
        }
    };
    let rate = rate_of(document, song.id);
    let within = (tick(song.start), tick(song.start + song.duration));
    let mut pieces = lay(&clips, &placed, &marks, within, rate);
    if pieces.is_empty() {
        return Err(ApiError::invalid("no change would fall on a beat"));
    }
    if plan.shuffle > 0 {
        shuffle(&mut pieces, &clips, within.1, plan.shuffle);
    }

    let velocity = if plan.velocity.is_finite() {
        plan.velocity.clamp(0.0, 100.0) / 100.0
    } else {
        0.0
    };
    let laid = Command::LayPieces { pieces };
    if velocity <= 0.0 && plan.hit.is_none() {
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
    let mut all = vec![laid];
    for id in made {
        let Some(item) = after.items.get(id) else {
            continue;
        };
        if item.start >= within.1 {
            continue;
        }
        if velocity > 0.0 && is_video(&after, item) && seconds(item.len.dur()) >= LEAST_CURVE {
            all.push(Command::SetClipSpeedCurve {
                item: id,
                curve: Some(curve(velocity)),
                ripple: false,
            });
        }
        if let Some(package) = &plan.hit {
            let mut effects: Vec<dm::Effect> = item
                .effects
                .iter()
                .filter_map(dm::Entry::known)
                .filter(|effect| effect.package != *package)
                .cloned()
                .collect();
            let mut hit = dm::Effect::new(commands::placeholder(), package.clone());
            if let Some(amount) = plan.hit_amount.filter(|amount| amount.is_finite()) {
                hit.params
                    .insert("amount".to_owned(), dm::Param::fixed(Some(amount)));
            }
            effects.push(hit);
            all.push(Command::UpdateClip {
                item: id,
                patch: ItemPatch {
                    effects: Some(effects),
                    ..ItemPatch::default()
                },
            });
        }
    }
    Ok(Command::Batch { commands: all })
}

/// Fast at both cuts, slow between: a curve whose mean is 1, so the piece
/// is as long as it was and shows the same stretch of its clip.
fn curve(strength: f64) -> Vec<dm::SpeedPoint> {
    let swing = 0.85 * strength;
    [(0.0, 1.0 + swing), (0.5, 1.0 - swing), (1.0, 1.0 + swing)]
        .into_iter()
        .map(|(at, speed)| dm::SpeedPoint {
            at,
            speed,
            slope: Some(0.0),
        })
        .collect()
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

fn is_video(document: &Model, item: &dm::Item) -> bool {
    match &item.content {
        dm::Content::Media(cut) => document
            .media
            .get(cut.media)
            .is_some_and(|media| media.kind == dm::MediaKind::Video),
        _ => false,
    }
}

fn rate_of(document: &Model, song: ItemId) -> Rate {
    document
        .items
        .get(song)
        .and_then(|item| document.lanes.get(item.lane))
        .and_then(|lane| document.sequences.get(lane.sequence))
        .map_or(Rate::FPS_30, |sequence| sequence.frame.rate)
}

/// The pictures to edit: those of the lane with the most footage, in the
/// song's own sequence, in order.
fn pictures(document: &Model, song: ItemId) -> Result<Vec<(ItemId, TickLen)>, ApiError> {
    let song_lane = document.items.get(song).map(|item| item.lane);
    let sequence = song_lane
        .and_then(|lane| document.lanes.get(lane))
        .map(|lane| lane.sequence);
    let mut lanes: BTreeMap<LaneId, Vec<(ItemId, Tick, TickLen)>> = BTreeMap::new();
    for (id, item) in document.items.iter() {
        let picture = match &item.content {
            dm::Content::Media(cut) => {
                !matches!(cut.take, dm::Take::Sound)
                    && document.media.get(cut.media).is_some_and(|media| {
                        matches!(media.kind, dm::MediaKind::Video | dm::MediaKind::Image)
                    })
            }
            _ => false,
        };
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
    let mut state = u64::from(seed).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut roll = |below: usize| -> usize {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) as usize % below.max(1)
    };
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
