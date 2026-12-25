// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! What the OverFlow page's buttons do to the timeline: presets on clips
//! or on a layer, a beat edit laid, a cutout on a lane of its own, speed
//! graphs, Reverse Remap, smooth slow motion and a colour match. Each is
//! one command, so one undo step. The page itself is `panes::flow`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use concat_api::hands;
use concat_api::message::{
    BeatInfo, BeatPlan, BridgeResult, CurvePoint, Suggestion, TrackFix, TrackSpace, TrackTarget,
};
use concat_api::wire;
use concat_core::Halt;
use concat_doc::commands::{self, Command, ItemPatch, speed_from_decimal};
use concat_doc::model::{Content, Effect, Item, ItemId, Model, Subject};
use concat_doc::{Document, Origin, Revision};
use serde_json::Value;

use super::{Studio, heads::BUMP, vision::covered_seconds};
use crate::doc_view::{self, Kind};
use crate::flow::{self, Link};
use crate::host::{on_ui_in_project, spawn_long_in_project};
use crate::i18n::t;
use crate::panes::{Msg, flow::FlowMsg};

fn effect_of(link: &Link) -> Effect {
    let mut effect = doc_view::new_effect(&link.id);
    for (key, value) in &link.params {
        doc_view::set_param(&mut effect, key, *value);
    }
    effect
}

fn effects(chain: Vec<Effect>) -> ItemPatch {
    ItemPatch {
        effects: Some(chain),
        ..ItemPatch::default()
    }
}

/// The clips whose heads a mixtape has to know: every picture there is when
/// characters come in cut out; else, for the heads that nod before the drop,
/// the stills, or the first videos when there are none.
pub(crate) fn mixtape_heads(document: &Document<Model>, cutouts: bool, bump: bool) -> Vec<String> {
    let mut pictures: Vec<(f64, Kind, String)> = doc_view::items(document)
        .into_iter()
        .filter(|(_, item)| item.picture.cutout.is_none())
        .map(|(id, item)| {
            (
                doc_view::start_s(item),
                doc_view::kind(document, item),
                id.to_string(),
            )
        })
        .filter(|(_, kind, _)| matches!(kind, Kind::Video | Kind::Image))
        .collect();
    pictures.sort_by(|a, b| a.0.total_cmp(&b.0));
    if !cutouts {
        if !bump {
            return Vec::new();
        }
        if pictures.iter().any(|(_, kind, _)| *kind == Kind::Image) {
            pictures.retain(|(_, kind, _)| *kind == Kind::Image);
        } else {
            pictures.truncate(3);
        }
    }
    pictures.into_iter().map(|(_, _, id)| id).collect()
}

impl Studio {
    /// The document's revision: whether anything was edited since.
    pub(crate) fn flow_revision(&self) -> Revision {
        self.document.revision()
    }

    /// The clips an edit is about: the ones selected, or the one under the
    /// playhead when none is, or every picture of the busiest lane.
    pub(crate) fn flow_pictures(&self, everywhere: bool) -> Vec<String> {
        let picture = |item: &Item| {
            matches!(self.kind(item), Kind::Video | Kind::Image) && !self.lane_locked(item.lane)
        };
        let chosen: Vec<String> = self
            .selection
            .iter()
            .filter(|id| self.clip(id).is_some_and(picture))
            .cloned()
            .collect();
        if !everywhere && !chosen.is_empty() {
            return chosen;
        }
        let lanes = doc_view::lanes(self.doc());
        let lane = chosen
            .first()
            .and_then(|id| self.clip(id))
            .map(|item| item.lane)
            .or_else(|| {
                let shown = |lane| -> f64 {
                    doc_view::on_lane(self.doc(), lane)
                        .filter(|(_, item)| picture(item))
                        .map(|(_, item)| doc_view::len_s(item))
                        .sum()
                };
                lanes
                    .into_iter()
                    .map(|lane| (lane, shown(lane)))
                    .filter(|(_, long)| *long > 0.0)
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(lane, _)| lane)
            });
        let Some(lane) = lane else {
            return Vec::new();
        };
        let at = f64::from(self.playhead);
        let mut clips: Vec<(f64, String)> = doc_view::on_lane(self.doc(), lane)
            .filter(|(_, item)| picture(item))
            .filter(|(_, item)| {
                everywhere || (at >= doc_view::start_s(item) && at < doc_view::end_s(item))
            })
            .map(|(id, item)| (doc_view::start_s(item), id.to_string()))
            .collect();
        clips.sort_by(|a, b| a.0.total_cmp(&b.0));
        clips.into_iter().map(|(_, id)| id).collect()
    }

    /// [`Studio::flow_pictures`], the videos alone.
    fn flow_videos(&self, everywhere: bool) -> Vec<String> {
        let mut ids = self.flow_pictures(everywhere);
        ids.retain(|id| self.kind_by(id) == Kind::Video);
        ids
    }

    /// Applies these as one step; whether there was anything to.
    fn flow_apply(&mut self, mut commands: Vec<Command>) -> bool {
        let command = match commands.len() {
            0 => return false,
            1 => commands.remove(0),
            _ => Command::Batch { commands },
        };
        self.apply(command);
        self.request_preview();
        true
    }

    /// Applies what the engine worked out, or says why it could not.
    fn flow_made(&mut self, made: Result<Command, concat_api::ApiError>) -> bool {
        match made {
            Ok(command) => self.flow_apply(vec![command]),
            Err(error) => {
                self.notify(&error.to_string(), true);
                false
            }
        }
    }

    /// Puts a chain on the clips, over the same effects already there.
    pub(crate) fn flow_put(&mut self, links: &[Link], everywhere: bool) -> bool {
        let commands: Vec<Command> = self
            .flow_pictures(everywhere)
            .iter()
            .filter_map(|id| {
                let mut chain = doc_view::chain_owned(&self.clip(id)?.effects);
                chain.retain(|held| !links.iter().any(|link| link.id == held.package));
                chain.extend(links.iter().map(effect_of));
                Some(Command::UpdateClip {
                    item: doc_view::parse(id)?,
                    patch: effects(chain),
                })
            })
            .collect();
        if commands.is_empty() {
            self.notify(&t("studio.selectClipTimelineFirst"), true);
            return false;
        }
        self.flow_apply(commands)
    }

    /// Puts a chain on a layer of its own over everything, at the playhead.
    pub(crate) fn flow_layer(&mut self, name: &str, links: &[Link]) -> bool {
        let Some(first) = links.first() else {
            return false;
        };
        let add = Command::AddLayerClip {
            start: doc_view::tick(f64::from(self.playhead.max(0.0))),
            len: None,
            package: first.id.clone(),
            name: name.to_owned(),
            sound: false,
            lane: None,
        };
        // Its id is known by making it on the side first, so the layer and
        // its effects are one step.
        let made = commands::run(&self.document, &add, Origin::default())
            .ok()
            .and_then(|trial| trial.applied.created)
            .and_then(|id| id.typed::<ItemId>());
        let Some(item) = made else {
            return false;
        };
        let chain = links.iter().map(effect_of).collect();
        let done = self.flow_apply(vec![
            add,
            Command::UpdateClip {
                item,
                patch: effects(chain),
            },
        ]);
        self.selection = vec![item.to_string()];
        done
    }

    /// Takes every effect off the clips.
    pub(crate) fn flow_clear(&mut self, everywhere: bool) -> bool {
        let commands = self
            .flow_pictures(everywhere)
            .iter()
            .filter(|id| self.clip(id).is_some_and(|clip| !clip.effects.is_empty()))
            .filter_map(|id| {
                Some(Command::UpdateClip {
                    item: doc_view::parse(id)?,
                    patch: effects(Vec::new()),
                })
            })
            .collect();
        self.flow_apply(commands)
    }

    /// A transition on the cut into each of the clips, where there is none.
    pub(crate) fn flow_transitions(&mut self, id: &str, seconds: f64, everywhere: bool) -> bool {
        let Some(name) = concat_effects::Catalogue::builtin()
            .get(id)
            .map(|package| package.manifest.effect.name.clone())
        else {
            return false;
        };
        let wanted = self.flow_pictures(everywhere);
        let lane: Vec<(f64, f64, bool)> = self
            .flow_pictures(true)
            .iter()
            .filter_map(|id| {
                let clip = self.clip(id)?;
                Some((
                    doc_view::start_s(clip),
                    doc_view::end_s(clip),
                    wanted.contains(id),
                ))
            })
            .collect();
        let held: Vec<(f64, f64)> = doc_view::items(self.doc())
            .iter()
            .filter(|(_, item)| self.kind(item) == Kind::Transition)
            .map(|(_, item)| (doc_view::start_s(item), doc_view::end_s(item)))
            .collect();
        let mut commands = Vec::new();
        for pair in lane.windows(2) {
            let ((from, end, _), (start, to, chosen)) = (pair[0], pair[1]);
            let taken = held
                .iter()
                .any(|(a, b)| start > a - 0.05 && start < b + 0.05);
            if !chosen || taken || (end - start).abs() > 0.02 {
                continue;
            }
            let long = seconds.min((end - from) * 0.9).min((to - start) * 0.9);
            if long < 0.1 {
                continue;
            }
            commands.push(Command::AddTransitionClip {
                start: doc_view::tick((start - long / 4.0).max(0.0)),
                len: Some(doc_view::len(long)),
                package: id.to_owned(),
                name: name.clone(),
                lane: None,
            });
        }
        self.flow_apply(commands)
    }

    /// One pace for the clips.
    pub(crate) fn flow_speed(&mut self, speed: f64, everywhere: bool) -> bool {
        let Some(speed) = speed_from_decimal(speed.clamp(0.1, 10.0)) else {
            return false;
        };
        let commands = self
            .flow_videos(everywhere)
            .iter()
            .filter_map(|id| {
                Some(Command::SetClipSpeed {
                    item: doc_view::parse(id)?,
                    speed,
                    ripple: false,
                })
            })
            .collect();
        self.flow_apply(commands)
    }

    /// A speed graph by its shape on the clips.
    pub(crate) fn flow_shape(&mut self, curve: &[CurvePoint], everywhere: bool) -> bool {
        let ids = self.flow_videos(everywhere);
        if ids.is_empty() {
            self.notify(&t("studio.selectClipTimelineFirst"), true);
            return false;
        }
        let made = hands::shape_speed(&self.document, &ids, curve);
        self.flow_made(made)
    }

    /// The character of the clips on a layer of its own.
    pub(crate) fn flow_separate(
        &mut self,
        subject: wire::Subject,
        look: &[Link],
        behind: &[Link],
        everywhere: bool,
    ) -> bool {
        let ids = self.flow_pictures(everywhere);
        if ids.is_empty() {
            self.notify(&t("studio.selectClipTimelineFirst"), true);
            return false;
        }
        let plan = |links: &[Link]| links.iter().map(Link::plan).collect::<Vec<_>>();
        let made = hands::separate(&self.document, &ids, subject, &plan(look), &plan(behind));
        // An analysis that failed before is tried again: it was asked for.
        self.failed_analyses.clear();
        let done = self.flow_made(made);
        self.ensure_cutouts();
        done
    }

    /// The background taken off the clips where they are, or given back
    /// when the first has it off already.
    pub(crate) fn flow_only_remove(&mut self, object: bool, everywhere: bool) {
        let ids = self.flow_pictures(everywhere);
        let off = ids
            .first()
            .and_then(|id| self.clip(id))
            .is_some_and(|clip| clip.picture.cutout.is_some());
        let commands: Vec<Command> = ids
            .iter()
            .filter_map(|id| {
                let mut cutout = doc_view::cutout_auto();
                cutout.subject = if object {
                    Subject::Object
                } else {
                    Subject::Person
                };
                Some(Command::SetClipCutout {
                    item: doc_view::parse(id)?,
                    cutout: (!off).then_some(cutout),
                })
            })
            .collect();
        if commands.is_empty() {
            self.notify(&t("studio.selectClipTimelineFirst"), true);
            return;
        }
        self.failed_analyses.clear();
        self.flow_apply(commands);
        self.ensure_cutouts();
    }

    /// How far the cutout running has got, and whether that is the model
    /// arriving.
    pub(crate) fn flow_cutting(&self) -> Option<(bool, f32)> {
        self.cutout_jobs.values().next().copied()
    }

    /// Asks the running cutout to stop.
    pub(crate) fn flow_stop_cutting(&mut self) {
        self.host.cutouts.cancel();
    }

    /// The song a beat edit goes to: the one named, or the longest sound.
    pub(crate) fn flow_songs(&self) -> Vec<(String, String)> {
        let mut songs: Vec<(bool, f64, String, String)> = doc_view::items(self.doc())
            .into_iter()
            .filter(|(_, item)| {
                matches!(self.kind(item), Kind::Audio | Kind::Video)
                    && doc_view::has_sound(self.doc(), item)
            })
            .map(|(id, item)| {
                let name = doc_view::media_of(self.doc(), item)
                    .map(|media| media.name.clone())
                    .unwrap_or_default();
                let sound = self.kind(item) == Kind::Audio;
                (sound, doc_view::len_s(item), id.to_string(), name)
            })
            .collect();
        songs.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
        songs
            .into_iter()
            .map(|(_, _, id, name)| (id, name))
            .collect()
    }

    /// What a song is heard under: its file, and with `watch` the videos
    /// looked through with it.
    pub(crate) fn flow_heard_as(&self, song: &str, watch: bool) -> Option<String> {
        let media = doc_view::media_id(self.clip(song)?)?.to_string();
        if !watch {
            return Some(media);
        }
        let mut videos: Vec<String> = doc_view::items(self.doc())
            .into_iter()
            .filter(|(_, item)| self.kind(item) == Kind::Video)
            .filter_map(|(_, item)| Some(doc_view::media_id(item)?.to_string()))
            .collect();
        videos.sort();
        videos.dedup();
        Some(format!("{media}|{}", videos.join("|")))
    }

    /// Hears the song, and looks through the videos with `watch`; the page
    /// is told as it goes.
    pub(crate) fn flow_listen(
        &mut self,
        song: &str,
        watch: bool,
        cancel: Arc<AtomicBool>,
    ) -> Result<(), String> {
        let listening =
            hands::listen(&self.document, song, watch).map_err(|error| error.to_string())?;
        let dirs = self.host.dirs.clone();
        let epoch = crate::host::project_epoch();
        spawn_long_in_project(
            move || {
                let mut last = ("", -1.0_f32);
                listening.run(&dirs, &cancel, &mut |stage, fraction| {
                    if stage != last.0 || fraction - last.1 >= 0.01 {
                        last = (stage, fraction);
                        on_ui_in_project(epoch, move |studio, _, _| {
                            studio.handle(Msg::Flow(FlowMsg::Hearing(stage, fraction)));
                        });
                    }
                })
            },
            |studio, _, _, heard| studio.handle(Msg::Flow(FlowMsg::Heard(heard))),
        );
        Ok(())
    }

    /// Lays the beat edit, in the place of the last one when nothing was
    /// done since.
    pub(crate) fn flow_lay(
        &mut self,
        song: &str,
        beats: &[BeatInfo],
        plan: &BeatPlan,
        last: Option<Revision>,
    ) -> bool {
        if last == Some(self.document.revision()) {
            self.undo();
        }
        let made = hands::lay_beats(&self.host.dirs, &self.document, song, beats, plan);
        let done = self.flow_made(made);
        // The last piece made is no choice of anybody's.
        self.selection.clear();
        done
    }

    /// Where the playhead is in the song's file, when it is over the song.
    pub(crate) fn flow_in_song(&self, song: &str) -> Option<f64> {
        let clip = self.clip(song)?;
        let at = f64::from(self.playhead);
        (at >= doc_view::start_s(clip) && at <= doc_view::end_s(clip))
            .then(|| doc_view::source_second(clip, at))
    }

    /// The one video Reverse Remap and smooth slow motion work on.
    pub(crate) fn flow_video(&mut self) -> Option<String> {
        let found = self.flow_videos(false).into_iter().next();
        if found.is_none() {
            self.notify(&t("studio.selectClipTimelineFirst"), true);
        }
        found
    }

    /// Points the clip there and back at the reversed copy: fast to slow,
    /// then slow to fast backwards.
    pub(super) fn flow_adopt_boomerang(
        &mut self,
        id: &str,
        path: &std::path::Path,
        start: f64,
        covered: f64,
    ) {
        let [out, back, ..] = flow::graphs();
        let made = hands::boomerang(
            &self.document,
            id,
            &path.to_string_lossy(),
            start,
            covered,
            &out,
            &back,
        );
        self.flow_made(made);
    }

    /// Whether the clip shows a copy with more frames.
    pub(crate) fn flow_is_smooth(&self, id: &str) -> bool {
        self.clip(id).is_some_and(|clip| {
            matches!(&clip.content, Content::Media(cut) if cut.enhanced.as_ref().is_some_and(|held| held.on))
        })
    }

    /// Frames drawn between the clip's frames, or the plain clip again.
    /// Whether a copy is being written.
    pub(crate) fn flow_smooth(&mut self, id: &str) -> bool {
        if self.flow_is_smooth(id) {
            if let Some(item) = doc_view::parse(id) {
                self.flow_apply(vec![Command::SetClipEnhanced { item, on: false }]);
            }
            return false;
        }
        let Some(project) = self
            .session
            .as_ref()
            .map(|session| std::path::PathBuf::from(session.path()))
        else {
            return false;
        };
        let request = match hands::smoothing(&self.document, &project, id) {
            Ok(request) => request,
            Err(error) => {
                self.notify(&error.to_string(), true);
                return false;
            }
        };
        let smoothers = Arc::clone(&self.host.smoothers);
        let epoch = crate::host::project_epoch();
        let id = id.to_owned();
        spawn_long_in_project(
            move || {
                let mut last = -1.0_f32;
                let result = smoothers.smooth(&request, &mut |fraction| {
                    if fraction - last >= 0.01 {
                        last = fraction;
                        on_ui_in_project(epoch, move |studio, _, _| {
                            studio.handle(Msg::Flow(FlowMsg::Smoothing(fraction)));
                        });
                    }
                });
                (id, request.start, request.duration, result)
            },
            |studio, _, _, (id, start, covered, result)| {
                studio.handle(Msg::Flow(FlowMsg::Smoothed));
                match result {
                    Ok(path) => {
                        let file = path.to_string_lossy().into_owned();
                        let made = hands::use_smooth(&studio.document, &id, &file, start, covered);
                        studio.flow_made(made);
                    }
                    Err(Halt::Cancelled) => {}
                    Err(Halt::Failed(error)) => studio.notify(&error, true),
                }
            },
        );
        true
    }

    /// Asks the smoothing under way to stop.
    pub(crate) fn flow_stop_smoothing(&self) {
        self.host.smoothers.cancel();
    }

    /// Brings the clip's colour to the picture at `file`.
    pub(crate) fn flow_match(&mut self, file: std::path::PathBuf) {
        let Some(id) = self.flow_pictures(false).into_iter().next() else {
            self.notify(&t("studio.selectClipTimelineFirst"), true);
            return;
        };
        // An earlier match comes off first, or this one would be measured
        // through it.
        if let (Some(clip), Some(item)) = (self.clip(&id), doc_view::parse(&id)) {
            let mut chain = doc_view::chain_owned(&clip.effects);
            let held = chain.len();
            chain.retain(|effect| effect.package != flow::MATCH);
            if chain.len() != held {
                self.flow_apply(vec![Command::UpdateClip {
                    item,
                    patch: effects(chain),
                }]);
            }
        }
        let Some((start, end)) = self
            .clip(&id)
            .map(|clip| (doc_view::start_s(clip), doc_view::end_s(clip)))
        else {
            return;
        };
        let Some((clips, settings)) = self.preview_clips() else {
            return;
        };
        let now = f64::from(self.playhead);
        let (wide, high) = self.output_size();
        let width = (240 * wide / high.max(1)).clamp(16, 960) / 2 * 2;
        let frame = doc_view::sequence(self.doc()).map(|sequence| sequence.frame.clone());
        let (color_space, canvas) =
            frame.map_or((concat_export::ColorSpace::Sdr, [0, 0, 0, 255]), |f| {
                (
                    concat_export::ColorSpace::of(&f.color),
                    [f.canvas.r, f.canvas.g, f.canvas.b, f.canvas.a],
                )
            });
        let spec = concat_host::preview::FrameSpec {
            time: if now >= start && now < end {
                now
            } else {
                (start + end) / 2.0
            },
            width,
            height: 240,
            moving: false,
            proxy: false,
            color_space,
            canvas,
            nearest: false,
        };
        let monitor = self.host.monitor.clone();
        spawn_long_in_project(
            move || -> Result<Link, String> {
                let wanted = image::open(&file)
                    .map_err(|error| error.to_string())?
                    .into_rgba8();
                let pixels = monitor.frame(clips, &settings, spec)?;
                let shown = image::RgbaImage::from_raw(width, 240, pixels)
                    .ok_or_else(|| "the frame came back the wrong size".to_owned())?;
                Ok(flow::ColourStats::of(&shown).toward(&flow::ColourStats::of(&wanted)))
            },
            move |studio, _, _, made| match made {
                Ok(link) => {
                    let Some(clip) = studio.clip(&id) else {
                        return;
                    };
                    // Under everything else, so a look on the clip is a
                    // look on the colour it was brought to.
                    let mut chain = doc_view::chain_owned(&clip.effects);
                    chain.insert(0, effect_of(&link));
                    if let Some(item) = doc_view::parse(&id) {
                        studio.flow_apply(vec![Command::UpdateClip {
                            item,
                            patch: effects(chain),
                        }]);
                    }
                }
                Err(error) => studio.notify(&error, true),
            },
        );
    }

    /// The chain on the clip selected, as a preset would hold it.
    pub(crate) fn flow_chain(&self) -> Vec<Link> {
        self.selection
            .first()
            .and_then(|id| self.clip(id))
            .map(|clip| {
                doc_view::chain(&clip.effects)
                    .into_iter()
                    .filter(|effect| effect.enabled)
                    .map(|effect| Link {
                        id: effect.package.clone(),
                        params: doc_view::plain_params(effect),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// What is on the timeline, in numbers, for a request in words.
    pub(crate) fn flow_state(&self) -> serde_json::Value {
        let all = doc_view::items(self.doc());
        let count = |kind: Kind| {
            all.iter()
                .filter(|(_, item)| self.kind(item) == kind)
                .count()
        };
        let (wide, high) = self.output_size();
        let selected = self.selection.first().and_then(|id| self.clip(id));
        serde_json::json!({
            "frame": format!("{wide}x{high}"),
            "seconds": doc_view::secs(doc_view::duration(self.doc())),
            "videos": count(Kind::Video),
            "pictures": count(Kind::Image),
            "song": count(Kind::Audio) > 0,
            "playhead": self.playhead,
            "selected": selected.map(|clip| serde_json::json!({
                "seconds": doc_view::len_s(clip),
                "speed": doc_view::speed(clip),
            })),
            "effectsOnSelected": self.flow_chain().into_iter().map(|link| link.id).collect::<Vec<_>>(),
        })
    }

    /// Reverses the clip, there and back for a Reverse Remap.
    pub(crate) fn flow_reverse(&mut self, remap: bool) -> bool {
        let Some(id) = self.flow_video() else {
            return false;
        };
        self.reverse_into(&id, remap);
        true
    }

    /// Whether the reversed copy still covers what the clip shows, or a
    /// word that it does not.
    pub(super) fn flow_still_covers(&mut self, id: &str, start: f64, covered: f64) -> bool {
        let holds = self.clip(id).is_some_and(|clip| {
            (doc_view::in_point_s(clip) - start).abs() < 1e-6
                && (covered_seconds(clip) - covered).abs() < 1e-6
        });
        if !holds {
            self.notify(&t("studio.clipChangedWhileBeing"), true);
        }
        holds
    }

    /// How far a reverse under way has got.
    pub(crate) fn flow_reversing(&self) -> Option<f32> {
        self.reverse_jobs.values().next().copied()
    }

    // ── the bridge: Mixtape, Head Bump and Check ──

    /// The document as it stands: one pointer.
    pub(crate) fn flow_document(&self) -> Document<Model> {
        self.document.clone()
    }

    /// The sounds an edit can go by, the longest first: a video's own sound
    /// is none.
    pub(crate) fn flow_music(&self) -> Vec<(String, String)> {
        let mut songs = self.flow_songs();
        songs.retain(|(id, _)| self.kind_by(id) == Kind::Audio);
        songs
    }

    /// How many videos and stills there are.
    pub(crate) fn flow_shots(&self) -> usize {
        doc_view::items(self.doc())
            .into_iter()
            .filter(|(_, item)| matches!(self.kind(item), Kind::Video | Kind::Image))
            .count()
    }

    /// The clips a head bump goes on: a character cut out over their own
    /// background is not nodded with everything else.
    pub(crate) fn flow_bump_clips(&self, everywhere: bool) -> Vec<String> {
        let mut clips = self.flow_pictures(everywhere);
        if everywhere {
            clips.retain(|id| {
                self.clip(id)
                    .is_some_and(|clip| clip.picture.cutout.is_none())
            });
        }
        clips
    }

    /// The clip whose head the page and the ring are about.
    pub(crate) fn flow_head_clip(&self) -> Option<String> {
        self.flow_pictures(false).into_iter().next()
    }

    /// The clip's head bump, the first when several heads nod.
    pub(crate) fn flow_bump(&self, clip: &str) -> Option<Effect> {
        doc_view::chain_owned(&self.clip(clip)?.effects)
            .into_iter()
            .find(|effect| effect.package == BUMP)
    }

    /// Chooses the picture under the playhead when no picture is chosen.
    pub(crate) fn flow_choose_picture(&mut self) {
        if let Some(id) = self.flow_head_clip()
            && !self.selection.contains(&id)
        {
            self.selection = vec![id];
        }
    }

    /// Hears the song, and with it looks through the videos when that is
    /// asked for, then looks for the heads in the clips: all on a worker,
    /// all kept, so what was known is only read. The page is told as it
    /// goes and when it is over.
    pub(crate) fn flow_prepare(
        &mut self,
        on: &Document<Model>,
        song: Option<(&str, bool)>,
        heads: &[String],
        cancel: Arc<AtomicBool>,
    ) -> Result<(), String> {
        let listening = song
            .map(|(song, watch)| hands::listen(on, song, watch))
            .transpose()
            .map_err(|error| error.to_string())?;
        let mut lookings: Vec<hands::Looking> = Vec::new();
        for clip in heads {
            // Pieces of one file are looked through once.
            if let Ok(looking) = hands::look_for_heads(on, clip)
                && !lookings.contains(&looking)
            {
                lookings.push(looking);
            }
        }
        let dirs = self.host.dirs.clone();
        let epoch = crate::host::project_epoch();
        spawn_long_in_project(
            move || {
                let mut last = ("", -1.0_f32);
                let mut said = |stage: &'static str, fraction: f32| {
                    if stage != last.0 || fraction - last.1 >= 0.01 {
                        last = (stage, fraction);
                        on_ui_in_project(epoch, move |studio, _, _| {
                            studio.handle(Msg::Flow(FlowMsg::Working(stage, fraction)));
                        });
                    }
                };
                if let Some(listening) = listening {
                    listening.run(&dirs, &cancel, &mut said)?;
                }
                let count = lookings.len().max(1) as f32;
                for (index, looking) in lookings.iter().enumerate() {
                    let mut on = |fraction: f32| said("heads", (index as f32 + fraction) / count);
                    match looking.run(&dirs, &cancel, &mut on) {
                        Err(Halt::Cancelled) => return Err(Halt::Cancelled),
                        // What cannot be looked through is said by the edit
                        // that needed it, and does not stop the others.
                        Err(Halt::Failed(error)) => {
                            log::warn!(
                                "overflow: a clip was not looked through for heads: {error}"
                            );
                        }
                        Ok(()) => {}
                    }
                }
                Ok(())
            },
            |studio, _, _, went| studio.handle(Msg::Flow(FlowMsg::Worked(went))),
        );
        Ok(())
    }

    /// Writes the shots' ways back a football edit of `on` would use, on a
    /// worker; the page is told as it goes and when it is over. False when
    /// all are there already.
    pub(crate) fn flow_ways_back(
        &mut self,
        on: &Document<Model>,
        ask: &Value,
        cancel: Arc<AtomicBool>,
    ) -> Result<bool, String> {
        let project = self
            .session
            .as_ref()
            .map(|session| std::path::PathBuf::from(session.path()))
            .unwrap_or_default();
        let mut wanted = hands::ways_back(&self.host.dirs, &project, on, std::slice::from_ref(ask))
            .map_err(|error| error.to_string())?;
        wanted.retain(|request| !request.target.is_file());
        if wanted.is_empty() {
            return Ok(false);
        }
        if self.host.reversers.is_busy() {
            return Err(t("studio.reverseAlreadyWorkOne"));
        }
        let reversers = Arc::clone(&self.host.reversers);
        let epoch = crate::host::project_epoch();
        spawn_long_in_project(
            move || {
                let count = wanted.len() as f32;
                let mut last = -1.0_f32;
                for (index, request) in wanted.iter().enumerate() {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(Halt::Cancelled);
                    }
                    reversers.reverse(request, &mut |fraction| {
                        if cancel.load(Ordering::Relaxed) {
                            reversers.cancel();
                        }
                        let along = (index as f32 + fraction) / count;
                        if along - last >= 0.01 {
                            last = along;
                            on_ui_in_project(epoch, move |studio, _, _| {
                                studio.handle(Msg::Flow(FlowMsg::Working("reversing", along)));
                            });
                        }
                    })?;
                }
                Ok(())
            },
            |studio, _, _, went| studio.handle(Msg::Flow(FlowMsg::Worked(went))),
        );
        Ok(true)
    }

    /// The videos Smart Reframe is for: the ones chosen, or the one under
    /// the playhead when none is; everywhere, every one but those made
    /// smaller than the frame, which are laid over another.
    pub(crate) fn flow_reframes(&self, everywhere: bool) -> Vec<String> {
        if !everywhere {
            return self.flow_videos(false);
        }
        doc_view::items(self.doc())
            .into_iter()
            .filter(|(_, item)| self.kind(item) == Kind::Video && !self.lane_locked(item.lane))
            .filter(|(_, item)| {
                item.picture.scale.value > 0.999 || !item.picture.scale.keys.is_empty()
            })
            .map(|(id, _)| id.to_string())
            .collect()
    }

    /// Turned, now or by keys: people are followed only in an upright
    /// picture.
    pub(crate) fn flow_turned(&self, id: &str) -> bool {
        self.clip(id).is_some_and(|clip| {
            clip.picture.rotation.value != 0.0 || !clip.picture.rotation.keys.is_empty()
        })
    }

    /// Does the engine's named actions, all that work as one step, or as a
    /// move of `gesture`'s; how each went.
    pub(crate) fn flow_bridge(
        &mut self,
        actions: &[Value],
        gesture: Option<&str>,
    ) -> Result<Vec<BridgeResult>, String> {
        self.flush_commit();
        let project = self
            .session
            .as_ref()
            .map(|session| std::path::PathBuf::from(session.path()))
            .unwrap_or_default();
        let (command, went) = hands::run(&self.host.dirs, &project, &self.document, actions)
            .map_err(|error| error.to_string())?;
        // An analysis that failed before is tried again: it was asked for.
        self.failed_analyses.clear();
        match (command, gesture) {
            (None, _) => {}
            (Some(command), None) => {
                self.flow_apply(vec![command]);
            }
            (Some(command), Some(gesture)) => {
                let now = std::time::Instant::now();
                self.continue_gesture(gesture, now);
                self.apply_within(gesture, command);
                self.last_commit = Some((gesture.to_owned(), now));
            }
        }
        Ok(went)
    }

    /// Chooses nothing: the last piece an edit made is no choice of anybody's.
    pub(crate) fn flow_let_go(&mut self) {
        self.selection.clear();
    }

    /// One knob of the clips' head bumps, on the echo and then committed as
    /// the inspector's are: a drag is one step. A head that goes the other
    /// way goes on doing so.
    pub(crate) fn flow_turn_heads(&mut self, knob: &str, value: f64, everywhere: bool) {
        let clips: Vec<String> = self
            .flow_bump_clips(everywhere)
            .into_iter()
            .filter(|id| self.flow_bump(id).is_some())
            .collect();
        if clips.is_empty() {
            return;
        }
        // A commit still waiting for other clips lands first.
        if self.commit_targets != clips {
            self.flush_commit();
        }
        self.begin_echo();
        for id in &clips {
            self.echo_edit(id, |clip| {
                for bump in clip
                    .effects
                    .iter_mut()
                    .filter_map(concat_doc::model::Entry::known_mut)
                    .filter(|effect| effect.package == BUMP)
                {
                    let other = matches!(knob, "tilt" | "sway")
                        && doc_view::param(bump, knob).is_some_and(|now| now < 0.0);
                    doc_view::set_param(bump, knob, if other { -value } else { value });
                }
            });
        }
        self.commit_targets = clips;
        self.clip_commit();
    }

    /// What could be better in the edit.
    pub(crate) fn flow_check(&mut self) -> Vec<Suggestion> {
        self.flush_commit();
        hands::check(&self.host.dirs, &self.document)
    }

    /// Makes the edit that puts a suggestion right.
    pub(crate) fn flow_fix(&mut self, fix: &Value) -> bool {
        let made = hands::fix(&self.document, fix);
        self.flow_made(made)
    }

    // ── motion tracking ──

    /// The playhead, in the timeline's seconds.
    pub(crate) fn flow_now(&self) -> f64 {
        f64::from(self.playhead)
    }

    /// The videos on screen at the playhead, the lowest first: that is what
    /// was filmed, and the rest lies over it. Nothing goes anywhere in a
    /// still, so one is offered only where there is no video.
    pub(crate) fn flow_films(&self) -> Vec<String> {
        let here = |kind: Kind| -> Vec<String> {
            self.stage_clips()
                .into_iter()
                .filter(|(_, clip)| self.kind(clip) == kind)
                .map(|(id, _)| id)
                .collect()
        };
        let videos = here(Kind::Video);
        if videos.is_empty() {
            here(Kind::Image)
        } else {
            videos
        }
    }

    pub(crate) fn flow_known(&self, id: &str) -> bool {
        self.clip(id).is_some()
    }

    /// Where a clip begins and ends on the timeline.
    pub(crate) fn flow_span(&self, id: &str) -> Option<(f64, f64)> {
        let clip = self.clip(id)?;
        Some((doc_view::start_s(clip), doc_view::end_s(clip)))
    }

    /// The playhead is on the clip.
    pub(crate) fn flow_on(&self, id: &str) -> bool {
        let now = self.flow_now();
        self.flow_span(id)
            .is_some_and(|(start, end)| now >= start && now < end)
    }

    /// What a clip is called on a chip: a title by its words.
    pub(crate) fn flow_called(&self, id: &str) -> String {
        let Some(clip) = self.clip(id) else {
            return String::new();
        };
        let words = doc_view::title(clip).and_then(|title| {
            let line = title.content.lines().find(|line| !line.trim().is_empty())?;
            Some(line.trim().to_owned())
        });
        words
            .or_else(|| (!clip.name.is_empty()).then(|| clip.name.clone()))
            .or_else(|| doc_view::media_of(self.doc(), clip).map(|media| media.name.clone()))
            .unwrap_or_default()
    }

    /// What can go along with something in a clip: whatever lies over it
    /// and is on screen with it, but for captions, which are many and have
    /// a place of their own.
    pub(crate) fn flow_riders(&self, film: &str) -> Vec<(String, String)> {
        let Some(under) = self.clip(film) else {
            return Vec::new();
        };
        let lanes = doc_view::lanes(self.doc());
        lanes
            .iter()
            .skip_while(|lane| **lane != under.lane)
            .skip(1)
            .filter(|lane| {
                doc_view::lane(self.doc(), **lane).is_some_and(|lane| lane.captions.is_none())
            })
            .flat_map(|lane| doc_view::on_lane(self.doc(), *lane))
            .filter(|(_, clip)| {
                self.kind(clip).is_visual()
                    && doc_view::start_s(clip) < doc_view::end_s(under)
                    && doc_view::end_s(clip) > doc_view::start_s(under)
            })
            .map(|(id, _)| (id.to_string(), self.flow_called(&id.to_string())))
            .collect()
    }

    pub(crate) fn flow_chosen(&self, id: &str) -> bool {
        self.selection.iter().any(|one| one == id)
    }

    pub(crate) fn flow_choose(&mut self, id: &str) {
        if self.flow_known(id) {
            self.selection = vec![id.to_owned()];
        }
    }

    /// What moves a clip's picture on the frame, as text to compare: a path
    /// found is right on the monitor while this is the same.
    pub(crate) fn flow_placed(&self, id: &str) -> String {
        let Some(clip) = self.clip(id) else {
            return String::new();
        };
        let mut picture = clip.picture.clone();
        picture.opacity = concat_doc::model::Animated::fixed(1.0);
        picture.cutout = None;
        picture.background = None;
        picture.blend = concat_doc::model::Blend::Normal;
        format!(
            "{:?} {:?} {:?} {:?} {picture:?} {:?}",
            clip.start,
            clip.len,
            clip.offset,
            clip.content,
            self.output_size()
        )
    }

    /// Follows a spot or a head of a clip on a worker; the page is told as
    /// it goes and when it is over.
    pub(crate) fn flow_follow(
        &mut self,
        clip: &str,
        target: &TrackTarget,
        at: f64,
        fixes: &[TrackFix],
        cancel: Arc<AtomicBool>,
    ) -> Result<(), String> {
        let project = self
            .session
            .as_ref()
            .map(|session| std::path::PathBuf::from(session.path()))
            .unwrap_or_default();
        let following = hands::Following::of(
            &self.document,
            &project,
            clip,
            target,
            Some(at),
            fixes,
            TrackSpace::Frame,
        )
        .map_err(|error| error.to_string())?;
        let dirs = self.host.dirs.clone();
        let epoch = crate::host::project_epoch();
        spawn_long_in_project(
            move || {
                let mut last = -1.0_f32;
                following
                    .run(&dirs, &cancel, &mut |done| {
                        if done - last >= 0.01 {
                            last = done;
                            on_ui_in_project(epoch, move |studio, _, _| {
                                studio.handle(Msg::Flow(FlowMsg::Following(done)));
                            });
                        }
                    })
                    .map_err(|error| error.to_string())
            },
            |studio, _, _, went| studio.handle(Msg::Flow(FlowMsg::Followed(went))),
        );
        Ok(())
    }

    /// Goes to a moment, and chooses the clip it is about when it is one.
    pub(crate) fn flow_show(&mut self, time: f64, clips: &[String]) {
        // A hair in, so the clip that starts there is the one shown.
        self.seek((time + 0.001) as f32);
        if let [clip] = clips
            && self.clip(clip).is_some()
        {
            self.selection = vec![clip.clone()];
        }
    }
}

#[cfg(test)]
mod tests {
    use concat_doc::model::MediaKind;

    use super::*;
    use crate::doc_view::bench::Bench;

    #[test]
    fn a_mixtape_looks_for_heads_only_where_it_needs_them() {
        let mut bench = Bench::new();
        let lane = bench.main_lane();
        let clips: Vec<String> = ["a.mov", "b.mov", "c.mov", "d.mov"]
            .iter()
            .enumerate()
            .map(|(at, name)| {
                let media = bench.add_media(name, MediaKind::Video, 2.0);
                bench.add_clip(media, lane, at as f64 * 2.0).to_string()
            })
            .collect();
        let song = bench.add_media("song.wav", MediaKind::Audio, 20.0);
        let under = bench.lane(0);
        bench.add_clip(song, under, 0.0);
        assert_eq!(mixtape_heads(&bench.document, true, true), clips);
        assert_eq!(mixtape_heads(&bench.document, false, true), clips[..3]);
        assert!(mixtape_heads(&bench.document, false, false).is_empty());
        let still = bench.add_media("face.png", MediaKind::Image, 0.0);
        let still = bench.add_clip(still, lane, 8.0).to_string();
        assert_eq!(mixtape_heads(&bench.document, false, true), [still]);
    }
}
