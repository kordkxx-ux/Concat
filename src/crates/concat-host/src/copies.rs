// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The light copies of a project's videos on a phone: a [`crate::proxy`] of
//! each, written while nothing else needs the phone.
//!
//! The desktop writes its proxies on the scheduler, beside whatever else
//! runs. A phone has fewer cores, a battery and little room, so here:
//!
//! - they are written one at a time on a thread of their own, which stands
//!   still while the preview plays and while a job the person waits for
//!   runs - an export, a transcription ([`crate::awake`]);
//! - a copy that would take more than a tenth of the room left is not made;
//! - closing the project stops the one being written, so nothing is put
//!   into a folder that may be deleted next.
//!
//! They live in the project's own `cache/proxy`, so they go with it.
//! Only a preview reads them: an export asks the pool for the files.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use concat_doc::model::{ColorSpace, MediaKind, Model};
use concat_media::ColorRange;

use crate::proxy;

/// How a phone writes a copy. The quality is a step under a desktop's: the
/// picture is a hand wide, and the file a third smaller.
const RECIPE: proxy::Recipe = proxy::Recipe {
    chip: true,
    hdr: false,
    crf: 25,
};

/// Bytes a copy takes for each pixel of each frame, at the most: what tells
/// whether there is room for one before it is written.
const BYTES_PER_PIXEL: f64 = 0.12;

/// The share of the room left a copy may take.
const SHARE_OF_ROOM: f64 = 0.1;

/// How often a writer standing still looks whether it may go on.
const LOOK_AGAIN: Duration = Duration::from_millis(250);

/// One writer at a time in the process: a project closed and opened again
/// finds the last one still putting its partial file away.
static WRITER: Mutex<()> = Mutex::new(());

/// A video that is to have a copy.
struct Source {
    media: String,
    target: PathBuf,
    size: (u32, u32),
    range: Option<ColorRange>,
    /// The most bytes its copy may come to.
    bytes: f64,
}

/// How far the copies are.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Progress {
    /// The videos that have a copy.
    pub ready: usize,
    /// The videos still to get one, the one being written among them.
    pub waiting: usize,
    /// How far the one being written is, 0 to 1.
    pub fraction: f32,
}

#[derive(Default)]
struct State {
    queue: VecDeque<Source>,
    /// Every copy asked about already, so one that failed is not tried
    /// again on every edit.
    asked: HashSet<PathBuf>,
    progress: Progress,
    playing: bool,
    off: bool,
    closed: bool,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits while the phone is wanted for something else; whether to go on.
    fn may_go_on(&self) -> bool {
        let mut state = self.state();
        while !state.closed && (state.playing || state.off || crate::awake::held()) {
            state = self
                .changed
                .wait_timeout(state, LOOK_AGAIN)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        !state.closed
    }
}

/// The copies of one open project; see the module's own words.
pub struct Copies {
    project: PathBuf,
    shared: Arc<Shared>,
}

impl Copies {
    /// The copies of the project at `project`: those of videos no longer in
    /// it go now, and nothing is written until [`Copies::tend`].
    pub fn open(project: &Path, document: &Model) -> Copies {
        let keep = videos(project, document)
            .into_iter()
            .map(|source| source.target)
            .collect();
        proxy::sweep(project, &keep);
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            changed: Condvar::new(),
        });
        let (theirs, folder) = (Arc::clone(&shared), project.to_path_buf());
        let started = std::thread::Builder::new()
            .name("concat-copies".to_owned())
            .spawn(move || work(&theirs, &folder));
        if let Err(error) = started {
            log::warn!("copies: no thread to write them on: {error}");
        }
        Copies {
            project: project.to_path_buf(),
            shared,
        }
    }

    /// Sees to it that every video of `document` has its copy: one that is
    /// there is read from now on, the rest are written in turn. For after
    /// every edit; a video asked about before costs nothing.
    pub fn tend(&self, document: &Model) {
        let mut state = self.shared.state();
        for source in videos(&self.project, document) {
            if state.closed || !state.asked.insert(source.target.clone()) {
                continue;
            }
            if source.target.is_file() {
                crate::scheduler()
                    .pool()
                    .adopt_proxy(Path::new(&source.media), source.target);
                state.progress.ready += 1;
            } else {
                state.queue.push_back(source);
                state.progress.waiting += 1;
            }
        }
        drop(state);
        self.shared.changed.notify_all();
    }

    /// Tells the writer whether the preview plays, which it stands still for.
    pub fn playing(&self, on: bool) {
        self.shared.state().playing = on;
        self.shared.changed.notify_all();
    }

    /// Whether they are wanted at all. Not wanted, the writer stands still
    /// where it is, and carries on once they are again.
    pub fn wanted(&self, on: bool) {
        self.shared.state().off = !on;
        self.shared.changed.notify_all();
    }

    /// How far they are.
    pub fn progress(&self) -> Progress {
        self.shared.state().progress
    }

    /// Stops writing, for good: the one being written is given up.
    pub fn close(&self) {
        let mut state = self.shared.state();
        state.closed = true;
        state.queue.clear();
        drop(state);
        self.shared.changed.notify_all();
    }
}

impl Drop for Copies {
    fn drop(&mut self) {
        self.close();
    }
}

/// The videos of `document`, each with where its copy goes. A slot of a
/// template holds no file yet, and a file that is gone has no copy.
fn videos(project: &Path, document: &Model) -> Vec<Source> {
    document
        .media
        .iter()
        .filter(|(_, media)| media.kind == MediaKind::Video && !media.placeholder)
        .filter_map(|(_, media)| {
            let picture = media.size?;
            let range = media.range.as_ref().and_then(concat_export::engine_range);
            let hdr = matches!(media.color, ColorSpace::Hlg | ColorSpace::Pq);
            let size = proxy::size_for(picture.width.get(), picture.height.get());
            let seconds = media.length.map_or(0.0, |length| {
                concat_doc::TickDur::from(length).display_seconds()
            });
            let rate = media.rate.map_or(30.0, |rate| rate.display_per_second());
            Some(Source {
                target: proxy::path_for(project, &media.path, range, hdr)?,
                media: media.path.clone(),
                size,
                range,
                bytes: f64::from(size.0) * f64::from(size.1) * rate * seconds * BYTES_PER_PIXEL,
            })
        })
        .collect()
}

fn work(shared: &Shared, project: &Path) {
    behind_the_rest();
    loop {
        let source = {
            let mut state = shared.state();
            loop {
                if state.closed {
                    return;
                }
                if let Some(source) = state.queue.pop_front() {
                    break source;
                }
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        let written = write(shared, project, &source);
        let mut state = shared.state();
        state.progress.waiting -= 1;
        state.progress.fraction = 0.0;
        match written {
            Ok(()) => {
                state.progress.ready += 1;
                drop(state);
                crate::scheduler()
                    .pool()
                    .adopt_proxy(Path::new(&source.media), source.target.clone());
                log::info!("copies: {} has its light copy", source.media);
            }
            Err(error) if error == proxy::STOPPED => return,
            Err(error) => log::warn!("copies: none of {}: {error}", source.media),
        }
    }
}

fn write(shared: &Shared, project: &Path, source: &Source) -> Result<(), String> {
    let _one = WRITER.lock().unwrap_or_else(PoisonError::into_inner);
    if !shared.may_go_on() || !project.is_dir() {
        return Err(proxy::STOPPED.to_owned());
    }
    if let Some(room) = room_at(project)
        && source.bytes > room * SHARE_OF_ROOM
    {
        return Err(format!(
            "it could take {:.0} MB, and {:.0} MB are left",
            source.bytes / 1e6,
            room / 1e6
        ));
    }
    let mut step = |fraction: f32| {
        shared.state().progress.fraction = fraction;
        shared.may_go_on()
    };
    proxy::write(
        &source.media,
        &source.target,
        source.size,
        source.range,
        &RECIPE,
        &mut step,
    )
}

/// How many copies the project at `project` keeps, and their bytes.
pub fn kept(project: &Path) -> (usize, u64) {
    files(project)
        .iter()
        .filter_map(|file| std::fs::metadata(file).ok())
        .fold((0, 0), |(count, bytes), meta| {
            (count + 1, bytes + meta.len())
        })
}

/// Deletes the copies of the project at `project`; the bytes freed. The
/// preview reads the videos themselves from then on, and the copies are
/// written again when the project is next opened.
pub fn clear(project: &Path) -> u64 {
    crate::scheduler().pool().abandon_proxies(&folder(project));
    files(project)
        .iter()
        .filter_map(|file| {
            let bytes = std::fs::metadata(file).ok()?.len();
            std::fs::remove_file(file).ok().map(|()| bytes)
        })
        .sum()
}

fn folder(project: &Path) -> PathBuf {
    project.join("cache").join("proxy")
}

fn files(project: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder(project)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "mp4"))
        .collect()
}

/// The bytes free to the app where `folder` is; None where the system will
/// not say.
#[cfg(unix)]
fn room_at(folder: &Path) -> Option<f64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    // SAFETY: `path` is a nul-ended string and `said` a struct of plain
    // numbers the call fills in; it is read only when the call succeeded.
    let said = unsafe {
        let mut said: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut said) == 0).then_some(said)?
    };
    Some(said.f_bavail as f64 * said.f_frsize as f64)
}

#[cfg(not(unix))]
fn room_at(_folder: &Path) -> Option<f64> {
    None
}

/// Puts this thread behind the ones the person is waiting on.
fn behind_the_rest() {
    // SAFETY: a call on plain numbers; on Linux and Android, nought is the
    // calling thread. A refusal leaves the thread as it was.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use concat_core::frame::Frame;
    use concat_core::time::FrameRate;
    use concat_doc::model::{Media, Size};
    use concat_media::{EncodeOptions, Encoder, FrameSink, VideoCodec};
    use std::time::Instant;

    fn film(path: &Path, frames: u8) {
        let options = EncodeOptions {
            codec: VideoCodec::Mpeg4,
            hardware: false,
            ..EncodeOptions::default()
        };
        let mut encoder =
            Encoder::create(path, 320, 180, FrameRate::THIRTY, &options).expect("encodes");
        for index in 0..frames {
            let mut frame = Frame::black(320, 180);
            frame.fill([index.wrapping_mul(5), 90, 30, 255]);
            encoder.write_frame(&frame).expect("writes");
        }
        encoder.finish().expect("finishes");
    }

    /// A project's folder and a document holding one video.
    fn project(frames: u8) -> (tempfile::TempDir, PathBuf, Model, String) {
        let dir = tempfile::tempdir().expect("a folder");
        let media = dir.path().join("clip.mp4");
        film(&media, frames);
        let media = media.to_string_lossy().into_owned();
        let folder = dir.path().join("project");
        std::fs::create_dir(&folder).expect("a project folder");
        let settings = crate::ProjectSettings {
            name: "Copies".to_owned(),
            frame: concat_doc::model::Frame::hd(),
        };
        let mut session = crate::Session::open(&folder.to_string_lossy(), settings).expect("opens");
        session
            .apply(&concat_doc::commands::Command::AddMedia {
                media: Media {
                    path: media.clone(),
                    name: "clip".to_owned(),
                    kind: MediaKind::Video,
                    size: Size::new(320, 180),
                    ..Media::default()
                },
            })
            .expect("adds");
        let document = Model::clone(&session.document());
        (dir, folder, document, media)
    }

    fn until(what: &str, met: impl Fn() -> bool) {
        let begun = Instant::now();
        while !met() {
            assert!(
                begun.elapsed() < Duration::from_secs(30),
                "{what}: waited 30 s"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_copy_is_written_read_counted_and_cleared() {
        let (_dir, folder, document, media) = project(30);
        let copies = Copies::open(&folder, &document);
        copies.tend(&document);
        until("the copy", || copies.progress().ready == 1);
        let pool = crate::scheduler().pool();
        until("its use", || pool.proxy_of(Path::new(&media)).is_some());
        let (count, bytes) = kept(&folder);
        assert!(count == 1 && bytes > 0);
        // Another edit asks for nothing more.
        copies.tend(&document);
        assert_eq!(copies.progress().waiting, 0);

        assert_eq!(clear(&folder), bytes);
        assert_eq!(kept(&folder), (0, 0));
        assert!(pool.proxy_of(Path::new(&media)).is_none());
        let request =
            concat_media::FrameRequest::new(&media, FrameRate::THIRTY.time_of_frame(3), 320, 180);
        pool.frame(&request.from_proxy(true))
            .expect("the video itself is read once its copy is gone");
    }

    #[test]
    fn nothing_is_written_while_the_preview_plays_or_after_the_project_closes() {
        let (_dir, folder, document, _) = project(30);
        let copies = Copies::open(&folder, &document);
        copies.playing(true);
        copies.tend(&document);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(copies.progress().ready, 0, "it stands still for playback");
        copies.close();
        copies.playing(false);
        std::thread::sleep(Duration::from_millis(400));
        assert!(
            !folder.join("cache").exists(),
            "a closed project is left alone"
        );
    }

    #[test]
    fn the_copy_of_a_video_taken_out_goes_when_the_project_opens() {
        let (_dir, folder, document, media) = project(5);
        let kept_copy = proxy::path_for(&folder, &media, None, false).expect("a path");
        let stale = folder.join("cache/proxy/1111111111111111.mp4");
        std::fs::create_dir_all(kept_copy.parent().expect("a folder")).expect("made");
        for file in [&kept_copy, &stale] {
            std::fs::write(file, b"x").expect("writes");
        }
        drop(Copies::open(&folder, &document));
        assert!(kept_copy.is_file() && !stale.is_file());
    }
}
