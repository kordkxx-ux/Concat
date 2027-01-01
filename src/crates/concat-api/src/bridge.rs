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
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use concat_doc::commands::{self, Command as Doc, ItemPatch};
use concat_doc::model::{self as dm, ItemId, Model};
use concat_doc::{Document, Origin, Tick, TickDur};
use concat_effects::Catalogue;
use concat_effects::manifest::Kind;
use concat_footage::action::Action as Moves;
use concat_footage::people::People;
use concat_footage::reframe;
use concat_footage::shots::Shots;
use concat_host::AppDirs;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::beats::tick;
use crate::football::{Back, Football};
use crate::heads::{BUMP, bumped, footage};
use crate::message::{BridgeReport, BridgeResult, BumpAsk, Event, Started};
use crate::mixtape::Mixtape;
use crate::track::{AttachAsk, EffectAsk};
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
    pub(crate) fn wire(self) -> KeyEase {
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
    pub(crate) fn wire(self) -> KeyProperty {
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

    /// Where a clip holds it.
    pub(crate) fn track(self, item: &dm::Item) -> &dm::Animated<f64> {
        match self {
            Property::X => &item.picture.offset_x,
            Property::Y => &item.picture.offset_y,
            Property::Scale => &item.picture.scale,
            Property::ScaleX => &item.picture.stretch_x,
            Property::ScaleY => &item.picture.stretch_y,
            Property::Rotation => &item.picture.rotation,
            Property::Opacity => &item.picture.opacity,
            Property::Volume => &item.sound.volume,
        }
    }

    pub(crate) fn range(self) -> (f64, f64) {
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
    /// The mixtapes' own is a shake of another kind.
    fn package(self) -> &'static str {
        match self {
            ShakePreset::MixtapeHard => "overflow.mixtape-shake",
            _ => SHAKE,
        }
    }

    fn knobs(self) -> &'static [(&'static str, f64)] {
        match self {
            ShakePreset::MixtapeHard => &[
                ("amount", 130.0),
                ("lens", 60.0),
                ("length", 400.0),
                ("blur", 40.0),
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
    /// Makes a knob of an effect, or a number of the clip itself, follow the
    /// sound over the clip: a jump on every kick or snare, or up and down
    /// with how loud the low end, the middle or the top is. Leaves plain
    /// keys; those there before go. The sound has to have been heard with
    /// `hits.find` first.
    React {
        /// The clip.
        clip: String,
        /// The effect's place in the chain, with `param`.
        #[serde(default)]
        index: Option<usize>,
        /// The effect's knob.
        #[serde(default)]
        param: Option<String>,
        /// The clip's own number instead of an effect's; `scale` jumps by a
        /// quarter of itself when no `to` is given.
        #[serde(default)]
        property: Option<Property>,
        /// To what, and how.
        #[serde(flatten)]
        ask: crate::message::ReactAsk,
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
    /// Makes a title, a sticker, a picture or a video go along with what
    /// `clips.track` followed in the clip under it: by keys on its place,
    /// size and turn, in place of those there.
    Attach {
        /// The clip that goes along.
        clip: String,
        /// With what, and how.
        #[serde(flatten)]
        ask: AttachAsk,
    },
    /// Puts an effect on a clip that works only where what `clips.track`
    /// followed in it is: blurs a face, makes a sign glow. The place is a
    /// mask of the clip's with keys on it.
    AttachEffect {
        /// The clip it was followed in.
        clip: String,
        /// Which effect, and how it follows.
        #[serde(flatten)]
        ask: EffectAsk,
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
    /// A copy of the clip in the same place in time, on a lane over it: with
    /// `cutout` the character alone, so that what is done to the copy is
    /// done to them and what is done to the clip is done to what is behind.
    DuplicateOver {
        /// The clip.
        clip: String,
        /// Its background taken away.
        #[serde(default)]
        cutout: bool,
        /// What is kept: `person`, `object`, or `auto`.
        #[serde(default)]
        subject: Option<wire::Subject>,
    },
    /// The clip's character comes in first, cut out, over the clip before
    /// it, and on the cut their own background is there behind them.
    CutoutIn {
        /// The clip that is cut to.
        clip: String,
        /// How long before the cut, 0.15 to 1.5; 0.4 when left out.
        #[serde(default)]
        seconds: Option<f64>,
        /// Where they come from.
        #[serde(default)]
        side: ComesFrom,
        /// The clip before goes dark behind them, 0 to 100; 70 when left out.
        #[serde(default)]
        dark: Option<f64>,
        /// A white line around them; off unless it is asked for.
        #[serde(default)]
        outline: bool,
        /// Who: `person`, `object`, or `auto`.
        #[serde(default)]
        subject: Option<wire::Subject>,
    },
    /// The camera flies into the face of the clip before, which is the face
    /// of this one as it lands. Uses the heads `clips.heads` found; without
    /// them, the middle of the picture.
    FaceZoom {
        /// The clip that is cut to.
        clip: String,
        /// How long, 0.1 to 1.5; 0.36 when left out.
        #[serde(default)]
        seconds: Option<f64>,
    },
    /// Real motion blur on clips: what moves in the picture, and what their
    /// shakes move, is smeared as far as it went.
    MotionBlur {
        /// The clips; every video and picture on the timeline when left out.
        #[serde(default)]
        clips: Option<Vec<String>>,
        /// How much, 0 to 200; 60 when left out, 0 takes it off.
        #[serde(default)]
        amount: Option<f64>,
    },
    /// Keeps the people of videos in the frame: each is cropped to fill it
    /// and follows them, by keys on its place, in place of the scale, place
    /// and keys it had. With `width` and `height` the timeline is given that
    /// frame first, in the same step. A video has to have been looked
    /// through with `clips.heads` first.
    Reframe {
        /// The clips; when left out, every video on the timeline but those
        /// made smaller than the frame.
        #[serde(default)]
        clips: Option<Vec<String>>,
        /// The frame's new width in pixels; `height` with it.
        #[serde(default)]
        width: Option<u32>,
        /// The frame's new height in pixels; `width` with it.
        #[serde(default)]
        height: Option<u32>,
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
    /// The whole football edit out of them: the goal, or a photo a beat,
    /// then from the drop a shot a beat that zooms and plays there and back.
    /// `bridge.prepare` first writes the videos' ways back.
    Football(Football),
    /// An edit of the person's clips cut as another one is: a new shot
    /// wherever the video `pattern` has one, over its sound. It has to have
    /// been looked through with `clips.scenes` first, and goes.
    RepeatEdit(crate::twin::Repeat),
    /// Photos move as if the camera did, the character nearer than what is
    /// behind them. Their masks are found as it is shown.
    LivePhoto(crate::lively::LivePhoto),
    /// Copies of a clip's character that do what they do a moment later,
    /// beside them or as a trail.
    Clones(crate::lively::Clones),
    /// 2 to 9 clips at once, each in a cell of its own.
    Collage(crate::lively::Collage),
    /// Lines drawn by hand over the picture, which draw themselves.
    Doodle(crate::doodle::Doodle),
}

/// Where a character comes in from.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComesFrom {
    /// Up from under the frame.
    #[default]
    Below,
    /// From the left.
    Left,
    /// From the right.
    Right,
    /// Large, down to their size.
    Front,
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
    /// Black on a white strip at the top.
    Strip,
    /// Small, white and wide apart, in the middle: a name on black.
    Sign,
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
            TextLook::Strip => (
                wire::TextStyle {
                    font_family: "Montserrat".to_owned(),
                    font_weight: 800.0,
                    font_size: 0.036,
                    color: "#0a0a0a".to_owned(),
                    background: "#ffffff".to_owned(),
                    shadow: false,
                    ..plain
                },
                -0.4,
            ),
            TextLook::Sign => (
                wire::TextStyle {
                    font_family: "Montserrat".to_owned(),
                    font_weight: 700.0,
                    font_size: 0.024,
                    tracking: 0.004,
                    ..plain
                },
                0.0,
            ),
        }
    }
}

/// Who is in a stretch of a file, and its shots, as the store has them.
struct Looked {
    file: String,
    span: (f64, f64),
    people: People,
    shots: Shots,
}

/// The edit as it goes: the document so far and the commands that made it.
pub(crate) struct Run<'a> {
    pub(crate) dirs: &'a AppDirs,
    /// The project's folder.
    pub(crate) project: PathBuf,
    pub(crate) document: Document<Model>,
    commands: Vec<Doc>,
    /// The ways back that would be shown if they were written.
    pub(crate) wants: Vec<Back>,
    /// Only tried: nothing is written to the disk.
    pub(crate) dry: bool,
}

/// What one command came to.
pub(crate) struct Made {
    /// The clips it made.
    pub(crate) items: Vec<ItemId>,
    /// What it would select.
    pub(crate) selection: Vec<ItemId>,
}

impl<'a> Run<'a> {
    pub(crate) fn new(dirs: &'a AppDirs, project: PathBuf, document: Document<Model>) -> Run<'a> {
        Run {
            dirs,
            project,
            document,
            commands: Vec::new(),
            wants: Vec::new(),
            dry: false,
        }
    }

    /// The file a way back is in, once it is written.
    pub(crate) fn turned(&self, way: &Back) -> Option<PathBuf> {
        target_of(&self.project, way).filter(|file| file.is_file())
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

    pub(crate) fn item(&self, clip: &str) -> Result<(ItemId, &dm::Item), ApiError> {
        let no = || ApiError::invalid(format!("no clip {clip} on the timeline"));
        let id: ItemId = clip.parse().map_err(|_| no())?;
        Ok((id, self.document.items.get(id).ok_or_else(no)?))
    }

    /// A copy of a clip on the first lane free over it, `long` seconds of it
    /// from `start` on, showing the file up to where the clip begins to when
    /// it is a lead-in; the copy.
    pub(crate) fn copy_over(
        &mut self,
        id: ItemId,
        lead: Option<f64>,
        subject: Option<wire::Subject>,
    ) -> Result<ItemId, ApiError> {
        let gone = || ApiError::failed("the copy was not made");
        let (from, _) = self
            .document
            .items
            .get(id)
            .map(|item| span(item))
            .ok_or_else(gone)?;
        let copy = self
            .put(Doc::DuplicateClips { items: vec![id] })?
            .selection
            .first()
            .copied()
            .ok_or_else(gone)?;
        let name = copy.to_string();
        let over = |start: f64, run: &Run<'_>| Wire::MoveClips {
            moves: vec![wire::ClipMove {
                clip_id: name.clone(),
                start,
                // Its own lane is taken there, so it goes up to the first
                // that is free, or a new one.
                track_id: run.document.items.get(id).map(|item| item.lane.to_string()),
            }],
        };
        match lead {
            None => {
                let command = over(from, self);
                self.wire(&command)?;
            }
            Some(lead) => {
                self.wire(&Wire::SetClipSpeedCurve {
                    clip_id: name.clone(),
                    curve: None,
                    ripple: false,
                })?;
                let item = self.document.items.get(copy).ok_or_else(gone)?;
                let (before, _) = crate::insight::spare(&self.document, item);
                let whole = span(item).1 - span(item).0;
                let film = crate::beats::is_video(&self.document, item);
                if film && before >= lead && !self.cut_before(item, lead) {
                    // What was filmed up to the cut.
                    let command = over(from, self);
                    self.wire(&command)?;
                    self.trim(copy, wire::TrimEdge::Start, -lead)?;
                    self.trim(copy, wire::TrimEdge::End, -whole)?;
                } else {
                    // A still, or nothing filmed before it: its first
                    // moment, held.
                    let kept = if film { (lead * 0.1).max(0.034) } else { lead }.min(whole);
                    self.trim(copy, wire::TrimEdge::End, kept - whole)?;
                    if film {
                        self.wire(&Wire::SetClipSpeed {
                            clip_id: name.clone(),
                            speed: (kept / lead).max(0.05),
                            ripple: false,
                        })?;
                    }
                    let item = self.document.items.get(copy).ok_or_else(gone)?;
                    let command = over((from - (span(item).1 - span(item).0)).max(0.0), self);
                    self.wire(&command)?;
                }
            }
        }
        self.put(Doc::UpdateClip {
            item: copy,
            patch: ItemPatch {
                muted: Some(true),
                ..ItemPatch::default()
            },
        })?;
        if let Some(subject) = subject {
            self.wire(&Wire::SetClipCutout {
                clip_id: name,
                cutout: Some(wire::Cutout {
                    mode: wire::CutoutMode::Auto,
                    subject,
                    feather: 0.006,
                    strokes: Vec::new(),
                }),
            })?;
        }
        Ok(copy)
    }

    /// Whether another shot of the footage ends within `lead` seconds
    /// before a clip begins: what was filmed up to it is somebody else.
    fn cut_before(&self, item: &dm::Item, lead: f64) -> bool {
        let known = crate::beats::file_of(&self.document, item)
            .and_then(|file| Moves::known(self.dirs, Path::new(file)));
        let (Some(action), Some((a, b))) = (
            known,
            crate::beats::source_of(item, TickDur::ZERO, item.len),
        ) else {
            return false;
        };
        let pace = (b - a).abs() / (span(item).1 - span(item).0).max(1e-6);
        action
            .cuts
            .iter()
            .any(|cut| *cut > a - lead * pace + 0.02 && *cut <= a + 0.02)
    }

    pub(crate) fn trim(
        &mut self,
        id: ItemId,
        edge: wire::TrimEdge,
        delta: f64,
    ) -> Result<(), ApiError> {
        if delta.abs() > 1e-6 {
            self.wire(&Wire::TrimClip {
                clip_id: id.to_string(),
                edge,
                delta,
                ripple: false,
            })?;
        }
        Ok(())
    }

    /// The clip that ends where `id` starts, on its lane.
    pub(crate) fn before(&self, id: ItemId) -> Option<ItemId> {
        let item = self.document.items.get(id)?;
        let cut = span(item).0;
        self.document
            .items
            .iter()
            .find(|(other, before)| {
                *other != id && before.lane == item.lane && (span(before).1 - cut).abs() < 0.02
            })
            .map(|(id, _)| id)
    }

    /// [`Action::CutoutIn`]; the copy and how long it leads.
    pub(crate) fn cutout_in(
        &mut self,
        id: ItemId,
        seconds: f64,
        from: ComesFrom,
        dark: f64,
        outline: bool,
        subject: wire::Subject,
    ) -> Result<ItemId, ApiError> {
        let last = self.before(id).ok_or_else(|| {
            ApiError::invalid(
                "nothing ends where this clip starts, so there is nobody to come in over",
            )
        })?;
        let before = self
            .document
            .items
            .get(last)
            .map(|item| span(item))
            .unwrap_or_default();
        let lead = seconds.min((before.1 - before.0) * 0.95);
        let copy = self.copy_over(id, Some(lead), Some(subject))?;
        // Their own hits belong to the cut, not to the way in.
        self.chain(copy, |effects| {
            effects.retain(|effect| !crate::insight::LOUD.contains(&effect.package.as_str()));
            // Over black, the rim of the background they were cut out of
            // would be a halo.
            effects.insert(0, effect_of("overflow.clean-edge", &BTreeMap::new()));
            if outline {
                effects.push(effect_of(
                    "overflow.outline",
                    &BTreeMap::from([("width".to_owned(), 30.0), ("glow".to_owned(), 25.0)]),
                ));
            }
            Ok(())
        })?;
        let item = self
            .document
            .items
            .get(copy)
            .ok_or_else(|| ApiError::failed("the copy is gone"))?;
        let picture = &item.picture;
        let (x, y, scale) = (
            picture.offset_x.value,
            picture.offset_y.value,
            picture.scale.value,
        );
        let name = copy.to_string();
        let ways: &[(KeyProperty, f64, f64)] = match from {
            ComesFrom::Below => &[(KeyProperty::OffsetY, y + 0.95, y)],
            ComesFrom::Left => &[(KeyProperty::OffsetX, x - 1.0, x)],
            ComesFrom::Right => &[(KeyProperty::OffsetX, x + 1.0, x)],
            ComesFrom::Front => &[
                (KeyProperty::Scale, scale * 2.6, scale),
                (KeyProperty::Opacity, 0.0, 1.0),
            ],
        };
        for (property, start, end) in ways {
            for (at, value, ease) in [(0.0, *start, Curve::Linear), (0.72, *end, Curve::EaseOut)] {
                self.wire(&Wire::SetClipKey {
                    clip_id: name.clone(),
                    property: *property,
                    at,
                    value,
                    ease: ease.wire(),
                })?;
            }
        }
        if dark > 0.0 {
            let item = self
                .document
                .items
                .get(last)
                .ok_or_else(|| ApiError::failed("a clip is gone"))?;
            let end = item.offset + item.len;
            let begin = end - (tick(lead) - Tick::ZERO);
            let middle = end - (tick(lead * 0.55) - Tick::ZERO);
            self.chain(last, |effects| {
                // Its own grade goes dark, rather than a second one over it.
                let at = effects
                    .iter()
                    .rposition(|effect| effect.package == "concat.adjust")
                    .unwrap_or_else(|| {
                        effects.push(effect_of("concat.adjust", &BTreeMap::new()));
                        effects.len() - 1
                    });
                // The light goes first, and what is white by nature, as a sky,
                // is taken down to black with it.
                let share = dark / 100.0;
                for (name, down, least) in [
                    ("exposure", 3.0 * share, -3.0),
                    ("brightness", 100.0 * share * share, -100.0),
                ] {
                    let held = effects[at]
                        .params
                        .get(name)
                        .and_then(|param| param.value)
                        .unwrap_or(0.0);
                    let mut param = dm::Param::fixed(Some(held));
                    param.keys = vec![
                        dm::Key::linear(begin, held),
                        dm::Key::linear(middle, (held - down).max(least)),
                    ];
                    effects[at].params.insert(name.to_owned(), param);
                }
                Ok(())
            })?;
        }
        Ok(copy)
    }

    /// [`Action::FaceZoom`]: where the two faces are, as the transition's
    /// knobs; none when either is not known.
    pub(crate) fn faces(
        &self,
        last: ItemId,
        next: ItemId,
        long: f64,
    ) -> Option<BTreeMap<String, f64>> {
        let (a, b) = (
            self.document.items.get(last)?,
            self.document.items.get(next)?,
        );
        let end = span(a).1 - span(a).0;
        let from = crate::heads::on_frame(self.dirs, &self.document, a, (end - 0.03).max(0.0))?;
        let to = crate::heads::on_frame(self.dirs, &self.document, b, long * 0.2)?;
        let share = |v: f64| (v * 100.0).clamp(0.0, 100.0);
        // A smaller face next would be flying back: into it a little anyway.
        let grow = (to.2 / from.2.max(0.02)).clamp(1.5, 6.0);
        Some(BTreeMap::from([
            ("from_x".to_owned(), share(from.0)),
            ("from_y".to_owned(), share(from.1)),
            ("to_x".to_owned(), share(to.0)),
            ("to_y".to_owned(), share(to.1)),
            ("grow".to_owned(), grow),
        ]))
    }

    /// The motion blur of a clip, `amount` of it, last in its chain; none
    /// for nothing.
    pub(crate) fn blur(&mut self, id: ItemId, amount: f64) -> Result<(), ApiError> {
        self.chain(id, |effects| {
            effects.retain(|effect| effect.package != BLUR);
            if amount > 0.0 {
                effects.push(effect_of(
                    BLUR,
                    &BTreeMap::from([("amount".to_owned(), amount)]),
                ));
            }
            Ok(())
        })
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

    /// [`Action::Reframe`]: the clips it framed, and what it left alone.
    fn reframe(
        &mut self,
        clips: Option<&[String]>,
        frame: (Option<u32>, Option<u32>),
    ) -> Result<(Vec<ItemId>, Option<String>), ApiError> {
        let showing = self
            .document
            .view
            .showing
            .ok_or_else(|| ApiError::invalid("there is no timeline open"))?;
        match frame {
            (None, None) => {}
            (Some(width), Some(height)) => {
                for (name, value) in [("width", width), ("height", height)] {
                    finite(name, f64::from(value), 16.0, 8192.0)?;
                }
                let mut frame = self
                    .document
                    .sequences
                    .get(showing)
                    .ok_or_else(|| ApiError::invalid("there is no timeline open"))?
                    .frame
                    .clone();
                if let (Some(width), Some(height)) =
                    (NonZeroU32::new(width), NonZeroU32::new(height))
                {
                    (frame.width, frame.height) = (width, height);
                }
                self.put(Doc::SetTimelineVideo {
                    sequence: showing,
                    frame,
                })?;
            }
            _ => return Err(ApiError::invalid("give width and height together")),
        }
        let is_video = |item: &dm::Item| {
            matches!(&item.content, dm::Content::Media(cut)
                if !matches!(cut.take, dm::Take::Sound)
                    && self.document.media.get(cut.media)
                        .is_some_and(|media| media.kind == dm::MediaKind::Video))
        };
        let ids: Vec<ItemId> = match clips {
            Some(clips) => {
                let mut ids = Vec::new();
                for clip in clips {
                    let (id, item) = self.item(clip)?;
                    if !is_video(item) {
                        return Err(ApiError::invalid(format!("{clip} is not a video")));
                    }
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                ids
            }
            None => self
                .document
                .items
                .iter()
                .filter(|(_, item)| {
                    self.document.lanes.get(item.lane).map(|lane| lane.sequence) == Some(showing)
                        && is_video(item)
                        && (item.picture.scale.is_keyed() || item.picture.scale.value > 0.999)
                })
                .map(|(id, _)| id)
                .collect(),
        };
        if ids.is_empty() {
            return Err(ApiError::invalid("there is no video to reframe"));
        }
        let (upright, turned): (Vec<ItemId>, Vec<ItemId>) = ids
            .into_iter()
            .partition(|id| reframe::upright(&self.document, *id));
        if upright.is_empty() {
            return Err(ApiError::invalid(
                "a turned video cannot be reframed: set its rotation to 0 and remove its rotation keys first",
            ));
        }
        // An edit's pieces are mostly of a few files: each is read once.
        let mut known: Vec<Looked> = Vec::new();
        let mut framed = Vec::new();
        for id in upright {
            let Some((file, _, span)) = self
                .document
                .items
                .get(id)
                .and_then(|item| footage(&self.document, item))
            else {
                continue;
            };
            let at = match known
                .iter()
                .position(|looked| looked.file == file && looked.span == span)
            {
                Some(at) => at,
                None => {
                    let (people, shots) = People::known_with_shots(
                        self.dirs,
                        Path::new(&file),
                        span,
                    )
                    .ok_or_else(|| {
                        ApiError::invalid(format!(
                            "nobody has looked for people in {id} yet: clips.heads on it first"
                        ))
                    })?;
                    known.push(Looked {
                        file,
                        span,
                        people,
                        shots,
                    });
                    known.len() - 1
                }
            };
            let Looked { people, shots, .. } = &known[at];
            if let Some(command) = reframe::command(&self.document, id, shots, people) {
                self.put(command)?;
                framed.push(id);
            }
        }
        let note = if !turned.is_empty() {
            Some(format!(
                "left alone, because they are turned: {}",
                turned
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        } else {
            framed
                .is_empty()
                .then(|| "the footage is the frame's shape already".to_owned())
        };
        Ok((framed, note))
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
                let track = property.track(item);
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
                    let at = index.unwrap_or(end_of(effects)).min(effects.len());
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
            Action::React {
                clip,
                index,
                param,
                property,
                ask,
            } => {
                let (id, _) = self.item(clip)?;
                match (property, index, param) {
                    (Some(property), None, None) => self.react_clip(id, *property, ask)?,
                    (None, Some(index), Some(param)) => self.react(id, *index, param, ask)?,
                    _ => {
                        return Err(ApiError::invalid(
                            "react takes an effect's index and param, or a property of the clip",
                        ));
                    }
                }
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
                let knobs = fitted(preset.package(), knobs);
                check(preset.package(), Kind::Effect, &knobs)?;
                let shakes = [SHAKE, "overflow.mixtape-shake"];
                self.chain(id, |effects| {
                    let at = effects
                        .iter()
                        .position(|effect| shakes.contains(&effect.package.as_str()));
                    effects.retain(|effect| !shakes.contains(&effect.package.as_str()));
                    let at = at.unwrap_or(end_of(effects)).min(effects.len());
                    effects.insert(at, effect_of(preset.package(), &knobs));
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
            Action::Attach { clip, ask } => {
                let (id, _) = self.item(clip)?;
                Ok((Vec::new(), self.attach(id, ask)?))
            }
            Action::AttachEffect { clip, ask } => {
                let (id, _) = self.item(clip)?;
                Ok((Vec::new(), self.attach_effect(id, ask)?))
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
            Action::DuplicateOver {
                clip,
                cutout,
                subject,
            } => {
                let (id, item) = self.item(clip)?;
                if !crate::beats::is_picture(&self.document, item) && *cutout {
                    return Err(ApiError::invalid("only a video or a picture is cut out"));
                }
                let copy = self.copy_over(
                    id,
                    None,
                    cutout.then(|| subject.unwrap_or(wire::Subject::Person)),
                )?;
                Ok((vec![copy], None))
            }
            Action::CutoutIn {
                clip,
                seconds,
                side,
                dark,
                outline,
                subject,
            } => {
                let (id, item) = self.item(clip)?;
                if !crate::beats::is_picture(&self.document, item) {
                    return Err(ApiError::invalid("only a video or a picture is cut out"));
                }
                let (seconds, dark) = (seconds.unwrap_or(0.4), dark.unwrap_or(70.0));
                finite("seconds", seconds, 0.15, 1.5)?;
                finite("dark", dark, 0.0, 100.0)?;
                let copy = self.cutout_in(
                    id,
                    seconds,
                    *side,
                    dark,
                    *outline,
                    subject.unwrap_or(wire::Subject::Person),
                )?;
                Ok((vec![copy], None))
            }
            Action::FaceZoom { clip, seconds } => {
                let (id, item) = self.item(clip)?;
                let cut = span(item).0;
                let last = self.before(id).ok_or_else(|| {
                    ApiError::invalid(
                        "nothing ends where this clip starts, so there is no cut to go over",
                    )
                })?;
                let long = seconds.unwrap_or(0.36);
                finite("seconds", long, 0.1, 1.5)?;
                let faces = self.faces(last, id, long);
                let note = faces.is_none().then(|| {
                    "a face was not known on both sides, so it flies into the middle: clips.heads on both, then again".to_owned()
                });
                let start = (cut - long * crate::mixtape::landing(FACE)).max(0.0);
                let made = self.transition(FACE, start, long, &faces.unwrap_or_default())?;
                Ok((vec![made], note))
            }
            Action::MotionBlur { clips, amount } => {
                let amount = amount.unwrap_or(60.0);
                finite("amount", amount, 0.0, 200.0)?;
                let ids: Vec<ItemId> = match clips {
                    Some(clips) => {
                        let mut ids = Vec::new();
                        for clip in clips {
                            let (id, item) = self.item(clip)?;
                            if !crate::beats::is_picture(&self.document, item) {
                                return Err(ApiError::invalid(format!(
                                    "{clip} is neither a video nor a picture"
                                )));
                            }
                            ids.push(id);
                        }
                        ids
                    }
                    None => self
                        .document
                        .items
                        .iter()
                        .filter(|(_, item)| crate::beats::is_picture(&self.document, item))
                        .map(|(id, _)| id)
                        .collect(),
                };
                for id in ids {
                    self.blur(id, amount)?;
                }
                none
            }
            Action::Reframe {
                clips,
                width,
                height,
            } => self.reframe(clips.as_deref(), (*width, *height)),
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
            Action::Football(ask) => {
                let note = crate::football::make(self, ask)?;
                Ok((Vec::new(), Some(note)))
            }
            Action::RepeatEdit(ask) => {
                let note = crate::twin::make(self, ask)?;
                Ok((Vec::new(), Some(note)))
            }
            Action::LivePhoto(ask) => Ok((crate::lively::live_photo(self, ask)?, None)),
            Action::Clones(ask) => Ok((crate::lively::clones(self, ask)?, None)),
            Action::Collage(ask) => Ok((crate::lively::collage(self, ask)?, None)),
            Action::Doodle(ask) => crate::doodle::make(self, ask),
        }
    }
}

/// Where a way back is written, whether it is yet or not.
fn target_of(project: &Path, way: &Back) -> Option<PathBuf> {
    concat_host::reverse::target_for(project, &way.media, way.start, way.covered, false)
}

/// Takes back what [`Run::cutout_in`] did to the light of the clip before.
pub(crate) fn lit_again(effects: &mut Vec<dm::Effect>) {
    effects.retain_mut(|effect| {
        if effect.package != "concat.adjust" {
            return true;
        }
        let mut dimmed = false;
        for name in ["exposure", "brightness"] {
            if let Some(param) = effect.params.get_mut(name)
                && let [from, to] = &param.keys[..]
                && to.value < from.value
            {
                *param = dm::Param::fixed(Some(from.value));
                dimmed = true;
            }
        }
        // One that was put there for it goes altogether.
        !dimmed
            || effect
                .params
                .values()
                .any(|param| !param.keys.is_empty() || param.value.is_none_or(|value| value != 0.0))
    });
}

/// The motion blur, which goes after whatever moves the picture.
pub(crate) const BLUR: &str = "overflow.live-blur";
/// Where a new effect goes: last, but before the motion blur.
pub(crate) fn end_of(effects: &[dm::Effect]) -> usize {
    match effects.last() {
        Some(last) if last.package == BLUR => effects.len() - 1,
        _ => effects.len(),
    }
}
/// The zoom from face to face.
pub(crate) const FACE: &str = "overflow.face-zoom";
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

pub(crate) fn finite(name: &str, value: f64, low: f64, high: f64) -> Result<(), ApiError> {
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

pub(crate) fn nth(effects: &mut [dm::Effect], index: usize) -> Result<&mut dm::Effect, ApiError> {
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

/// Does the actions on a copy of the document: everything that worked as one
/// command, none when nothing did, and how each went.
pub(crate) fn ran(
    dirs: &AppDirs,
    project: PathBuf,
    document: &Document<Model>,
    actions: &[Value],
    dry: bool,
) -> Result<(Option<Doc>, Vec<BridgeResult>), ApiError> {
    let (run, out) = tried(dirs, project, document, actions, dry)?;
    Ok((run.whole(), out))
}

/// [`ran`], with what it came to still in hand.
fn tried<'a>(
    dirs: &'a AppDirs,
    project: PathBuf,
    document: &Document<Model>,
    actions: &[Value],
    dry: bool,
) -> Result<(Run<'a>, Vec<BridgeResult>), ApiError> {
    if actions.is_empty() || actions.len() > MOST {
        return Err(ApiError::invalid(format!(
            "give between 1 and {MOST} actions"
        )));
    }
    let mut run = Run::new(dirs, project, document.clone());
    run.dry = dry;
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
    Ok((run, out))
}

/// The files the actions would use if they were there: the videos' ways
/// back, each once.
pub(crate) fn ways_back(
    dirs: &AppDirs,
    project: PathBuf,
    document: &Document<Model>,
    actions: &[Value],
) -> Result<Vec<concat_host::ReverseRequest>, ApiError> {
    let (run, _) = tried(dirs, project.clone(), document, actions, true)?;
    let mut wanted: Vec<concat_host::ReverseRequest> = Vec::new();
    for way in run.wants {
        let target = target_of(&project, &way)
            .ok_or_else(|| ApiError::failed(format!("could not read {}", way.media)))?;
        if wanted.iter().all(|other| other.target != target) {
            wanted.push(concat_host::ReverseRequest {
                media_path: way.media,
                audio_only: false,
                start: way.start,
                duration: way.covered,
                target,
            });
        }
    }
    Ok(wanted)
}

impl Api {
    /// [`crate::Request::BridgeRun`].
    pub(crate) fn bridge(
        &mut self,
        path: &str,
        actions: &[Value],
        dry_run: bool,
    ) -> Result<BridgeReport, ApiError> {
        let dirs = self.dirs.clone();
        let session = self.session(path)?;
        let project = PathBuf::from(session.path());
        let document = Document::clone(&session.document());
        let (command, out) = ran(&dirs, project, &document, actions, dry_run)?;
        let mut changed = false;
        if !dry_run && let Some(command) = command {
            self.apply_doc(path, command)?;
            changed = true;
        }
        Ok(BridgeReport {
            changed,
            actions: out,
        })
    }

    /// [`crate::Request::BridgePrepare`].
    pub(crate) fn prepare_bridge(
        &mut self,
        path: &str,
        actions: &[Value],
    ) -> Result<Started, ApiError> {
        if self.reversers.is_busy() {
            return Err(ApiError::failed("a reverse is already running"));
        }
        let dirs = self.dirs.clone();
        let (project, wanted) = {
            let session = self.session(path)?;
            let document = Document::clone(&session.document());
            let project = PathBuf::from(session.path());
            let wanted = ways_back(&dirs, project.clone(), &document, actions)?;
            (project, wanted)
        };
        let path = project.to_string_lossy().into_owned();
        let started = Started {
            job: self.jobs.mint(),
            path: path.clone(),
            output: String::new(),
        };
        let job = started.job.clone();
        let events = Arc::clone(&self.events);
        let reversers = Arc::clone(&self.reversers);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        self.stoppable(started, "reversing for an edit", stop, move || {
            let count = wanted.len().max(1) as f32;
            for (index, one) in wanted.iter().enumerate() {
                let mut said = |fraction: f32| {
                    if stopped.load(Ordering::Relaxed) {
                        reversers.cancel();
                    }
                    events(Event::BridgeProgress {
                        job: job.clone(),
                        path: path.clone(),
                        fraction: (index as f32 + fraction.clamp(0.0, 1.0)) / count,
                    });
                };
                let went = if stopped.load(Ordering::Relaxed) {
                    Err(concat_core::Halt::Cancelled)
                } else {
                    reversers.reverse(one, &mut said).map(|_| ())
                };
                if let Err(halt) = went {
                    return Event::BridgeFailed {
                        job,
                        path,
                        error: crate::halt_error(halt, "The preparing was cancelled"),
                    };
                }
            }
            Event::BridgeDone {
                job,
                path,
                files: wanted.len() as u32,
            }
        })
    }
}
