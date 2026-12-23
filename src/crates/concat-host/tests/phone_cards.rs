// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Draws the phone library's moving pictures that are missing, for
//! `scripts/phone-cards.sh`: eight frames side by side for every `overflow.`
//! package and every preset without one under the phone's `assets/cards`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use concat_core::frame::Frame;
use concat_core::time::Rational;
use concat_effects::Catalogue;
use concat_effects::applied::AppliedFilter;
use concat_media::{DecodeOptions, Decoder, FrameSource};
use concat_render::{Compositor, FramePlan, PlannedLayer, WgpuCompositor, detached_clip};

/// A picture's side, and how many times larger it is drawn and brought down.
const SIDE: u32 = 116;
const FINER: u32 = 4;
/// Pictures in a strip, and thirtieths of a second from one to the next.
const PICTURES: u32 = 8;
const APART: i64 = 2;
/// The shipped strip the plain picture is taken from: past its first
/// picture, Black Blink leaves it as it was.
const PLAIN: &str = "overflow.blink.webp";

#[derive(serde::Deserialize)]
struct Link {
    id: String,
    params: BTreeMap<String, f64>,
}

#[derive(serde::Deserialize)]
struct Preset {
    id: String,
    chain: Vec<Link>,
}

/// The picture under every effect, at the size it is drawn at.
fn plain(cards: &Path) -> Frame {
    let big = SIDE * FINER;
    let options = DecodeOptions::default().scaled_to(big * PICTURES, big);
    let strip = Decoder::open(cards.join(PLAIN), &options)
        .expect("the plain strip")
        .next_frame()
        .expect("decodes")
        .expect("a picture");
    let mut out = Frame::transparent(big, big);
    for y in 0..big {
        for x in 0..big {
            out.set_pixel(x, y, strip.pixel(big * 3 + x, y).expect("inside"));
        }
    }
    out
}

/// `picture` part way through a slow swing from side to side, closer in so
/// that no edge shows: footage, for an effect that only repeats its frames.
fn swung(picture: &Frame, frame: i64) -> Frame {
    let side = f64::from(picture.width());
    let shift = (frame as f64 / 24.0 * std::f64::consts::TAU).sin() * side * 0.09;
    let mut out = picture.clone();
    let near = |v: f64| (v.round().clamp(0.0, side - 1.0)) as u32;
    for y in 0..picture.height() {
        for x in 0..picture.width() {
            let from = |v: u32| (f64::from(v) - side / 2.0) / 1.25 + side / 2.0;
            let pixel = picture.pixel(near(from(x) + shift), near(from(y)));
            out.set_pixel(x, y, pixel.expect("inside"));
        }
    }
    out
}

/// One strip, as a PPM.
fn strip(gpu: &mut WgpuCompositor, plain: &Frame, chain: &[Link]) -> Vec<u8> {
    let catalogue = Catalogue::builtin();
    let applied: Vec<AppliedFilter> = chain
        .iter()
        .map(|link| {
            let mut one = AppliedFilter::new(&link.id);
            one.params = link.params.clone().into_iter().collect();
            one
        })
        .collect();
    let repeat = catalogue.repeat_of(&applied);
    let big = SIDE * FINER;
    let still = Arc::new(plain.clone());
    let mut pixels = vec![0u8; (SIDE * PICTURES * SIDE * 3) as usize];
    for index in 0..PICTURES {
        let at = i64::from(index) * APART;
        let source = match repeat {
            Some((frames, times, length)) => {
                let (piece, round) = (i64::from(frames), i64::from(frames * times));
                let held = length == 0 || at < i64::from(length);
                let shown = if held {
                    at / round * round + at % piece
                } else {
                    at
                };
                Arc::new(swung(plain, shown))
            }
            None => Arc::clone(&still),
        };
        let mut layer = PlannedLayer::picture(detached_clip(), source);
        layer.effects = chain
            .iter()
            .map(|link| {
                let package = catalogue.get(&link.id).expect("a package");
                let mut set = package.params_at(concat_effects::At::Default);
                set.extend(link.params.clone());
                package.pass(&set, None).expect("a shader")
            })
            .collect();
        let drawn = gpu.render(&FramePlan {
            time: Rational::new(at, 30),
            layers: vec![layer],
            ..FramePlan::empty(big, big)
        });
        for y in 0..SIDE {
            for x in 0..SIDE {
                let mut sum = [0u32; 3];
                for step in 0..FINER * FINER {
                    let (dx, dy) = (step % FINER, step / FINER);
                    let pixel = drawn.pixel(x * FINER + dx, y * FINER + dy).expect("inside");
                    for (total, part) in sum.iter_mut().zip(pixel) {
                        *total += u32::from(part);
                    }
                }
                let to = ((y * SIDE * PICTURES + index * SIDE + x) * 3) as usize;
                for (slot, total) in pixels[to..to + 3].iter_mut().zip(sum) {
                    *slot = (total / (FINER * FINER)) as u8;
                }
            }
        }
    }
    let mut out = format!("P6\n{} {SIDE}\n255\n", SIDE * PICTURES).into_bytes();
    out.extend(pixels);
    out
}

#[test]
#[ignore = "writes the phone's missing pictures to CONCAT_PHONE_CARDS_OUT"]
fn draw_the_missing_phone_cards() {
    let out = PathBuf::from(std::env::var("CONCAT_PHONE_CARDS_OUT").expect("a folder"));
    let assets =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../android-native/app/src/main/assets");
    let cards = assets.join("cards");
    let have: BTreeSet<String> = std::fs::read_dir(&cards)
        .expect("the cards")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    let presets = std::fs::read_to_string(assets.join("presets.json")).expect("the presets");
    let presets: Vec<Preset> = serde_json::from_str(&presets).expect("a list of presets");
    let presets = presets
        .into_iter()
        .map(|preset| (format!("preset.{}", preset.id), preset.chain));
    let packages = Catalogue::builtin()
        .packages()
        .filter(|package| package.kind().is_visual() && package.transition().is_none())
        .filter(|package| package.id().starts_with("overflow."))
        .map(|package| {
            let id = package.id().to_owned();
            let params = BTreeMap::new();
            (id.clone(), vec![Link { id, params }])
        });
    let plain = plain(&cards);
    let mut gpu = WgpuCompositor::new().expect("a GPU or a software renderer");
    for (id, chain) in packages.chain(presets) {
        if have.contains(&format!("{id}.webp")) {
            continue;
        }
        let ppm = strip(&mut gpu, &plain, &chain);
        std::fs::write(out.join(format!("{id}.ppm")), ppm).expect("writes");
    }
}
