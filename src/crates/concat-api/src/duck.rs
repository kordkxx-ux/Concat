// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `duck.find` and `duck.lay`: music turned down while somebody speaks over
//! it. Where they speak is heard once a file by `concat_footage::sound`;
//! what is laid is ordinary volume keys, so a hand can move them after.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use concat_doc::commands::{Command, KeyProperty};
use concat_doc::model::{self as dm, ItemId, Model};
use concat_doc::{Document, Tick, TickDur};
use concat_footage::sound::Sound;
use concat_host::AppDirs;

use crate::message::{Event, Started};
use crate::{Api, ApiError, ClipKind, EditorView, facts, halt_error};

/// What is left of the music under speech when nothing is said: 12 dB down,
/// heard and never in the way.
const LEVEL: f64 = 0.25;
/// How long it takes down and back when nothing is said, in seconds.
const FADE: f64 = 0.3;
/// Silence between two words of speech shorter than this, once both fades
/// are taken out of it, keeps the music down: coming back up for a breath
/// is what makes ducking sound like a pump.
const BREATH: f64 = 0.4;
/// How finely a clip is walked to find where it speaks, in seconds.
const STEP: f64 = 0.02;

/// A clip that may speak, and what is heard of it.
struct Speaker {
    item: ItemId,
    file: String,
    stream: Option<u32>,
}

impl Api {
    /// [`crate::Request::DuckFind`].
    pub(crate) fn find_speech(
        &mut self,
        path: &str,
        clip_ids: &[String],
        voice_ids: &[String],
    ) -> Result<Started, ApiError> {
        let (document, project) = {
            let session = self.session(path)?;
            (session.document(), session.path().to_owned())
        };
        let music = music(&document, clip_ids)?;
        let speakers = speakers(&document, &music, voice_ids)?;
        let files = files_of(&speakers);
        let started = Started {
            job: self.jobs.mint(),
            path: project.clone(),
            output: String::new(),
        };
        let job = started.job.clone();
        let dirs = self.dirs.clone();
        let events = Arc::clone(&self.events);
        let cancel = Arc::new(AtomicBool::new(false));
        let watched = Arc::clone(&cancel);
        self.stoppable(started, "listening for speech", cancel, move || {
            let mut last = -1.0_f32;
            let heard = listen(&dirs, &files, &watched, &mut |fraction| {
                if fraction - last >= 0.01 {
                    last = fraction;
                    events(Event::DuckProgress {
                        job: job.clone(),
                        path: project.clone(),
                        fraction,
                    });
                }
            });
            if let Err(halt) = heard {
                return Event::DuckFailed {
                    job,
                    path: project,
                    error: halt_error(halt, "The listening was cancelled"),
                };
            }
            let speech = spoken(&document, &speakers, &mut |file, stream| {
                Sound::known(&dirs, Path::new(file), stream)
            });
            Event::DuckDone {
                job,
                path: project,
                speech: over(&document, &music, &speech.unwrap_or_default()),
            }
        })
    }

    /// [`crate::Request::DuckLay`].
    pub(crate) fn duck(
        &mut self,
        path: &str,
        clip_ids: &[String],
        voice_ids: &[String],
        level: Option<f64>,
        fade: Option<f64>,
    ) -> Result<EditorView, ApiError> {
        let document = self.session(path)?.document();
        let command = lay(&self.dirs, &document, clip_ids, voice_ids, level, fade)?;
        self.apply_doc(path, command)
    }
}

/// The files to listen to before music can be turned down under speech.
/// See [`crate::Request::DuckFind`].
pub struct Hearkening {
    files: Vec<(String, Option<u32>)>,
}

impl Hearkening {
    /// Those heard while the music, `clip_ids`, plays.
    pub fn of(document: &Document<Model>, clip_ids: &[String]) -> Result<Hearkening, ApiError> {
        let music = music(document, clip_ids)?;
        let speakers = speakers(document, &music, &[])?;
        Ok(Hearkening {
            files: files_of(&speakers),
        })
    }

    /// Listens to each, unless somebody has: what is heard is kept with the
    /// file.
    pub fn run(
        &self,
        dirs: &AppDirs,
        cancel: &AtomicBool,
        said: &mut dyn FnMut(f32),
    ) -> Result<(), concat_core::Halt> {
        listen(dirs, &self.files, cancel, said)
    }
}

/// Each file the speakers are heard in, once.
fn files_of(speakers: &[Speaker]) -> Vec<(String, Option<u32>)> {
    let mut files: Vec<(String, Option<u32>)> = Vec::new();
    for speaker in speakers {
        let file = (speaker.file.clone(), speaker.stream);
        if !files.contains(&file) {
            files.push(file);
        }
    }
    files
}

fn listen(
    dirs: &AppDirs,
    files: &[(String, Option<u32>)],
    cancel: &AtomicBool,
    said: &mut dyn FnMut(f32),
) -> Result<(), concat_core::Halt> {
    let count = files.len().max(1) as f32;
    for (index, (file, stream)) in files.iter().enumerate() {
        Sound::of(dirs, Path::new(file), *stream, cancel, &mut |part| {
            said((index as f32 + part) / count);
        })?;
    }
    Ok(())
}

/// The command of [`crate::Request::DuckLay`].
pub(crate) fn lay(
    dirs: &AppDirs,
    document: &Document<Model>,
    clip_ids: &[String],
    voice_ids: &[String],
    level: Option<f64>,
    fade: Option<f64>,
) -> Result<Command, ApiError> {
    let level = level.unwrap_or(LEVEL);
    let fade = fade.unwrap_or(FADE);
    if !(0.0..=1.0).contains(&level) {
        return Err(ApiError::invalid("level is from 0 to 1"));
    }
    if !(0.02..=3.0).contains(&fade) {
        return Err(ApiError::invalid("fade is from 0.02 to 3 seconds"));
    }
    let music = music(document, clip_ids)?;
    let speakers = speakers(document, &music, voice_ids)?;
    let speech = spoken(document, &speakers, &mut |file, stream| {
        Sound::known(dirs, Path::new(file), stream)
    })
    .ok_or_else(|| ApiError::invalid("nobody has listened for speech yet: duck.find does"))?;
    ducked(document, &music, &speech, level, fade)
        .ok_or_else(|| ApiError::invalid("nobody speaks over this music"))
}

/// The clips of `clip_ids`, each one that has sound to turn down.
fn music(document: &Model, clip_ids: &[String]) -> Result<Vec<ItemId>, ApiError> {
    if clip_ids.is_empty() {
        return Err(ApiError::invalid("name the music to turn down"));
    }
    clip_ids
        .iter()
        .map(|clip_id| Ok(speaker(document, clip_id)?.item))
        .collect()
}

/// One clip by its id, when it is a clip with sound.
fn speaker(document: &Model, clip_id: &str) -> Result<Speaker, ApiError> {
    let clip = facts(document, clip_id)?;
    clip.media
        .filter(|media| media.has_sound)
        .filter(|_| matches!(clip.kind, Some(ClipKind::Video | ClipKind::Audio)))
        .map(|media| Speaker {
            item: clip.id,
            file: media.path,
            stream: clip.stream,
        })
        .ok_or_else(|| ApiError::invalid(format!("clip {clip_id} has no sound")))
}

/// The clips to listen to: those named, or else every other clip of the
/// music's timeline that is heard while the music plays.
fn speakers(
    document: &Model,
    music: &[ItemId],
    voice_ids: &[String],
) -> Result<Vec<Speaker>, ApiError> {
    if !voice_ids.is_empty() {
        return voice_ids
            .iter()
            .map(|clip_id| speaker(document, clip_id))
            .collect();
    }
    let sequence_of = |item: &dm::Item| document.lanes.get(item.lane).map(|lane| lane.sequence);
    let songs: Vec<&dm::Item> = music
        .iter()
        .filter_map(|id| document.items.get(*id).map(AsRef::as_ref))
        .collect();
    Ok(document
        .items
        .iter()
        .filter(|(id, item)| {
            !music.contains(id)
                && !item.sound.muted
                && document
                    .lanes
                    .get(item.lane)
                    .is_some_and(|lane| !lane.muted)
                && songs.iter().any(|song| {
                    sequence_of(song) == sequence_of(item)
                        && item.start < song.start + song.len
                        && song.start < item.start + item.len
                })
        })
        .filter_map(|(id, _)| speaker(document, &id.to_string()).ok())
        .collect())
}

/// Where the speakers speak, in the timeline's seconds, in order and apart.
/// `None` when a file has not been listened to.
fn spoken(
    document: &Model,
    speakers: &[Speaker],
    known: &mut dyn FnMut(&str, Option<u32>) -> Option<Sound>,
) -> Option<Vec<(f64, f64)>> {
    let mut all = Vec::new();
    for speaker in speakers {
        let sound = known(&speaker.file, speaker.stream)?;
        if let Some(item) = document.items.get(speaker.item) {
            all.extend(shown(item, &sound.speech));
        }
    }
    Some(joined(all, 0.0))
}

/// The stretches of a file's `speech` as a clip of it plays them, in the
/// timeline's seconds. The clip is walked rather than its time turned
/// round, so one on a speed curve, or backwards, is heard where it plays.
fn shown(item: &dm::Item, speech: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let dm::Content::Media(cut) = &item.content else {
        return Vec::new();
    };
    let start = item.start.display_seconds();
    let length = item.len.dur().display_seconds();
    let steps = (length / STEP).ceil() as usize;
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut from: Option<f64> = None;
    for step in 0..steps {
        let at = step as f64 * STEP;
        let speaks = TickDur::from_display_seconds(at)
            .and_then(|at| cut.time.source_of(item.offset + at))
            .map(Tick::display_seconds)
            .is_some_and(|source| {
                let next = speech.partition_point(|(_, to)| *to <= source);
                speech.get(next).is_some_and(|(from, _)| *from <= source)
            });
        match (speaks, from) {
            (true, None) => from = Some(at),
            (false, Some(begun)) => {
                out.push((start + begun, start + at));
                from = None;
            }
            _ => {}
        }
    }
    if let Some(begun) = from {
        out.push((start + begun, start + length));
    }
    out
}

/// Stretches in order, those no further apart than `gap` made one.
fn joined(mut spans: Vec<(f64, f64)>, gap: f64) -> Vec<(f64, f64)> {
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (from, to) in spans {
        match out.last_mut() {
            Some(last) if from - last.1 <= gap => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

/// Where an item is, in the timeline's seconds.
fn span(item: &dm::Item) -> (f64, f64) {
    let start = item.start.display_seconds();
    (start, start + item.len.dur().display_seconds())
}

/// The parts of `speech` while any of the music plays.
fn over(document: &Model, music: &[ItemId], speech: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let songs = joined(
        music
            .iter()
            .filter_map(|id| document.items.get(*id))
            .map(|item| span(item))
            .collect(),
        0.0,
    );
    speech
        .iter()
        .flat_map(|(from, to)| {
            songs
                .iter()
                .map(move |song| (from.max(song.0), to.min(song.1)))
        })
        .filter(|(from, to)| to > from)
        .collect()
}

/// The music turned down under `speech`, as one command; `None` when none
/// of it is spoken over. A clip nobody speaks over keeps its volume as it
/// is.
fn ducked(
    document: &Model,
    music: &[ItemId],
    speech: &[(f64, f64)],
    level: f64,
    fade: f64,
) -> Option<Command> {
    let speech = joined(speech.to_vec(), 2.0 * fade + BREATH);
    let mut commands = Vec::new();
    for id in music {
        let Some(item) = document.items.get(*id) else {
            continue;
        };
        let (start, end) = span(item);
        let keys = curve(&speech, (start, end), fade);
        if keys.is_empty() {
            continue;
        }
        let full = item.sound.volume.value;
        commands.push(Command::ClearClipKeys {
            item: *id,
            property: KeyProperty::Volume,
        });
        for (at, down) in keys {
            let Some(into) = TickDur::from_display_seconds(at - start) else {
                continue;
            };
            commands.push(Command::SetClipKey {
                item: *id,
                property: KeyProperty::Volume,
                at: item.offset + into,
                value: if down { full * level } else { full },
                ease: dm::Ease::Bezier {
                    x1: 0.42,
                    y1: 0.0,
                    x2: 0.58,
                    y2: 1.0,
                },
            });
        }
    }
    (!commands.is_empty()).then_some(Command::Batch { commands })
}

/// The keys that turn one clip down under `speech`: where, in the
/// timeline's seconds, and whether it is down there. Down by the first
/// word, and up again from the last. None when nobody speaks over it.
fn curve(speech: &[(f64, f64)], (start, end): (f64, f64), fade: f64) -> Vec<(f64, bool)> {
    let mut keys = Vec::new();
    for (from, to) in speech {
        if *to <= start || *from >= end {
            continue;
        }
        // Speech from the clip's first moment finds it down already.
        if *from > start {
            keys.push(((from - fade).max(start), false));
        }
        keys.push((from.max(start), true));
        if *to < end {
            keys.push((*to, true));
            keys.push(((to + fade).min(end), false));
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_breath_keeps_the_music_down_and_a_pause_lets_it_up() {
        let spans = vec![(4.0, 5.0), (1.0, 2.0), (2.5, 3.0), (2.8, 3.2)];
        assert_eq!(joined(spans.clone(), 0.5), [(1.0, 3.2), (4.0, 5.0)]);
        assert_eq!(joined(spans, 1.0), [(1.0, 5.0)]);
    }

    /// Down by the first word and up from the last; at the clip's own ends
    /// there is nothing to come down from or go back up to.
    #[test]
    fn the_curve_keeps_inside_its_clip() {
        let clip = (10.0, 20.0);
        assert_eq!(
            curve(&[(12.0, 14.0)], clip, 0.5),
            [(11.5, false), (12.0, true), (14.0, true), (14.5, false)]
        );
        assert_eq!(curve(&[(8.0, 25.0)], clip, 0.5), [(10.0, true)]);
        assert_eq!(
            curve(&[(10.2, 19.9)], clip, 0.5),
            [(10.0, false), (10.2, true), (19.9, true), (20.0, false)]
        );
        assert!(curve(&[(1.0, 10.0), (20.0, 21.0)], clip, 0.5).is_empty());
    }
}
