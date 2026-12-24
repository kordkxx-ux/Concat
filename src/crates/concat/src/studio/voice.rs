// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! Voice isolation's jobs: each media file a clip asks to have its voice
//! set apart is split once, in the background, into its voice and the
//! rest, and every clip cut from it - a split, a copy - plays from the two.
//! See `concat_speech::split` for the engine and `VoiceMix` for what a
//! clip asks.

use concat_core::Halt;
use concat_speech::split::Split;

use super::*;

/// The sound stream an item plays, by its index in the file; none for the
/// first, and for what is not a cut.
fn stream_of(clip: &Item) -> Option<u32> {
    match &clip.content {
        Content::Media(cut) => cut.stream,
        _ => None,
    }
}

impl Studio {
    /// The parts of `clip`'s sound, as the flattener looks for them.
    fn voice_dir(&self, clip: &Item) -> Option<std::path::PathBuf> {
        let session = self.session.as_ref()?;
        let media = doc_view::media_of(self.doc(), clip)?;
        let kind = clip.sound.voice.as_ref()?.kind.clone();
        if matches!(kind, model::VoiceKind::Unknown(_)) {
            return None;
        }
        Some(concat_export::voice_stems_dir(
            std::path::Path::new(session.path()),
            &media.path,
            stream_of(clip),
            &kind,
        ))
    }

    /// How far splitting `clip`'s sound has got, 0 to 1, or -1 when nothing
    /// is splitting it: done, failed, or never asked; and whether that is
    /// the model still downloading.
    pub(super) fn voice_progress(&self, clip: &Item) -> (f32, bool) {
        self.voice_dir(clip)
            .and_then(|dir| self.voice_jobs.get(&dir).copied())
            .map_or((-1.0, false), |(fetching, fraction)| (fraction, fetching))
    }

    /// Starts splitting the next file a clip asks to have split, if nothing
    /// is splitting already. One at a time: the engine spreads one file
    /// over the cores itself.
    pub fn ensure_voices(&mut self) {
        if !self.voice_jobs.is_empty() {
            return;
        }
        let mut next = None;
        for (_, clip) in doc_view::items(self.doc()) {
            let Some(voice) = clip.sound.voice.as_ref() else {
                continue;
            };
            let Some(dir) = self.voice_dir(clip) else {
                continue;
            };
            if self.voice_failed.contains(&dir) {
                continue;
            }
            let Some(media) = doc_view::media_of(self.doc(), clip) else {
                continue;
            };
            if !media.has_sound {
                continue;
            }
            let split = Split {
                dir,
                source: std::path::PathBuf::from(&media.path),
                stream: stream_of(clip).map(|index| index as usize),
                vocals: voice.kind == model::VoiceKind::Vocals,
            };
            if split.is_ready() {
                continue;
            }
            next = Some(split);
            break;
        }
        let Some(request) = next else {
            return;
        };
        self.voice_jobs
            .insert(request.dir.clone(), (request.vocals, 0.0));
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.voice_cancel = Some(Arc::clone(&cancel));
        let epoch = crate::host::project_epoch();
        let data = self.host.dirs.data.clone();
        // The job's own line, timed, is the splitter's; this is detail.
        let source = crate::studio::file_name_of(&request.source.to_string_lossy());
        log::debug!("voice: splitting {source}");
        spawn_long_in_project(
            move || {
                let reporting = request.dir.clone();
                let report = move |fetching: bool, fraction: f32| {
                    let dir = reporting.clone();
                    on_ui_in_project(epoch, move |studio, _, _| {
                        if let Some(held) = studio.voice_jobs.get_mut(&dir) {
                            *held = (fetching, fraction);
                        }
                    });
                };
                let mut last = -1.0f32;
                let mut step = move |fetching: bool, fraction: f32| {
                    // Every percent, not every chunk's tick.
                    if (fraction - last).abs() >= 0.01 || fraction == 0.0 {
                        last = fraction;
                        report(fetching, fraction);
                    }
                };
                let result = request.run(&data, &cancel, &mut step);
                (request.dir, result)
            },
            move |studio, _, _, (dir, result)| {
                studio.voice_jobs.remove(&dir);
                studio.voice_cancel = None;
                match result {
                    Ok(()) => {
                        log::debug!("voice: split {source}");
                        // The clips now play from the parts: the mix is
                        // handed over again, and the waveforms redrawn.
                        studio.flat = None;
                        studio.sync_audio();
                        studio.request_media_art();
                        studio.ensure_voices();
                    }
                    Err(Halt::Cancelled) => {}
                    Err(Halt::Failed(error)) => {
                        log::error!(
                            "voice: splitting {source} failed: {error}; its clips keep their whole sound"
                        );
                        studio.voice_failed.insert(dir);
                        studio.notify(&tf("studio.voiceFailed", &[&error]), true);
                        studio.ensure_voices();
                    }
                }
            },
        );
    }

    /// Sets the voice levels of every selected clip that has sound, or
    /// takes isolation off them: one undo step. A file that failed to
    /// split before is tried again, since asking again is asking.
    pub fn set_voice(&mut self, mix: Option<model::VoiceMix>) {
        let ids: Vec<String> = self
            .selection
            .iter()
            .filter(|id| matches!(self.kind_by(id), Kind::Video | Kind::Audio))
            .cloned()
            .collect();
        if ids.is_empty() {
            return;
        }
        for id in &ids {
            if let Some(dir) = self.clip(id).and_then(|clip| self.voice_dir(clip)) {
                self.voice_failed.remove(&dir);
            }
        }
        let commands = ids
            .iter()
            .filter_map(|id| doc_view::parse(id))
            .map(|item| Command::SetClipVoice {
                item,
                voice: mix.clone(),
            })
            .collect();
        self.apply(Command::Batch { commands });
    }

    /// Stops a split in progress, for a project closing.
    pub(super) fn cancel_voices(&mut self) {
        if let Some(cancel) = self.voice_cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.voice_jobs.clear();
        self.voice_failed.clear();
    }
}
