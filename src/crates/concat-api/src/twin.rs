// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The bridge's `repeat_edit`: somebody else's edit as the pattern for one
//! out of the person's own clips. A new shot falls wherever the pattern has
//! one, a calm place of it gets a calm moment and a wild one a wild one,
//! and the pattern's sound is kept under them while its picture goes.
//!
//! The pattern is a video on the timeline, looked through with
//! [`crate::Request::ClipsScenes`] first.

use std::collections::BTreeMap;
use std::path::Path;

use concat_doc::commands::{Command as Doc, Framing, ItemPatch, Piece};
use concat_doc::model::{self as dm, ItemId, Model};
use concat_doc::{Rate, Snap, Tick, TickDur};
use concat_footage::action::Action;
use serde::{Deserialize, Serialize};

use crate::ApiError;
use crate::beats::{self, Roll, tick};
use crate::bridge::Run;

/// Two changes of shot nearer than this are one: a flash between two shots
/// is seen as a shot of its own.
const LEAST: f64 = 0.09;
/// Shots taken from one pattern at most.
const MOST: usize = 400;

/// An edit after the pattern of another. Everything but `pattern` may be
/// left out.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Repeat {
    /// The video whose cuts are repeated: a clip's id.
    pub pattern: String,
    /// The pattern's sound goes with its picture, for a song already there.
    #[serde(default)]
    pub no_sound: bool,
    /// Another number, another choice of moments and order.
    #[serde(default)]
    pub shuffle: u32,
}

/// A clip there is to cut from.
struct Reel {
    id: ItemId,
    len: f64,
    /// A place and how much moves there, for a clip that was watched.
    action: Option<Action>,
    item: dm::Item,
    taken: Vec<(f64, f64)>,
}

fn whole(item: &dm::Item) -> f64 {
    item.len.dur().display_seconds()
}

/// How much moves in `len` seconds of a clip from `from` on, if it is known.
fn level(item: &dm::Item, action: &Action, from: f64, len: f64) -> Option<f64> {
    let span = tick(len).checked_since(Tick::ZERO)?.to_len()?;
    let (a, b) = beats::source_of(item, tick(from) - Tick::ZERO, span)?;
    Some(f64::from(action.worth(a.min(b), (b - a).abs(), 0.5)))
}

/// Where in the reel a shot is best taken from: where as much moves as in
/// the pattern, more rather than less, and not where one was before.
fn moment(reel: &Reel, len: f64, wanted: f64, mut noise: Option<&mut Roll>) -> f64 {
    let room = (reel.len - len).max(0.0);
    let steps = (room / 0.1).ceil().clamp(0.0, 240.0) as usize;
    let mut best = (f64::MIN, 0.0);
    for step in 0..=steps {
        let from = room * step as f64 / steps.max(1) as f64;
        let crowd = reel
            .taken
            .iter()
            .map(|(a, b)| ((from + len).min(*b) - from.max(*a)).max(0.0) / len.max(1e-6))
            .fold(0.0, f64::max);
        let worth = reel
            .action
            .as_ref()
            .and_then(|action| level(&reel.item, action, from, len))
            .map_or(0.4, |here| 0.35 * here + 1.0 - (here - wanted).abs());
        let score = worth - 1.5 * crowd + noise.as_mut().map_or(0.0, |roll| 0.4 * roll.share());
        if score > best.0 + 1e-9 {
            best = (score, from);
        }
    }
    best.1
}

/// The pattern's shots: where each starts and how long it is, in seconds
/// from its own start.
fn slots(length: f64, cuts: &[f64]) -> Vec<(f64, f64)> {
    let mut at = vec![0.0];
    for cut in cuts {
        let last = at.last().copied().unwrap_or(0.0);
        if *cut - last >= LEAST && length - *cut >= LEAST && at.len() < MOST {
            at.push(*cut);
        }
    }
    let ends = at.iter().skip(1).copied().chain([length]);
    at.iter().copied().zip(ends).collect()
}

fn frame(rate: Rate, at: Tick) -> Tick {
    rate.snap(at, Snap::Nearest).unwrap_or(at)
}

/// The footage of every clip as it was watched, by file.
fn watched(run: &Run<'_>, document: &Model, pattern: ItemId) -> BTreeMap<String, Action> {
    beats::videos(document, pattern)
        .into_iter()
        .filter_map(|file| {
            let action = Action::known(run.dirs, Path::new(&file))?;
            Some((file, action))
        })
        .collect()
}

/// Makes the edit; what is worth saying about it.
pub(crate) fn make(run: &mut Run<'_>, ask: &Repeat) -> Result<String, ApiError> {
    let (pattern, item) = run.item(&ask.pattern)?;
    let item = item.clone();
    if !beats::is_video(&run.document, &item) {
        return Err(ApiError::invalid("only a video has cuts to repeat"));
    }
    let action = beats::file_of(&run.document, &item)
        .and_then(|file| Action::known(run.dirs, Path::new(file)))
        .ok_or_else(|| {
            ApiError::invalid("nobody has watched the pattern yet: clips.scenes on it first")
        })?;
    let length = whole(&item);
    let begin = item.start.display_seconds();
    let cuts: Vec<f64> = crate::insight::shots_of(&item, &action, LEAST)
        .into_iter()
        .map(|at| at - begin)
        .collect();
    let slots = slots(length, &cuts);
    if slots.len() < 2 {
        return Err(ApiError::invalid(
            "the pattern is one shot from end to end, so there is nothing to repeat",
        ));
    }

    crate::mixtape::clear(run)?;
    let clips = beats::pictures(&run.document, pattern)?;
    let known = watched(run, &run.document, pattern);
    let mut reels: Vec<Reel> = clips
        .iter()
        .filter_map(|(id, _)| {
            let item = run.document.items.get(*id)?;
            Some(Reel {
                id: *id,
                len: whole(item),
                action: beats::file_of(&run.document, item)
                    .and_then(|file| known.get(file))
                    .cloned(),
                item: dm::Item::clone(item),
                taken: Vec::new(),
            })
        })
        .collect();
    let mut roll = Roll::new(ask.shuffle.wrapping_add(71));
    if ask.shuffle > 0 {
        for at in (1..reels.len()).rev() {
            reels.swap(at, roll.below(at + 1));
        }
    }

    // The edit starts where the person's clips do, or the pattern if it is
    // earlier.
    let origin = clips
        .iter()
        .filter_map(|(id, _)| run.document.items.get(*id))
        .map(|item| item.start)
        .chain([item.start])
        .min()
        .unwrap_or(Tick::ZERO);
    let rate = beats::rate_of(&run.document, pattern);
    let on = |at: f64| frame(rate, origin + (tick(at) - Tick::ZERO));

    let mut pieces: Vec<Piece> = Vec::new();
    let mut looped = 0;
    for (from, to) in &slots {
        let (start, end) = (on(*from), on(*to));
        let Some(len) = (end - start).to_len() else {
            continue;
        };
        let long = len.dur().display_seconds();
        // The one that has waited longest and is long enough, or the longest.
        let at = reels
            .iter()
            .position(|reel| reel.len + 1e-6 >= long)
            .or_else(|| (0..reels.len()).max_by(|a, b| reels[*a].len.total_cmp(&reels[*b].len)))
            .ok_or_else(|| ApiError::invalid("there are no videos or pictures to edit"))?;
        let mut reel = reels.remove(at);
        let wanted = level(&item, &action, *from, to - from).unwrap_or(0.5);
        let dice = (ask.shuffle > 0).then_some(&mut roll);
        let place = moment(&reel, long.min(reel.len), wanted, dice);
        reel.taken.push((place, place + long));
        let have = reel.item.len.dur();
        let place = (tick(place) - Tick::ZERO)
            .min(have - len.dur())
            .max(TickDur::ZERO);
        let mut played = TickDur::ZERO;
        while let Some(part) = (len.dur() - played).min(have - place).to_len() {
            pieces.push(Piece {
                item: reel.id,
                from: place,
                start: start + played,
                len: part,
            });
            played = played + part.dur();
        }
        looped += usize::from(len.dur() > have);
        reels.push(reel);
    }

    // The pattern's sound stays under the edit, its picture does not.
    let mut sound = None;
    if !ask.no_sound && !item.sound.muted {
        let before: Vec<ItemId> = run.document.items.iter().map(|(id, _)| id).collect();
        run.put(Doc::DetachAudio { item: pattern })?;
        sound = run
            .document
            .items
            .iter()
            .map(|(id, _)| id)
            .find(|id| !before.contains(id));
    }
    let used = |id: ItemId| pieces.iter().any(|piece| piece.item == id);
    let mut gone = vec![pattern];
    gone.extend(clips.iter().map(|(id, _)| *id).filter(|id| !used(*id)));
    let left_out = gone.len() - 1;
    run.put(Doc::RemoveClips {
        items: gone,
        ripple: false,
    })?;
    let laid = run.put(Doc::LayPieces { pieces })?.selection;
    if let Some(sound) = sound {
        run.wire(&crate::wire::Command::MoveClips {
            moves: vec![crate::wire::ClipMove {
                clip_id: sound.to_string(),
                start: origin.display_seconds(),
                track_id: None,
            }],
        })?;
    }
    for id in laid {
        let Some(item) = run.document.items.get(id).cloned() else {
            continue;
        };
        if !beats::is_picture(&run.document, &item) {
            continue;
        }
        if beats::untouched(&item) {
            run.put(Doc::FrameClip {
                item: id,
                framing: Framing::Fill,
                at: item.offset,
            })?;
        }
        if sound.is_some() {
            quiet(run, id)?;
        }
    }

    let mut said = format!("{} shots over {length:.1} s", slots.len());
    if ask.no_sound {
        said.push_str("; the pattern's sound went with it");
    } else if sound.is_none() {
        said.push_str("; the pattern has no sound");
    }
    if left_out > 0 {
        said.push_str(&format!("; {left_out} clips were not needed"));
    }
    if looped > 0 {
        said.push_str(&format!(
            "; {looped} shots are longer than any clip, so their clip plays again"
        ));
    }
    Ok(said)
}

/// A picture and the sounds detached from it, muted.
pub(crate) fn quiet(run: &mut Run<'_>, id: ItemId) -> Result<(), ApiError> {
    let sounds: Vec<ItemId> = run
        .document
        .items
        .index()
        .tied_to(id)
        .filter(|tied| {
            let tied = run.document.items.get(*tied);
            let link = tied.and_then(|item| item.link.as_ref());
            link.is_some_and(|link| link.kind == dm::LinkKind::SoundOf)
        })
        .collect();
    for one in std::iter::once(id).chain(sounds) {
        run.put(Doc::UpdateClip {
            item: one,
            patch: ItemPatch {
                muted: Some(true),
                ..ItemPatch::default()
            },
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::slots;

    #[test]
    fn a_flash_between_two_shots_is_not_a_shot() {
        let made = slots(4.0, &[1.0, 1.04, 2.5, 3.95]);
        assert_eq!(made, vec![(0.0, 1.0), (1.0, 2.5), (2.5, 4.0)]);
    }

    #[test]
    fn one_shot_is_the_whole_of_it() {
        assert_eq!(slots(2.0, &[]), vec![(0.0, 2.0)]);
    }
}
