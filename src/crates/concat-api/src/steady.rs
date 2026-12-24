// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `stabilize.prepare`, `stabilize.status`: the camera's shake measured as
//! soon as a clip is asked to be steady, so the preview shows it steadied
//! and not only the export, and how each clip then stands. The measuring
//! is `concat_host::stabilize`, the window's and the export's.
//!
//! Only what the clips show is measured, and once: changing a clip's
//! settings measures nothing again, making it longer only what is new, and
//! a job that was stopped is gone on with by the next.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use concat_host::stabilize::{StabilizeRequest, Stabilizers};

use crate::message::{Event, Started, SteadyClip, SteadyInfo};
use crate::{Api, ApiError, ErrorCode, halt_error};

/// The seconds of source `request` still needs measured.
fn seconds(request: &StabilizeRequest) -> f64 {
    Stabilizers::outstanding(request)
        .iter()
        .map(|(from, to)| to - from)
        .sum()
}

impl Api {
    /// [`crate::Request::StabilizePrepare`].
    pub(crate) fn prepare_steadies(
        &mut self,
        path: &str,
        retry: bool,
    ) -> Result<Started, ApiError> {
        if self.stabilizers.is_busy() {
            return Err(ApiError::new(
                ErrorCode::Busy,
                "a clip's shake is already being measured",
            ));
        }
        let (requests, project) = {
            let session = self.session(path)?;
            let project = session.path().to_owned();
            let requests = Stabilizers::requests(&session.document(), Path::new(&project));
            (requests, project)
        };
        let mut wanted: Vec<(String, StabilizeRequest, f64)> = Vec::new();
        let mut skipped = Vec::new();
        for (media_id, request) in requests {
            let seconds = seconds(&request);
            if seconds <= 0.0 {
                continue;
            }
            if Stabilizers::tripped(&request) {
                if !retry {
                    skipped.push(media_id);
                    continue;
                }
                Stabilizers::untrip(&request);
            }
            wanted.push((media_id, request, seconds));
        }
        let started = Started {
            job: self.jobs.mint(),
            path: project.clone(),
            output: String::new(),
        };
        let job = started.job.clone();
        let events = Arc::clone(&self.events);
        let stabilizers = Arc::clone(&self.stabilizers);
        let cancel = Arc::new(AtomicBool::new(false));
        let watched = Arc::clone(&cancel);
        self.stoppable(started, "stabilization", cancel, move || {
            let total: f64 = wanted.iter().map(|(_, _, seconds)| seconds).sum();
            let mut before = 0.0;
            let mut last = -1.0_f32;
            for (media_id, request, seconds) in &wanted {
                let done = stabilizers.analyse_in_turn(request, &watched, &mut |part| {
                    let fraction = ((before + f64::from(part) * seconds) / total) as f32;
                    // Every hundredth, not every frame.
                    if fraction - last >= 0.01 {
                        last = fraction;
                        events(Event::StabilizeProgress {
                            job: job.clone(),
                            path: project.clone(),
                            media_id: media_id.clone(),
                            fraction,
                        });
                    }
                });
                if let Err(halt) = done {
                    return Event::StabilizeFailed {
                        job,
                        path: project,
                        error: halt_error(halt, "The stabilization was cancelled"),
                    };
                }
                before += seconds;
            }
            Event::StabilizeDone {
                job,
                path: project,
                skipped,
            }
        })
    }

    /// [`crate::Request::StabilizeStatus`].
    pub(crate) fn steadies(&self, path: &str) -> Result<SteadyInfo, ApiError> {
        let session = self.session(path)?;
        let measuring = self.stabilizers.is_busy();
        let clips = Stabilizers::clips(&session.document(), Path::new(session.path()));
        Ok(SteadyInfo {
            measuring,
            clips: clips
                .into_iter()
                .map(|clip| SteadyClip {
                    clip_id: clip.item.to_string(),
                    measured: clip.measured,
                    skipped: clip.tripped && !clip.measured && !measuring,
                    zoom: clip.steadied.map(|steadied| steadied.zoom),
                    needed: clip.steadied.map(|steadied| steadied.needed),
                    shake: clip.steadied.map(|steadied| steadied.shake),
                })
                .collect(),
        })
    }
}
