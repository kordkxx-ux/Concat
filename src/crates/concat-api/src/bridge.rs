// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `bridge.run`: the editor's own tools under plain names, for whoever
//! edits by asking - an assistant in the app, a model on the phone or an
//! agent over MCP. Nothing here knows who that is.
//!
//! Places are in the timeline's seconds, never in shares or ticks. Every
//! action is checked against what the packages and the document allow and
//! tried on a copy first, so one that cannot be done says why and leaves
//! the others standing. What can be done is one step to undo, made of the
//! same commands a hand's edit is, and stays as editable.

use std::collections::BTreeMap;

use concat_doc::commands::{self, Command as Doc, ItemPatch};
use concat_doc::model::{self as dm, ItemId, Model};
use concat_doc::{Document, Origin, Tick};
use concat_effects::Catalogue;
use concat_effects::manifest::Kind;
use concat_host::AppDirs;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::beats::tick;
use crate::heads::{BUMP, bumped};
use crate::message::{BridgeReport, BridgeResult, BumpAsk};
use crate::mixtape::Mixtape;
use crate::wire::{self, Command as Wire, KeyEase, KeyProperty};
use crate::{Api, ApiError};

/// Actions taken from one request at most.
const MOST: usize = 64;
/// Keys taken for one number at most.
const MOST_KEYS: usize = 600;

/// How a key is reached.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Curve {
    /// Evenly.
    #[default]
    Linear,
    /// Slow at both ends.
    Smooth,
    /// Slow, then fast.
    EaseIn,
    /// Fast, then slow: how a hit lands.
    EaseOut,
    /// Past the value and back.
    Overshoot,
    /// Almost at once.
    Snap,
}

impl Curve {
    fn wire(self) -> KeyEase {
        match self {
            Curve::Linear => [0.0, 0.0, 1.0, 1.0],
            Curve::Smooth => [0.42, 0.0, 0.58, 1.0],
            Curve::EaseIn => [0.55, 0.0, 1.0, 0.45],
            Curve::EaseOut => [0.0, 0.55, 0.45, 1.0],
            Curve::Overshoot => [0.34, 1.56, 0.64, 1.0],
            Curve::Snap => [0.0, 0.95, 0.05, 1.0],
        }
    }
}

/// A number of a clip that can be keyed.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Property {
    /// Across from the frame's middle, a share of its width.
    X,
    /// Down from the middle, a share of its height.
    Y,
    /// 1 is as it was fitted.
    Scale,
    /// Width beyond the scale.
    ScaleX,
    /// Height beyond the scale.
    ScaleY,
    /// Clockwise degrees.
    Rotation,
    /// 0 to 1.
    Opacity,
    /// 1 is the file's own level.
    Volume,
}

impl Property {
    fn wire(self) -> KeyProperty {
        match self {
            Property::X => KeyProperty::OffsetX,
            Property::Y => KeyProperty::OffsetY,
            Property::Scale => KeyProperty::Scale,
            Property::ScaleX => KeyProperty::StretchX,
            Property::ScaleY => KeyProperty::StretchY,
            Property::Rotation => KeyProperty::Rotation,
            Property::Opacity => KeyProperty::Opacity,
            Property::Volume => KeyProperty::Volume,
        }
    }

    fn range(self) -> (f64, f64) {
        match self {
            Property::X | Property::Y => (-5.0, 5.0),
            Property::Scale | Property::ScaleX | Property::ScaleY => (0.01, 20.0),
            Property::Rotation => (-3600.0, 3600.0),
            Property::Opacity => (0.0, 1.0),
            Property::Volume => (0.0, 10.0),
        }
    }
}

/// A key: a time on the timeline and the value there.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyAt {
    /// The timeline's seconds.
    pub time: f64,
    /// The value there.
    pub value: f64,
    /// How it is reached from the key before.
    #[serde(default)]
    pub curve: Curve,
}

/// A named shake: a preset of `overflow.pro-shake`, at its own strength.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShakePreset {
    /// Short, hard and mostly up and down.
    MixtapeHard,
    /// Everything, fast.
    AggressiveShake,
    /// A rig's sway, evenly.
    SmoothAe,
    /// One heavy hit that rings out.
    PhonkImpact,
    /// Level, along a fast move.
    VelocityShake,
    /// Quick with a turn in it.
    AnimeAmv,
    /// Too much on purpose.
    BrainrotChaos,
    /// Somebody holding the camera.
    HandheldCamera,
    /// Down on the bass and back.
    BassHit,
    /// A tremble.
    MicroJitter,
}

impl ShakePreset {
    fn knobs(self) -> &'static [(&'static str, f64)] {
        match self {
            ShakePreset::MixtapeHard => &[
                ("amount", 85.0),
                ("speed", 13.0),
                ("across", 100.0),
                ("down", 70.0),
                ("push", 70.0),
                ("tilt", 45.0),
                ("wave", 55.0),
                ("wild", 60.0),
                ("attack", 0.0),
                ("hold", 2.0),
                ("settle", 14.0),
                ("curve", 60.0),
                ("blur", 80.0),
                ("split", 45.0),
            ],
            ShakePreset::AggressiveShake => &[
                ("amount", 90.0),
                ("speed", 22.0),
                ("across", 90.0),
                ("down", 100.0),
                ("push", 80.0),
                ("tilt", 70.0),
                ("wave", 25.0),
                ("wild", 100.0),
                ("smoothness", 60.0),
                ("hold", 4.0),
                ("settle", 12.0),
                ("curve", 35.0),
                ("blur", 65.0),
                ("split", 80.0),
            ],
            ShakePreset::SmoothAe => &[
                ("amount", 45.0),
                ("speed", 4.0),
                ("across", 80.0),
                ("down", 60.0),
                ("push", 20.0),
                ("tilt", 25.0),
                ("wave", 70.0),
                ("wild", 30.0),
                ("smoothness", 80.0),
                ("settle", 0.0),
                ("blur", 50.0),
                ("split", 0.0),
            ],
            ShakePreset::PhonkImpact => &[
                ("amount", 95.0),
                ("speed", 17.0),
                ("across", 60.0),
                ("down", 100.0),
                ("push", 100.0),
                ("tilt", 30.0),
                ("wave", 40.0),
                ("wild", 80.0),
                ("aim", 55.0),
                ("angle", 90.0),
                ("hold", 1.0),
                ("settle", 11.0),
                ("curve", 80.0),
                ("blur", 75.0),
                ("split", 60.0),
            ],
            ShakePreset::VelocityShake => &[
                ("amount", 95.0),
                ("speed", 7.0),
                ("across", 100.0),
                ("down", 60.0),
                ("push", 60.0),
                ("tilt", 30.0),
                ("wave", 90.0),
                ("wild", 35.0),
                ("aim", 60.0),
                ("angle", -25.0),
                ("phase", 70.0),
                ("attack", 1.0),
                ("hold", 0.0),
                ("settle", 26.0),
                ("curve", 55.0),
                ("blur", 95.0),
                ("split", 15.0),
            ],
            ShakePreset::AnimeAmv => &[
                ("amount", 70.0),
                ("speed", 15.0),
                ("across", 70.0),
                ("down", 70.0),
                ("push", 90.0),
                ("tilt", 55.0),
                ("wave", 20.0),
                ("wild", 80.0),
                ("hold", 2.0),
                ("settle", 16.0),
                ("curve", 50.0),
                ("blur", 85.0),
                ("split", 30.0),
            ],
            ShakePreset::BrainrotChaos => &[
                ("amount", 100.0),
                ("speed", 26.0),
                ("across", 100.0),
                ("down", 100.0),
                ("push", 100.0),
                ("tilt", 100.0),
                ("wave", 30.0),
                ("wild", 100.0),
                ("smoothness", 35.0),
                ("blur", 40.0),
                ("split", 100.0),
            ],
            ShakePreset::HandheldCamera => &[
                ("amount", 22.0),
                ("speed", 1.6),
                ("across", 80.0),
                ("down", 70.0),
                ("push", 8.0),
                ("tilt", 30.0),
                ("wave", 25.0),
                ("wild", 75.0),
                ("smoothness", 90.0),
                ("settle", 0.0),
                ("blur", 10.0),
                ("split", 0.0),
            ],
            ShakePreset::BassHit => &[
                ("amount", 85.0),
                ("speed", 9.0),
                ("across", 10.0),
                ("down", 100.0),
                ("push", 90.0),
                ("tilt", 5.0),
                ("wave", 80.0),
                ("wild", 15.0),
                ("aim", 85.0),
                ("angle", 90.0),
                ("phase", 90.0),
                ("attack", 0.0),
                ("hold", 1.0),
                ("settle", 14.0),
                ("curve", 65.0),
                ("blur", 70.0),
                ("split", 20.0),
            ],
            ShakePreset::MicroJitter => &[
                ("amount", 14.0),
                ("speed", 24.0),
                ("across", 70.0),
                ("down", 70.0),
                ("push", 8.0),
                ("tilt", 12.0),
                ("wave", 0.0),
                ("wild", 100.0),
                ("smoothness", 15.0),
                ("blur", 10.0),
                ("split", 20.0),
            ],
        }
    }
}

/// One thing to do. `clip` is always a clip's id from the timeline, and
/// every time is the timeline's seconds.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    /// Moves a clip in time, and to another lane when `track` names one.
    MoveClip {
        /// The clip.
        clip: String,
        /// Its new start.
        start: f64,
        /// The lane's id.
        #[serde(default)]
        track: Option<String>,
    },
    /// Trims a clip to begin at `start` and end at `end`; one left out
    /// stays. Never past what its file has.
    TrimClip {
        /// The clip.
        clip: String,
        /// Its new first moment.
        #[serde(default)]
        start: Option<f64>,
        /// Its new end.
        #[serde(default)]
        end: Option<f64>,
    },
    /// Cuts a clip at each of `times`; the new pieces' ids come back.
    SplitClip {
        /// The clip.
        clip: String,
        /// Where.
        times: Vec<f64>,
    },
    /// Takes clips off the timeline. Their files are left alone.
    RemoveClips {
        /// The clips.
        clips: Vec<String>,
        /// Closes the hole they leave.
        #[serde(default)]
        ripple: bool,
    },
    /// A clip's constant speed; 1 is its own.
    SetSpeed {
        /// The clip.
        clip: String,
        /// The factor, 0.05 to 20.
        speed: f64,
    },
    /// Where and how large a clip's picture is, now and unkeyed. What is
    /// left out stays.
    SetTransform {
        /// The clip.
        clip: String,
        /// Across from the middle, a share of the frame's width.
        #[serde(default)]
        x: Option<f64>,
        /// Down from the middle, a share of the frame's height.
        #[serde(default)]
        y: Option<f64>,
        /// 1 is as it was fitted.
        #[serde(default)]
        scale: Option<f64>,
        /// Width beyond the scale.
        #[serde(default)]
        scale_x: Option<f64>,
        /// Height beyond the scale.
        #[serde(default)]
        scale_y: Option<f64>,
        /// Clockwise degrees.
        #[serde(default)]
        rotation: Option<f64>,
        /// 0 to 1.
        #[serde(default)]
        opacity: Option<f64>,
        /// The point it turns and grows about, across from its centre: 0.5
        /// is its right edge.
        #[serde(default)]
        anchor_x: Option<f64>,
        /// The same, down.
        #[serde(default)]
        anchor_y: Option<f64>,
        /// Mirrored left to right.
        #[serde(default)]
        mirror: Option<bool>,
        /// Covers the whole frame, cutting what is over.
        #[serde(default)]
        fill: bool,
    },
    /// Keys on one number of a clip.
    SetKeys {
        /// The clip.
        clip: String,
        /// The number.
        property: Property,
        /// The keys. A time outside the clip is refused.
        keys: Vec<KeyAt>,
        /// Those there before go first.
        #[serde(default)]
        replace: bool,
    },
    /// One key somewhere else in time, its value kept.
    MoveKey {
        /// The clip.
        clip: String,
        /// The number.
        property: Property,
        /// Where the key is, to the nearest one within a twentieth of a
        /// second.
        from: f64,
        /// Where it goes.
        to: f64,
    },
    /// Takes keys off one number: those at `times`, or all.
    RemoveKeys {
        /// The clip.
        clip: String,
        /// The number.
        property: Property,
        /// Which; all when left out.
        #[serde(default)]
        times: Option<Vec<f64>>,
    },
    /// Puts an effect on a clip, last or at `index`.
    AddEffect {
        /// The clip.
        clip: String,
        /// Its package's id.
        effect: String,
        /// The knobs that are not at their defaults.
        #[serde(default)]
        params: BTreeMap<String, f64>,
        /// Its place in the chain, 0 the first to run.
        #[serde(default)]
        index: Option<usize>,
    },
    /// Changes an effect already on a clip.
    SetEffect {
        /// The clip.
        clip: String,
        /// Its place in the chain.
        index: usize,
        /// The knobs to change; keys on them go.
        #[serde(default)]
        params: BTreeMap<String, f64>,
        /// Off keeps it and does nothing.
        #[serde(default)]
        enabled: Option<bool>,
    },
    /// Takes an effect off.
    RemoveEffect {
        /// The clip.
        clip: String,
        /// Its place in the chain.
        index: usize,
    },
    /// Another place in the chain for an effect: they run in order.
    MoveEffect {
        /// The clip.
        clip: String,
        /// Where it is.
        index: usize,
        /// Where it goes.
        to: usize,
    },
    /// Keys on one knob of an effect; those there before go.
    SetEffectKeys {
        /// The clip.
        clip: String,
        /// The effect's place in the chain.
        index: usize,
        /// The knob.
        param: String,
        /// The keys.
        keys: Vec<KeyAt>,
    },
    /// A shake by name, in place of one already on the clip.
    Shake {
        /// The clip.
        clip: String,
        /// Which.
        preset: ShakePreset,
        /// A factor on its strength, 100 for its own.
        #[serde(default)]
        intensity: Option<f64>,
        /// Knobs over the preset's.
        #[serde(default)]
        params: BTreeMap<String, f64>,
    },
    /// Makes a head nod to the song while the body stays. Finds the head by
    /// itself; a video has to have been looked through with `clips.heads`
    /// first. In place of one already on the clip.
    HeadBump {
        /// The clip.
        clip: String,
        /// How.
        #[serde(flatten)]
        ask: BumpAsk,
    },
    /// Takes the head bump off.
    RemoveHeadBump {
        /// The clip.
        clip: String,
    },
    /// A transition over the cut into a clip.
    AddTransition {
        /// The clip the cut goes into.
        clip: String,
        /// Its package's id.
        transition: String,
        /// How long, 0.1 to 3.
        #[serde(default)]
        seconds: Option<f64>,
        /// The knobs that are not at their defaults.
        #[serde(default)]
        params: BTreeMap<String, f64>,
    },
    /// Words on the picture.
    AddText {
        /// The words.
        text: String,
        /// From.
        start: f64,
        /// To.
        end: f64,
        /// How they look.
        #[serde(default)]
        look: TextLook,
        /// Their middle, down from the frame's, a share of its height.
        #[serde(default)]
        y: Option<f64>,
    },
    /// The whole mixtape edit out of the clips and the song that are there.
    Mixtape(Mixtape),
}

/// How words of the bridge look.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextLook {
    /// Narrow, heavy, white, under the picture: the question.
    #[default]
    Meme,
    /// Large, in the middle: letters on the beat.
    Big,
    /// Blackletter, for a name in a flash.
    Tag,
}

impl TextLook {
    /// The look as a title, and where it is down the frame.
    pub(crate) fn style(self, text: &str) -> (wire::TextStyle, f64) {
        let plain = wire::TextStyle {
            content: text.to_owned(),
            color: "#ffffff".to_owned(),
            max_width: 0.92,
            shadow: true,
            background: String::new(),
            ..wire::TextStyle::default()
        };
        match self {
            TextLook::Meme => (
                wire::TextStyle {
                    font_family: "Anton".to_owned(),
                    font_size: 0.062,
                    stroke_color: "#000000".to_owned(),
                    stroke_width: 0.003,
                    ..plain
                },
                0.38,
            ),
            TextLook::Big => (
                wire::TextStyle {
                    font_family: "Anton".to_owned(),
                    font_size: 0.17,
                    tracking: 0.02,
                    ..plain
                },
                0.3,
            ),
            TextLook::Tag => (
                wire::TextStyle {
                    font_family: "Germania One".to_owned(),
                    font_size: 0.085,
                    color: "#0a0a0a".to_owned(),
                    shadow: false,
                    ..plain
                },
                0.0,
            ),
        }
    }
}

/// The edit as it goes: the document so far and the commands that made it.
pub(crate) struct Run<'a> {
    pub(crate) dirs: &'a AppDirs,
    pub(crate) document: Document<Model>,
    commands: Vec<Doc>,
}

/// What one command came to.
pub(crate) struct Made {
    /// The clips it made.
    pub(crate) items: Vec<ItemId>,
    /// What it would select.
    pub(crate) selection: Vec<ItemId>,
}

impl<'a> Run<'a> {
    pub(crate) fn new(dirs: &'a AppDirs, document: Document<Model>) -> Run<'a> {
        Run {
            dirs,
            document,
            commands: Vec::new(),
        }
    }

    /// Does one of the document's own commands.
    pub(crate) fn put(&mut self, command: Doc) -> Result<Made, ApiError> {
        let outcome = commands::run(&self.document, &command, Origin::default())
            .map_err(|error| ApiError::invalid(error.to_string()))?;
        if let Some(commit) = outcome.commit {
            self.document = commit.document().clone();
            self.commands.push(command);
        }
        Ok(Made {
            items: outcome
                .applied
                .minted
                .into_iter()
                .filter_map(|id| id.typed::<ItemId>())
                .collect(),
            selection: outcome.applied.selection.unwrap_or_default(),
        })
    }

    /// Does a command as it is written on the wire.
    pub(crate) fn wire(&mut self, command: &Wire) -> Result<Made, ApiError> {
        let doc = wire::to_doc(&self.document, command).map_err(ApiError::invalid)?;
        self.put(doc)
    }

    /// Everything as one step.
    pub(crate) fn whole(self) -> Option<Doc> {
        (!self.commands.is_empty()).then_some(Doc::Batch {
            commands: self.commands,
        })
    }

    fn item(&self, clip: &str) -> Result<(ItemId, &dm::Item), ApiError> {
        let no = || ApiError::invalid(format!("no clip {clip} on the timeline"));
        let id: ItemId = clip.parse().map_err(|_| no())?;
        Ok((id, self.document.items.get(id).ok_or_else(no)?))
    }

    /// Words on the picture; the clip they are.
    pub(crate) fn words(
        &mut self,
        text: &str,
        (start, end): (f64, f64),
        look: TextLook,
        y: Option<f64>,
    ) -> Result<ItemId, ApiError> {
        let (style, down) = look.style(text);
        self.wire(&Wire::AddTextClip {
            start,
            duration: Some(end - start),
            track_id: None,
            above: true,
            offset_y: Some(y.unwrap_or(down)),
            style: Some(style),
        })?
        .items
        .first()
        .copied()
        .ok_or_else(|| ApiError::failed("the words were not placed"))
    }

    /// A transition from `start` for `long` seconds, with its knobs.
    pub(crate) fn transition(
        &mut self,
        package: &str,
        start: f64,
        long: f64,
        params: &BTreeMap<String, f64>,
    ) -> Result<ItemId, ApiError> {
        check(package, Kind::Transition, params)?;
        let id = self
            .put(Doc::AddTransitionClip {
                start: tick(start),
                len: (tick(long) - Tick::ZERO).to_len(),
                package: package.to_owned(),
                name: String::new(),
                lane: None,
            })?
            .items
            .first()
            .copied()
            .ok_or_else(|| ApiError::failed("the transition was not placed"))?;
        let effect = self
            .document
            .items
            .get(id)
            .and_then(|item| match &item.content {
                dm::Content::Transition(effect) => Some((effect.id, item.offset)),
                _ => None,
            });
        if let Some((effect, at)) = effect {
            for (param, value) in params {
                self.put(Doc::SetEffectKey {
                    item: id,
                    effect,
                    param: param.clone(),
                    at,
                    value: *value,
                    ease: dm::Ease::LINEAR,
                })?;
            }
        }
        Ok(id)
    }

    /// The clip's effects as they are after `change`.
    pub(crate) fn chain(
        &mut self,
        id: ItemId,
        change: impl FnOnce(&mut Vec<dm::Effect>) -> Result<(), ApiError>,
    ) -> Result<(), ApiError> {
        let mut effects: Vec<dm::Effect> = self
            .document
            .items
            .get(id)
            .ok_or_else(|| ApiError::invalid("no such clip"))?
            .effects
            .iter()
            .filter_map(dm::Entry::known)
            .cloned()
            .collect();
        change(&mut effects)?;
        self.put(Doc::UpdateClip {
            item: id,
            patch: ItemPatch {
                effects: Some(effects),
                ..ItemPatch::default()
            },
        })?;
        Ok(())
    }

    /// The head bump, in place of one that is there.
    pub(crate) fn bump(&mut self, id: ItemId, ask: &BumpAsk) -> Result<Option<String>, ApiError> {
        check(BUMP, Kind::Effect, &ask.params)?;
        let (made, note) = bumped(self.dirs, &self.document, id, ask)?;
        self.chain(id, |effects| {
            effects.retain(|effect| effect.package != BUMP);
            // The head is moved before anything is done to the picture.
            effects.splice(0..0, made);
            Ok(())
        })?;
        Ok(note)
    }

    fn act(&mut self, action: &Action) -> Result<(Vec<ItemId>, Option<String>), ApiError> {
        let none = Ok((Vec::new(), None));
        match action {
            Action::MoveClip { clip, start, track } => {
                self.item(clip)?;
                finite("start", *start, 0.0, 86_400.0)?;
                self.wire(&Wire::MoveClips {
                    moves: vec![wire::ClipMove {
                        clip_id: clip.clone(),
                        start: *start,
                        track_id: track.clone(),
                    }],
                })?;
                none
            }
            Action::TrimClip { clip, start, end } => {
                let (id, item) = self.item(clip)?;
                let (from, to) = span(item);
                if start.is_none() && end.is_none() {
                    return Err(ApiError::invalid("say where it starts or ends"));
                }
                let (a, b) = (start.unwrap_or(from), end.unwrap_or(to));
                if !(a.is_finite() && b.is_finite() && a >= 0.0 && b - a >= 0.03) {
                    return Err(ApiError::invalid(format!(
                        "a clip cannot run from {a} to {b}"
                    )));
                }
                for (edge, delta) in [
                    (wire::TrimEdge::Start, a - from),
                    (wire::TrimEdge::End, b - to),
                ] {
                    if delta.abs() > 1e-6 {
                        self.wire(&Wire::TrimClip {
                            clip_id: clip.clone(),
                            edge,
                            delta,
                            ripple: false,
                        })?;
                    }
                }
                let now = self
                    .document
                    .items
                    .get(id)
                    .map_or((a, b), |item| span(item));
                let short = (now.0 - a).abs() > 0.02 || (now.1 - b).abs() > 0.02;
                Ok((
                    Vec::new(),
                    short.then(|| {
                        format!(
                            "it reaches from {:.3} to {:.3}: there is no more footage or room",
                            now.0, now.1
                        )
                    }),
                ))
            }
            Action::SplitClip { clip, times } => {
                let (_, item) = self.item(clip)?;
                let (from, to) = span(item);
                let mut times = times.clone();
                times.sort_by(f64::total_cmp);
                times.dedup();
                if times.is_empty() || times.len() > 400 {
                    return Err(ApiError::invalid("say between 1 and 400 times to cut at"));
                }
                for at in &times {
                    inside(*at, (from, to))?;
                }
                let mut made = Vec::new();
                // From the end, so the clip named is always the one cut.
                for at in times.iter().rev() {
                    made.extend(
                        self.wire(&Wire::SplitClips {
                            clip_ids: vec![clip.clone()],
                            time: *at,
                        })?
                        .items,
                    );
                }
                made.reverse();
                Ok((made, None))
            }
            Action::RemoveClips { clips, ripple } => {
                for clip in clips {
                    self.item(clip)?;
                }
                self.wire(&Wire::RemoveClips {
                    clip_ids: clips.clone(),
                    ripple: *ripple,
                })?;
                none
            }
            Action::SetSpeed { clip, speed } => {
                self.item(clip)?;
                finite("speed", *speed, 0.05, 20.0)?;
                self.wire(&Wire::SetClipSpeed {
                    clip_id: clip.clone(),
                    speed: *speed,
                    ripple: false,
                })?;
                none
            }
            Action::SetTransform {
                clip,
                x,
                y,
                scale,
                scale_x,
                scale_y,
                rotation,
                opacity,
                anchor_x,
                anchor_y,
                mirror,
                fill,
            } => {
                let (_, item) = self.item(clip)?;
                let held = (item.picture.anchor_x, item.picture.anchor_y);
                let mut keyed = Vec::new();
                for (property, value, track) in [
                    (Property::X, x, &item.picture.offset_x),
                    (Property::Y, y, &item.picture.offset_y),
                    (Property::Scale, scale, &item.picture.scale),
                    (Property::ScaleX, scale_x, &item.picture.stretch_x),
                    (Property::ScaleY, scale_y, &item.picture.stretch_y),
                    (Property::Rotation, rotation, &item.picture.rotation),
                    (Property::Opacity, opacity, &item.picture.opacity),
                ] {
                    if let Some(value) = value {
                        let (low, high) = property.range();
                        finite(name_of(&property).as_str(), *value, low, high)?;
                        if !track.keys.is_empty() {
                            keyed.push(name_of(&property));
                        }
                    }
                }
                if !keyed.is_empty() {
                    return Err(ApiError::invalid(format!(
                        "{} is keyed: use set_keys, or remove_keys first",
                        keyed.join(", ")
                    )));
                }
                for (name, value) in [("anchor_x", anchor_x), ("anchor_y", anchor_y)] {
                    if let Some(value) = value {
                        finite(name, *value, -2.0, 2.0)?;
                    }
                }
                if *fill {
                    self.wire(&Wire::FrameClip {
                        clip_id: clip.clone(),
                        framing: wire::Framing::Fill,
                        at: 0.0,
                    })?;
                }
                self.wire(&Wire::SetClipTransform {
                    clip_id: clip.clone(),
                    offset_x: *x,
                    offset_y: *y,
                    rotation: *rotation,
                    scale: *scale,
                    stretch_x: *scale_x,
                    stretch_y: *scale_y,
                })?;
                self.wire(&Wire::UpdateClip {
                    clip_id: clip.clone(),
                    patch: wire::ClipPatch {
                        opacity: *opacity,
                        flip_h: *mirror,
                        anchor: (anchor_x.is_some() || anchor_y.is_some()).then(|| wire::Anchor {
                            x: anchor_x.unwrap_or(held.0),
                            y: anchor_y.unwrap_or(held.1),
                        }),
                        ..wire::ClipPatch::default()
                    },
                })?;
                none
            }
            Action::SetKeys {
                clip,
                property,
                keys,
                replace,
            } => {
                let (_, item) = self.item(clip)?;
                let span = span(item);
                let (low, high) = property.range();
                checked(keys, span, (low, high), &name_of(property))?;
                if *replace {
                    self.wire(&Wire::ClearClipKeys {
                        clip_id: clip.clone(),
                        property: property.wire(),
                    })?;
                }
                for key in keys {
                    self.wire(&Wire::SetClipKey {
                        clip_id: clip.clone(),
                        property: property.wire(),
                        at: share(key.time, span),
                        value: key.value,
                        ease: key.curve.wire(),
                    })?;
                }
                none
            }
            Action::MoveKey {
                clip,
                property,
                from,
                to,
            } => {
                let (_, item) = self.item(clip)?;
                let whole = span(item);
                inside(*to, whole)?;
                let track = match property {
                    Property::X => &item.picture.offset_x,
                    Property::Y => &item.picture.offset_y,
                    Property::Scale => &item.picture.scale,
                    Property::ScaleX => &item.picture.stretch_x,
                    Property::ScaleY => &item.picture.stretch_y,
                    Property::Rotation => &item.picture.rotation,
                    Property::Opacity => &item.picture.opacity,
                    Property::Volume => &item.sound.volume,
                };
                let (at, value, ease) = track
                    .keys
                    .iter()
                    .map(|key| {
                        (
                            whole.0 + (key.at - item.offset).display_seconds(),
                            key.value,
                            key.ease.clone(),
                        )
                    })
                    .min_by(|a, b| (a.0 - from).abs().total_cmp(&(b.0 - from).abs()))
                    .filter(|(at, _, _)| (at - from).abs() <= 0.05)
                    .ok_or_else(|| ApiError::invalid(format!("there is no key at {from}")))?;
                self.wire(&Wire::ClearClipKey {
                    clip_id: clip.clone(),
                    property: property.wire(),
                    at: share(at, whole),
                })?;
                self.wire(&Wire::SetClipKey {
                    clip_id: clip.clone(),
                    property: property.wire(),
                    at: share(*to, whole),
                    value,
                    ease: match ease {
                        dm::Ease::Bezier { x1, y1, x2, y2 } => [x1, y1, x2, y2],
                        dm::Ease::Unknown(_) => Curve::Linear.wire(),
                    },
                })?;
                none
            }
            Action::RemoveKeys {
                clip,
                property,
                times,
            } => {
                let (_, item) = self.item(clip)?;
                let whole = span(item);
                match times {
                    None => {
                        self.wire(&Wire::ClearClipKeys {
                            clip_id: clip.clone(),
                            property: property.wire(),
                        })?;
                    }
                    Some(times) => {
                        for at in times {
                            inside(*at, whole)?;
                            self.wire(&Wire::ClearClipKey {
                                clip_id: clip.clone(),
                                property: property.wire(),
                                at: share(*at, whole),
                            })?;
                        }
                    }
                }
                none
            }
            Action::AddEffect {
                clip,
                effect,
                params,
                index,
            } => {
                let (id, _) = self.item(clip)?;
                check(effect, Kind::Effect, params)?;
                let made = effect_of(effect, params);
                self.chain(id, |effects| {
                    let at = index.unwrap_or(effects.len()).min(effects.len());
                    effects.insert(at, made);
                    Ok(())
                })?;
                none
            }
            Action::SetEffect {
                clip,
                index,
                params,
                enabled,
            } => {
                let (id, _) = self.item(clip)?;
                self.chain(id, |effects| {
                    let effect = nth(effects, *index)?;
                    check(&effect.package, Kind::Effect, params)?;
                    for (name, value) in params {
                        effect
                            .params
                            .insert(name.clone(), dm::Param::fixed(Some(*value)));
                    }
                    if let Some(on) = enabled {
                        effect.enabled = *on;
                    }
                    Ok(())
                })?;
                none
            }
            Action::RemoveEffect { clip, index } => {
                let (id, _) = self.item(clip)?;
                self.chain(id, |effects| {
                    nth(effects, *index)?;
                    effects.remove(*index);
                    Ok(())
                })?;
                none
            }
            Action::MoveEffect { clip, index, to } => {
                let (id, _) = self.item(clip)?;
                self.chain(id, |effects| {
                    nth(effects, *index)?;
                    let effect = effects.remove(*index);
                    effects.insert((*to).min(effects.len()), effect);
                    Ok(())
                })?;
                none
            }
            Action::SetEffectKeys {
                clip,
                index,
                param,
                keys,
            } => {
                let (id, item) = self.item(clip)?;
                let (whole, offset) = (span(item), item.offset);
                checked(keys, whole, (f64::MIN, f64::MAX), param)?;
                self.chain(id, |effects| {
                    let effect = nth(effects, *index)?;
                    for key in keys {
                        check(
                            &effect.package,
                            Kind::Effect,
                            &BTreeMap::from([(param.clone(), key.value)]),
                        )?;
                    }
                    let mut track = dm::Param::fixed(keys.first().map(|key| key.value));
                    track.keys = keys
                        .iter()
                        .map(|key| {
                            let mut made = dm::Key::linear(
                                offset + (tick(key.time - whole.0) - Tick::ZERO),
                                key.value,
                            );
                            made.ease = wire::ease(key.curve.wire());
                            made
                        })
                        .collect();
                    track.keys.sort_by_key(|key| key.at);
                    track.keys.dedup_by_key(|key| key.at);
                    effect.params.insert(param.clone(), track);
                    Ok(())
                })?;
                none
            }
            Action::Shake {
                clip,
                preset,
                intensity,
                params,
            } => {
                let (id, _) = self.item(clip)?;
                let how = intensity.unwrap_or(100.0);
                finite("intensity", how, 0.0, 300.0)?;
                let mut knobs: BTreeMap<String, f64> = preset
                    .knobs()
                    .iter()
                    .map(|(name, value)| ((*name).to_owned(), *value))
                    .collect();
                if let Some(amount) = knobs.get_mut("amount") {
                    *amount *= how / 100.0;
                }
                knobs.extend(params.clone());
                let knobs = fitted(SHAKE, knobs);
                check(SHAKE, Kind::Effect, &knobs)?;
                self.chain(id, |effects| {
                    let at = effects.iter().position(|effect| effect.package == SHAKE);
                    effects.retain(|effect| effect.package != SHAKE);
                    let at = at.unwrap_or(effects.len()).min(effects.len());
                    effects.insert(at, effect_of(SHAKE, &knobs));
                    Ok(())
                })?;
                none
            }
            Action::HeadBump { clip, ask } => {
                let (id, _) = self.item(clip)?;
                let note = self.bump(id, ask)?;
                Ok((Vec::new(), note))
            }
            Action::RemoveHeadBump { clip } => {
                let (id, _) = self.item(clip)?;
                self.chain(id, |effects| {
                    effects.retain(|effect| effect.package != BUMP);
                    Ok(())
                })?;
                none
            }
            Action::AddTransition {
                clip,
                transition,
                seconds,
                params,
            } => {
                let (id, item) = self.item(clip)?;
                let cut = span(item).0;
                let lane = item.lane;
                let meets = self.document.items.iter().any(|(other, before)| {
                    other != id && before.lane == lane && (span(before).1 - cut).abs() < 0.02
                });
                if !meets {
                    return Err(ApiError::invalid(
                        "nothing ends where this clip starts, so there is no cut to go over",
                    ));
                }
                let long = seconds.unwrap_or(crate::mixtape::length_of(transition));
                finite("seconds", long, 0.1, 3.0)?;
                let start = (cut - long * crate::mixtape::landing(transition)).max(0.0);
                let made = self.transition(transition, start, long, params)?;
                Ok((vec![made], None))
            }
            Action::AddText {
                text,
                start,
                end,
                look,
                y,
            } => {
                if text.trim().is_empty() || text.chars().count() > 400 {
                    return Err(ApiError::invalid("say the words, up to 400 characters"));
                }
                finite("start", *start, 0.0, 86_400.0)?;
                finite("end", *end, start + 0.03, 86_400.0)?;
                if let Some(y) = y {
                    finite("y", *y, -0.6, 0.6)?;
                }
                let made = self.words(text, (*start, *end), *look, *y)?;
                Ok((vec![made], None))
            }
            Action::Mixtape(ask) => {
                let note = crate::mixtape::make(self, ask)?;
                Ok((Vec::new(), Some(note)))
            }
        }
    }
}

/// The shake the named ones are of.
const SHAKE: &str = "overflow.pro-shake";

fn name_of(property: &Property) -> String {
    serde_json::to_value(property)
        .ok()
        .and_then(|name| name.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn span(item: &dm::Item) -> (f64, f64) {
    let start = item.start.display_seconds();
    (start, start + item.len.dur().display_seconds())
}

fn share(time: f64, (from, to): (f64, f64)) -> f64 {
    ((time - from) / (to - from).max(1e-6)).clamp(0.0, 1.0)
}

fn inside(time: f64, (from, to): (f64, f64)) -> Result<(), ApiError> {
    if time.is_finite() && time >= from - 0.01 && time <= to + 0.01 {
        Ok(())
    } else {
        Err(ApiError::invalid(format!(
            "{time} is outside the clip, which runs from {from:.3} to {to:.3}"
        )))
    }
}

fn finite(name: &str, value: f64, low: f64, high: f64) -> Result<(), ApiError> {
    if value.is_finite() && value >= low && value <= high {
        Ok(())
    } else {
        Err(ApiError::invalid(format!(
            "{name} is {low} to {high}, not {value}"
        )))
    }
}

fn checked(
    keys: &[KeyAt],
    whole: (f64, f64),
    (low, high): (f64, f64),
    name: &str,
) -> Result<(), ApiError> {
    if keys.is_empty() || keys.len() > MOST_KEYS {
        return Err(ApiError::invalid(format!(
            "give between 1 and {MOST_KEYS} keys"
        )));
    }
    for key in keys {
        inside(key.time, whole)?;
        finite(name, key.value, low, high)?;
    }
    Ok(())
}

fn nth(effects: &mut [dm::Effect], index: usize) -> Result<&mut dm::Effect, ApiError> {
    let count = effects.len();
    effects.get_mut(index).ok_or_else(|| {
        ApiError::invalid(format!(
            "the clip has {count} effects, counted from 0: there is no {index}"
        ))
    })
}

pub(crate) fn effect_of(package: &str, params: &BTreeMap<String, f64>) -> dm::Effect {
    let mut effect = dm::Effect::new(commands::placeholder(), package);
    for (name, value) in params {
        effect
            .params
            .insert(name.clone(), dm::Param::fixed(Some(*value)));
    }
    effect
}

/// A package's knobs as far as it has them, each inside its range: a
/// preset written for more of them than there are still works.
fn fitted(package: &str, params: BTreeMap<String, f64>) -> BTreeMap<String, f64> {
    let catalogue = Catalogue::builtin();
    let Some(package) = catalogue.get(package) else {
        return params;
    };
    params
        .into_iter()
        .filter_map(|(name, value)| {
            let knob = package
                .manifest
                .params
                .iter()
                .find(|knob| knob.key == name)?;
            Some((name, value.clamp(knob.min, knob.max)))
        })
        .collect()
}

/// Whether there is such a package and its knobs can be so.
pub(crate) fn check(
    package: &str,
    kind: Kind,
    params: &BTreeMap<String, f64>,
) -> Result<(), ApiError> {
    let catalogue = Catalogue::builtin();
    let found = catalogue
        .get(package)
        .filter(|found| found.manifest.effect.kind == kind)
        .ok_or_else(|| {
            ApiError::invalid(format!(
                "there is no {} {package}",
                if kind == Kind::Transition {
                    "transition"
                } else {
                    "effect"
                }
            ))
        })?;
    for (name, value) in params {
        let knob = found
            .manifest
            .params
            .iter()
            .find(|knob| knob.key == *name)
            .ok_or_else(|| {
                let known: Vec<&str> = found
                    .manifest
                    .params
                    .iter()
                    .map(|knob| knob.key.as_str())
                    .collect();
                ApiError::invalid(format!(
                    "{package} has no {name}: it has {}",
                    known.join(", ")
                ))
            })?;
        finite(&format!("{package}'s {name}"), *value, knob.min, knob.max)?;
    }
    Ok(())
}

impl Api {
    /// [`crate::Request::BridgeRun`].
    pub(crate) fn bridge(
        &mut self,
        path: &str,
        actions: &[Value],
        dry_run: bool,
    ) -> Result<BridgeReport, ApiError> {
        if actions.is_empty() || actions.len() > MOST {
            return Err(ApiError::invalid(format!(
                "give between 1 and {MOST} actions"
            )));
        }
        let dirs = self.dirs.clone();
        let mut run = Run::new(&dirs, Document::clone(&self.session(path)?.document()));
        let mut out = Vec::new();
        for given in actions {
            let name = given["do"].as_str().unwrap_or_default().to_owned();
            let mut result = BridgeResult {
                action: name,
                ..BridgeResult::default()
            };
            let before = (run.document.clone(), run.commands.len());
            let went = serde_json::from_value::<Action>(given.clone())
                .map_err(|error| ApiError::invalid(error.to_string()))
                .and_then(|action| run.act(&action));
            match went {
                Ok((clips, note)) => {
                    result.ok = true;
                    result.clips = clips.iter().map(ToString::to_string).collect();
                    result.note = note;
                }
                Err(error) => {
                    // Half of one is none of it.
                    run.document = before.0;
                    run.commands.truncate(before.1);
                    result.error = Some(error.message);
                }
            }
            out.push(result);
        }
        let mut changed = false;
        if !dry_run && let Some(command) = run.whole() {
            self.apply_doc(path, command)?;
            changed = true;
        }
        Ok(BridgeReport {
            changed,
            actions: out,
        })
    }
}
