// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Groups: clips on a timeline of their own, drawn as one picture.
//!
//! The flattener lists a group as a clip of [`crate::ClipKind::Group`] on
//! the timeline it is on, and what is in it as clips marked with the
//! timeline they are [`ExportClip::within`]. A plan is built with the two
//! put together again: the group's clip is placed, cut, keyed and treated as
//! footage is, and where footage has a frame of its file, the group has the
//! frame of its own timeline at that time, planned by the same lines as the
//! timeline around it.

use concat_doc::model::SequenceId;
use concat_render::Nested;

use super::*;
use crate::resolve::BuiltTimeline;

/// How deep groups in groups are drawn: a stop for a list that names itself.
const DEEPEST: usize = 16;

/// A group on a timeline: which timeline is in it, and the length of that.
#[derive(Clone, PartialEq, Debug)]
pub struct ExportGroup {
    /// The timeline in it, as [`ExportClip::within`] names it.
    pub key: SequenceId,
    /// How long that runs, in its own seconds.
    pub length: f64,
}

/// The clips that are in groups, by the timeline they are on.
#[derive(Default)]
pub(crate) struct Members(HashMap<SequenceId, Vec<ExportClip>>);

impl Members {
    /// Takes the clips that are in groups out of a flat list, which is left
    /// with those on the timeline itself.
    pub(crate) fn taken_out_of(clips: &mut Vec<ExportClip>) -> Members {
        let mut members = Members::default();
        if clips.iter().all(|clip| clip.within.is_none()) {
            return members;
        }
        for clip in std::mem::take(clips) {
            match clip.within {
                Some(key) => members.0.entry(key).or_default().push(clip),
                None => clips.push(clip),
            }
        }
        members
    }

    /// What a timeline's groups are built from.
    pub(crate) fn inside(&self) -> Inside<'_> {
        Inside {
            members: self,
            deep: 0,
        }
    }
}

/// [`Members`] seen from one timeline, so many groups down.
#[derive(Clone, Copy)]
pub(crate) struct Inside<'a> {
    members: &'a Members,
    deep: usize,
}

/// A group's own timeline, built to be drawn at one size.
pub(crate) struct GroupPlan {
    pub(crate) plan: PreviewPlan,
    /// The last time there is anything at, on the frame grid: a group shown
    /// a frame longer than its timeline, which rounding can make it, holds
    /// that frame rather than blinking.
    last: Rational,
}

impl Inside<'_> {
    /// The plan of the timeline in `group`, shown by `clip` on the timeline
    /// `request` draws, at `size`.
    pub(crate) fn plan(
        self,
        group: &ExportGroup,
        clip: &ExportClip,
        request: &ExportRequest,
        size: (u32, u32),
        rate: FrameRate,
    ) -> GroupPlan {
        let origin = origin(clip, rate, request.effect_time_offset);
        let mut clips = match self.members.0.get(&group.key) {
            Some(clips) if self.deep < DEEPEST => clips.clone(),
            _ => Vec::new(),
        };
        let transitions = resolve_transitions(&mut clips, rate, origin);
        let visible: Vec<&ExportClip> = clips.iter().filter(|clip| drawn(clip)).collect();
        let inner = ExportRequest {
            output: String::new(),
            width: size.0,
            height: size.1,
            // What is under a group shows through wherever it has nothing.
            canvas: [0, 0, 0, 0],
            clips: Vec::new(),
            effect_time_offset: origin,
            span: None,
            resume: None,
            ..request.clone()
        };
        let deeper = Inside {
            deep: self.deep + 1,
            ..self
        };
        let end = quantise_at(group.length, rate, origin);
        GroupPlan {
            plan: PreviewPlan {
                built: build_timeline(&inner, rate, &visible, transitions, deeper),
                rate,
                width: size.0,
                height: size.1,
                output: output_of(request.color_space),
            },
            last: (end - rate.time_of_frame(1)).max(Rational::ZERO),
        }
    }
}

/// Whether a clip is part of the picture.
pub(crate) fn drawn(clip: &ExportClip) -> bool {
    (clip.kind.is_visual() || clip.kind == ClipKind::Layer) && !clip.hidden
}

/// Where the zero of a group's own timeline is on the one around it, which
/// is what its clips are put on the frame grid from: a cut in a group that
/// starts between two frames then falls on the frame it did before the
/// clips were grouped. Moved on by whole frames where that is before the
/// timeline's start. Zero for a group at another speed, whose frames are not
/// the timeline's.
fn origin(clip: &ExportClip, rate: FrameRate, offset: f64) -> f64 {
    if (clip.speed - 1.0).abs() > 1e-9 || !clip.speed_curve.is_empty() {
        return 0.0;
    }
    let origin = clip.start + offset - clip.source_start;
    let fps = rate.fps().as_f64();
    if origin >= 0.0 {
        origin
    } else {
        origin + (-origin * fps).ceil() / fps
    }
}

/// Where in the group's own timeline its clip starts, on the frame grid.
pub(crate) fn source_start(clip: &ExportClip, rate: FrameRate, offset: f64) -> Rational {
    quantise_at(clip.source_start, rate, origin(clip, rate, offset))
}

/// How the pictures of a plan are read: a layer's frame, or None for one
/// that could not be and is left out.
pub(crate) type Fetch<'a> =
    dyn FnMut(&PreviewPlan, &PlannedLayer) -> Result<Option<Arc<Frame>>, String> + 'a;

/// What `group` shows at `time` of its own timeline.
pub(crate) fn nested_at(
    group: &GroupPlan,
    time: Rational,
    pool: &concat_media::ReaderPool,
    fetch: &mut Fetch<'_>,
) -> Result<Nested, String> {
    let plan = pictures(&group.plan, time.min(group.last), pool, fetch)?;
    let BuiltTimeline {
        treatments,
        transitions,
        ..
    } = &group.plan.built;
    Ok(folded(plan, treatments, transitions))
}

/// A plan's frame at `time`, with every picture read and in its place, its
/// treatments and transitions left to the caller.
pub(crate) fn pictures(
    plan: &PreviewPlan,
    time: Rational,
    pool: &concat_media::ReaderPool,
    fetch: &mut Fetch<'_>,
) -> Result<FramePlan, String> {
    let built = &plan.built;
    let planned = plan_frame(&built.timeline, time);
    let mut layers: Vec<PlannedLayer> = Vec::with_capacity(planned.layers.len());
    for layer in &planned.layers {
        let frame = match built.groups.get(&layer.clip) {
            Some(_) => None,
            None => match fetch(plan, layer)? {
                Some(frame) => Some(frame),
                None => continue,
            },
        };
        let mut filled = filled(
            layer,
            frame,
            built.tracks.get(&layer.clip).copied().unwrap_or(0),
            passes_at(
                &built.chains,
                &built.reveal_maps,
                &built.timeline,
                layer.clip,
                time,
            ),
            built.geometry.get(&layer.clip),
            shapes_at(&built.shapes, layer, time, plan.rate),
            built.stabilized.get(&layer.clip),
        );
        if let Some(group) = built.groups.get(&layer.clip) {
            filled.nested = Some(Arc::new(nested_at(group, layer.source_time, pool, fetch)?));
        }
        layers.push(filled);
    }
    Ok(FramePlan {
        time,
        width: plan.width,
        height: plan.height,
        canvas: planned.canvas,
        layers: with_backdrops(
            layers,
            &built.backdrops,
            |clip| !built.stills.contains(&clip) && !built.cutouts.contains_key(&clip),
            pool,
            (plan.width, plan.height),
        ),
        treatments: Vec::new(),
        output: plan.output,
    })
}

/// A frame with its treatments and its transition in it, as one thing to
/// draw: what [`composite_treated`] draws in several goes for a timeline,
/// put into words for a group, whose picture never leaves the device.
fn folded(plan: FramePlan, treatments: &[Treatment], transitions: &[TransitionSpan]) -> Nested {
    let time = plan.time;
    let live = live_treatments(treatments, time);
    let Some(span) = transitions.iter().find(|span| span.covers(time)) else {
        return Nested::Stack(FramePlan {
            treatments: live,
            ..plan
        });
    };
    let (below, over): (Vec<PlannedTreatment>, Vec<PlannedTreatment>) = live
        .into_iter()
        .partition(|treatment| treatment.track < span.track);
    let (mut from, mut to) = transition_stages(&plan, span);
    from.treatments = below.clone();
    to.treatments = below;
    let cut = Nested::Cut {
        from: Box::new(from),
        to: Box::new(to),
        pass: Catalogue::builtin().transition_pass(&span.id, &span.params, span.progress(time)),
        progress: span.progress(time) as f32,
    };
    let above: Vec<PlannedLayer> = plan
        .layers
        .into_iter()
        .filter(|layer| layer.track > span.track)
        .collect();
    if above.is_empty() && over.is_empty() {
        return cut;
    }
    let mut ground = ground_layer(Frame::transparent(1, 1));
    ground.source = None;
    ground.nested = Some(Arc::new(cut));
    let mut layers = vec![ground];
    layers.extend(above);
    Nested::Stack(FramePlan {
        layers,
        treatments: over,
        ..FramePlan {
            layers: Vec::new(),
            ..plan
        }
    })
}

/// The frames a plan reads at `time`, those of its groups among them.
pub(crate) fn frames_at(
    plan: &PreviewPlan,
    time: Rational,
    ask: &mut dyn FnMut(&PreviewPlan, &PlannedLayer),
) {
    for layer in &plan_frame(&plan.built.timeline, time).layers {
        match plan.built.groups.get(&layer.clip) {
            Some(group) => frames_at(&group.plan, layer.source_time.min(group.last), ask),
            None => ask(plan, layer),
        }
    }
}
