// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The bridge's `football`: a whole edit in the football style, out of the
//! clips and the song on the timeline.
//!
//! The shape is measured off six references, two of them lessons. Before
//! the drop there is one thing to watch: the goal, as it was filmed, or a
//! photo a beat, each pulled out of all through its beat, the last four
//! before the drop out of a red flash and into grey. From the drop on there
//! is a shot a beat, and every shot goes there and back: the picture plays
//! forward for half of the beat and backwards for the other half, while the
//! zoom goes in and out again (or out and in), fast at both cuts and almost
//! still between. The shots take the two ways in turn, so that the camera
//! goes on over the cut the way it was going. The picture ends on a cut, and
//! the song goes on for a second over the black.
//!
//! The way back is a file of its own, as a reverse always is here (see
//! `concat_host::reverse`). Which ones an edit needs is known only once it
//! is laid out, so [`crate::Request::BridgePrepare`] lays it out on a copy
//! and writes them; without them a video plays its beat forward.

use std::collections::BTreeMap;
use std::path::Path;

use concat_doc::commands::{Command as Doc, Framing, ItemPatch, Piece};
use concat_doc::model::{self as dm, ItemId};
use concat_doc::{Snap, Tick, TickDur, TickLen};
use concat_footage::action::Action;
use concat_host::media;
use serde::{Deserialize, Serialize};

use crate::ApiError;
use crate::beats::{self, Roll, tick};
use crate::bridge::{BLUR, Run, TextLook, effect_of, finite};
use crate::heads::BUMP;
use crate::mixtape::{self, HIT, OLD_HIT};

/// What a clip this made is called, so the next one takes it away again.
pub(crate) const NAME: &str = "Football";
/// What a piece that carries on the shot before it is called: the next edit
/// makes the shot whole again.
pub(crate) const CARRIED: &str = "Football back";
/// The zoom there and back.
pub(crate) const ZOOM: &str = "overflow.bouncy-zoom";
const GRADE: &str = "concat.adjust";
const FLASH: &str = "overflow.white-hit";
/// Shots after the drop when nobody says how long: four bars.
const SHOTS: usize = 16;
/// Beats of photos before the drop, the last of them the build.
const PHOTOS: usize = 12;
const BUILD: usize = 4;
/// The fewest beats before a drop that are worth having.
const LEAST: usize = 4;
/// Seconds of the goal before the drop at most.
const GOAL: f64 = 7.0;
/// Seconds of black at the end.
const BLACK: f64 = 1.4;

/// The colours of the style, and how dark the build before the drop is.
const LOOK: [(&str, f64); 3] = [("contrast", 14.0), ("sharpen", 25.0), ("vignette", 18.0)];
const DIM: f64 = -0.25;

/// Whether an effect is the colours an earlier football edit put on.
pub(crate) fn is_look(effect: &dm::Effect) -> bool {
    let at = |name: &str| effect.params.get(name).and_then(|param| param.value);
    let grey = effect
        .params
        .get("saturation")
        .is_some_and(|param| param.keys.len() == 2);
    effect.package == GRADE
        && (LOOK.iter().all(|(name, value)| at(name) == Some(*value))
            || (at("exposure") == Some(DIM) && grey))
}

/// Which way the zoom of a shot goes.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoomWay {
    /// In and back, then out and back, in turn.
    #[default]
    InTurn,
    /// Always in and back.
    In,
    /// Always out and back.
    Out,
}

/// A football edit. Everything may be left out.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Football {
    /// The song's clip; the longest sound when left out. It has to have been
    /// listened to with `beats.find`.
    pub song: Option<String>,
    /// Words on a white strip at the top until the drop.
    pub caption: Option<String>,
    /// The editor's name, on the black at the end.
    pub tag: Option<String>,
    /// How long the whole edit is; from the song when left out.
    pub length: Option<f64>,
    /// How far the zooms go, 0 to 100; 50 when left out.
    pub intensity: Option<f64>,
    /// Which way they go.
    pub zoom: ZoomWay,
    /// Motion blur, 0 to 200; 150 when left out, 0 for none.
    pub motion_blur: Option<f64>,
    /// Light that comes up at every cut, 0 to 100; 30 when left out.
    pub light: Option<f64>,
    /// Videos play only forward.
    pub no_reverse: bool,
    /// Straight in at the drop.
    pub no_intro: bool,
    /// No red flashes and grey over the last four photos before the drop.
    pub no_build: bool,
    /// Now and then a beat has two shots.
    pub doubles: bool,
    /// Every fourth shot flickers grey.
    pub strobe: bool,
    /// The colours as they are: no contrast, sharpness or dark corners.
    pub no_look: bool,
    /// Another number, another choice of moments and order.
    pub shuffle: u32,
}

/// The way back of a shot: which stretch of which file.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Back {
    pub(crate) media: String,
    pub(crate) start: f64,
    pub(crate) covered: f64,
}

/// One shot, from a clip.
struct Shot {
    item: ItemId,
    start: Tick,
    len: TickLen,
    /// The first of those before the drop is 0; none after it.
    before: Option<usize>,
    /// A photo pulled out of before the drop.
    pulled: bool,
    /// Into grey out of red.
    build: bool,
}

/// What a piece laid at a time is of its shot.
struct Part {
    shot: usize,
    /// How much of the shot has played by then.
    played: TickDur,
    back: Option<Back>,
}

fn long(len: TickLen) -> f64 {
    len.dur().display_seconds()
}

/// Where in a clip a shot of `len` seconds is best taken from: where most
/// happens at `peak` of it, away from what was `taken` before.
fn moment(
    item: &dm::Item,
    len: f64,
    peak: f64,
    action: Option<&Action>,
    taken: &[(f64, f64)],
    roll: Option<&mut Roll>,
) -> TickDur {
    let whole = item.len.dur().display_seconds();
    let room = (whole - len).max(0.0);
    let steps = (room / 0.1).ceil().clamp(0.0, 240.0) as usize;
    let mut noise = roll;
    let mut best = (f64::MIN, 0.0);
    for step in 0..=steps {
        let from = room * step as f64 / steps.max(1) as f64;
        let crowd = taken
            .iter()
            .map(|(a, b)| ((from + len).min(*b) - from.max(*a)).max(0.0) / len.max(1e-6))
            .fold(0.0, f64::max);
        let worth = tick(len.min(whole))
            .checked_since(Tick::ZERO)
            .and_then(TickDur::to_len)
            .zip(action)
            .and_then(|(span, action)| {
                let (a, b) = beats::source_of(item, tick(from) - Tick::ZERO, span)?;
                Some(f64::from(action.worth(a.min(b), (b - a).abs(), peak)))
            })
            .unwrap_or(0.4);
        let score = worth - 1.2 * crowd + noise.as_mut().map_or(0.0, |roll| 0.3 * roll.share());
        if score > best.0 + 1e-9 {
            best = (score, from);
        }
    }
    tick(best.1) - Tick::ZERO
}

/// The clips' own order, or another one for another `seed`.
fn dealt(mut clips: Vec<(ItemId, TickLen)>, roll: &mut Roll, seed: u32) -> Vec<(ItemId, TickLen)> {
    if seed > 0 {
        for at in (1..clips.len()).rev() {
            clips.swap(at, roll.below(at + 1));
        }
    }
    clips
}

/// Makes the edit; what is worth saying about it.
pub(crate) fn make(run: &mut Run<'_>, ask: &Football) -> Result<String, ApiError> {
    for (name, value, low, high) in [
        ("length", ask.length, 4.0, 600.0),
        ("intensity", ask.intensity, 0.0, 100.0),
        ("motion_blur", ask.motion_blur, 0.0, 200.0),
        ("light", ask.light, 0.0, 100.0),
    ] {
        if let Some(value) = value {
            finite(name, value, low, high)?;
        }
    }
    let words = |text: &Option<String>, name: &str, most: usize| {
        let text = text
            .as_deref()
            .map(str::trim)
            .unwrap_or_default()
            .to_owned();
        if text.chars().count() > most {
            return Err(ApiError::invalid(format!(
                "the {name} has up to {most} letters"
            )));
        }
        Ok((!text.is_empty()).then_some(text))
    };
    let caption = words(&ask.caption, "caption", 80)?;
    let tag = words(&ask.tag, "tag", 24)?;
    let power = ask.intensity.unwrap_or(50.0) / 100.0;

    mixtape::clear(run)?;
    let song = mixtape::song(run, ask.song.as_deref())?;
    let clips = beats::pictures(&run.document, song.id)?;
    let (films, photos): (Vec<_>, Vec<_>) = clips.iter().copied().partition(|(id, _)| {
        run.document
            .items
            .get(*id)
            .is_some_and(|item| beats::is_video(&run.document, item))
    });
    let mut roll = Roll::new(ask.shuffle.wrapping_add(53));

    // -- what is before the drop, in beats --
    let mut goal: Vec<(ItemId, usize)> = Vec::new();
    let mut shown = 0;
    if !ask.no_intro && song.drop >= LEAST {
        let most = ((GOAL / song.gap) as usize).clamp(LEAST, song.drop);
        for (id, len) in &films {
            let beats = ((long(*len) / song.gap + 0.05) as usize).min(most - shown);
            // Something has to be left for after the drop.
            if beats == 0 || goal.len() + 1 >= clips.len() {
                continue;
            }
            goal.push((*id, beats));
            shown += beats;
            if shown >= LEAST {
                break;
            }
        }
        if shown < LEAST {
            goal.clear();
            shown = 0;
        }
    }
    let photos_first = !ask.no_intro && goal.is_empty() && photos.len() > 1;
    if photos_first {
        shown = [PHOTOS, 8, LEAST]
            .into_iter()
            .find(|beats| *beats <= song.drop && *beats <= photos.len() * 2)
            .or((song.drop >= LEAST).then_some(LEAST))
            .unwrap_or(0);
    }
    let build = if photos_first && shown >= 2 * BUILD && !ask.no_build {
        BUILD
    } else {
        0
    };
    let first = song.drop - shown;

    // -- the times, on frames --
    let origin = run
        .document
        .items
        .get(song.id)
        .map_or(Tick::ZERO, |item| item.start);
    let rate = beats::rate_of(&run.document, song.id);
    let skip = song.beats[first].0;
    let drop_in = song.beats[song.drop].0 - skip;
    let left = song.whole - skip;
    let on = |at: f64| {
        let at = tick(at) + (origin - Tick::ZERO);
        rate.snap(at, Snap::Nearest).unwrap_or(at)
    };
    // The beat after which the picture is over: the last one there is room
    // for the black after, or with none such the last one there is.
    let wanted = ask.length.map_or(left, |length| length.min(left));
    let last = song.beats.len() - 1;
    let fits = |black: f64| {
        (song.drop + 1..=last)
            .rev()
            .find(|at| song.beats[*at].0 - skip + black <= wanted + 0.05)
    };
    let mut over = fits(BLACK).or_else(|| fits(0.0)).ok_or_else(|| {
        ApiError::invalid(format!(
            "{wanted:.1} seconds end before the drop has begun: at least {:.1} are needed",
            drop_in + 4.0 * song.gap + BLACK
        ))
    })?;
    if ask.length.is_none() {
        over = over.min(song.drop + SHOTS);
    }
    let beat = |index: usize| on(song.beats[index].0 - skip);
    let end = beat(over);
    let whole = (song.beats[over].0 - skip + BLACK).min(left);

    // -- which picture is where --
    let mut shots: Vec<Shot> = Vec::new();
    let mut add = |item: ItemId, from: Tick, to: Tick, before: Option<usize>, pulled, build| {
        if let Some(len) = (to - from).to_len() {
            shots.push(Shot {
                item,
                start: from,
                len,
                before,
                pulled,
                build,
            });
        }
    };
    let mut used: Vec<ItemId> = Vec::new();
    let mut at = first;
    for (index, (id, beats)) in goal.iter().enumerate() {
        add(*id, beat(at), beat(at + beats), Some(index), false, false);
        used.push(*id);
        at += beats;
    }
    if photos_first && shown > 0 {
        // Enough of them, and those after the drop are others.
        let cast = if photos.len() >= 6 {
            &photos[..photos.len().div_ceil(2)]
        } else {
            &photos[..]
        };
        let cast = dealt(cast.to_vec(), &mut roll, ask.shuffle);
        for index in 0..shown {
            let at = first + index;
            let id = cast[index % cast.len()].0;
            let build = index + build >= shown;
            add(id, beat(at), beat(at + 1), Some(index), true, build);
        }
        if photos.len() >= 6 {
            used.extend(cast.iter().map(|(id, _)| *id));
        }
    }
    let reel: Vec<(ItemId, TickLen)> = clips
        .iter()
        .copied()
        .filter(|(id, _)| !used.contains(id))
        .collect();
    let reel = dealt(
        if reel.is_empty() { clips.clone() } else { reel },
        &mut roll,
        ask.shuffle,
    );
    let mut next = 0;
    for at in song.drop..over {
        let (from, to) = (beat(at), beat(at + 1));
        let middle = from + TickDur::new((to - from).get() / 2);
        let cuts = if ask.doubles && (at - song.drop) % 6 == 5 {
            vec![from, rate.snap(middle, Snap::Nearest).unwrap_or(middle), to]
        } else {
            vec![from, to]
        };
        for two in cuts.windows(2) {
            add(
                reel[next % reel.len()].0,
                two[0],
                two[1],
                None,
                false,
                false,
            );
            next += 1;
        }
    }

    // -- which moments, there and back --
    let mut known: BTreeMap<String, Action> = BTreeMap::new();
    for video in beats::videos(&run.document, song.id) {
        if let Some(action) = Action::known(run.dirs, Path::new(&video)) {
            known.insert(video, action);
        }
    }
    let mut taken: BTreeMap<ItemId, Vec<(f64, f64)>> = BTreeMap::new();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut parts: BTreeMap<Tick, Part> = BTreeMap::new();
    let mut forward = 0;
    for (index, shot) in shots.iter().enumerate() {
        let item = run
            .document
            .items
            .get(shot.item)
            .cloned()
            .ok_or_else(|| ApiError::failed("a clip is gone"))?;
        let film = beats::is_video(&run.document, &item);
        let mut put = |from: TickDur, played: TickDur, len: TickLen, back: Option<Back>| {
            pieces.push(Piece {
                item: shot.item,
                from,
                start: shot.start + played,
                len,
            });
            parts.insert(
                shot.start + played,
                Part {
                    shot: index,
                    played,
                    back,
                },
            );
        };
        // The way there is a frame longer than the way back, never shorter,
        // so that the copy has all of it.
        let middle = shot.start + TickDur::new(shot.len.get() / 2);
        let middle = rate
            .frame_at(middle)
            .and_then(|frame| match rate.frame_start(frame)? {
                start if start == middle => Some(start),
                _ => rate.frame_start(frame + 1),
            })
            .unwrap_or(middle);
        let halves = (middle - shot.start)
            .to_len()
            .zip((shot.start + shot.len - middle).to_len());
        let turns = film && shot.before.is_none() && !ask.no_reverse;
        let span = match halves {
            Some((there, _)) if turns => there,
            _ => shot.len,
        };
        let from = if film {
            let taken = taken.entry(shot.item).or_default();
            // The goal goes in just before the drop.
            let peak = if shot.before.is_some() { 0.8 } else { 0.5 };
            let action = beats::file_of(&run.document, &item).and_then(|file| known.get(file));
            let dice = (ask.shuffle > 0).then_some(&mut roll);
            let from = moment(&item, long(span), peak, action, taken, dice);
            // On a frame, so that the way back turns round where the way
            // there ended.
            let from = rate
                .snap(Tick::ZERO + from, Snap::Nearest)
                .map_or(from, |at| at - Tick::ZERO)
                .min((item.len.dur() - span.dur()).max(TickDur::ZERO));
            let start = from.display_seconds();
            taken.push((start, start + long(span)));
            from
        } else {
            TickDur::ZERO
        };
        if turns
            && let Some((there, back)) = halves
            && from + there.dur() <= item.len.dur()
            && let Some((a, b)) = beats::source_of(&item, from, there)
            && b > a
            && let Some(media) = beats::file_of(&run.document, &item)
        {
            let way = Back {
                media: media.to_owned(),
                start: a,
                covered: b - a,
            };
            if run.turned(&way).is_some() {
                put(from, TickDur::ZERO, there, None);
                put(from, there.dur(), back, Some(way));
                continue;
            }
            run.wants.push(way);
        }
        if turns {
            forward += 1;
        }
        // As it is, from as far back as there has to be; one too short for
        // its place starts again.
        let from = from.min((item.len.dur() - shot.len.dur()).max(TickDur::ZERO));
        let mut played = TickDur::ZERO;
        while let Some(len) = (shot.len.dur() - played)
            .min(item.len.dur() - from)
            .to_len()
        {
            put(from, played, len, None);
            played = played + len.dur();
        }
    }
    let spare: Vec<ItemId> = clips
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| !shots.iter().any(|shot| shot.item == *id))
        .collect();
    if !spare.is_empty() {
        run.put(Doc::RemoveClips {
            items: spare,
            ripple: false,
        })?;
    }
    if let Some(item) = run.document.items.get(song.id)
        && let Some(len) = (on(whole) - origin).to_len()
    {
        let len = len.min(item.len);
        let limit = item.len.dur() - len.dur();
        pieces.push(Piece {
            item: song.id,
            from: (tick(skip) - Tick::ZERO).min(limit),
            start: origin,
            len,
        });
    }
    let laid = run.put(Doc::LayPieces { pieces })?.selection;

    // -- what every one of them wears --
    let blur = ask.motion_blur.unwrap_or(150.0);
    let grade = |build: bool| {
        let mut knobs = BTreeMap::new();
        if !ask.no_look {
            knobs.extend(LOOK.map(|(name, value)| (name.to_owned(), value)));
        }
        if build {
            knobs.insert("exposure".to_owned(), DIM);
        }
        knobs
    };
    let after = shots.iter().filter(|shot| shot.before.is_none()).count();
    let ahead = shots.len() - after;
    let mut turned = 0;
    for id in laid {
        let Some(item) = run.document.items.get(id).cloned() else {
            continue;
        };
        if id == song.id || !beats::is_picture(&run.document, &item) {
            continue;
        }
        let part = parts
            .get(&item.start)
            .ok_or_else(|| ApiError::failed("a piece is gone"))?;
        let shot = &shots[part.shot];
        if beats::untouched(&item) {
            run.put(Doc::FrameClip {
                item: id,
                framing: Framing::Fill,
                at: item.offset,
            })?;
        }
        if part.played > TickDur::ZERO {
            mixtape::called(run, id, CARRIED)?;
        }
        if let Some(way) = &part.back
            && let Some(copy) = run.turned(way)
        {
            let mut file = media::probe(&copy.to_string_lossy())
                .map_err(ApiError::failed)?
                .to_new_media();
            if let Some(name) = Path::new(&way.media).file_name() {
                file.name = format!("{} (reversed)", name.to_string_lossy());
            }
            file.origin = Some(dm::MediaOrigin::Processed);
            // A file says its length in millionths, and ten frames of
            // thirty a second come out a hair under a third of it.
            let hair = tick(0.002) - Tick::ZERO;
            file.length = file.length.map(|length| {
                if length < item.len && length.dur() + hair >= item.len.dur() {
                    item.len
                } else {
                    length
                }
            });
            // One pace, as the copy was measured at.
            run.put(Doc::SetClipSpeedCurve {
                item: id,
                curve: None,
                ripple: false,
            })?;
            run.put(Doc::ReplaceClipMedia {
                item: id,
                file,
                enhanced: false,
                copy_start: TickDur::ZERO,
                source_start: Some(Tick::ZERO),
            })?;
            turned += 1;
        }
        // The song alone from the drop on: half a beat of a stadium, and
        // then the same backwards, is noise.
        if shot.before.is_none() {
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
            for sound in std::iter::once(id).chain(sounds) {
                run.put(Doc::UpdateClip {
                    item: sound,
                    patch: ItemPatch {
                        muted: Some(true),
                        ..ItemPatch::default()
                    },
                })?;
            }
        }
        let place = part.shot.saturating_sub(ahead);
        let zoom = if shot.before.is_none() || shot.pulled {
            let out = match ask.zoom {
                ZoomWay::InTurn => place % 2 == 1,
                ZoomWay::In => false,
                ZoomWay::Out => true,
            };
            let way = if shot.pulled {
                3.0
            } else {
                f64::from(u8::from(out))
            };
            let turn = if shot.pulled || place % 4 >= 2 {
                0.0
            } else {
                3.0
            };
            let mut knobs = BTreeMap::from([
                ("way".to_owned(), way),
                (
                    "zoom".to_owned(),
                    if shot.pulled { 70.0 } else { 56.0 } * power,
                ),
                (
                    "turn".to_owned(),
                    if out { -turn } else { turn } * power * 2.0,
                ),
                ("bend".to_owned(), 55.0),
                ("blur".to_owned(), blur),
                (
                    "light".to_owned(),
                    if shot.pulled {
                        0.0
                    } else {
                        ask.light.unwrap_or(30.0)
                    },
                ),
                (
                    "length".to_owned(),
                    (long(shot.len) * 1000.0).clamp(100.0, 10_000.0),
                ),
                (
                    "start".to_owned(),
                    (part.played.display_seconds() * 1000.0).clamp(0.0, 10_000.0),
                ),
            ]);
            if ask.strobe && !shot.pulled && place % 4 == 3 {
                knobs.insert("strobe".to_owned(), 100.0);
            }
            // At whose face it is, where that is known.
            if let Some((x, y, _)) =
                crate::heads::on_frame(run.dirs, &run.document, &item, long(item.len) * 0.5)
            {
                let near = |at: f64| (50.0 + (at - 0.5) * 70.0).clamp(10.0, 90.0);
                knobs.insert("x".to_owned(), near(x));
                knobs.insert("y".to_owned(), near(y));
            }
            Some(effect_of(ZOOM, &knobs))
        } else {
            None
        };
        let knobs = grade(shot.build);
        run.chain(id, |effects| {
            // What an earlier edit put on goes; colours of the person's own
            // stay.
            let ours = [BUMP, HIT, OLD_HIT, BLUR, ZOOM];
            effects.retain(|effect| !ours.contains(&effect.package.as_str()) && !is_look(effect));
            effects.extend(zoom);
            if !knobs.is_empty() {
                let mut look = effect_of(GRADE, &knobs);
                if shot.build {
                    let begin = item.offset;
                    let mut colour = dm::Param::fixed(Some(0.0));
                    colour.keys = vec![
                        dm::Key::linear(begin, 0.0),
                        dm::Key::linear(begin + TickDur::new(item.len.get() * 3 / 5), -100.0),
                    ];
                    look.params.insert("saturation".to_owned(), colour);
                }
                effects.push(look);
            }
            Ok(())
        })?;
    }

    // -- the flashes: red into the build, white on the drop --
    let drop_at = beat(song.drop);
    let mut flashes: Vec<(Tick, f64, f64)> = shots
        .iter()
        .filter(|shot| shot.build)
        .map(|shot| (shot.start, 1.0, (long(shot.len) * 0.6).min(0.4)))
        .collect();
    if ahead > 0 {
        flashes.push((drop_at, 0.0, (song.gap * 0.8).min(0.5)));
    }
    for (at, colour, seconds) in flashes {
        let from = at.display_seconds() - seconds * mixtape::landing(FLASH);
        let knobs = BTreeMap::from([
            ("colour".to_owned(), colour),
            ("zoom".to_owned(), 0.0),
            ("fade".to_owned(), 25.0),
        ]);
        let made = run.transition(FLASH, from.max(0.0), seconds, &knobs)?;
        mixtape::called(run, made, NAME)?;
    }

    // -- the words --
    if let Some(caption) = &caption {
        let start = origin.display_seconds();
        // Until the build, the drop, or with nothing before it a bar.
        let to = if ahead == 0 {
            beat((song.drop + 4).min(over))
        } else {
            beat(song.drop - build)
        };
        let made = run.words(
            caption,
            (start, to.display_seconds()),
            TextLook::Strip,
            None,
        )?;
        mixtape::called(run, made, NAME)?;
    }
    let black = whole - (end - origin).display_seconds();
    if let Some(tag) = &tag {
        let from = end.display_seconds();
        // No black, no room: over the last shot.
        let at = if black > 0.4 {
            (from, from + black)
        } else {
            ((from - 2.0 * song.gap).max(0.0), from)
        };
        let made = run.words(tag, at, TextLook::Sign, None)?;
        mixtape::called(run, made, NAME)?;
    }
    run.put(Doc::UpdateClip {
        item: song.id,
        patch: ItemPatch {
            fade_out: Some(tick(BLACK.min(black.max(0.3))) - Tick::ZERO),
            ..ItemPatch::default()
        },
    })?;

    let mut said = format!(
        "{} shots, {ahead} of them before the drop at {:.2} s; {whole:.1} s in all, a beat every {:.2} s",
        shots.len(),
        drop_at.display_seconds(),
        song.gap
    );
    if turned > 0 {
        said.push_str(&format!("; {turned} shots play there and back"));
    }
    if forward > 0 {
        said.push_str(&format!(
            "; {forward} shots play only forward: bridge.prepare with the same actions first writes their way back"
        ));
    }
    if ahead == 0 && !ask.no_intro {
        said.push_str("; nothing is shown before the drop: the song drops too early, or there are too few clips");
    }
    Ok(said)
}
