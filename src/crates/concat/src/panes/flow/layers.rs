// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The OverFlow page's Layers: what moves the chosen clip along with it,
//! clips put in a group, and the camera over them all. What each button
//! does is `studio::rig`.

use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::doc_view::Kind;
use crate::i18n::t;
use crate::studio::rig::{CAMERA_MOVES, at_rest};
use crate::studio::{Studio, sync};
use crate::ui::{App, FlowChip, FlowDial};

/// How near to the camera and how far a layer may be.
const DEPTHS: (f64, f64) = (-0.5, 4.0);
/// The chip of a clip on its own.
const ALONE: &str = "alone";
/// The chip of a camera held still.
const STILL: &str = "still";

/// The camera's moves by the words for them, in the page's order.
const MOVES: [(&str, &str); 8] = [
    (STILL, "phoneRig.still"),
    ("in", "phoneRig.moveIn"),
    ("out", "phoneRig.moveOut"),
    ("left", "phoneRig.moveLeft"),
    ("right", "phoneRig.moveRight"),
    ("up", "phoneRig.moveUp"),
    ("down", "phoneRig.moveDown"),
    ("roll", "phoneRig.moveRoll"),
];

#[derive(Default)]
pub struct LayerModels {
    parents: Rc<VecModel<FlowChip>>,
    moves: Rc<VecModel<FlowChip>>,
    dials: Rc<VecModel<FlowDial>>,
}

/// Something done on the page; false for a name that is none of its.
pub fn act(what: &str, on: &str, studio: &mut Studio) -> bool {
    match what {
        "rig-tie" => {
            let chosen = studio.rig_chosen();
            studio.rig_tie(&chosen, (on != ALONE).then_some(on));
        }
        "rig-group" => studio.group_selected(),
        "rig-ungroup" => studio.ungroup_selected(),
        "rig-open" => {
            if let Some(id) = group(studio) {
                studio.open_group(&id);
            }
        }
        "rig-leave" => {
            studio.leave_group();
        }
        "rig-camera" => studio.add_camera(),
        "rig-move" => {
            if let Some(camera) = studio.rig_camera() {
                let to = CAMERA_MOVES.iter().find(|one| one.id == on);
                studio.move_camera(&camera, to);
            }
        }
        _ => return false,
    }
    true
}

/// A slider of the page; false for one that is none of its.
pub fn set(what: &str, value: f64, studio: &mut Studio) -> bool {
    if what != "rig-depth" {
        return false;
    }
    let chosen = studio.rig_chosen();
    studio.rig_depth(&chosen, (value / 100.0).clamp(DEPTHS.0, DEPTHS.1));
    true
}

/// The one group chosen.
fn group(studio: &Studio) -> Option<String> {
    let mut groups = studio
        .rig_chosen()
        .into_iter()
        .filter(|id| studio.kind_by(id) == Kind::Group);
    let first = groups.next();
    first.filter(|_| groups.next().is_none())
}

pub fn publish(studio: &Studio, app: &App, models: &LayerModels) {
    let page = app.global::<crate::ui::Flow>();
    let chip = |id: &str, label: String, on: bool| FlowChip {
        id: id.into(),
        label: label.into(),
        on,
    };
    let chosen = studio.rig_chosen();
    page.set_rig_chosen(!chosen.is_empty());
    let parents: Vec<String> = chosen.first().map_or_else(Vec::new, |first| {
        let mut all = studio.rig_parents(first);
        for other in &chosen[1..] {
            let its = studio.rig_parents(other);
            all.retain(|id| its.contains(id));
        }
        all.retain(|id| !chosen.contains(id));
        all
    });
    page.set_rig_others(!parents.is_empty());
    let tied = chosen.first().and_then(|id| studio.rig_parent(id));
    let mut ties = Vec::new();
    if !chosen.is_empty() && (tied.is_some() || !parents.is_empty()) {
        ties.push(chip(ALONE, t("phoneRig.alone"), tied.is_none()));
    }
    ties.extend(
        parents
            .iter()
            .map(|id| chip(id, studio.flow_called(id), tied.as_ref() == Some(id))),
    );
    sync(&models.parents, ties);
    let filmed = chosen.iter().any(|id| studio.rig_filmed(id));
    let depth = chosen
        .first()
        .and_then(|id| studio.clip(id))
        .map(|clip| clip.picture.depth);
    sync(
        &models.dials,
        depth
            .filter(|_| filmed)
            .map(|depth| FlowDial {
                id: "rig-depth".into(),
                label: t("phoneRig.depth").into(),
                value: (depth * 100.0) as f32,
                low: (DEPTHS.0 * 100.0) as f32,
                high: (DEPTHS.1 * 100.0) as f32,
                rest: 0.0,
                unit: "%".into(),
                step: 1.0,
            })
            .into_iter()
            .collect(),
    );
    page.set_rig_can_group(studio.can_group());
    page.set_rig_is_group(chosen.iter().any(|id| studio.kind_by(id) == Kind::Group));
    page.set_rig_can_open(group(studio).is_some());
    page.set_rig_inside(studio.group_open().is_some());
    let camera = studio.rig_camera();
    let camera = camera.as_deref().and_then(|id| studio.clip(id));
    page.set_rig_filming(camera.is_some());
    sync(
        &models.moves,
        camera.map_or_else(Vec::new, |camera| {
            MOVES
                .iter()
                .map(|(id, key)| {
                    let on = CAMERA_MOVES
                        .iter()
                        .find(|one| one.id == *id)
                        .map_or_else(|| at_rest(camera), |one| one.on(camera));
                    chip(id, t(key), on)
                })
                .collect()
        }),
    );
}

impl LayerModels {
    pub fn bind(&self, app: &App) {
        let page = app.global::<crate::ui::Flow>();
        page.set_rig_parents(ModelRc::from(self.parents.clone()));
        page.set_rig_moves(ModelRc::from(self.moves.clone()));
        page.set_rig_dials(ModelRc::from(self.dials.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_camera_move_has_its_words_and_every_word_its_move() {
        for one in &CAMERA_MOVES {
            assert!(MOVES.iter().any(|(id, _)| *id == one.id), "{}", one.id);
        }
        assert_eq!(MOVES.len(), CAMERA_MOVES.len() + 1);
    }
}
