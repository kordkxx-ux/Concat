// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Draws the pictures of the phone's library, for `scripts/phone-cards.sh`:
//! one for every picture package and every preset, under the phone's
//! `assets/cards`. An effect that stands still is one square; one that moves
//! is a strip of squares, its most telling moment first, which is the one
//! shown while the pictures are kept from moving.
//!
//! No single picture suits every effect, so each kind has a scene of its own
//! (`tests/scenes`): daylight, skin and loud colour for a look; a night
//! street with neon for a glow; a tiled wall, whose straight lines give a
//! shake or a bend away; a figure cut out for an outline; a screen for a key;
//! two shots with nothing in common for a transition. An effect that changes
//! how the picture looks rather than where it is shows before and after,
//! either side of a line.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use concat_core::frame::Frame;
use concat_core::time::Rational;
use concat_effects::applied::AppliedFilter;
use concat_effects::{At, Catalogue};
use concat_media::{DecodeOptions, Decoder, FrameSource};
use concat_render::{Compositor, FramePlan, PlannedLayer, WgpuCompositor, detached_clip};

/// The side a picture is drawn at, and what it is brought down by: a strip's
/// squares to 144, a still, which is one square and not ten, to 216.
const DRAWN: u32 = 432;
const MOVING: u32 = 3;
const STILL: u32 = 2;
/// Pictures in a strip, and milliseconds of the clip from one to the next.
const PICTURES: usize = 10;
const APART: i64 = 67;
/// How far through its cut each picture of a transition is: it holds on
/// both shots, long enough to see that there are two.
const CUT: [f64; PICTURES] = [0.0, 0.0, 0.15, 0.3, 0.42, 0.54, 0.68, 0.84, 1.0, 1.0];
/// The pictures of a transition that may come first in its strip, those with
/// both shots in them before the rest.
const CUT_FIRST: [usize; 6] = [4, 3, 5, 2, 6, 7];

#[derive(serde::Deserialize)]
struct Link {
    id: String,
    params: BTreeMap<String, f64>,
}

#[derive(serde::Deserialize)]
struct Preset {
    id: String,
    category: String,
    chain: Vec<Link>,
}

/// What an effect is shown on.
#[derive(Clone, Copy, PartialEq)]
enum Scene {
    /// Daylight, skin, sky and loud colour.
    Day,
    /// A dark street with neon.
    Night,
    /// The figure before a tiled wall.
    Wall,
    /// The same, the figure swinging to the right and back: footage, for what
    /// only shows on a picture that moves by itself.
    Footage,
    /// The figure cut out, the effect on her alone.
    Cutout,
    /// The figure before a screen of one colour, over a sunset.
    Keyed([u8; 3]),
    /// Fireworks on black, over the figure.
    Sparks,
}

/// One card: what is put on what, and how it is shown.
struct Card {
    id: String,
    chain: Vec<Link>,
    scene: Scene,
    /// Before and after, either side of a line.
    split: bool,
    /// The middle alone, as large as it is drawn: for grain and fine lines,
    /// which are lost in a whole picture made small.
    close: bool,
    apart: i64,
    /// The picture to show first, where the most telling is not the one
    /// furthest from the plain scene.
    first: Option<usize>,
}

impl Card {
    /// The card of `id`, whose category is `category` and which only
    /// colours the picture when `look`.
    fn of(id: String, category: &str, look: bool, chain: Vec<Link>) -> Card {
        let name = id.split_once('.').map_or(id.as_str(), |(_, name)| name);
        let scene = match name {
            "chroma-key" => Scene::Keyed([0, 177, 64]),
            "luma-key" => Scene::Keyed([0, 0, 0]),
            "remove-black" => Scene::Sparks,
            "frame-repeat"
            | "live-blur"
            | "glitch-frame-loop"
            | "glitch-low-fps"
            | "impact-freeze-impact" => Scene::Footage,
            "embers"
            | "fog"
            | "lightning"
            | "sparkle"
            | "night-vision"
            | "focus-in"
            | "particles-ash-and-embers"
            | "particles-magic-dust"
            | "particles-thunderstorm"
            | "particles-gold-rain"
            | "impact-lightning-strike"
            | "impact-focus-punch"
            | "glow-stage-flare"
            | "style-night-raid"
            | "city-lights"
            | "neon"
            | "night"
            | "wet-street"
            | "corona"
            | "halation"
            | "glow"
            | "colour-night-stadium"
            | "shake-brainrot-chaos"
            | "glitch-neon-tear"
            | "glitch-cyber-break" => Scene::Night,
            "old-film"
            | "style-cartoon"
            | "style-game-boy"
            | "style-thermal-cam"
            | "style-vhs-tape"
            | "style-torn-poster"
            | "style-manga-page"
            | "style-manga-rush"
            | "style-comic-panels"
            | "style-underwater"
            | "style-terminal"
            | "style-ascii-in-colour"
            | "style-home-video"
            | "style-pop-art-print"
            | "style-oil-painting"
            | "style-notebook-sketch"
            | "style-coloured-pencil"
            | "style-liquid-gold"
            | "style-oil-slick" => Scene::Day,
            _ if look => Scene::Day,
            _ => match category {
                "Color" | "Colour" | "Basic" | "Stylize" | "Retro" => Scene::Day,
                "Light" | "Glow" => Scene::Night,
                "Cutout" => Scene::Cutout,
                _ => Scene::Wall,
            },
        };
        let split = match name {
            // These frame the picture or fill it, and are plain without.
            "crt"
            | "burn-edges"
            | "speed-lines"
            | "light-leak"
            | "lens-flare"
            | "blur-frame"
            | "live-blur"
            | "glow-electric-edges"
            | "glow-stage-flare"
            | "glow-gleam"
            | "glow-glitter"
            | "glow-end-of-the-roll"
            | "embers"
            | "fog"
            | "lightning"
            | "sparkle"
            | "focus-in"
            | "light-sweep"
            | "night-vision"
            | "camcorder"
            | "style-night-raid"
            | "impact-lightning-strike"
            | "impact-focus-punch"
            | "shake-brainrot-chaos"
            | "glitch-neon-tear"
            | "glitch-cyber-break"
            | "colour-dark-cinema" => false,
            "style-cartoon" | "style-game-boy" | "style-thermal-cam" | "style-vhs-tape"
            | "old-film" => true,
            _ if name.starts_with("particles-") => false,
            _ => {
                look || matches!(scene, Scene::Keyed(_) | Scene::Sparks | Scene::Night)
                    || matches!(
                        category,
                        "Color" | "Colour" | "Basic" | "Stylize" | "Retro" | "Blur"
                    )
            }
        };
        // Slow ones need longer to be seen moving; ones on a beat or a
        // clock go round in one strip.
        let apart = match name {
            "handheld" | "light-leak" | "card" | "falling-dust" | "fog" => 260,
            "kaleidoscope" | "mirror-tunnel" | "cube" | "prism" | "shake-camera-man"
            | "style-kaleidoscope" | "turbulent" | "displace" => 160,
            "tunnel" | "style-wormhole" | "style-underwater" | "style-acid-trip" | "pixel-melt"
            | "hologram" | "droste" | "style-endless-fall" | "glass-pane" | "style-glass-drop"
            | "chrome" | "style-liquid-gold" | "style-oil-slick" | "camcorder"
            | "style-home-video" | "sparkle" | "glow-glitter" | "wet-glass"
            | "style-rainy-window" | "light-sweep" | "glow-gleam" => 110,
            "beat-pulse"
            | "beat-shake"
            | "zoom-pulse"
            | "bloom-pulse"
            | "rgb-flash"
            | "heartbeat"
            | "shake-heartbeat-red"
            | "drill"
            | "focus-in"
            | "shake-drill-in"
            | "strobe" => 50,
            "head-bump" => 55,
            _ => APART,
        };
        let close = matches!(
            name,
            "sharpen"
                | "edit-sharp"
                | "colour-4k-crisp"
                | "film-grain"
                | "film"
                | "super-8"
                | "old-film"
                | "vhs"
                | "vhs-tracking"
                | "vhs-pro"
                | "style-vhs-tape"
                | "scan-lines"
                | "chromatic-aberration"
                | "point-and-shoot"
                | "luminous"
                | "toon"
                | "style-cartoon"
        );
        let first = match name {
            "panels" | "style-comic-panels" | "style-manga-page" => Some(5),
            "pixel-melt" => Some(6),
            "live-blur" => Some(3),
            "impact-frame" => Some(0),
            "impact-anime-hit" | "impact-red-impact" | "impact-glass-break" => Some(2),
            "impact-blackout-slam" => Some(1),
            _ => None,
        };
        Card {
            id,
            chain,
            scene,
            split,
            close,
            apart,
            first,
        }
    }
}

/// A picture of `tests/scenes` at the side cards are drawn at.
fn scene(name: &str) -> Arc<Frame> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/scenes")
        .join(name);
    let options = DecodeOptions::default().scaled_to(DRAWN, DRAWN);
    let frame = Decoder::open(path, &options)
        .expect("a scene")
        .next_frame()
        .expect("decodes")
        .expect("a picture");
    Arc::new(frame)
}

fn plain_colour([r, g, b]: [u8; 3]) -> Frame {
    let mut out = Frame::black(DRAWN, DRAWN);
    out.fill([r, g, b, 255]);
    out
}

/// `over` on `under`, moved `shift` to the right.
fn laid(under: &Frame, over: &Frame, shift: i64) -> Frame {
    let mut out = under.clone();
    for y in 0..DRAWN {
        for x in 0..DRAWN {
            let Ok(from) = u32::try_from(i64::from(x) - shift) else {
                continue;
            };
            let Some([r, g, b, a]) = over.pixel(from, y) else {
                continue;
            };
            let below = under.pixel(x, y).expect("inside");
            let mix = |top: u8, low: u8| {
                ((u32::from(top) * u32::from(a) + u32::from(low) * (255 - u32::from(a))) / 255)
                    as u8
            };
            let mixed = [mix(r, below[0]), mix(g, below[1]), mix(b, below[2]), 255];
            out.set_pixel(x, y, mixed);
        }
    }
    out
}

/// The scenes, read once.
struct Scenes {
    day: Arc<Frame>,
    night: Arc<Frame>,
    tiles: Arc<Frame>,
    wall: Arc<Frame>,
    person: Arc<Frame>,
    backdrop: Arc<Frame>,
    sunset: Arc<Frame>,
    sparks: Arc<Frame>,
    other: Arc<Frame>,
}

impl Scenes {
    fn read() -> Scenes {
        let (tiles, person) = (scene("wall.png"), scene("person.png"));
        Scenes {
            day: scene("day.jpg"),
            night: scene("night.jpg"),
            wall: Arc::new(laid(&tiles, &person, 0)),
            tiles,
            person,
            backdrop: scene("backdrop.jpg"),
            sunset: scene("sunset.png"),
            sparks: scene("sparks.jpg"),
            other: scene("cat.jpg"),
        }
    }

    /// What lies under the effect's layer, and that layer, `frame`
    /// thirtieths of a second in.
    fn at(&self, scene: Scene, frame: i64) -> (Option<Arc<Frame>>, Arc<Frame>) {
        match scene {
            Scene::Day => (None, Arc::clone(&self.day)),
            Scene::Night => (None, Arc::clone(&self.night)),
            Scene::Wall => (None, Arc::clone(&self.wall)),
            Scene::Footage => {
                let round = PICTURES as f64 * 2.0;
                let swing = 1.0 - (frame as f64 / round * std::f64::consts::TAU).cos();
                let shift = (swing * f64::from(DRAWN) * 0.2).round() as i64;
                (None, Arc::new(laid(&self.tiles, &self.person, shift)))
            }
            Scene::Cutout => (Some(Arc::clone(&self.backdrop)), Arc::clone(&self.person)),
            Scene::Sparks => (Some(Arc::clone(&self.wall)), Arc::clone(&self.sparks)),
            Scene::Keyed(colour) => (
                Some(Arc::clone(&self.sunset)),
                Arc::new(laid(&plain_colour(colour), &self.person, 0)),
            ),
        }
    }
}

/// The pictures of a card with an effect on it.
fn worked(gpu: &mut WgpuCompositor, scenes: &Scenes, card: &Card) -> Vec<Frame> {
    let catalogue = Catalogue::builtin();
    let applied: Vec<AppliedFilter> = card
        .chain
        .iter()
        .map(|link| {
            let mut one = AppliedFilter::new(&link.id);
            one.params = link.params.clone().into_iter().collect();
            one
        })
        .collect();
    let repeat = catalogue.repeat_of(&applied);
    (0..PICTURES as i64)
        .map(|index| {
            let time = Rational::new(index * card.apart, 1000);
            let at = index * card.apart * 30 / 1000;
            let shown = match repeat {
                Some((frames, times, length)) if length == 0 || at < i64::from(length) => {
                    let (piece, round) = (i64::from(frames), i64::from(frames * times));
                    at / round * round + at % piece
                }
                _ => at,
            };
            let (under, source) = scenes.at(card.scene, shown);
            let mut layers: Vec<PlannedLayer> = under
                .into_iter()
                .map(|under| PlannedLayer::picture(detached_clip(), under))
                .collect();
            let mut layer = PlannedLayer::picture(detached_clip(), Arc::clone(&source));
            layer.track = layers.len();
            layer.effects = card
                .chain
                .iter()
                .map(|link| {
                    let package = catalogue.get(&link.id).expect("a package");
                    let mut set = package.params_at(At::Default);
                    set.extend(link.params.clone());
                    package.pass(&set, None).expect("a shader")
                })
                .collect();
            layers.push(layer);
            let mut drawn = gpu.render(&FramePlan {
                time,
                layers,
                ..FramePlan::empty(DRAWN, DRAWN)
            });
            if card.split {
                before(&mut drawn, &source);
            }
            if card.close {
                drawn = enlarged(&drawn);
            }
            drawn
        })
        .collect()
}

/// The middle of `picture`, where the face is, at twice the size.
fn enlarged(picture: &Frame) -> Frame {
    let (left, top) = (DRAWN / 4, DRAWN / 5);
    let mut out = picture.clone();
    for y in 0..DRAWN {
        for x in 0..DRAWN {
            let pixel = picture.pixel(left + x / 2, top + y / 2);
            out.set_pixel(x, y, pixel.expect("inside"));
        }
    }
    out
}

/// Puts `source` back on the left half of `drawn`, and a line between.
fn before(drawn: &mut Frame, source: &Frame) {
    let middle = DRAWN / 2;
    for y in 0..DRAWN {
        for x in 0..middle + 3 {
            let pixel = if x + 3 < middle {
                source.pixel(x, y).expect("inside")
            } else {
                [255; 4]
            };
            drawn.set_pixel(x, y, pixel);
        }
    }
}

/// The pictures of a transition from one shot to the other.
fn cut(gpu: &mut WgpuCompositor, scenes: &Scenes, card: &Card) -> Vec<Frame> {
    let link = &card.chain[0];
    CUT.iter()
        .enumerate()
        .map(|(index, progress)| {
            let pass = Catalogue::builtin()
                .transition_pass(&link.id, &link.params, *progress)
                .expect("a transition");
            let time = index as f32 / 15.0;
            gpu.combine(DRAWN, DRAWN, time, &scenes.wall, &scenes.other, &pass)
                .expect("the transition draws")
        })
        .collect()
}

/// Every eighth pixel of `frame`, each way: enough to compare pictures by.
fn sampled(frame: &Frame) -> Vec<f64> {
    let across = DRAWN / 8;
    (0..across * across)
        .flat_map(|at| {
            let pixel = frame.pixel(at % across * 8, at / across * 8);
            let [r, g, b, _] = pixel.expect("inside");
            [f64::from(r), f64::from(g), f64::from(b)]
        })
        .collect()
}

/// How far `values` lie from their middle: little in a white flash.
fn spread(values: &[f64]) -> f64 {
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    values.iter().map(|v| (v - mean).abs()).sum::<f64>() / values.len() as f64
}

/// The picture to show first: the one furthest from the plain `scene`, of
/// those that still show something, which a white flash does not.
fn most_telling(pictures: &[Frame], scene: &Frame) -> usize {
    let plain = sampled(scene);
    let enough = spread(&plain) * 0.7;
    // Every one a flash: the one that shows the most.
    let fallback = (0..pictures.len())
        .max_by(|a, b| spread(&sampled(&pictures[*a])).total_cmp(&spread(&sampled(&pictures[*b]))));
    let mut best = (fallback.unwrap_or(0), 0.0);
    for (index, picture) in pictures.iter().enumerate() {
        let values = sampled(picture);
        let apart: f64 = values.iter().zip(&plain).map(|(a, b)| (a - b).abs()).sum();
        if spread(&values) > enough && apart > best.1 {
            best = (index, apart);
        }
    }
    best.0
}

/// `pictures` side by side from the one at `first`, `finer` times smaller,
/// as a PPM.
fn strip(pictures: &[Frame], first: usize, finer: u32) -> Vec<u8> {
    let side = DRAWN / finer;
    let wide = side * pictures.len() as u32;
    let mut out = format!("P6\n{wide} {side}\n255\n").into_bytes();
    for y in 0..side {
        for index in 0..pictures.len() {
            let picture = &pictures[(first + index) % pictures.len()];
            for x in 0..side {
                let mut sum = [0u32; 3];
                for step in 0..finer * finer {
                    let (dx, dy) = (step % finer, step / finer);
                    let pixel = picture.pixel(x * finer + dx, y * finer + dy);
                    for (total, part) in sum.iter_mut().zip(pixel.expect("inside")) {
                        *total += u32::from(part);
                    }
                }
                out.extend(sum.map(|total| (total / (finer * finer)) as u8));
            }
        }
    }
    out
}

/// Every card the phone shows: the packages', then the presets'.
fn cards(assets: &Path) -> Vec<Card> {
    let presets = std::fs::read_to_string(assets.join("presets.json")).expect("the presets");
    let presets: Vec<Preset> = serde_json::from_str(&presets).expect("a list of presets");
    let packages = Catalogue::builtin()
        .packages()
        .filter(|package| package.kind().is_visual())
        .filter(|package| !package.category().eq_ignore_ascii_case("Text"))
        .map(|package| {
            let id = package.id().to_owned();
            // A knob that does nothing at its default is turned for a card.
            let mut params = package.manifest.card.clone().unwrap_or_default().params;
            match id.as_str() {
                // Where the faces are.
                "overflow.head-bump" => params.extend(
                    [
                        ("head_x", 42.0),
                        ("head_y", 38.0),
                        ("size", 44.0),
                        ("neck_x", 44.0),
                        ("neck_y", 62.0),
                    ]
                    .map(|(knob, value)| (knob.to_owned(), value)),
                ),
                "overflow.face-zoom" => params.extend(
                    [
                        ("from_x", 40.0),
                        ("from_y", 42.0),
                        ("to_x", 52.0),
                        ("to_y", 45.0),
                    ]
                    .map(|(knob, value)| (knob.to_owned(), value)),
                ),
                _ => {}
            }
            let look = package.kind() == concat_effects::Kind::Filter;
            let chain = vec![Link {
                id: id.clone(),
                params,
            }];
            Card::of(id, package.category(), look, chain)
        });
    let presets = presets.into_iter().map(|preset| {
        let id = format!("preset.{}", preset.id);
        Card::of(id, &preset.category, false, preset.chain)
    });
    packages.chain(presets).collect()
}

/// Draws the cards that are missing, or those CONCAT_PHONE_CARDS_ONLY names
/// between spaces, or with `all` there every one.
#[test]
#[ignore = "writes the phone's pictures to CONCAT_PHONE_CARDS_OUT"]
fn draw_the_phone_cards() {
    let out = PathBuf::from(std::env::var("CONCAT_PHONE_CARDS_OUT").expect("a folder"));
    let only = std::env::var("CONCAT_PHONE_CARDS_ONLY").unwrap_or_default();
    let only: BTreeSet<&str> = only.split_whitespace().collect();
    let assets =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../android-native/app/src/main/assets");
    let have = assets.join("cards");
    let wanted = |id: &str| {
        if only.is_empty() {
            !have.join(format!("{id}.webp")).is_file()
        } else {
            only.contains("all") || only.contains(id)
        }
    };
    let scenes = Scenes::read();
    let mut gpu = WgpuCompositor::new().expect("a GPU or a software renderer");
    for card in cards(&assets) {
        if !wanted(&card.id) {
            continue;
        }
        let package = Catalogue::builtin().get(&card.chain[0].id);
        let ppm = if package.expect("a package").transition().is_some() {
            let pictures = cut(&mut gpu, &scenes, &card);
            let enough = spread(&sampled(&scenes.other)) * 0.7;
            let shows = |index: &usize| spread(&sampled(&pictures[*index]));
            let first = CUT_FIRST
                .into_iter()
                .find(|index| shows(index) > enough)
                // All of it burnt white: the least burnt.
                .or_else(|| {
                    CUT_FIRST
                        .into_iter()
                        .max_by(|a, b| shows(a).total_cmp(&shows(b)))
                })
                .expect("a picture to start with");
            strip(&pictures, first, MOVING)
        } else {
            let pictures = worked(&mut gpu, &scenes, &card);
            let still = pictures
                .iter()
                .all(|one| one.pixels() == pictures[0].pixels());
            if still {
                strip(&pictures[..1], 0, STILL)
            } else {
                let plain = scenes.at(card.scene, 0).1;
                let first = card
                    .first
                    .unwrap_or_else(|| most_telling(&pictures, &plain));
                strip(&pictures, first, MOVING)
            }
        };
        std::fs::write(out.join(format!("{}.ppm", card.id)), ppm).expect("writes");
    }
}
