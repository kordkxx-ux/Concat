// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The OverFlow page's Hits: a strong effect on the chosen clip in one
//! click, at one of three strengths, and off with another. The phone's
//! panel of the same name has the same effects at the same settings.

use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::doc_view;
use crate::i18n::t;
use crate::studio::drums::LAST;
use crate::studio::{Studio, sync};
use crate::ui::{App, FlowCard, FlowChip};

/// An effect put on in one click: what its `amount` is at the three
/// strengths, and its other knobs where they are not at rest.
pub struct Hit {
    pub id: &'static str,
    /// The same in every language.
    name: &'static str,
    levels: [f64; 3],
    with: &'static [(&'static str, f64)],
}

const USUAL: [f64; 3] = [35.0, 60.0, 95.0];
/// A 3D card at half strength is a double picture.
const WHOLE: [f64; 3] = [100.0, 100.0, 100.0];

const fn hit(id: &'static str, name: &'static str) -> Hit {
    Hit {
        id,
        name,
        levels: USUAL,
        with: &[],
    }
}

const fn graded(id: &'static str, name: &'static str, levels: [f64; 3]) -> Hit {
    Hit {
        levels,
        ..hit(id, name)
    }
}

pub const HITS: [Hit; 21] = [
    hit("overflow.shake-in", "Shake In"),
    graded("overflow.spin-in", "Spin In", [35.0, 65.0, 100.0]),
    hit("overflow.stretch-frame", "Stretch"),
    graded("overflow.grid", "Grid", WHOLE),
    graded("overflow.blink", "Blink", WHOLE),
    graded("overflow.card", "3D Card", WHOLE),
    graded("overflow.cube", "3D Cube", WHOLE),
    hit("overflow.dream-glow", "Dream Glow"),
    hit("overflow.cut-hit", "Cut Hit"),
    Hit {
        with: &[("settle", 12.0)],
        ..hit("overflow.edit-shake", "Shake")
    },
    hit("overflow.colour-hit", "RGB"),
    Hit {
        with: &[("settle", 8.0)],
        ..hit("overflow.block-glitch", "Glitch")
    },
    hit("overflow.slice-shift", "Slices"),
    hit("overflow.swing", "Swing"),
    graded("overflow.negative-flash", "Negative", [50.0, 80.0, 100.0]),
    hit("overflow.twitch", "Twitch"),
    hit("overflow.pixel-melt", "Melt"),
    hit("overflow.deep-glow", "Deep Glow"),
    graded("overflow.edge-glow", "Edge Glow", [45.0, 75.0, 100.0]),
    graded("overflow.manga-ink", "Manga", [60.0, 85.0, 100.0]),
    hit("overflow.edit-sharp", "4K Sharp"),
];

/// How much the picture is smeared as it moves, in one click.
const BLURS: [(&str, &str); 4] = [
    ("0", "phoneBlur.off"),
    ("35", "phoneHits.light"),
    ("60", "phoneHits.medium"),
    ("110", "phoneHits.hard"),
];

#[derive(Default)]
pub struct HitModels {
    cards: Rc<VecModel<FlowCard>>,
    blurs: Rc<VecModel<FlowChip>>,
}

pub struct HitPane {
    /// Which of the three strengths.
    level: usize,
    everywhere: bool,
}

impl Default for HitPane {
    fn default() -> HitPane {
        HitPane {
            level: 1,
            everywhere: false,
        }
    }
}

impl HitPane {
    /// Something done on the page; false for a name that is none of its.
    pub fn act(&mut self, what: &str, on: &str, studio: &mut Studio) -> bool {
        match what {
            "hit-level" => self.level = on.parse().unwrap_or(1).min(2),
            "hit-everywhere" => self.everywhere = !self.everywhere,
            "hit" => {
                if let Some(hit) = HITS.iter().find(|hit| hit.id == on) {
                    let amount = hit.levels[self.level];
                    studio.hit_toggle(hit.id, amount, hit.with, self.everywhere);
                }
            }
            "hit-blur" => {
                if let Ok(amount) = on.parse() {
                    studio.hit_toggle(LAST, amount, &[], self.everywhere);
                }
            }
            _ => return false,
        }
        true
    }

    pub fn publish(
        &self,
        studio: &Studio,
        app: &App,
        models: &HitModels,
        card: impl Fn(&str) -> slint::Image,
    ) {
        let page = app.global::<crate::ui::Flow>();
        page.set_hit_level(self.level as i32);
        page.set_hit_everywhere(self.everywhere);
        let clip = studio.flow_pictures(self.everywhere).into_iter().next();
        page.set_hit_clip(clip.is_some());
        let held = |package: &str| studio.hit_on(clip.as_deref()?, package);
        sync(
            &models.cards,
            HITS.iter()
                .map(|hit| FlowCard {
                    id: hit.id.into(),
                    name: hit.name.into(),
                    art: card(hit.id),
                    on: held(hit.id).is_some(),
                })
                .collect(),
        );
        let blur = held(LAST).map_or(0.0, |effect| doc_view::param_or(&effect, "amount", 100.0));
        sync(
            &models.blurs,
            BLURS
                .iter()
                .map(|(amount, key)| FlowChip {
                    id: (*amount).into(),
                    label: t(key).into(),
                    on: clip.is_some()
                        && amount
                            .parse::<f64>()
                            .is_ok_and(|amount| (amount - blur).abs() < 0.5),
                })
                .collect(),
        );
    }
}

impl HitModels {
    pub fn bind(&self, app: &App) {
        let page = app.global::<crate::ui::Flow>();
        page.set_hit_cards(ModelRc::from(self.cards.clone()));
        page.set_hit_blurs(ModelRc::from(self.blurs.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hit_ships_has_a_picture_and_the_knobs_it_turns() {
        let catalogue = concat_effects::Catalogue::builtin();
        for hit in HITS.iter().chain([&super::hit(LAST, "Motion Blur")]) {
            let package = catalogue.get(hit.id).expect(hit.id);
            let knob = |key: &str| {
                let found = package.manifest.params.iter().find(|knob| knob.key == key);
                found.unwrap_or_else(|| panic!("{} has no {key}", hit.id))
            };
            for amount in hit.levels {
                let amount_knob = knob("amount");
                assert!(
                    amount_knob.min <= amount && amount <= amount_knob.max,
                    "{}",
                    hit.id
                );
            }
            for (key, value) in hit.with {
                assert!(
                    knob(key).min <= *value && *value <= knob(key).max,
                    "{}",
                    hit.id
                );
            }
            if hit.id != LAST {
                assert!(
                    crate::flow::reel(hit.id).is_some(),
                    "{} has no picture",
                    hit.id
                );
            }
        }
    }
}
