// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The app's own page of the library, without a window: the presets, the
//! styles of a beat edit, the speed graphs, what goes behind a cutout, and
//! what the person keeps of them between launches. The page is
//! `panes::flow`; what its buttons do to the timeline is `studio::flow`.

pub mod ai;

use std::collections::BTreeMap;
use std::path::PathBuf;

use concat_api::message::{BeatPlan, CurvePoint, PlanEffect};
use serde::{Deserialize, Serialize};

mod reels {
    include!(concat!(env!("OUT_DIR"), "/reels.rs"));
}

/// The moving picture `id` has in the phone's library: its frames side by
/// side, each a square as tall as the picture.
pub fn reel(id: &str) -> Option<image::RgbaImage> {
    let (_, bytes) = reels::REELS.iter().find(|(name, _)| *name == id)?;
    let picture = image::load_from_memory_with_format(bytes, image::ImageFormat::WebP).ok()?;
    Some(picture.into_rgba8())
}

/// One effect with its knobs set, as a preset holds it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub id: String,
    #[serde(default)]
    pub params: BTreeMap<String, f64>,
}

impl Link {
    fn new(id: &str, params: &[(&str, f64)]) -> Link {
        Link {
            id: id.to_owned(),
            params: params
                .iter()
                .map(|(key, value)| ((*key).to_owned(), *value))
                .collect(),
        }
    }

    pub fn plan(&self) -> PlanEffect {
        PlanEffect {
            package: self.id.clone(),
            params: self.params.clone(),
        }
    }
}

/// Several effects with their knobs set, put on in one click.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    pub chain: Vec<Link>,
}

/// The categories of the presets that ship, and each one's key in the
/// interface's words. After them comes the person's own.
pub const CATEGORIES: [(&str, &str); 8] = [
    ("Shake", "phoneLibrary.shake"),
    ("Glitch", "phoneLibrary.glitch"),
    ("Impact", "phoneLibrary.impact"),
    ("Glow", "phoneLibrary.light"),
    ("Particles", "phoneLibrary.particles"),
    ("Style", "phoneLibrary.style"),
    ("Colour", "phoneLibrary.colour"),
    ("Cutout", "phoneLibrary.cutout"),
];

/// What a preset sent as text starts with; the phone's own, so one goes
/// either way.
const MARK: &str = "OVERFLOW-PRESET:";

impl Preset {
    /// What its picture is kept under.
    pub fn card(&self) -> String {
        format!("preset.{}", self.id)
    }

    /// The preset as text to send to somebody.
    pub fn as_text(&self) -> String {
        use base64::Engine;
        let json = serde_json::to_string(self).unwrap_or_default();
        format!(
            "{MARK}{}",
            base64::engine::general_purpose::URL_SAFE.encode(json)
        )
    }

    /// The preset in a message, if there is one.
    pub fn from_text(text: &str) -> Option<Preset> {
        use base64::Engine;
        let code = text.split_once(MARK)?.1.trim_start();
        let code = code.split_whitespace().next()?.trim_end_matches('=');
        let json = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(code)
            .ok()?;
        serde_json::from_slice::<Preset>(&json).ok()?.checked()
    }

    /// The preset with a name and effects to put on, or nothing.
    pub fn checked(mut self) -> Option<Preset> {
        self.name = self.name.trim().chars().take(40).collect();
        self.chain.retain(|link| !link.id.is_empty());
        self.chain.truncate(24);
        (!self.name.is_empty() && !self.chain.is_empty()).then_some(self)
    }
}

/// The presets that ship: the phone's own file.
pub fn presets() -> &'static [Preset] {
    static HELD: std::sync::OnceLock<Vec<Preset>> = std::sync::OnceLock::new();
    HELD.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../../android-native/app/src/main/assets/presets.json"
        ))
        .unwrap_or_default()
    })
}

/// How a beat edit looks: what is put on which beats, and how fast it is
/// cut.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Style {
    pub name: String,
    pub card: String,
    pub pace: String,
    pub velocity: f64,
    pub curve: Vec<CurvePoint>,
    pub density: f64,
    pub hits: Vec<PlanEffect>,
    pub strong: Vec<PlanEffect>,
    pub transitions: Vec<PlanEffect>,
    pub look: Vec<PlanEffect>,
    pub drop_hit: Option<PlanEffect>,
    pub build_up: bool,
}

/// The styles that ship: the phone's.
pub fn styles() -> &'static [Style] {
    static HELD: std::sync::OnceLock<Vec<Style>> = std::sync::OnceLock::new();
    HELD.get_or_init(|| serde_json::from_str(include_str!("styles.json")).unwrap_or_default())
}

/// How often the picture changes, and each choice's key.
pub const PACES: [(&str, &str); 5] = [
    ("auto", "phoneBeats.auto"),
    ("bar", "beats.marksBar"),
    ("second", "beats.marksSecond"),
    ("beat", "beats.marksEvery"),
    ("half", "phoneBeats.half"),
];

/// Lengths one click away, in seconds; none is the whole song.
pub const LENGTHS: [f64; 4] = [10.0, 15.0, 20.0, 30.0];

pub const HITS: [&str; 15] = [
    "shake-in",
    "cut-hit",
    "edit-shake",
    "colour-hit",
    "slice-shift",
    "block-glitch",
    "stretch-frame",
    "twitch",
    "swing",
    "negative-flash",
    "spin-in",
    "grid",
    "blink",
    "card",
    "cube",
];
pub const TRANSITIONS: [&str; 5] = [
    "strips-cut",
    "lens-cut",
    "spin-cut",
    "smash-cut",
    "flip-cut",
];
pub const LOOKS: [&str; 5] = [
    "dream-glow",
    "deep-glow",
    "edge-glow",
    "manga-ink",
    "edit-sharp",
];

/// Those a lighter hand makes lighter; a 3D card at half strength is a
/// double picture.
const GRADED: [&str; 12] = [
    "overflow.shake-in",
    "overflow.edit-shake",
    "overflow.cut-hit",
    "overflow.colour-hit",
    "overflow.block-glitch",
    "overflow.slice-shift",
    "overflow.swing",
    "overflow.twitch",
    "overflow.stretch-frame",
    "overflow.deep-glow",
    "overflow.dream-glow",
    "overflow.edge-glow",
];

/// What a style's effect is called on a chip.
pub fn short_name(id: &str) -> String {
    id.trim_start_matches("overflow.")
        .split('-')
        .map(|part| {
            let mut letters = part.chars();
            letters
                .next()
                .map(|first| first.to_uppercase().chain(letters).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Which list of a style a chip belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Hits,
    Strong,
    Transitions,
    Look,
}

impl List {
    pub const ALL: [List; 4] = [List::Hits, List::Strong, List::Transitions, List::Look];

    /// The effects it may hold.
    pub fn known(self) -> &'static [&'static str] {
        match self {
            List::Hits | List::Strong => &HITS,
            List::Transitions => &TRANSITIONS,
            List::Look => &LOOKS,
        }
    }
}

impl Style {
    pub fn list(&self, list: List) -> &[PlanEffect] {
        match list {
            List::Hits => &self.hits,
            List::Strong => &self.strong,
            List::Transitions => &self.transitions,
            List::Look => &self.look,
        }
    }

    fn list_mut(&mut self, list: List) -> &mut Vec<PlanEffect> {
        match list {
            List::Hits => &mut self.hits,
            List::Strong => &mut self.strong,
            List::Transitions => &mut self.transitions,
            List::Look => &mut self.look,
        }
    }

    /// An effect put in the list, or taken out when it is there.
    pub fn toggle(&mut self, list: List, short: &str) {
        let held = self.list_mut(list);
        let package = format!("overflow.{short}");
        match held.iter().position(|one| one.package == package) {
            Some(at) => {
                held.remove(at);
            }
            None => held.push(pick(short)),
        }
    }

    /// The list made of these, each with the knobs it had if it was there.
    pub fn set(&mut self, list: List, shorts: &[String]) {
        let held = self.list_mut(list);
        let mut next: Vec<PlanEffect> = Vec::new();
        for short in shorts {
            let short = short.trim_start_matches("overflow.");
            let package = format!("overflow.{short}");
            if !list.known().contains(&short) || next.iter().any(|one| one.package == package) {
                continue;
            }
            next.push(
                held.iter()
                    .find(|one| one.package == package)
                    .cloned()
                    .unwrap_or_else(|| pick(short)),
            );
        }
        *held = next;
    }

    /// The plan the engine lays, with the hits at `strength` of the
    /// style's own.
    pub fn plan(&self, strength: f64) -> BeatPlan {
        let graded = |effect: &PlanEffect| {
            let mut effect = effect.clone();
            if GRADED.contains(&effect.package.as_str())
                && let Some(amount) = effect.params.get_mut("amount")
            {
                *amount = (*amount * strength).clamp(0.0, 100.0);
            }
            effect
        };
        let all = |effects: &[PlanEffect]| effects.iter().map(graded).collect::<Vec<_>>();
        // What an earlier edit put on comes off; a look stays unless this
        // style brings its own.
        let clear = HITS
            .iter()
            .chain(&TRANSITIONS)
            .chain(if self.look.is_empty() {
                [].iter()
            } else {
                LOOKS.iter()
            })
            .map(|short| format!("overflow.{short}"))
            .collect();
        BeatPlan {
            pace: Some(self.pace.clone()),
            velocity: self.velocity,
            curve: self.curve.clone(),
            density: Some(self.density),
            hits: all(&self.hits),
            strong: all(&self.strong),
            transitions: all(&self.transitions),
            look: all(&self.look),
            drop_hit: self.drop_hit.as_ref().map(graded),
            build_up: self.build_up,
            clear,
            ..BeatPlan::default()
        }
    }
}

fn pick(short: &str) -> PlanEffect {
    let mut effect = PlanEffect {
        package: format!("overflow.{short}"),
        ..PlanEffect::default()
    };
    if !TRANSITIONS.contains(&short) {
        effect.params.insert("amount".to_owned(), 65.0);
    }
    effect
}

/// The speed graphs one click away, in the order Zakk keeps them: fast to
/// slow, slow to fast, fast-slow-fast, slow-fast-slow, one pace.
pub fn graphs() -> [Vec<CurvePoint>; 5] {
    let of = |points: &[(f64, f64)]| {
        points
            .iter()
            .map(|(at, speed)| CurvePoint {
                at: *at,
                speed: *speed,
                slope: Some(0.0),
            })
            .collect::<Vec<_>>()
    };
    [
        of(&[(0.0, 2.6), (1.0, 0.16)]),
        of(&[(0.0, 0.16), (1.0, 2.6)]),
        of(&[(0.0, 2.6), (0.5, 0.18), (1.0, 2.6)]),
        of(&[(0.0, 0.2), (0.5, 2.6), (1.0, 0.2)]),
        of(&[(0.0, 1.0), (1.0, 1.0)]),
    ]
}

/// What may be done to the picture left behind a cutout, and each
/// choice's key.
pub const BEHIND: [(&str, &str); 7] = [
    ("none", "phoneCutout.asIs"),
    ("blur", "phoneLibrary.blur"),
    ("grey", "phoneCutout.grey"),
    ("dark", "phoneCutout.dark"),
    ("rush", "phoneCutout.rush"),
    ("glitch", "phoneLibrary.glitch"),
    ("red", "phoneCutout.red"),
];

/// The effects of a choice of [`BEHIND`].
pub fn behind(name: &str) -> Vec<Link> {
    let adjust = |params: &[(&str, f64)]| Link::new("concat.adjust", params);
    match name {
        "blur" => vec![Link::new("concat.gaussian-blur", &[])],
        "grey" => vec![adjust(&[("saturation", -100.0), ("contrast", 15.0)])],
        "dark" => vec![adjust(&[("exposure", -1.6), ("saturation", -30.0)])],
        "rush" => vec![Link::new("concat.zoom-blur", &[])],
        "glitch" => vec![
            Link::new("overflow.mosh", &[]),
            adjust(&[("exposure", -0.7)]),
        ],
        "red" => vec![Link::new("overflow.gradient-map", &[])],
        _ => Vec::new(),
    }
}

/// The preset a cutout wears, by its id or the id without `cutout-`.
pub fn cutout_look(name: &str) -> Vec<Link> {
    presets()
        .iter()
        .find(|preset| {
            preset.category == "Cutout"
                && (preset.id == name || preset.id.strip_prefix("cutout-") == Some(name))
        })
        .map(|preset| preset.chain.clone())
        .unwrap_or_default()
}

/// A picture's colour in a few numbers, for bringing another to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColourStats {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    /// How far light and dark are apart.
    pub spread: f64,
    /// How much colour there is.
    pub colour: f64,
}

impl ColourStats {
    pub fn of(picture: &image::RgbaImage) -> ColourStats {
        let small = image::imageops::thumbnail(picture, 64, 64);
        // Black bars around a picture are not its colour.
        let lit =
            |pixel: &&image::Rgba<u8>| pixel.0[..3].iter().map(|c| u32::from(*c)).sum::<u32>() > 6;
        let mut seen: Vec<_> = small.pixels().filter(lit).collect();
        if seen.is_empty() {
            seen = small.pixels().collect();
        }
        let n = seen.len().max(1) as f64;
        let (mut r, mut g, mut b, mut light, mut square, mut colour) =
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for pixel in seen {
            let [red, green, blue] = [0, 1, 2].map(|at| f64::from(pixel.0[at]) / 255.0);
            let y = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
            r += red;
            g += green;
            b += blue;
            light += y;
            square += y * y;
            colour += red.max(green).max(blue) - red.min(green).min(blue);
        }
        let mean = light / n;
        let spread = (square / n - mean * mean).max(0.0).sqrt();
        ColourStats {
            red: r / n * 100.0,
            green: g / n * 100.0,
            blue: b / n * 100.0,
            spread: (spread * 100.0).clamp(2.0, 60.0),
            colour: colour / n * 100.0,
        }
    }

    /// The effect that brings a picture like this one to `wanted`.
    pub fn toward(&self, wanted: &ColourStats) -> Link {
        Link::new(
            MATCH,
            &[
                ("amount", 85.0),
                ("r_from", self.red),
                ("g_from", self.green),
                ("b_from", self.blue),
                ("spread_from", self.spread),
                ("r_to", wanted.red),
                ("g_to", wanted.green),
                ("b_to", wanted.blue),
                ("spread_to", wanted.spread),
                (
                    "sat",
                    (100.0 * wanted.colour / self.colour.max(1.0)).clamp(40.0, 220.0),
                ),
            ],
        )
    }
}

/// The package a colour match is.
pub const MATCH: &str = "overflow.colour-match";

/// What is kept between launches. No key is in it: those are the system's
/// to hold, see [`ai`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub presets: Vec<Preset>,
    pub styles: Vec<Style>,
    /// The service that answers, and the model picked for each.
    pub provider: String,
    pub models: BTreeMap<String, String>,
    /// The address of the service that is nobody's in particular.
    pub address: String,
}

impl Kept {
    fn path(dirs: &concat_host::AppDirs) -> PathBuf {
        dirs.config.join("overflow.json")
    }

    pub fn load(dirs: &concat_host::AppDirs) -> Kept {
        let path = Kept::path(dirs);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Kept::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            // Set aside rather than written over: presets are in it.
            log::warn!("overflow: {} could not be read: {error}", path.display());
            let _ = std::fs::rename(&path, path.with_extension("unread.json"));
            Kept::default()
        })
    }

    pub fn save(&self, dirs: &concat_host::AppDirs) {
        let path = Kept::path(dirs);
        let made = serde_json::to_string_pretty(self).map_err(|error| error.to_string());
        let beside = path.with_extension("new");
        let written = made.and_then(|text| {
            std::fs::write(&beside, text)
                .and_then(|()| std::fs::rename(&beside, &path))
                .map_err(|error| error.to_string())
        });
        if let Err(error) = written {
            log::warn!("overflow: {} could not be written: {error}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use concat_effects::Catalogue;

    fn known(id: &str, params: &BTreeMap<String, f64>) {
        let package = Catalogue::builtin()
            .get(id)
            .unwrap_or_else(|| panic!("no package {id}"));
        for key in params.keys() {
            assert!(
                package
                    .manifest
                    .params
                    .iter()
                    .any(|param| param.key == *key),
                "{id} has no knob {key}"
            );
        }
    }

    #[test]
    fn every_preset_is_of_packages_that_ship_and_has_a_picture() {
        assert!(presets().len() > 60);
        for preset in presets() {
            assert!(
                CATEGORIES.iter().any(|(name, _)| *name == preset.category),
                "{}",
                preset.id
            );
            assert!(
                reel(&preset.card()).is_some(),
                "{} has no picture",
                preset.id
            );
            for link in &preset.chain {
                known(&link.id, &link.params);
            }
        }
        for (name, _) in BEHIND {
            for link in behind(name) {
                known(&link.id, &link.params);
            }
        }
    }

    #[test]
    fn every_style_is_of_packages_that_ship() {
        assert_eq!(styles().len(), 8);
        for style in styles() {
            let plan = style.plan(1.0);
            for effect in List::ALL
                .iter()
                .flat_map(|list| style.list(*list))
                .chain(&plan.drop_hit)
            {
                known(&effect.package, &effect.params);
            }
            assert!(PACES.iter().any(|(pace, _)| *pace == style.pace));
            assert!(reel(&style.card).is_some(), "{}", style.card);
        }
    }

    #[test]
    fn a_preset_survives_being_sent_as_text() {
        let preset = &presets()[0];
        let text = format!("look at this\n{}\nnice", preset.as_text());
        assert_eq!(Preset::from_text(&text).as_ref(), Some(preset));
        assert_eq!(Preset::from_text("nothing here"), None);
        assert_eq!(Preset::from_text("OVERFLOW-PRESET:%%%"), None);
    }

    #[test]
    fn a_lighter_hand_makes_only_the_graded_hits_lighter() {
        let mut style = styles()[0].clone();
        style.set(
            List::Hits,
            &[
                "shake-in".to_owned(),
                "card".to_owned(),
                "nonsense".to_owned(),
            ],
        );
        style.hits[1].params.insert("amount".to_owned(), 80.0);
        let before = style.hits[0].params["amount"];
        let plan = style.plan(0.5);
        assert_eq!(plan.hits.len(), 2);
        assert_eq!(plan.hits[0].params["amount"], before / 2.0);
        assert_eq!(plan.hits[1].params["amount"], 80.0);
    }

    #[test]
    fn a_colour_match_of_a_picture_to_itself_changes_nothing() {
        let picture = image::RgbaImage::from_fn(80, 60, |x, y| {
            image::Rgba([(x * 3) as u8, (y * 4) as u8, 90, 255])
        });
        let stats = ColourStats::of(&picture);
        let link = stats.toward(&stats);
        known(&link.id, &link.params);
        assert_eq!(link.params["r_from"], link.params["r_to"]);
        assert_eq!(link.params["sat"], 100.0);
    }
}
