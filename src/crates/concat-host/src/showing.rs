// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! A lighter way of showing an edit: without its blur, or without its
//! effects. Only a preview is shown so; the document and an export are not
//! touched.

use std::sync::Arc;

use concat_effects::{AppliedFilter, Catalogue};
use concat_export::{ClipKind, ExportClip};

/// What of an edit a preview draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Showing {
    /// All of it.
    #[default]
    Everything,
    /// Every blur left out: the effects that are one, and the blur other
    /// effects and transitions draw their movement with, which costs them
    /// many pictures for one.
    NoBlur,
    /// The clips as they were cut and placed: no effects, looks, layers or
    /// transitions. The keys stay, since without one a clip's screen covers
    /// everything under it. What a "before and after" shows as before.
    NoEffects,
}

/// The knob every OverFlow effect and Concat shake names its blur by.
const BLUR: &str = "blur";

/// The effects that say which part of a clip there is, not how it looks.
const KEYS: [&str; 3] = [
    "concat.chroma-key",
    "concat.luma-key",
    "concat.remove-black",
];

impl Showing {
    /// The one called `name`: "all", "no-blur" or "no-effects".
    pub fn named(name: &str) -> Option<Showing> {
        match name {
            "all" => Some(Showing::Everything),
            "no-blur" => Some(Showing::NoBlur),
            "no-effects" => Some(Showing::NoEffects),
            _ => None,
        }
    }

    /// `clips` as this shows them.
    pub fn of(self, clips: &Arc<Vec<ExportClip>>) -> Arc<Vec<ExportClip>> {
        match self {
            Showing::Everything => Arc::clone(clips),
            Showing::NoBlur => Arc::new(clips.iter().cloned().map(unblurred).collect()),
            Showing::NoEffects => Arc::new(
                clips
                    .iter()
                    .filter(|clip| !matches!(clip.kind, ClipKind::Layer | ClipKind::Transition))
                    .cloned()
                    .map(plain)
                    .collect(),
            ),
        }
    }
}

fn plain(mut clip: ExportClip) -> ExportClip {
    let catalogue = Catalogue::builtin();
    clip.effects.retain(|link| {
        catalogue
            .get(&link.id)
            .is_some_and(|package| KEYS.contains(&package.id()))
    });
    clip.transition = None;
    clip
}

fn unblurred(mut clip: ExportClip) -> ExportClip {
    clip.effects.retain_mut(|link| {
        if !has_blur_knob(&link.id) {
            return !is_blur(&link.id);
        }
        no_blur(link);
        true
    });
    if let Some(cut) = clip.transition.as_mut()
        && has_blur_knob(&cut.kind)
    {
        cut.params.insert(BLUR.to_owned(), 0.0);
    }
    clip
}

fn no_blur(link: &mut AppliedFilter) {
    link.params.insert(BLUR.to_owned(), 0.0);
    link.keys.remove(BLUR);
}

fn has_blur_knob(id: &str) -> bool {
    Catalogue::builtin().get(id).is_some_and(|package| {
        package
            .manifest
            .params
            .iter()
            .any(|param| param.key == BLUR && param.min <= 0.0)
    })
}

fn is_blur(id: &str) -> bool {
    Catalogue::builtin()
        .get(id)
        .is_some_and(|package| package.manifest.effect.category == "Blur")
}

#[cfg(test)]
mod tests {
    use super::*;
    use concat_export::TransitionSpec;

    fn edit() -> Arc<Vec<ExportClip>> {
        let link = |id: &str| AppliedFilter::new(id);
        let mut shake = link("overflow.edit-shake");
        shake.keys.insert(BLUR.to_owned(), Vec::new());
        let picture = ExportClip {
            effects: vec![
                shake,
                link("overflow.live-blur"),
                link("concat.blur-frame"),
                link("concat.chroma-key"),
                link("overflow.outline"),
            ],
            ..ExportClip::blank(ClipKind::Video, 0.0, 2.0, 0)
        };
        let cut = ExportClip {
            transition: Some(TransitionSpec {
                kind: "overflow.whip-cut".to_owned(),
                duration: 0.4,
                params: Default::default(),
            }),
            ..ExportClip::blank(ClipKind::Transition, 1.8, 0.4, 0)
        };
        let layer = ExportClip {
            effects: vec![link("concat.gaussian-blur")],
            ..ExportClip::blank(ClipKind::Layer, 0.0, 2.0, 1)
        };
        Arc::new(vec![picture, cut, layer])
    }

    fn ids(clip: &ExportClip) -> Vec<&str> {
        clip.effects.iter().map(|link| link.id.as_str()).collect()
    }

    #[test]
    fn everything_is_the_same_list() {
        let clips = edit();
        assert!(Arc::ptr_eq(&Showing::Everything.of(&clips), &clips));
    }

    #[test]
    fn without_blur_the_rest_of_the_edit_stays() {
        let shown = Showing::NoBlur.of(&edit());
        assert_eq!(shown.len(), 3);
        assert_eq!(
            ids(&shown[0]),
            [
                "overflow.edit-shake",
                "concat.blur-frame",
                "concat.chroma-key",
                "overflow.outline"
            ]
        );
        assert_eq!(shown[0].effects[0].params[BLUR], 0.0);
        assert!(
            shown[0].effects[0].keys.is_empty(),
            "keys would bring it back"
        );
        let cut = shown[1].transition.as_ref().expect("the transition stays");
        assert_eq!(cut.params[BLUR], 0.0);
        assert!(shown[2].effects.is_empty());
    }

    #[test]
    fn without_effects_only_the_clips_and_their_keys_are_left() {
        let shown = Showing::NoEffects.of(&edit());
        assert_eq!(shown.len(), 1);
        assert_eq!(ids(&shown[0]), ["concat.chroma-key"]);
        assert_eq!(Showing::named("no-effects"), Some(Showing::NoEffects));
        assert_eq!(Showing::named("half"), None);
    }
}
