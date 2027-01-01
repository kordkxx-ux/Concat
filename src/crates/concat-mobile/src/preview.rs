// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! The phone app's picture and sound of the project its API has open.
//!
//! [`crate::EditorApi`] edits; a [`Preview`] shows. It reads the session the
//! API holds rather than opening the project again - a second session on
//! the folder would fight the first for its lock and drift from its edits -
//! and the app calls [`Preview::refresh`] after each edit it sends. The
//! drawing is the spike's: a thread of its own owns the GPU device and the
//! Surface, draws the monitor's texture straight to it, and paces playback
//! from the audio device's clock.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use concat_api::Api;
use concat_host::copies::{self, Copies};
use concat_host::playback::Playback;
use concat_host::showing::Showing;

use crate::{Clock, MobileError, Stats, audio_specs, render};

/// How far the light copies of a project's videos are.
#[derive(Clone, Copy, Debug, uniffi::Record)]
pub struct CopiesProgress {
    /// The videos that have one.
    pub ready: u32,
    /// The videos still to get one.
    pub waiting: u32,
    /// How far the one being written is, 0 to 1.
    pub fraction: f32,
}

/// The light copies a project keeps.
#[derive(Clone, Copy, Debug, uniffi::Record)]
pub struct CopiesKept {
    /// How many.
    pub files: u32,
    /// Their bytes on the disk.
    pub bytes: u64,
}

/// The light copies kept by the project whose folder is `path`, open or not.
#[uniffi::export]
pub fn copies_kept(path: String) -> CopiesKept {
    let (files, bytes) = copies::kept(std::path::Path::new(&path));
    CopiesKept {
        files: u32::try_from(files).unwrap_or(u32::MAX),
        bytes,
    }
}

/// Deletes them, and says how many bytes that freed. Nothing of the edit is
/// lost: they are written again when the project is next opened with them on.
#[uniffi::export]
pub fn clear_copies(path: String) -> u64 {
    copies::clear(std::path::Path::new(&path))
}

/// The picture and sound of one open project.
#[derive(uniffi::Object)]
pub struct Preview {
    api: Arc<Mutex<Api>>,
    path: String,
    playback: Arc<Playback>,
    renderer: render::Handle,
    copies: Arc<Copies>,
    /// Whether copies are to be written; off until the app says so.
    copying: AtomicBool,
    /// Where the last clip ends, in seconds, as of the last refresh: read
    /// on every frame of the transport, so never by locking the API.
    duration_bits: AtomicU64,
}

impl Preview {
    /// A preview of `path`, which `api` must have open.
    pub(crate) fn open(api: Arc<Mutex<Api>>, path: String) -> Result<Arc<Preview>, MobileError> {
        let copies = {
            let api = lock(&api);
            let session = api
                .open_session(&path)
                .map_err(|error| MobileError::Failed {
                    reason: error.message,
                })?;
            let folder = std::path::Path::new(session.path());
            Arc::new(Copies::open(folder, &session.document()))
        };
        let clock = Arc::new(Clock {
            position_bits: AtomicU64::new(0f64.to_bits()),
        });
        let playback = Playback::start(clock)?;
        let renderer = render::Handle::start(Arc::clone(&playback), Some(Arc::clone(&copies)));
        let preview = Arc::new(Preview {
            api,
            path,
            playback,
            renderer,
            copies,
            copying: AtomicBool::new(false),
            duration_bits: AtomicU64::new(0f64.to_bits()),
        });
        preview.refresh()?;
        Ok(preview)
    }
}

#[uniffi::export]
impl Preview {
    /// Draws the preview at a share of its size each way - 1 full, 2 half,
    /// 3 a third, 4 a quarter - from the next frame on. Exports are
    /// untouched.
    pub fn set_quality(&self, share: u32) {
        render::set_share(share);
        self.renderer.seek(self.playback.position_now());
    }

    /// What of the edit the preview draws, from the next frame on: "all",
    /// "no-blur" or "no-effects" - lighter to play, and what a held "before
    /// and after" shows as before - or "painting:<track>:<start>", the clip
    /// under a cutout's brushes; see [`Showing`]. Exports and the edit are untouched.
    pub fn set_showing(&self, showing: String) -> Result<(), MobileError> {
        let showing = Showing::named(&showing).ok_or_else(|| MobileError::Failed {
            reason: format!("a preview cannot show \"{showing}\""),
        })?;
        self.renderer.show(showing);
        Ok(())
    }

    /// Whether the videos get light copies, which the preview reads while it
    /// plays and under a finger; at rest it shows the videos themselves, as
    /// an export always does. On, they are written while nothing else needs
    /// the phone. Off, none is written or read, and those there stay.
    pub fn set_copies(&self, on: bool) {
        render::use_copies(on);
        self.copying.store(on, Ordering::Relaxed);
        self.copies.wanted(on);
        if on {
            let api = lock(&self.api);
            if let Ok(session) = api.open_session(&self.path) {
                self.copies.tend(&session.document());
            }
        }
    }

    /// How far the light copies are.
    pub fn copies(&self) -> CopiesProgress {
        let progress = self.copies.progress();
        CopiesProgress {
            ready: u32::try_from(progress.ready).unwrap_or(u32::MAX),
            waiting: u32::try_from(progress.waiting).unwrap_or(u32::MAX),
            fraction: progress.fraction,
        }
    }

    /// Reads the edit again from the API and hands it to playback and the
    /// picture: call it after every edit sent through the API.
    pub fn refresh(&self) -> Result<(), MobileError> {
        let api = lock(&self.api);
        let session = api
            .open_session(&self.path)
            .map_err(|error| MobileError::Failed {
                reason: error.message,
            })?;
        // The titles, captions and shapes too, which the flattening leaves
        // out: painted once at the timeline's size and held in memory.
        let mut clips = session.flattened_clips();
        clips.extend(
            api.title_pictures(&self.path)
                .map_err(|error| MobileError::Failed {
                    reason: error.message,
                })?,
        );
        let clips = Arc::new(clips);
        let specs = audio_specs(&clips);
        self.playback
            .set_clips(std::path::PathBuf::from(session.path()), specs);
        self.renderer.edit(clips, session.frame());
        let document = session.document();
        if self.copying.load(Ordering::Relaxed) {
            self.copies.tend(&document);
        }
        let duration = document.showing_end().display_seconds();
        self.duration_bits
            .store(duration.to_bits(), Ordering::Relaxed);
        drop(api);
        // The frame at the playhead, as the edit now is.
        self.renderer.seek(self.playback.position_now());
        Ok(())
    }

    /// Where the last clip ends, in seconds, as of the last refresh.
    pub fn duration(&self) -> f64 {
        f64::from_bits(self.duration_bits.load(Ordering::Relaxed))
    }

    /// The playhead, in seconds: the audio device's clock while playing.
    pub fn position(&self) -> f64 {
        self.playback.position_now()
    }

    /// Whether playback is running.
    pub fn is_playing(&self) -> bool {
        self.playback.is_playing()
    }

    /// The loudest sample each side has played since this was last asked,
    /// left then right, 1 full scale: what level meters move by.
    pub fn levels(&self) -> Vec<f32> {
        let (left, right) = self.playback.take_levels();
        vec![left, right]
    }

    /// Starts playback from the playhead (from the start, at the end).
    pub fn play(&self) {
        let duration = self.duration();
        let mut at = self.playback.position_now();
        if at >= duration - 0.01 {
            at = 0.0;
        }
        self.playback.play(at);
        self.renderer.playing(true, duration);
    }

    /// Stops playback where it is.
    pub fn pause(&self) {
        self.playback.pause();
        self.renderer.playing(false, self.duration());
        self.renderer.seek(self.playback.position_now());
    }

    /// Moves the playhead and shows the frame there: a scrub.
    pub fn seek(&self, seconds: f64) {
        let seconds = seconds.clamp(0.0, self.duration().max(0.0));
        self.playback.seek(seconds);
        self.renderer.seek(seconds);
    }

    /// Takes the ANativeWindow of the preview's Surface (from
    /// `ConcatNative.windowFromSurface`, whose reference this now owns) and
    /// draws on it: `mode` "vulkan" (falling back to OpenGL ES), "gl" or
    /// "cpu". Returns at once: the render thread takes it after the frame it
    /// is on, and the log says which renderer took it.
    pub fn attach_surface(&self, window: u64, width: u32, height: u32, mode: String) {
        self.renderer.attach_soon(window, width, height, &mode);
        self.renderer.seek(self.playback.position_now());
    }

    /// Lets the Surface go: nothing draws on it after, but for a frame that
    /// takes longer than the main thread may wait; see `Handle::detach`.
    pub fn detach_surface(&self) {
        self.renderer.detach();
    }

    /// What the render thread measured.
    pub fn stats(&self) -> Stats {
        self.renderer.stats()
    }
}

impl Drop for Preview {
    /// Nothing more goes into the project's folder: it may be deleted next.
    /// And nothing more to the speakers.
    fn drop(&mut self) {
        self.copies.close();
        self.playback.close();
    }
}

/// The API, whatever an earlier panic left of its lock.
fn lock(api: &Mutex<Api>) -> std::sync::MutexGuard<'_, Api> {
    api.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
