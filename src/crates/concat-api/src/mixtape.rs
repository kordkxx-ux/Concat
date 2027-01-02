// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The bridge's `mixtape`: a whole edit in one style, out of the clips and
//! the song on the timeline.
//!
//! The shape is measured off thirteen edits of the kind. A question under
//! two or more pictures whose heads nod, each for two beats; one picture
//! for four, the answer; then the drop, white, and from there a new shot on
//! every beat, or as [`Pace`] says, each cut its own way and never the same
//! way twice running, with a white one every few beats, every other of them
//! with the next shot's character rising over the last one gone dark; and
//! the last second goes to black.
//! A longer one comes in two waves: some way after the drop the screen says
//! that a new foe has appeared, there is a silhouette, whose it is nods as
//! the answer did, and it drops again.
//! What differs from edit to edit is asked for in [`Mixtape`].

use std::collections::BTreeMap;
use std::path::Path;

use concat_doc::commands::{Command as Doc, Framing, ItemPatch, Piece};
use concat_doc::model::{self as dm, ItemId};
use concat_doc::{Snap, Tick, TickLen};
use concat_footage::action::Action;
use serde::{Deserialize, Serialize};

use crate::ApiError;
use crate::beats::{self, Roll, Slot, known_song, source_of, tick};
use crate::bridge::{BLUR, ComesFrom, FACE, Run, TextLook, effect_of, lit_again};
use crate::football;
use crate::heads::{BUMP, BumpPreset};
use crate::message::{BeatPlan, BumpAsk};
use crate::react::known_hits;
use crate::wire;

/// What a clip this made is called, so the next one takes it away again.
const NAME: &str = "Mixtape";
/// What a piece that carries on the picture before it, mirrored or back
/// again, is called: the next one makes the picture whole again.
const CARRIED: &str = "Mixtape mirror";
/// The hit under a cut.
pub(crate) const HIT: &str = "overflow.mixtape-shake";
/// What it was before.
pub(crate) const OLD_HIT: &str = "overflow.cut-hit";
const GRADE: &str = "concat.adjust";
const FLASH: &str = "overflow.white-hit";
/// The cuts between the white ones, in the order they are common.
const CUTS: [&str; 8] = [
    "overflow.wide-hit",
    FACE,
    "overflow.card-cut",
    "overflow.whip-cut",
    "overflow.dark-rise",
    "overflow.spin-cut",
    "overflow.band-cut",
    "overflow.smash-cut",
];
/// The one of them that a character cut out exactly takes the place of.
const RISE: &str = "overflow.dark-rise";
/// Beats in a bar, for the pace.
const BAR: usize = 4;
/// Half a beat shorter than this is a flicker and not a shot.
const LEAST_HALF: f64 = 0.18;
/// The shortest way in of a character that is seen at all.
const LEAD: f64 = 0.22;
/// How tall a head is, in frames, for its character to be worth cutting out.
const LARGE: f64 = 0.14;
/// Stills looked at for a head when there are more than are asked about.
const LOOKED: usize = 12;
/// Beats a candidate is shown for, and the answer.
const EACH: usize = 2;
const ANSWER: usize = 4;
/// Beats the foe is on the screen for, given the room; [`ANSWER`] otherwise.
const FOE: usize = 8;
/// The fewest beats of shots a wave is, before the foe and after.
const WAVE: usize = 4;
/// What the screen before the second wave says.
const APPEARED: &str = "A new foe has appeared!";
const SILHOUETTE: &str = "overflow.silhouette";
/// Beats closer than this are felt two at a time.
const QUICK: f64 = 0.42;

/// How much of a transition is before its cut.
pub(crate) fn landing(package: &str) -> f64 {
    match package {
        "overflow.card-cut" | "overflow.band-cut" => 0.8,
        "overflow.dark-rise" => 0.86,
        "overflow.white-hit" => 0.06,
        FACE => 0.6,
        "overflow.strips-cut" | "overflow.smash-cut" => 0.25,
        _ => 0.5,
    }
}

/// How long a transition is when nobody says, in seconds.
pub(crate) fn length_of(package: &str) -> f64 {
    match package {
        "overflow.card-cut" | "overflow.dark-rise" => 0.46,
        "overflow.band-cut" => 0.42,
        "overflow.white-hit" => 0.4,
        "overflow.whip-cut" => 0.26,
        "overflow.wide-hit" => 0.3,
        FACE => 0.36,
        _ => 0.34,
    }
}

/// How often the picture changes after a drop.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pace {
    /// As the song goes: a shot a beat, two beats each where it is quiet,
    /// and now and then two in a beat where a drum hits in the middle of it.
    #[default]
    Song,
    /// A shot on every beat.
    Beat,
    /// A shot every two beats.
    TwoBeats,
}

/// A mixtape edit. Everything may be left out.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mixtape {
    /// The song's clip; the longest sound when left out. It has to have been
    /// listened to with `beats.find`.
    pub song: Option<String>,
    /// The words under the pictures before the drop, as "WHO'S THE GOAT?".
    pub question: Option<String>,
    /// A word put together a letter a beat over the answer, up to 8 letters.
    pub answer: Option<String>,
    /// The editor's name, in the flash of the drop.
    pub tag: Option<String>,
    /// How long the whole edit is; from the song and the clips when left
    /// out.
    pub length: Option<f64>,
    /// How hard it hits, 0 to 100; 60 when left out.
    pub intensity: Option<f64>,
    /// How the heads move before the drop.
    pub head_bump: Option<BumpPreset>,
    /// No head bump at all.
    pub no_head_bump: bool,
    /// A white cut every so many beats, 2 to 16; 4 when left out. 0 for the
    /// drop's alone.
    pub flash_every: Option<u32>,
    /// Straight in at the drop, with no question before it.
    pub no_intro: bool,
    /// Before every other white cut, and here and there between them, the
    /// next shot's character comes in first, cut out exactly, over the last
    /// one gone dark. Their masks are found as it is shown.
    pub cutouts: bool,
    /// How often the picture changes after a drop.
    pub pace: Pace,
    /// The dark, cold, washed look over what is after the drop.
    pub dark_look: bool,
    /// Motion blur after the drop, 0 to 200; 55 when left out, 0 for none.
    pub motion_blur: Option<f64>,
    /// A second wave after the drop: a black screen with `foe_words`, the
    /// silhouette of whoever comes next, their picture with its head bump,
    /// and another drop. Left out, and said so, when the song is too short
    /// for it after the drop.
    pub second_wave: bool,
    /// The words of that screen; "A new foe has appeared!" when left out.
    pub foe_words: Option<String>,
    /// The pictures before a drop are mirrored on every beat, so the heads
    /// change sides.
    pub mirror: bool,
    /// Another number, another choice of moments and cuts.
    pub shuffle: u32,
}

fn long(len: TickLen) -> f64 {
    len.dur().display_seconds()
}

/// The clips an edit is made of, and its beats.
pub(crate) struct Song {
    pub(crate) id: ItemId,
    /// Seconds into the song's clip, how hard, and whether a bar starts.
    pub(crate) beats: Vec<(f64, f64, bool)>,
    /// Which of them is the drop.
    pub(crate) drop: usize,
    pub(crate) whole: f64,
    pub(crate) gap: f64,
    /// Seconds into the clip of every kick and snare worth cutting on; none
    /// when nobody has listened for them.
    drums: Option<Vec<f64>>,
}

impl Song {
    /// Whether a drum hits halfway from a beat to the next.
    fn between(&self, at: usize) -> Option<bool> {
        let drums = self.drums.as_ref()?;
        let (a, b) = (self.beats.get(at)?.0, self.beats.get(at + 1)?.0);
        let near = |hit: &f64| (hit - (a + b) / 2.0).abs() < 0.12 * (b - a);
        Some(drums.iter().any(near))
    }
}

/// The song named, or the longest sound there is, as it was heard.
pub(crate) fn song(run: &Run<'_>, named: Option<&str>) -> Result<Song, ApiError> {
    let sound = |item: &dm::Item| match &item.content {
        dm::Content::Media(cut) => run
            .document
            .media
            .get(cut.media)
            .is_some_and(|media| media.kind == dm::MediaKind::Audio),
        _ => false,
    };
    let id = match named {
        Some(name) => {
            let no = || ApiError::invalid(format!("no clip {name} on the timeline"));
            let id: ItemId = name.parse().map_err(|_| no())?;
            run.document.items.get(id).ok_or_else(no)?;
            id
        }
        None => run
            .document
            .items
            .iter()
            .filter(|(_, item)| sound(item))
            .max_by_key(|(_, item)| item.len.get())
            .map(|(id, _)| id)
            .ok_or_else(|| ApiError::invalid("there is no song on the timeline"))?,
    };
    let item = run
        .document
        .items
        .get(id)
        .ok_or_else(|| ApiError::invalid("no such song"))?;
    let heard = known_song(run.dirs, &run.document, item).ok_or_else(|| {
        ApiError::invalid("nobody has listened to the song yet: beats.find on it first")
    })?;
    let whole = long(item.len);
    let (a, b) = source_of(item, concat_doc::TickDur::ZERO, item.len)
        .ok_or_else(|| ApiError::invalid("the song cannot be read"))?;
    let pace = (b - a) / whole.max(1e-6);
    let into = |time: f64| (time - a) / pace;
    let mut all: Vec<(f64, f64, bool)> = heard
        .beats
        .iter()
        .map(|beat| (into(beat.time), beat.force.clamp(0.0, 1.0), beat.bar))
        .filter(|(at, _, _)| *at >= 0.0 && *at < whole)
        .collect();
    all.sort_by(|x, y| x.0.total_cmp(&y.0));
    if all.len() < 8 {
        return Err(ApiError::invalid(
            "too few beats were heard in this sound to edit to",
        ));
    }
    let gap_of = |beats: &[(f64, f64, bool)]| {
        let mut gaps: Vec<f64> = beats.windows(2).map(|two| two[1].0 - two[0].0).collect();
        gaps.sort_by(f64::total_cmp);
        gaps[gaps.len() / 2]
    };
    let nearest = |beats: &[(f64, f64, bool)], at: f64| {
        (0..beats.len())
            .min_by(|x, y| {
                (beats[*x].0 - at)
                    .abs()
                    .total_cmp(&(beats[*y].0 - at).abs())
            })
            .unwrap_or(0)
    };
    let at_drop = heard
        .drop
        .map(into)
        .filter(|at| *at > 0.5 && *at < whole * 0.85);
    // Twice as fast as it is felt: every other beat, those the drop, or
    // the first bar, is one of.
    if gap_of(&all) < QUICK {
        let on = at_drop.map_or_else(
            || all.iter().position(|beat| beat.2).unwrap_or(0),
            |at| nearest(&all, at),
        ) % 2;
        all = all.into_iter().skip(on).step_by(2).collect();
    }
    let drop = match at_drop {
        Some(at) => nearest(&all, at),
        // Nothing drops: a bar about a dozen beats in.
        None => (8..all.len().min(20))
            .find(|at| all[*at].2)
            .unwrap_or(all.len().min(12) - 1),
    };
    let drums = known_hits(run.dirs, &run.document, item).map(|hits| {
        hits.kicks
            .iter()
            .chain(&hits.snares)
            .filter(|hit| hit.force > 0.35)
            .map(|hit| into(hit.time))
            .collect()
    });
    Ok(Song {
        drums,
        id,
        gap: gap_of(&all),
        beats: all,
        drop,
        whole,
    })
}

/// The second wave, as places among the song's beats.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Wave {
    /// Where the screen with the words starts.
    screen: usize,
    /// Where the silhouette does.
    shade: usize,
    /// Where whose it is does.
    foe: usize,
    /// The second drop.
    drop: usize,
}

/// Where the second wave goes between the drop and `end`, the beat the edit
/// is over by: its own drop where the song grows the most, a bar's start
/// before any other beat. `most` is the beats the foe's picture lasts for.
fn second(beats: &[(f64, f64, bool)], drop: usize, end: usize, most: usize) -> Option<Wave> {
    let mean = |from: usize, to: usize| {
        beats[from..to].iter().map(|beat| beat.1).sum::<f64>() / (to - from) as f64
    };
    [FOE, ANSWER]
        .into_iter()
        .filter(|held| *held <= most.max(ANSWER))
        .find_map(|held| {
            let pause = 2 * EACH + held;
            // Twice the least of a wave on each side of a long one.
            let wave = if held > ANSWER { 2 * WAVE } else { WAVE };
            let worth = |at: usize| {
                let grows = mean(at, at + WAVE) - mean(at - pause, at);
                // Of two as good, the one that leaves the waves alike.
                let (before, after) = (at - pause - drop, end - at);
                grows + if beats[at].2 { 1.0 } else { 0.0 } - 0.01 * before.abs_diff(after) as f64
            };
            (drop + wave + pause..=end.min(beats.len()).checked_sub(wave)?)
                .max_by(|a, b| worth(*a).total_cmp(&worth(*b)))
                .map(|at| Wave {
                    screen: at - pause,
                    shade: at - pause + EACH,
                    foe: at - held,
                    drop: at,
                })
        })
}

/// Where the shots of a wave start, from the beat of its drop up to beat
/// `to`: which beat, and whether it is the middle of it. `between` says if a
/// drum hits there, and is none when nobody knows; `halves` is whether half
/// a beat is long enough to be seen.
fn cuts(
    beats: &[(f64, f64, bool)],
    from: usize,
    to: usize,
    pace: Pace,
    halves: bool,
    between: impl Fn(usize) -> Option<bool>,
) -> Vec<(usize, bool)> {
    let to = to.min(beats.len());
    let bars: Vec<(usize, usize)> = (from..to)
        .step_by(BAR)
        .map(|at| (at, (at + BAR).min(to)))
        .collect();
    let loud = |(a, b): (usize, usize)| {
        beats[a..b].iter().map(|beat| beat.1).sum::<f64>() / (b - a).max(1) as f64
    };
    let mut all: Vec<f64> = bars.iter().copied().map(loud).collect();
    all.sort_by(f64::total_cmp);
    let usual = all.get(all.len() / 2).copied().unwrap_or(0.0);
    let mut out = Vec::new();
    for (index, bar) in bars.into_iter().enumerate() {
        // The drop's own bar is never a quiet one.
        let quiet = index > 0 && loud(bar) < 0.7 * usual;
        let slow = pace == Pace::TwoBeats || pace == Pace::Song && quiet;
        // One beat in two at most once a bar, towards its end: where a drum
        // says, or without one to go by at the end of every other bar.
        let split = (pace == Pace::Song && !slow && halves && bar.1 - bar.0 == BAR)
            .then(|| {
                (bar.0 + 1..bar.1)
                    .rev()
                    .find(|at| between(*at).unwrap_or(index % 2 == 1 && *at + 1 == bar.1))
            })
            .flatten();
        for at in (bar.0..bar.1).step_by(if slow { 2 } else { 1 }) {
            out.push((at, false));
            if split == Some(at) {
                out.push((at, true));
            }
        }
    }
    out
}

/// The cuts of an edit dealt like cards: all of them are seen before one
/// comes again, and never one twice running.
#[derive(Default)]
struct Deck {
    left: Vec<&'static str>,
    last: &'static str,
}

impl Deck {
    /// The next one of those that `fit`; some always have to.
    fn next(&mut self, roll: &mut Roll, mut fit: impl FnMut(&str) -> bool) -> &'static str {
        for _ in 0..2 {
            let last = self.last;
            if let Some(at) = (0..self.left.len())
                .rev()
                .find(|at| self.left[*at] != last && fit(self.left[*at]))
            {
                self.last = self.left.remove(at);
                return self.last;
            }
            self.left = CUTS.to_vec();
            for at in (1..self.left.len()).rev() {
                self.left.swap(at, roll.below(at + 1));
            }
        }
        self.last = if self.last == CUTS[0] {
            CUTS[3]
        } else {
            CUTS[0]
        };
        self.last
    }
}

/// A picture nobody has placed fills the frame, with the heads in it where
/// they are seen: an upright frame shows a third of a wide picture, and the
/// middle third is often nobody.
fn fill(run: &mut Run<'_>, id: ItemId) -> Result<(), ApiError> {
    let gone = || ApiError::failed("a piece is gone");
    let item = run.document.items.get(id).cloned().ok_or_else(gone)?;
    if !beats::untouched(&item) {
        return Ok(());
    }
    run.put(Doc::FrameClip {
        item: id,
        framing: Framing::Fill,
        at: item.offset,
    })?;
    let item = run.document.items.get(id).cloned().ok_or_else(gone)?;
    let Some(staged) = crate::heads::staged(run.dirs, &run.document, &item, long(item.len) * 0.5)
    else {
        return Ok(());
    };
    let (x, y) = staged.shift();
    if x.abs() > 0.005 || y.abs() > 0.005 {
        moved(run, id, (Some(x), Some(y)))?;
    }
    Ok(())
}

fn moved(run: &mut Run<'_>, id: ItemId, to: (Option<f64>, Option<f64>)) -> Result<(), ApiError> {
    run.wire(&wire::Command::SetClipTransform {
        clip_id: id.to_string(),
        offset_x: to.0,
        offset_y: to.1,
        rotation: None,
        scale: None,
        stretch_x: None,
        stretch_y: None,
    })?;
    Ok(())
}

/// The head bump on a picture before a drop, on both heads of a pair;
/// without a head to be found, the whole picture thumps to the beat
/// instead. Whether there was one.
fn nod(run: &mut Run<'_>, id: ItemId, preset: BumpPreset, gap: f64) -> Result<bool, ApiError> {
    let heads = run
        .document
        .items
        .get(id)
        .and_then(|item| crate::heads::staged(run.dirs, &run.document, item, 0.0))
        .map_or(1, |staged| staged.heads.len());
    let bump = BumpAsk {
        preset: Some(preset),
        everyone: heads > 1,
        ..BumpAsk::default()
    };
    let found = run.bump(id, &bump).is_ok();
    run.chain(id, |effects| {
        if found {
            // Whoever is small behind them stands still.
            let mut count = 0;
            effects.retain(|effect| {
                count += usize::from(effect.package == BUMP);
                effect.package != BUMP || count <= heads
            });
        } else {
            let knobs = BTreeMap::from([
                ("amount".to_owned(), 22.0),
                ("lens".to_owned(), 30.0),
                ("length".to_owned(), 200.0),
                ("drift".to_owned(), 60.0),
                ("bpm".to_owned(), (60.0 / gap.max(0.25)).min(240.0)),
            ]);
            effects.push(effect_of(HIT, &knobs));
        }
        Ok(())
    })?;
    Ok(found)
}

/// Takes away what an earlier edit of any style put on: its words and its
/// cuts, and a picture it cut up on the beat is in one piece again.
pub(crate) fn clear(run: &mut Run<'_>) -> Result<(), ApiError> {
    let end = |item: &dm::Item| item.start + item.len;
    let mut old: Vec<ItemId> = Vec::new();
    let mut carried: Vec<(concat_doc::model::LaneId, Tick, Tick)> = Vec::new();
    for (id, item) in run.document.items.iter() {
        let name = item.name.as_str();
        let carries = [CARRIED, football::CARRIED].contains(&name);
        if carries {
            carried.push((item.lane, item.start, end(item)));
        }
        if carries || [NAME, football::NAME].contains(&name) {
            old.push(id);
        }
    }
    if old.is_empty() {
        return Ok(());
    }
    carried.sort_by_key(|(_, start, _)| *start);
    let mut grown: Vec<(ItemId, f64)> = Vec::new();
    for (id, item) in run.document.items.iter() {
        if old.contains(&id) {
            continue;
        }
        let mut to = end(item);
        for (lane, start, end) in &carried {
            if *lane == item.lane && *start == to {
                to = *end;
            }
        }
        if to > end(item) {
            grown.push((id, (to - end(item)).display_seconds()));
        }
    }
    run.put(Doc::RemoveClips {
        items: old,
        ripple: false,
    })?;
    for (id, more) in grown {
        run.trim(id, wire::TrimEdge::End, more)?;
    }
    Ok(())
}

fn named(run: &mut Run<'_>, id: ItemId) -> Result<(), ApiError> {
    called(run, id, NAME)
}

pub(crate) fn called(run: &mut Run<'_>, id: ItemId, name: &str) -> Result<(), ApiError> {
    run.put(Doc::UpdateClip {
        item: id,
        patch: ItemPatch {
            name: Some(name.to_owned()),
            ..ItemPatch::default()
        },
    })?;
    Ok(())
}

/// What is before the foe: the screen the words are on, black, or with
/// `shade` their silhouette, black on a red light. Both are the foe's own
/// picture filled in, so there is no hole in the lane, and both are named,
/// so the next mixtape takes them away.
fn curtain(run: &mut Run<'_>, id: ItemId, shade: bool, time: f64) -> Result<(), ApiError> {
    fill(run, id)?;
    run.put(Doc::UpdateClip {
        item: id,
        patch: ItemPatch {
            name: Some(NAME.to_owned()),
            muted: Some(true),
            effects: Some(Vec::new()),
            ..ItemPatch::default()
        },
    })?;
    let paint = |run: &mut Run<'_>, id: ItemId, package: &str, knobs: &[(&str, f64)]| {
        let knobs = knobs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), *value))
            .collect();
        run.chain(id, |effects| {
            *effects = vec![effect_of(package, &knobs)];
            Ok(())
        })
    };
    let item = run
        .document
        .items
        .get(id)
        .cloned()
        .ok_or_else(|| ApiError::failed("a piece is gone"))?;
    if !shade {
        return paint(run, id, SILHOUETTE, &[]);
    }
    // Nobody to cut out: the picture itself, almost gone in the dark.
    if crate::heads::on_frame(run.dirs, &run.document, &item, time * 0.2).is_none() {
        return paint(
            run,
            id,
            GRADE,
            &[
                ("exposure", -2.2),
                ("contrast", 45.0),
                ("saturation", -100.0),
            ],
        );
    }
    let figure = run.copy_over(id, None, Some(wire::Subject::Person))?;
    paint(run, figure, SILHOUETTE, &[])?;
    named(run, figure)?;
    paint(
        run,
        id,
        SILHOUETTE,
        &[("light", 100.0), ("second", 0.0), ("blend", 100.0)],
    )
}

/// Makes the edit; what is worth saying about it.
pub(crate) fn make(run: &mut Run<'_>, ask: &Mixtape) -> Result<String, ApiError> {
    let range = |name: &str, value: Option<f64>, low: f64, high: f64| match value {
        Some(v) if !(v.is_finite() && v >= low && v <= high) => Err(ApiError::invalid(format!(
            "{name} is {low} to {high}, not {v}"
        ))),
        _ => Ok(()),
    };
    range("length", ask.length, 4.0, 600.0)?;
    range("intensity", ask.intensity, 0.0, 100.0)?;
    range("motion_blur", ask.motion_blur, 0.0, 200.0)?;
    let every = ask.flash_every.unwrap_or(4) as usize;
    if every == 1 || every > 16 {
        return Err(ApiError::invalid("flash_every is 0, or 2 to 16"));
    }
    let letters: Vec<char> = ask
        .answer
        .iter()
        .flat_map(|word| word.trim().chars())
        .collect();
    if letters.len() > 8 {
        return Err(ApiError::invalid("the answer has up to 8 letters"));
    }
    let foe_words = ask
        .foe_words
        .as_deref()
        .map(str::trim)
        .filter(|words| !words.is_empty())
        .unwrap_or(APPEARED);
    if foe_words.chars().count() > 80 {
        return Err(ApiError::invalid("the foe's words have up to 80 letters"));
    }
    let power = ask.intensity.unwrap_or(60.0) / 100.0;
    clear(run)?;
    let song = song(run, ask.song.as_deref())?;
    let clips = beats::pictures(&run.document, song.id)?;
    let moves = |run: &Run<'_>, id: ItemId| {
        run.document
            .items
            .get(id)
            .is_some_and(|item| beats::is_video(&run.document, item))
    };

    // Who is asked about: the stills, or else the first clips there are.
    let stills: Vec<(ItemId, TickLen)> = clips
        .iter()
        .copied()
        .filter(|(id, _)| !moves(run, *id))
        .collect();
    let films = clips.len() - stills.len();
    // Somebody not seen yet is kept back for the second wave, when there
    // are enough to ask about without them.
    let kept = usize::from(ask.second_wave && stills.len() > 2);
    let mut cast: Vec<(ItemId, TickLen)> = if ask.no_intro {
        Vec::new()
    } else if stills.is_empty() {
        clips
            .iter()
            .copied()
            .take(if clips.len() > 4 {
                3
            } else {
                clips.len().min(2)
            })
            .collect()
    } else {
        let asked = &stills[..stills.len() - kept];
        let most = if films == 0 {
            stills.len().div_ceil(2).min(4)
        } else {
            5
        };
        if asked.len() > most && !ask.no_head_bump {
            // More than are shown: those with a head to nod come first, all
            // in the order they are in.
            let (mut with, mut without) = (Vec::new(), Vec::new());
            for (at, one) in asked.iter().enumerate() {
                let nods =
                    at < LOOKED
                        && run.document.items.get(one.0).is_some_and(|item| {
                            crate::heads::has_head(run.dirs, &run.document, item)
                        });
                if nods { &mut with } else { &mut without }.push((at, *one));
            }
            with.extend(without);
            with.truncate(most);
            with.sort_by_key(|(at, _)| *at);
            with.into_iter().map(|(_, one)| one).collect()
        } else {
            asked.iter().copied().take(most).collect()
        }
    };
    let room = song.drop;
    if room < ANSWER {
        cast.clear();
    }
    let mut shows = if cast.is_empty() {
        0
    } else {
        cast.len().saturating_sub(1).max(1)
    };
    while shows > 0 && shows * EACH + ANSWER > room {
        shows -= 1;
    }
    let before = if cast.is_empty() {
        0
    } else {
        shows * EACH + ANSWER
    };
    let first = song.drop - before;
    // Who the second wave is about: the still kept back, or a clip nobody
    // was asked about, or the first of those that were.
    let foe = ask.second_wave.then(|| {
        let known = |one: &&(ItemId, TickLen)| cast.iter().any(|(id, _)| *id == one.0);
        let from = if stills.is_empty() { &clips } else { &stills };
        if kept > 0 {
            from[from.len() - 1]
        } else {
            *from.iter().find(|one| !known(one)).unwrap_or(&from[0])
        }
    });

    // From the first beat used to the end, on frames.
    let origin = run
        .document
        .items
        .get(song.id)
        .map(|item| item.start)
        .unwrap_or(Tick::ZERO);
    let rate = beats::rate_of(&run.document, song.id);
    let skip = song.beats[first].0;
    let drop_in = song.beats[song.drop].0 - skip;
    let left = song.whole - skip;
    let wanted = ask.length.unwrap_or_else(|| {
        // Two or three shots of each clip, and no more than a short is.
        let mut shots = (clips.len() * 3).clamp(16, 40) as f64;
        if foe.is_some() {
            shots += (2 * EACH + FOE) as f64;
        }
        (drop_in + shots * song.gap + 0.8).min(40.0)
    });
    let whole = wanted.min(left);
    if whole < drop_in + 2.0 * song.gap {
        return Err(ApiError::invalid(format!(
            "{whole:.1} seconds end before the drop has begun: at least {:.1} are needed",
            drop_in + 4.0 * song.gap
        )));
    }
    let on = |at: f64| {
        let at = tick(at) + (origin - Tick::ZERO);
        rate.snap(at, Snap::Nearest).unwrap_or(at)
    };
    let end = on(whole);
    let beat = |index: usize| on(song.beats[index].0 - skip);
    let slot = |from: Tick, to: Tick, power: f64| {
        (to - from).to_len().map(|len| Slot {
            start: from,
            len,
            power,
        })
    };

    let over = song.beats.partition_point(|beat| beat.0 - skip < whole);
    let wave = foe.and_then(|(_, len)| {
        let most = (long(len) / song.gap + 0.05) as usize;
        second(&song.beats, song.drop, over, most)
    });

    // -- where every picture goes --
    let mut pieces: Vec<Piece> = Vec::new();
    let mut intro: Vec<Tick> = Vec::new();
    let mut lacking = false;
    // The starts of the pieces that are the other way round, and of those
    // that carry on the one before.
    let mut turned: Vec<Tick> = Vec::new();
    let mut carried: Vec<Tick> = Vec::new();
    // A picture from one beat to another, in one piece or mirrored on every
    // beat; whether there was enough of it.
    let mut hold = |pieces: &mut Vec<Piece>,
                    (item, len): (ItemId, TickLen),
                    part: i64,
                    beats: std::ops::Range<usize>| {
        let start = beat(beats.start);
        let Some(whole) = (beat(beats.end) - start).to_len() else {
            return true;
        };
        let films = moves(run, item);
        // Back and forth over a clip shown twice: each its own part.
        let spare = (len.dur() - whole.dur()).max(concat_doc::TickDur::ZERO);
        let from = concat_doc::TickDur::new(spare.get() / 3 * if films { part % 3 } else { 0 });
        let step = if ask.mirror { 1 } else { beats.len() };
        let mut enough = true;
        for (count, at) in beats.clone().step_by(step).enumerate() {
            let (a, b) = (beat(at), beat((at + step).min(beats.end)));
            // A still is the same all through; a film goes on.
            let into = if films {
                from + (a - start)
            } else {
                concat_doc::TickDur::ZERO
            };
            let wanted = b - a;
            let held = wanted.min(len.dur() - into);
            enough &= held >= wanted;
            let Some(len) = held.to_len() else { continue };
            pieces.push(Piece {
                item,
                from: into,
                start: a,
                len,
            });
            if count > 0 {
                carried.push(a);
            }
            if count % 2 == 1 {
                turned.push(a);
            }
        }
        enough
    };
    if before > 0 {
        let mut at = first;
        for show in 0..=shows {
            let beats = if show == shows { ANSWER } else { EACH };
            let which = if show == shows {
                cast.len() - 1
            } else {
                show % cast.len().saturating_sub(1).max(1)
            };
            lacking |= !hold(&mut pieces, cast[which], show as i64, at..at + beats);
            intro.push(beat(at));
            at += beats;
        }
    }
    if let (Some(foe), Some(wave)) = (foe, wave) {
        // Their picture first: a clip's first piece is the clip itself, and
        // the two before it are taken away by the next mixtape.
        lacking |= !hold(&mut pieces, foe, 0, wave.foe..wave.drop);
        for (from, to) in [(wave.screen, wave.shade), (wave.shade, wave.foe)] {
            if let Some(len) = (beat(to) - beat(from)).to_len() {
                lacking |= foe.1 < len;
                pieces.push(Piece {
                    item: foe.0,
                    from: concat_doc::TickDur::ZERO,
                    start: beat(from),
                    len: len.min(foe.1),
                });
            }
        }
    }
    let mut slots: Vec<Slot> = Vec::new();
    // For the start of each shot, beats since its drop, and whether it is
    // the second of two in one.
    let mut counted: BTreeMap<Tick, (usize, bool)> = BTreeMap::new();
    let halves = song.gap / 2.0 >= LEAST_HALF;
    let waves = match wave {
        Some(wave) => vec![(song.drop, wave.screen), (wave.drop, song.beats.len())],
        None => vec![(song.drop, song.beats.len())],
    };
    for (from, to) in waves {
        let places = cuts(&song.beats, from, to, ask.pace, halves, |at| {
            song.between(at)
        });
        let place = |(at, half): (usize, bool)| match song.beats.get(at + 1) {
            Some(next) if half => on((song.beats[at].0 + next.0) / 2.0 - skip),
            _ => beat(at),
        };
        for (index, cut) in places.iter().enumerate() {
            let start = place(*cut);
            if start >= end {
                break;
            }
            let to = match places.get(index + 1) {
                Some(next) => place(*next).min(end),
                None if to < song.beats.len() => beat(to).min(end),
                None => end,
            };
            // The last one runs out into the black.
            let last = to >= end || (end - to).display_seconds() < 0.9;
            let to = if last { end } else { to };
            let heard = song.beats[cut.0];
            let power = match *cut {
                // The drop has the best moment there is.
                (at, false) if at == from => 2.0,
                (_, half) => {
                    heard.1 * if half { 0.4 } else { 0.65 }
                        + if heard.2 && !half { 0.35 } else { 0.0 }
                }
            };
            slots.extend(slot(start, to, power));
            counted.insert(start, (cut.0 - from, cut.1));
            if last {
                break;
            }
        }
    }
    let reel: Vec<(ItemId, TickLen)> = {
        let rest: Vec<_> = clips
            .iter()
            .copied()
            .filter(|(id, _)| {
                let asked = || cast.iter().chain(foe.iter().filter(|_| wave.is_some()));
                moves(run, *id) || !asked().any(|(cast, _)| cast == id)
            })
            .collect();
        if rest.is_empty() { clips.clone() } else { rest }
    };
    // Nothing to show long enough for a place: the place is cut in two.
    let most = reel
        .iter()
        .map(|(_, len)| *len)
        .max()
        .ok_or_else(|| ApiError::invalid("there is nothing to edit"))?;
    let mut fits: Vec<Slot> = Vec::new();
    for one in slots {
        let mut from = one.start;
        let to = one.start + one.len;
        while from < to {
            let end = (from + most).min(to);
            fits.extend(slot(from, end, one.power));
            from = end;
        }
    }
    let mut known: BTreeMap<String, Action> = BTreeMap::new();
    for video in beats::videos(&run.document, song.id) {
        if let Some(action) = Action::known(run.dirs, Path::new(&video)) {
            known.insert(video, action);
        }
    }
    let plan = BeatPlan {
        shuffle: ask.shuffle,
        velocity: 50.0 * power,
        ..BeatPlan::default()
    };
    let dealt = beats::deal(&run.document, &fits, &reel, &known, &plan);
    if dealt.is_empty() {
        return Err(ApiError::invalid("no clip is long enough for a beat"));
    }
    pieces.extend(dealt);
    let used: Vec<ItemId> = pieces.iter().map(|piece| piece.item).collect();
    let spare: Vec<ItemId> = clips
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| !used.contains(id))
        .collect();
    if !spare.is_empty() {
        run.put(Doc::RemoveClips {
            items: spare,
            ripple: false,
        })?;
    }
    if let Some(len) = (end - origin).to_len()
        && let Some(item) = run.document.items.get(song.id)
    {
        let limit = (item.len.dur() - len.dur()).max(concat_doc::TickDur::ZERO);
        pieces.push(Piece {
            item: song.id,
            from: (tick(skip) - Tick::ZERO).min(limit),
            start: origin,
            len: len.min(item.len),
        });
    }
    let laid = run.put(Doc::LayPieces { pieces })?.selection;
    let mut shots: Vec<(ItemId, Tick, TickLen)> = laid
        .into_iter()
        .filter(|id| *id != song.id)
        .filter_map(|id| {
            let item = run.document.items.get(id)?;
            beats::is_picture(&run.document, item).then_some((id, item.start, item.len))
        })
        .collect();
    shots.sort_by_key(|(_, start, _)| *start);
    let falls = beat(song.drop);
    let again = wave.map(|wave| beat(wave.drop));

    // -- what every picture wears --
    let mut roll = Roll::new(ask.shuffle.wrapping_add(29));
    let mut heads = 0;
    let mut headless = 0;
    let grade = BTreeMap::from([
        ("temperature".to_owned(), 7600.0),
        ("saturation".to_owned(), -28.0),
        ("exposure".to_owned(), -0.35),
        ("contrast".to_owned(), 26.0),
        ("vignette".to_owned(), 22.0),
    ]);
    let mut free = origin;
    let mut deck = Deck::default();
    // White cuts so far, and whether the last cut was one.
    let (mut whites, mut was_white) = (0_usize, false);
    for (index, (id, start, len)) in shots.iter().copied().enumerate() {
        let item = run
            .document
            .items
            .get(id)
            .cloned()
            .ok_or_else(|| ApiError::failed("a piece is gone"))?;
        run.chain(id, |effects| {
            effects.retain(|effect| {
                ![BUMP, HIT, OLD_HIT, BLUR, football::ZOOM].contains(&effect.package.as_str())
                    && !football::is_look(effect)
            });
            lit_again(effects);
            Ok(())
        })?;
        if let Some(wave) = wave
            && (beat(wave.screen)..beat(wave.foe)).contains(&start)
        {
            curtain(run, id, start >= beat(wave.shade), long(len))?;
            continue;
        }
        if carried.contains(&start) {
            called(run, id, CARRIED)?;
        }
        fill(run, id)?;
        if turned.contains(&start) {
            // The frame as a mirror shows it: what was off to one side is
            // off to the other.
            let picture = run.document.items.get(id).map(|item| item.picture.clone());
            if let Some(off) = picture.map(|picture| picture.offset_x)
                && off.keys.is_empty()
                && off.value != 0.0
            {
                moved(run, id, (Some(-off.value), None))?;
            }
            run.put(Doc::UpdateClip {
                item: id,
                patch: ItemPatch {
                    flip_h: Some(!item.picture.flip_h),
                    ..ItemPatch::default()
                },
            })?;
        }
        let nods = wave.is_some_and(|wave| (beat(wave.foe)..beat(wave.drop)).contains(&start));
        if start < falls || nods {
            if !ask.no_head_bump {
                let preset = ask.head_bump.unwrap_or(BumpPreset::SideToSide);
                let found = nod(run, id, preset, song.gap)?;
                // A picture in pieces is one picture.
                match found {
                    _ if carried.contains(&start) => {}
                    true => heads += 1,
                    false => headless += 1,
                }
            }
            continue;
        }
        let time = long(len);
        if power > 0.0
            && beats::is_video(&run.document, &item)
            && time >= 0.18
            && let Some(curve) = beats::curve_for(&item, &[], power * 0.5)
        {
            run.put(Doc::SetClipSpeedCurve {
                item: id,
                curve: Some(curve),
                ripple: false,
            })?;
        }
        let knobs = BTreeMap::from([
            ("amount".to_owned(), 25.0 + power * 120.0),
            ("lens".to_owned(), 20.0 + 45.0 * power),
            // Over before the next one, however fast the song.
            ("length".to_owned(), (time * 700.0).clamp(80.0, 380.0)),
            ("seed".to_owned(), (index % 97 + 1) as f64),
            // A photo has nothing of its own that moves: it is pushed into.
            (
                "drift".to_owned(),
                if beats::is_video(&run.document, &item) {
                    25.0
                } else {
                    100.0
                },
            ),
        ]);
        run.chain(id, |effects| {
            effects.push(effect_of(HIT, &knobs));
            if ask.dark_look {
                effects.push(effect_of(GRADE, &grade));
            }
            Ok(())
        })?;
        run.blur(id, ask.motion_blur.unwrap_or(55.0))?;
        let drops = start == falls || again == Some(start);
        let (beats_in, half) = counted.get(&start).copied().unwrap_or((usize::MAX, true));
        let white = drops || every > 0 && !half && beats_in.is_multiple_of(every) && !was_white;
        if index == 0 {
            // Nothing before it to cut from.
            free = start;
            whites += 1;
            was_white = true;
            continue;
        }
        was_white = white;
        // Short ones come one after another with nothing between.
        let short = time.min(long(shots[index - 1].2)) < 0.7 * song.gap;
        if short && !white {
            continue;
        }
        // Who walks in before they are there.
        let rises = ask.cutouts
            && !drops
            && if white {
                whites % 2 == 1
            } else {
                every == 0 && beats_in % 4 == 2
            };
        whites += usize::from(white);
        let last = shots[index - 1].0;
        let exact = |run: &Run<'_>, lead: f64| {
            lead >= LEAD
                // Somebody has to be there, and large enough to be seen.
                && run.document.items.get(id).is_some_and(|item| {
                    crate::heads::on_frame(run.dirs, &run.document, item, time * 0.2)
                        .is_some_and(|head| head.2 > LARGE)
                })
        };
        // Not while the cut before is still going on.
        let lead = (long(shots[index - 1].2) * 0.8)
            .min(0.42)
            .min((start - free).display_seconds());
        let can = ask.cutouts && !drops && exact(run, lead);
        let mut package = if white {
            FLASH
        } else if rises && can {
            RISE
        } else {
            deck.next(&mut roll, |package| match package {
                // Blind, it is a zoom into nothing.
                FACE => run.faces(last, id, length_of(FACE)).is_some(),
                // With the cutouts on it is an exact one or none.
                RISE => can || !ask.cutouts,
                _ => true,
            })
        };
        if can && (rises || package == RISE) {
            let ways = [
                ComesFrom::Below,
                ComesFrom::Front,
                ComesFrom::Below,
                ComesFrom::Left,
                ComesFrom::Right,
            ];
            let from = ways[roll.below(ways.len())];
            match run.cutout_in(id, lead, from, 100.0, false, wire::Subject::Person) {
                Ok(copy) => {
                    named(run, copy)?;
                    if !white {
                        deck.last = RISE;
                        free = start;
                        continue;
                    }
                }
                Err(_) if white => {}
                Err(_) => package = CUTS[0],
            }
        }
        let gap = long(shots[index - 1].2).min(time);
        let mut span = length_of(package).min(gap * 0.95);
        if drops {
            span = 0.6_f64.min(time);
        }
        let mut from = start - (tick(span * landing(package)) - Tick::ZERO);
        // One at a time: the last has to be over.
        if from < free {
            from = free;
            span = (start - from).display_seconds() / landing(package).max(0.05);
        }
        if span < 0.1 {
            continue;
        }
        let mut params = BTreeMap::new();
        if package == FACE {
            params = run.faces(shots[index - 1].0, id, span).unwrap_or_default();
        }
        if package == "overflow.whip-cut" || package == "overflow.card-cut" {
            params.insert(
                "way".to_owned(),
                roll.below(if package == "overflow.card-cut" { 2 } else { 4 }) as f64,
            );
        }
        if drops {
            params.insert("fade".to_owned(), 70.0);
        }
        let made = run.transition(package, from.display_seconds(), span, &params)?;
        named(run, made)?;
        free = from + (tick(span) - Tick::ZERO);
    }

    // -- the words --
    let begin = origin.display_seconds();
    let drop_at = falls.display_seconds();
    let answer_at = intro.last().map_or(drop_at, |at| at.display_seconds());
    let clean = |text: &Option<String>| {
        text.as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    if let Some(question) = clean(&ask.question)
        && before > 0
    {
        if question.chars().count() > 80 {
            return Err(ApiError::invalid("the question has up to 80 letters"));
        }
        let to = if letters.is_empty() {
            drop_at
        } else {
            answer_at
        };
        let made = run.words(&question, (begin, to), TextLook::Meme, None)?;
        named(run, made)?;
    }
    if !letters.is_empty() && before > 0 {
        let step = (drop_at - answer_at) / letters.len().max(ANSWER) as f64;
        for at in 0..letters.len() {
            let word: String = letters[..=at].iter().collect();
            let from = answer_at + step * at as f64;
            let to = if at + 1 == letters.len() {
                drop_at
            } else {
                from + step
            };
            let made = run.words(&word, (from, to), TextLook::Big, None)?;
            named(run, made)?;
        }
    }
    if let Some(wave) = wave {
        let to = (beat(wave.screen), beat(wave.shade));
        let screen = (to.0.display_seconds(), to.1.display_seconds());
        let made = run.words(foe_words, screen, TextLook::Meme, Some(0.0))?;
        named(run, made)?;
    }
    if let Some(tag) = clean(&ask.tag) {
        if tag.chars().count() > 24 {
            return Err(ApiError::invalid("the tag has up to 24 letters"));
        }
        let made = run.words(
            &tag,
            (drop_at, (drop_at + song.gap).min(end.display_seconds())),
            TextLook::Tag,
            None,
        )?;
        run.chain(made, |effects| {
            effects.push(effect_of("overflow.pixel-melt", &BTreeMap::new()));
            Ok(())
        })?;
        named(run, made)?;
    }

    // -- out into the black, the song with it --
    if let Some((id, start, len)) = shots.last().copied() {
        let over = (long(len) * 0.8).min(0.9);
        let whole = long(len);
        for (at, value) in [((whole - over) / whole, 1.0), (1.0, 0.0)] {
            run.wire(&wire::Command::SetClipKey {
                clip_id: id.to_string(),
                property: wire::KeyProperty::Opacity,
                at,
                value,
                ease: [0.42, 0.0, 0.58, 1.0],
            })?;
        }
        let _ = start;
    }
    run.put(Doc::UpdateClip {
        item: song.id,
        patch: ItemPatch {
            fade_out: Some(tick(0.8) - Tick::ZERO),
            ..ItemPatch::default()
        },
    })?;

    // A picture mirrored on the beat is one shot, however many pieces.
    let shown = shots
        .iter()
        .map(|(_, start, _)| *start)
        .filter(|start| !carried.contains(start));
    let mut said = format!(
        "{} shots, {} of them before the drop at {:.2} s; {:.1} s in all, a beat every {:.2} s",
        shown.clone().count(),
        shown.filter(|start| *start < falls).count(),
        drop_at,
        whole,
        song.gap
    );
    if headless > 0 {
        said.push_str(&format!(
            "; no head was found in {headless} of the {} pictures that should nod: give each its place with head_bump, or look through a video with clips.heads first",
            heads + headless
        ));
    }
    if before == 0 && !ask.no_intro {
        said.push_str("; the song drops too early for a question before it");
    }
    if let Some(wave) = wave {
        said.push_str(&format!(
            "; a second wave from {:.2} s, its drop at {:.2} s",
            beat(wave.screen).display_seconds(),
            beat(wave.drop).display_seconds()
        ));
    } else if ask.second_wave {
        said.push_str(&format!(
            "; no room for a second wave: it needs {} beats after the drop, and there are {}",
            2 * WAVE + 2 * EACH + ANSWER,
            over - song.drop
        ));
    }
    if lacking {
        said.push_str("; a picture before the drop is shorter than its place: make it longer");
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Beats half a second apart, a bar every four, as hard as `force` says.
    fn beats(count: usize, force: impl Fn(usize) -> f64) -> Vec<(f64, f64, bool)> {
        (0..count)
            .map(|at| (at as f64 * 0.5, force(at), at % 4 == 0))
            .collect()
    }

    #[test]
    fn the_second_drop_is_on_a_bar_where_the_song_grows() {
        let song = beats(64, |at| if (28..40).contains(&at) { 0.1 } else { 0.8 });
        assert_eq!(
            second(&song, 12, 60, 10),
            Some(Wave {
                screen: 28,
                shade: 30,
                foe: 32,
                drop: 40
            })
        );
        // A picture too short to be held for eight beats is held for four.
        let short = second(&song, 12, 60, 4).expect("there is room");
        assert_eq!((short.drop - short.foe, short.drop % 4), (ANSWER, 0));
    }

    #[test]
    fn the_shots_go_as_the_song_does() {
        // Two loud bars, a quiet one, a loud one.
        let song = beats(20, |at| if (12..16).contains(&at) { 0.2 } else { 0.8 });
        let at = |pace, halves, drum: fn(usize) -> Option<bool>| {
            cuts(&song, 4, 20, pace, halves, drum)
                .into_iter()
                .map(|(at, half)| at as f64 + if half { 0.5 } else { 0.0 })
                .collect::<Vec<_>>()
        };
        let every: Vec<f64> = (4..20).map(f64::from).collect();
        assert_eq!(at(Pace::Beat, true, |_| Some(true)), every);
        let two: Vec<f64> = (2..10).map(|at| f64::from(at) * 2.0).collect();
        assert_eq!(at(Pace::TwoBeats, true, |_| Some(true)), two);
        // Nobody has heard the drums: the end of every other bar is split.
        let quiet = [12.0, 14.0];
        let wanted = |halves: [f64; 2]| {
            let mut all: Vec<f64> = (4..12).chain(16..20).map(f64::from).collect();
            all.extend(quiet.iter().chain(&halves));
            all.sort_by(f64::total_cmp);
            all
        };
        assert_eq!(at(Pace::Song, true, |_| None), wanted([11.5, 19.5]));
        // Somebody has: where they hit, and nowhere else.
        let hit = |at| Some(at == 6 || at == 17 || at == 13);
        assert_eq!(at(Pace::Song, true, hit), wanted([6.5, 17.5]));
        // Too fast a song to cut its beats in two.
        assert_eq!(at(Pace::Song, false, hit).len(), 14);
    }

    #[test]
    fn every_cut_is_seen_before_one_comes_again() {
        let mut roll = Roll::new(3);
        let mut deck = Deck::default();
        let all: Vec<&str> = (0..24).map(|_| deck.next(&mut roll, |_| true)).collect();
        for eight in all.chunks(CUTS.len()) {
            let seen: std::collections::BTreeSet<&&str> = eight.iter().collect();
            assert!(seen.len() >= CUTS.len() - 1, "{eight:?}");
        }
        // And not one twice running, nor one that does not fit.
        let some: Vec<&str> = (0..40)
            .map(|_| deck.next(&mut roll, |cut| cut != FACE && cut != RISE))
            .collect();
        assert!(
            all.windows(2)
                .chain(some.windows(2))
                .all(|two| two[0] != two[1])
        );
        assert!(!some.contains(&FACE) && !some.contains(&RISE));
    }

    #[test]
    fn there_is_no_second_wave_without_shots_on_both_sides_of_it() {
        let song = beats(64, |_| 0.5);
        let least = 2 * WAVE + 2 * EACH + ANSWER;
        assert_eq!(second(&song, 8, 8 + least - 1, 10), None);
        let wave = second(&song, 8, 8 + least, 10).expect("just enough");
        assert_eq!((wave.screen, wave.drop), (8 + WAVE, 8 + least - WAVE));
        // More beats asked for than the song has.
        assert!(second(&song, 60, 200, 10).is_none());
    }
}
