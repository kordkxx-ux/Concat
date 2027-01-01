// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! The OverFlow page's Under speech: the music turned down where somebody
//! speaks over it, as ordinary volume keys.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use concat_core::Halt;
use concat_doc::Revision;
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::i18n::{t, tf};
use crate::studio::{Studio, sync};
use crate::ui::{App, FlowChip, FlowDial};

#[derive(Default)]
pub struct DuckModels {
    songs: Rc<VecModel<FlowChip>>,
    dials: Rc<VecModel<FlowDial>>,
}

/// The listening under way, and the music it is for.
struct Work {
    music: Vec<String>,
    done: f32,
    cancel: Arc<AtomicBool>,
}

pub struct DuckPane {
    epoch: u64,
    song: String,
    /// What is left of the music, and the seconds it takes to get there.
    level: f64,
    fade: f64,
    work: Option<Work>,
    /// The timeline as the last go left it, and the music it was for: a
    /// slider moved right after has it done again in its place.
    made: Option<(Revision, Vec<String>)>,
    said: String,
    error: String,
}

impl Default for DuckPane {
    fn default() -> DuckPane {
        DuckPane {
            epoch: 0,
            song: String::new(),
            level: 0.25,
            fade: 0.3,
            work: None,
            made: None,
            said: String::new(),
            error: String::new(),
        }
    }
}

impl DuckPane {
    /// Forgets what belonged to a project that is no longer open.
    pub fn settle(&mut self) {
        let epoch = crate::host::project_epoch();
        if self.epoch != epoch {
            self.stop();
            *self = DuckPane {
                epoch,
                ..DuckPane::default()
            };
        }
    }

    fn stop(&self) {
        if let Some(work) = &self.work {
            work.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The song picked while it is there, else the longest.
    fn song(&self, studio: &Studio) -> Option<String> {
        let songs = studio.duck_songs();
        let held = songs.iter().find(|(id, _)| *id == self.song);
        held.or_else(|| songs.first()).map(|(id, _)| id.clone())
    }

    /// Something done on the page; false for a name that is none of its.
    pub fn act(&mut self, what: &str, on: &str, studio: &mut Studio) -> bool {
        match what {
            "duck-song" => {
                self.song = on.to_owned();
                self.made = None;
                self.said.clear();
                self.error.clear();
            }
            "duck" => self.go(studio),
            "duck-stop" => self.stop(),
            "duck-clear" => {
                if let Some(song) = self.song(studio) {
                    let music = studio.duck_music(&song);
                    studio.duck_clear(&music);
                    self.made = None;
                    self.said.clear();
                }
            }
            _ => return false,
        }
        true
    }

    /// A slider of the page; false for one that is none of its.
    pub fn set(&mut self, what: &str, value: f64, studio: &mut Studio) -> bool {
        match what {
            "duck-level" => self.level = (value / 100.0).clamp(0.0, 1.0),
            "duck-fade" => self.fade = value.clamp(0.05, 1.5),
            _ => return false,
        }
        let held = self
            .made
            .take()
            .filter(|(left, _)| *left == studio.flow_revision());
        if let Some((_, music)) = held {
            studio.undo();
            self.lay(&music, studio);
        }
        true
    }

    fn go(&mut self, studio: &mut Studio) {
        let Some(song) = self.song(studio).filter(|_| self.work.is_none()) else {
            return;
        };
        self.said.clear();
        self.error.clear();
        let music = studio.duck_music(&song);
        let cancel = Arc::new(AtomicBool::new(false));
        match studio.duck_listen(&music, Arc::clone(&cancel)) {
            Ok(()) => {
                self.work = Some(Work {
                    music,
                    done: 0.0,
                    cancel,
                });
            }
            Err(error) => self.error = error,
        }
    }

    pub fn speaking(&mut self, done: f32) {
        if let Some(work) = &mut self.work {
            work.done = done;
        }
    }

    pub fn spoken(&mut self, went: Result<(), Halt>, studio: &mut Studio) {
        let Some(work) = self.work.take() else {
            return;
        };
        match went {
            Ok(()) => self.lay(&work.music, studio),
            Err(Halt::Cancelled) => {}
            Err(Halt::Failed(error)) => self.error = error,
        }
    }

    fn lay(&mut self, music: &[String], studio: &mut Studio) {
        match studio.duck_lay(music, self.level, self.fade) {
            0 => self.said = t("phoneSound.noSpeech"),
            times => {
                self.said = tf("phoneSound.ducked", &[&times]);
                self.made = Some((studio.flow_revision(), music.to_vec()));
            }
        }
    }

    pub fn publish(&self, studio: &Studio, app: &App, models: &DuckModels) {
        let page = app.global::<crate::ui::Flow>();
        let songs = studio.duck_songs();
        let song = self.song(studio);
        page.set_duck_ready(song.is_some());
        page.set_duck_keyed(
            song.as_deref()
                .is_some_and(|song| studio.duck_keyed(&studio.duck_music(song))),
        );
        sync(
            &models.songs,
            if songs.len() > 1 {
                songs
                    .into_iter()
                    .map(|(id, name)| FlowChip {
                        on: song.as_deref() == Some(id.as_str()),
                        id: id.into(),
                        label: name.into(),
                    })
                    .collect()
            } else {
                Vec::new()
            },
        );
        sync(
            &models.dials,
            vec![
                FlowDial {
                    id: "duck-level".into(),
                    label: t("phoneSound.left").into(),
                    value: (self.level * 100.0) as f32,
                    low: 0.0,
                    high: 100.0,
                    rest: 25.0,
                    unit: "%".into(),
                    step: 1.0,
                },
                FlowDial {
                    id: "duck-fade".into(),
                    label: t("phoneSound.fade").into(),
                    value: self.fade as f32,
                    low: 0.05,
                    high: 1.5,
                    rest: 0.3,
                    unit: "s".into(),
                    step: 0.05,
                },
            ],
        );
        page.set_duck_working(self.work.is_some());
        if let Some(work) = &self.work {
            page.set_duck_done(work.done);
            page.set_duck_note(tf("phoneSound.listening", &[&super::percent(work.done)]).into());
        }
        page.set_duck_said(self.said.as_str().into());
        page.set_duck_error(self.error.as_str().into());
    }
}

impl DuckModels {
    pub fn bind(&self, app: &App) {
        let page = app.global::<crate::ui::Flow>();
        page.set_duck_songs(ModelRc::from(self.songs.clone()));
        page.set_duck_dials(ModelRc::from(self.dials.clone()));
    }
}
