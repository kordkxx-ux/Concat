// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `sounds.*`: Concat's sounds and the person's own, listed, downloaded and
//! laid on the timeline as the window's Audio page does. Both shelves are
//! `concat_host::sounds`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use concat_doc::commands::{self, Command};
use concat_doc::model::{LaneId, MediaId};
use concat_doc::{Origin, Tick};
use concat_host::sounds::{self, Library};

use crate::message::{Event, JobState, SoundInfo, SoundsInfo, Started};
use crate::{Api, ApiError, EditorView, ErrorCode, halt_error, lane_of, media};

/// What an id of Concat's begins with, and one of the person's own: the
/// two shelves name theirs apart from one another.
const CONCAT: &str = "concat-";
const OWN: &str = "mine-";

impl Api {
    /// [`crate::Request::SoundsList`].
    pub(crate) fn sounds(&self) -> SoundsInfo {
        let shelf = sounds::cached_catalogue(&self.dirs);
        let listed = shelf.is_some();
        let on_disk = |path: PathBuf| path.is_file().then(|| path.to_string_lossy().into_owned());
        let library = Library::open(&self.dirs);
        let concat = shelf
            .unwrap_or_default()
            .sounds
            .into_iter()
            .map(|sound| SoundInfo {
                id: format!("{CONCAT}{}", sound.id),
                file: on_disk(sounds::cached_file(&self.dirs, &sound)),
                name: sound.name,
                category: sound.category,
                duration: sound.duration,
                bytes: sound.bytes,
                own: false,
            });
        let own = library.sounds.iter().map(|sound| SoundInfo {
            id: format!("{OWN}{}", sound.id),
            name: sound.name.clone(),
            category: sound.category.clone(),
            duration: sound.duration,
            bytes: 0,
            own: true,
            file: on_disk(library.path_of(sound)),
        });
        SoundsInfo {
            listed,
            sounds: concat.chain(own).collect(),
        }
    }

    /// [`crate::Request::SoundsKeep`].
    pub(crate) fn keep_sound(
        &self,
        file: &str,
        name: Option<String>,
    ) -> Result<SoundsInfo, ApiError> {
        let mut library = Library::open(&self.dirs);
        let mut sound =
            sounds::prepare(&library.dir, Path::new(file)).map_err(ApiError::invalid)?;
        if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
            sound.name = name.trim().to_owned();
        }
        library.add(sound).map_err(ApiError::failed)?;
        Ok(self.sounds())
    }

    /// [`crate::Request::SoundsDrop`].
    pub(crate) fn drop_sound(&self, id: &str) -> Result<SoundsInfo, ApiError> {
        self.sound(id)?;
        let own = id
            .strip_prefix(OWN)
            .ok_or_else(|| ApiError::invalid("only a sound of the person's own can go"))?;
        Library::open(&self.dirs)
            .remove(own)
            .map_err(ApiError::failed)?;
        Ok(self.sounds())
    }

    /// The sound `id` names.
    fn sound(&self, id: &str) -> Result<SoundInfo, ApiError> {
        self.sounds()
            .sounds
            .into_iter()
            .find(|sound| sound.id == id)
            .ok_or_else(|| {
                ApiError::new(
                    ErrorCode::NotFound,
                    format!("no sound {id}: sounds.list has them"),
                )
            })
    }

    /// [`crate::Request::SoundsRefresh`].
    pub(crate) fn refresh_sounds(&mut self) -> Result<Started, ApiError> {
        let started = self.sounds_job();
        let job = started.job.clone();
        let dirs = self.dirs.clone();
        self.background(
            started,
            "sound list",
            move || match sounds::fetch_catalogue(&dirs) {
                Ok(shelf) => Event::SoundsListed {
                    job,
                    count: shelf.as_ref().map_or(0, |shelf| shelf.sounds.len()),
                    published: shelf.is_some(),
                },
                Err(error) => Event::SoundsFailed {
                    job,
                    id: None,
                    error: ApiError::failed(error),
                },
            },
        )
    }

    /// [`crate::Request::SoundsFetch`].
    pub(crate) fn fetch_sound(&mut self, id: &str) -> Result<Started, ApiError> {
        if let Some(coming) = self.fetching.get(id)
            && self
                .book
                .status(&coming.job)
                .is_some_and(|status| status.state == JobState::Running)
        {
            return Ok(coming.clone());
        }
        let known = self.sound(id)?;
        let wanted = id
            .strip_prefix(CONCAT)
            .and_then(|id| sounds::cached_catalogue(&self.dirs)?.get(id).cloned());
        let started = self.sounds_job();
        let job = started.job.clone();
        let id = known.id;
        self.fetching.insert(id.clone(), started.clone());
        let dirs = self.dirs.clone();
        let events = Arc::clone(&self.events);
        let cancel = Arc::new(AtomicBool::new(false));
        let watched = Arc::clone(&cancel);
        self.stoppable(started, "sound download", cancel, move || {
            let mut last = 0;
            let came = match (known.file, wanted) {
                (Some(file), _) => Ok(PathBuf::from(file)),
                (None, Some(sound)) => {
                    sounds::fetch_sound(&dirs, &sound, &watched, &mut |received, total| {
                        // Every hundredth, or every 64 KB of who knows how
                        // much.
                        if received < last || received - last >= (total / 100).max(1 << 16) {
                            last = received;
                            events(Event::SoundsProgress {
                                job: job.clone(),
                                id: id.clone(),
                                received,
                                total,
                            });
                        }
                    })
                }
                (None, None) => Err("the sound's file is gone".into()),
            };
            match came {
                Ok(file) => Event::SoundsDone {
                    job,
                    id,
                    file: file.to_string_lossy().into_owned(),
                },
                Err(halt) => Event::SoundsFailed {
                    job,
                    id: Some(id),
                    error: halt_error(halt, "The download was cancelled"),
                },
            }
        })
    }

    /// A job that is no project's.
    fn sounds_job(&mut self) -> Started {
        Started {
            job: self.jobs.mint(),
            path: String::new(),
            output: String::new(),
        }
    }

    /// [`crate::Request::SoundsPlace`].
    pub(crate) fn place_sound(
        &mut self,
        path: &str,
        id: &str,
        start: f64,
        track_id: Option<&str>,
    ) -> Result<EditorView, ApiError> {
        let start = Tick::from_display_seconds(start)
            .filter(|start| *start >= Tick::ZERO)
            .ok_or_else(|| ApiError::invalid("start is not a time on the timeline"))?;
        let sound = self.sound(id)?;
        let file = sound.file.ok_or_else(|| {
            ApiError::invalid(format!(
                "{} is not on this device yet: sounds.fetch it first",
                sound.name
            ))
        })?;
        let (document, project) = {
            let session = self.session(path)?;
            (session.document(), PathBuf::from(session.path()))
        };
        let lane: Option<LaneId> = track_id.map(|id| lane_of(&document, id)).transpose()?;
        let copy = sounds::adopt(&project, Path::new(&file))
            .map_err(|error| ApiError::failed(format!("could not copy {}: {error}", sound.name)))?;
        let copy_path = copy.to_string_lossy().into_owned();
        let cut = |media: MediaId| match lane {
            Some(lane) => Command::AddClip {
                media,
                lane,
                start,
                ripple: true,
            },
            None => Command::AddClipAtFirstFree { media, start },
        };
        let held = document
            .media
            .iter()
            .find(|(_, media)| media.path == copy_path)
            .map(|(id, _)| id);
        let command = match held {
            Some(media) => cut(media),
            None => {
                let mut media = media::probe(&copy_path)
                    .map_err(ApiError::failed)?
                    .to_new_media();
                media.name = match copy.extension() {
                    Some(extension) => format!("{}.{}", sound.name, extension.to_string_lossy()),
                    None => sound.name,
                };
                let add = Command::AddMedia { media };
                // The id the bin gives it, from adding it to a copy of the
                // document.
                let id = commands::run(&document, &add, Origin::default())
                    .map_err(|error| ApiError::invalid(error.to_string()))?
                    .applied
                    .created
                    .and_then(|id| id.typed::<MediaId>())
                    .ok_or_else(|| ApiError::failed("the sound could not be put in the bin"))?;
                Command::Batch {
                    commands: vec![add, cut(id)],
                }
            }
        };
        self.apply_doc(path, command)
    }
}
