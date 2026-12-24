// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `voice.prepare`: the voices the timeline's clips ask to have set apart,
//! split while there is still something to listen to, not only as an
//! export begins. The splitting is `concat_speech::split`, the window's.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use concat_core::Halt;
use concat_doc::model::{self as dm, Model};
use concat_speech::split::{Split, Splitters};

use crate::message::{Event, Started};
use crate::{Api, ApiError, ErrorCode, halt_error};

impl Api {
    /// [`crate::Request::VoicePrepare`].
    pub(crate) fn prepare_voices(&mut self, path: &str) -> Result<Started, ApiError> {
        if self.splitters.is_busy() {
            return Err(ApiError::new(
                ErrorCode::Busy,
                "a voice is already being set apart",
            ));
        }
        let (voices, project) = {
            let session = self.session(path)?;
            let project = session.path().to_owned();
            (
                outstanding(&session.document(), Path::new(&project)),
                project,
            )
        };
        let started = Started {
            job: self.jobs.mint(),
            path: project.clone(),
            output: String::new(),
        };
        let job = started.job.clone();
        let events = Arc::clone(&self.events);
        let splitters = Arc::clone(&self.splitters);
        let data = self.dirs.data.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let watched = Arc::clone(&cancel);
        self.stoppable(started, "voice separation", cancel, move || {
            let done = set_apart(
                &splitters,
                &voices,
                &data,
                &watched,
                &mut |file, fetching, fraction| {
                    events(Event::VoiceProgress {
                        job: job.clone(),
                        path: project.clone(),
                        file,
                        fetching,
                        fraction,
                    });
                },
            );
            match done {
                Ok(()) => Event::VoiceDone { job, path: project },
                Err(halt) => Event::VoiceFailed {
                    job,
                    path: project,
                    error: halt_error(halt, "Setting the voice apart was cancelled"),
                },
            }
        })
    }
}

/// What the timeline showing asks to have split and is not yet, each file
/// once however many clips are cut from it.
pub(crate) fn outstanding(document: &Model, project: &Path) -> Vec<Split> {
    let mut wanted: Vec<Split> = Vec::new();
    let Some(sequence) = document.view.showing else {
        return wanted;
    };
    for (lane, _) in document.lanes.index().of(sequence) {
        for (id, _, _) in document.items.index().on_lane(lane) {
            let Some(item) = document.items.get(id) else {
                continue;
            };
            let (dm::Content::Media(cut), Some(voice)) = (&item.content, &item.sound.voice) else {
                continue;
            };
            let vocals = match voice.kind {
                dm::VoiceKind::Vocals => true,
                dm::VoiceKind::Speech => false,
                dm::VoiceKind::Unknown(_) => continue,
            };
            let Some(media) = document.media.get(cut.media).filter(|m| m.has_sound) else {
                continue;
            };
            let split = Split {
                dir: concat_export::voice_stems_dir(project, &media.path, cut.stream, &voice.kind),
                source: PathBuf::from(&media.path),
                stream: cut.stream.map(|index| index as usize),
                vocals,
            };
            if !split.is_ready() && !wanted.contains(&split) {
                wanted.push(split);
            }
        }
    }
    wanted
}

/// Splits `voices` one after the other, each spread over the cores by
/// itself. `progress` hears the file, whether the networks are still
/// downloading, and how far that or all of the files are, at every
/// hundredth.
pub(crate) fn set_apart(
    splitters: &Splitters,
    voices: &[Split],
    data: &Path,
    cancel: &AtomicBool,
    progress: &mut (dyn FnMut(String, bool, f32) + Send),
) -> Result<(), Halt> {
    let count = voices.len().max(1) as f32;
    for (index, split) in voices.iter().enumerate() {
        let file = split.source.to_string_lossy();
        let mut last = (false, -1.0_f32);
        splitters.split(split, data, cancel, &mut |fetching, fraction| {
            let fraction = if fetching {
                fraction
            } else {
                (index as f32 + fraction) / count
            };
            if fetching != last.0 || (fraction - last.1).abs() >= 0.01 {
                last = (fetching, fraction);
                progress(file.to_string(), fetching, fraction);
            }
        })?;
    }
    Ok(())
}
