// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! What the OverFlow page's Hits, To the drums and Under speech do to the
//! timeline, and the kicks and snares drawn on a song's clip. The listening
//! and the keys are the engine's; what was heard is kept with the file.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use concat_api::hands::{self, Band, Hits};
use concat_api::message::SoundPart;
use concat_core::Halt;
use concat_doc::model::Content;
use serde_json::Value;

use super::*;
use crate::host::{on_ui_in_project, spawn_long_in_project};
use crate::panes::{Msg, flow::FlowMsg};

/// Motion blur is drawn last, over what the others did.
pub(crate) const LAST: &str = "overflow.live-blur";
/// Two marks on a clip closer than this are drawn as the harder one.
const APART: f64 = 5.0;

/// The file and the stream a clip is heard from.
fn heard_as(clip: &Item) -> Option<String> {
    match &clip.content {
        Content::Media(cut) => Some(format!("{}|{:?}", cut.media, cut.stream)),
        _ => None,
    }
}

/// Of hits closer together than `gap` seconds, the harder.
fn roomy(hits: &[(f64, f64)], gap: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for hit in hits {
        match out.last_mut() {
            Some(last) if hit.0 - last.0 < gap => {
                if hit.1 > last.1 {
                    *last = *hit;
                }
            }
            _ => out.push(*hit),
        }
    }
    out
}

/// Hits as ticks hanging from the top of a 1x1 box, as long as each is hard.
fn ticks(hits: &[(f64, f64)], (start, long): (f64, f64)) -> SharedString {
    hits.iter()
        .map(|(at, force)| {
            let x = ((at - start) / long.max(1e-6)).clamp(0.0, 1.0);
            format!("M {x:.5} 0 L {x:.5} {:.2} ", 0.35 + 0.65 * force)
        })
        .collect::<String>()
        .into()
}

impl Studio {
    // ── the drums ──

    /// What was heard in the song, if anybody listened since the project was
    /// opened or kept it from before.
    pub(crate) fn drums_of(&self, song: &str) -> Option<Rc<Hits>> {
        let key = heard_as(self.clip(song)?)?;
        self.drums.borrow().get(&key).cloned().flatten()
    }

    /// Another project is opened: nothing in it is known by the old names.
    pub(super) fn forget_heard(&mut self) {
        self.drums.borrow_mut().clear();
        self.outside.clear();
    }

    /// Reads what was heard in the song on another day.
    pub(crate) fn drums_recall(&self, song: &str) {
        let Some(key) = self.clip(song).and_then(heard_as) else {
            return;
        };
        if self.drums.borrow().contains_key(&key) {
            return;
        }
        let known = hands::Drums::of(&self.document, song)
            .ok()
            .and_then(|drums| drums.known(&self.host.dirs))
            .map(Rc::new);
        self.drums.borrow_mut().insert(key, known);
    }

    /// Listens to the song on a worker; the page is told as it goes and
    /// when it is over.
    pub(crate) fn drums_listen(
        &mut self,
        song: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<(), String> {
        let drums = hands::Drums::of(&self.document, song).map_err(|error| error.to_string())?;
        let key = self.clip(song).and_then(heard_as).unwrap_or_default();
        let dirs = self.host.dirs.clone();
        let epoch = crate::host::project_epoch();
        spawn_long_in_project(
            move || {
                drums.run(&dirs, &cancel, &mut along(epoch, FlowMsg::Drumming))?;
                drums
                    .known(&dirs)
                    .ok_or_else(|| Halt::Failed(t("phoneJobs.didNotWork")))
            },
            move |studio, _, _, went| {
                let went = went.map(|hits| {
                    studio.drums.borrow_mut().insert(key, Some(Rc::new(hits)));
                });
                studio.handle(Msg::Flow(FlowMsg::Drummed(went)));
            },
        );
        Ok(())
    }

    /// Every clip that plays what the song plays.
    fn drums_pieces(&self, song: &str) -> Vec<&Item> {
        let Some(key) = self.clip(song).and_then(heard_as) else {
            return Vec::new();
        };
        doc_view::items(self.doc())
            .into_iter()
            .map(|(_, item)| item)
            .filter(|item| heard_as(item).as_ref() == Some(&key))
            .collect()
    }

    /// The hits of a drum heard over `clip`, in the timeline's seconds and
    /// in order, each with its force.
    pub(crate) fn drums_over(&self, clip: &str, song: &str, part: SoundPart) -> Vec<(f64, f64)> {
        let (Some(hits), Some((start, end))) = (self.drums_of(song), self.flow_span(clip)) else {
            return Vec::new();
        };
        let drum = match part {
            SoundPart::Kick => &hits.kicks,
            SoundPart::Snare => &hits.snares,
            _ => return Vec::new(),
        };
        let times: Vec<f64> = drum.iter().map(|hit| hit.time).collect();
        let mut out: Vec<(f64, f64)> = self
            .drums_pieces(song)
            .into_iter()
            .flat_map(|piece| {
                hands::heard_at(piece, &times)
                    .into_iter()
                    .zip(drum)
                    .filter_map(|(at, hit)| Some((at?, f64::from(hit.force))))
            })
            .filter(|(at, _)| *at >= start && *at < end)
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// How loud a band is over `clip`, at `count` places along it, 0 to 1.
    pub(crate) fn drums_levels(
        &self,
        clip: &str,
        song: &str,
        part: SoundPart,
        count: usize,
    ) -> Vec<f64> {
        let band = match part {
            SoundPart::Low => Band::Low,
            SoundPart::Mid => Band::Mid,
            SoundPart::High => Band::High,
            SoundPart::Kick | SoundPart::Snare => return Vec::new(),
        };
        let (Some(hits), Some((start, end))) = (self.drums_of(song), self.flow_span(clip)) else {
            return Vec::new();
        };
        let pieces = self.drums_pieces(song);
        (0..count)
            .map(|at| start + (end - start) * (at as f64 + 0.5) / count as f64)
            .map(|at| {
                pieces
                    .iter()
                    .filter(|piece| at >= doc_view::start_s(piece) && at < doc_view::end_s(piece))
                    .map(|piece| hits.level(band, doc_view::source_second(piece, at)))
                    .fold(0.0, f64::max)
            })
            .collect()
    }

    /// The kicks and the snares drawn on a clip that plays them.
    pub(super) fn drum_marks(&self, clip: &Item) -> (SharedString, SharedString) {
        if !self.flow.react.marks() || !self.kind(clip).is_audible() {
            return Default::default();
        }
        let Some(hits) = heard_as(clip)
            .and_then(|key| self.drums.borrow().get(&key).cloned())
            .flatten()
        else {
            return Default::default();
        };
        let span = (doc_view::start_s(clip), doc_view::len_s(clip));
        let gap = APART * f64::from(self.lanes.seconds_per_pixel);
        let path = |drum: &[hands::Hit]| {
            let times: Vec<f64> = drum.iter().map(|hit| hit.time).collect();
            let placed: Vec<(f64, f64)> = hands::heard_at(clip, &times)
                .into_iter()
                .zip(drum)
                .filter_map(|(at, hit)| Some((at?, f64::from(hit.force))))
                .collect();
            ticks(&roomy(&placed, gap), span)
        };
        (path(&hits.kicks), path(&hits.snares))
    }

    /// What can be listened to under `clip`: songs before videos, the
    /// longest first, and one clip for each file.
    pub(crate) fn drums_songs(&self, clip: &str) -> Vec<(String, String)> {
        let Some((start, end)) = self.flow_span(clip) else {
            return Vec::new();
        };
        let mut known: Vec<Option<String>> = Vec::new();
        self.flow_songs()
            .into_iter()
            .filter(|(id, _)| {
                self.flow_span(id)
                    .is_some_and(|(from, to)| from < end && to > start)
            })
            .filter(|(id, _)| {
                let key = self.clip(id).and_then(heard_as);
                let new = !known.contains(&key);
                known.push(key);
                new
            })
            .collect()
    }

    /// The clips an effect that follows the drums goes on: the pictures
    /// chosen or under the playhead, or a layer that is chosen.
    pub(crate) fn drums_clips(&self, everywhere: bool) -> Vec<String> {
        let taken = |id: &String| {
            self.clip(id).is_some_and(|clip| {
                (self.kind(clip).is_visual() || self.kind(clip) == Kind::Layer)
                    && !self.lane_locked(clip.lane)
            })
        };
        let chosen: Vec<String> = self
            .selection
            .iter()
            .filter(|id| taken(id))
            .cloned()
            .collect();
        if everywhere || chosen.is_empty() {
            self.flow_pictures(everywhere)
        } else {
            chosen
        }
    }

    /// Does what `ask` says for the clips as one step, leaving out those
    /// nothing is heard over; why not, when that is all of them.
    pub(crate) fn drums_tie(
        &mut self,
        clips: &[String],
        ask: &dyn Fn(&[String]) -> Vec<Value>,
    ) -> Result<(), String> {
        self.flush_commit();
        let project = self
            .session
            .as_ref()
            .map(|session| std::path::PathBuf::from(session.path()))
            .unwrap_or_default();
        // On the side first: an effect is not to be put where nothing would
        // move it.
        let actions = ask(clips);
        let (_, went) = hands::run(&self.host.dirs, &project, &self.document, &actions)
            .map_err(|error| error.to_string())?;
        let failed: Vec<&str> = went
            .iter()
            .zip(&actions)
            .filter(|(went, _)| !went.ok)
            .filter_map(|(_, action)| action["clip"].as_str())
            .collect();
        let moved: Vec<String> = clips
            .iter()
            .filter(|clip| !failed.contains(&clip.as_str()))
            .cloned()
            .collect();
        if moved.is_empty() {
            let why = went.into_iter().find_map(|one| one.error);
            return Err(why.unwrap_or_else(|| t("phoneJobs.didNotWork")));
        }
        self.flow_bridge(&ask(&moved), None).map(|_| ())
    }

    // ── hits ──

    /// The chain on the clip, off ones too.
    pub(crate) fn hit_on(&self, clip: &str, package: &str) -> Option<Effect> {
        doc_view::chain_owned(&self.clip(clip)?.effects)
            .into_iter()
            .find(|effect| effect.package == package)
    }

    /// Puts a hit on the clips at these settings in the place of the one
    /// there, or takes it off where the first has just that.
    pub(crate) fn hit_toggle(
        &mut self,
        package: &str,
        amount: f64,
        with: &[(&str, f64)],
        everywhere: bool,
    ) {
        let clips = self.flow_pictures(everywhere);
        let Some(first) = clips.first() else {
            self.notify(&t("studio.selectClipTimelineFirst"), true);
            return;
        };
        let off = amount == 0.0
            || self
                .hit_on(first, package)
                .is_some_and(|held| doc_view::param(&held, "amount") == Some(amount));
        let commands: Vec<Command> = clips
            .iter()
            .filter_map(|id| {
                let held = doc_view::chain_owned(&self.clip(id)?.effects);
                let mut chain: Vec<Effect> = held
                    .iter()
                    .filter(|effect| effect.package != package)
                    .cloned()
                    .collect();
                if !off {
                    let mut effect = doc_view::new_effect(package);
                    doc_view::set_param(&mut effect, "amount", amount);
                    for (knob, value) in with {
                        doc_view::set_param(&mut effect, knob, *value);
                    }
                    let at = chain
                        .iter()
                        .position(|effect| effect.package == LAST)
                        .unwrap_or(chain.len());
                    chain.insert(at, effect);
                }
                (chain != held).then_some(Command::UpdateClip {
                    item: doc_view::parse(id)?,
                    patch: ItemPatch {
                        effects: Some(chain),
                        ..ItemPatch::default()
                    },
                })
            })
            .collect();
        if !commands.is_empty() {
            self.apply(Command::Batch { commands });
            self.request_preview();
        }
    }

    // ── music under speech ──

    /// Every clip of the song, an edit having perhaps cut it up.
    pub(crate) fn duck_music(&self, song: &str) -> Vec<String> {
        let key = self.clip(song).and_then(heard_as);
        doc_view::items(self.doc())
            .into_iter()
            .filter(|(_, item)| key.is_some() && heard_as(item) == key)
            .filter(|(_, item)| !self.lane_locked(item.lane))
            .map(|(id, _)| id.to_string())
            .collect()
    }

    /// The songs under everything, one clip for each file.
    pub(crate) fn duck_songs(&self) -> Vec<(String, String)> {
        let mut known: Vec<Option<String>> = Vec::new();
        self.flow_music()
            .into_iter()
            .filter(|(id, _)| {
                let key = self.clip(id).and_then(heard_as);
                let new = !known.contains(&key);
                known.push(key);
                new
            })
            .collect()
    }

    pub(crate) fn duck_listen(
        &mut self,
        music: &[String],
        cancel: Arc<AtomicBool>,
    ) -> Result<(), String> {
        let hearkening =
            hands::Hearkening::of(&self.document, music).map_err(|error| error.to_string())?;
        let dirs = self.host.dirs.clone();
        let epoch = crate::host::project_epoch();
        spawn_long_in_project(
            move || hearkening.run(&dirs, &cancel, &mut along(epoch, FlowMsg::Speaking)),
            |studio, _, _, went| studio.handle(Msg::Flow(FlowMsg::Spoken(went))),
        );
        Ok(())
    }

    /// Turns the music down where somebody speaks; how many times it goes
    /// down, none when nobody does.
    pub(crate) fn duck_lay(&mut self, music: &[String], level: f64, fade: f64) -> usize {
        self.flush_commit();
        let Ok(command) = hands::duck(&self.host.dirs, &self.document, music, level, fade) else {
            return 0;
        };
        self.apply(command);
        let times = music
            .iter()
            .filter_map(|id| self.clip(id))
            .map(|clip| {
                let volume = &clip.sound.volume;
                let low = |value: f64| value < volume.value * (level + 1.0) / 2.0;
                let keys = &volume.keys;
                let begins = keys.first().is_some_and(|key| low(key.value));
                usize::from(begins)
                    + keys
                        .windows(2)
                        .filter(|pair| !low(pair[0].value) && low(pair[1].value))
                        .count()
            })
            .sum();
        self.request_preview();
        times
    }

    /// The music's volume keys taken off.
    pub(crate) fn duck_clear(&mut self, music: &[String]) {
        let commands: Vec<Command> = music
            .iter()
            .filter(|id| self.duck_keyed(std::slice::from_ref(id)))
            .filter_map(|id| {
                Some(Command::ClearClipKeys {
                    item: doc_view::parse(id)?,
                    property: KeyProperty::Volume,
                })
            })
            .collect();
        if !commands.is_empty() {
            self.apply(Command::Batch { commands });
        }
    }

    pub(crate) fn duck_keyed(&self, music: &[String]) -> bool {
        music.iter().any(|id| {
            self.clip(id)
                .is_some_and(|clip| clip.sound.volume.is_keyed())
        })
    }

    // ── shots ──

    /// Cuts the video up where its footage changes shot by itself: looked
    /// for on a worker, one step.
    pub(crate) fn split_shots(&mut self, id: &str) {
        let shots = match hands::Shots::of(&self.document, id) {
            Ok(shots) => shots,
            Err(error) => {
                self.notify(&error.to_string(), true);
                return;
            }
        };
        self.notify(&t("phoneScenes.looking"), false);
        let dirs = self.host.dirs.clone();
        let id = id.to_owned();
        let asked = self.clip(&id).cloned();
        spawn_long_in_project(
            move || shots.run(&dirs, &AtomicBool::new(false), &mut |_| {}),
            move |studio, _, _, went| match went {
                Ok(cuts) => {
                    // Moved or trimmed since, the places are not its own.
                    let clip = studio.clip(&id);
                    let same = clip.zip(asked.as_ref()).is_some_and(|(now, then)| {
                        (now.start, now.len, now.offset, &now.content)
                            == (then.start, then.len, then.offset, &then.content)
                    });
                    if !same {
                        studio.notify(&t("studio.clipChangedWhileBeing"), true);
                        return;
                    }
                    let Some(item) = doc_view::parse::<ItemId>(&id).filter(|_| !cuts.is_empty())
                    else {
                        studio.notify(&t("phoneScenes.none"), false);
                        return;
                    };
                    // From the last to the first: what is left of a cut
                    // keeps the clip's id.
                    let commands = cuts
                        .iter()
                        .rev()
                        .map(|at| Command::SplitClips {
                            items: vec![item],
                            at: doc_view::tick(*at),
                        })
                        .collect();
                    studio.apply(Command::Batch { commands });
                    studio.notify(&tf("phoneScenes.done", &[&(cuts.len() + 1)]), false);
                }
                Err(Halt::Cancelled) => {}
                Err(Halt::Failed(error)) => studio.notify(&error, true),
            },
        );
    }
}

/// Tells the page how far a worker is, a hundredth at a time.
fn along(epoch: u64, say: fn(f32) -> FlowMsg) -> impl FnMut(f32) {
    let mut last = -1.0_f32;
    move |fraction| {
        if fraction - last >= 0.01 {
            last = fraction;
            on_ui_in_project(epoch, move |studio, _, _| {
                studio.handle(Msg::Flow(say(fraction)));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_two_hits_with_no_room_between_the_harder_is_drawn() {
        let hits = [(0.0, 0.5), (0.05, 0.9), (1.0, 0.4), (1.04, 0.2)];
        assert_eq!(roomy(&hits, 0.1), [(0.05, 0.9), (1.0, 0.4)]);
        assert_eq!(roomy(&hits, 0.0), hits);
    }

    #[test]
    fn a_tick_is_as_long_as_its_hit_is_hard() {
        let path = ticks(&[(3.0, 1.0), (4.0, 0.0)], (2.0, 4.0));
        assert_eq!(
            path.as_str(),
            "M 0.25000 0 L 0.25000 1.00 M 0.50000 0 L 0.50000 0.35 "
        );
    }
}
