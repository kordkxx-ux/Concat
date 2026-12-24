// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! What the API remembers about its jobs: how far each running one has
//! got, how each finished one ended, and the flag that stops it.
//!
//! Events are fire-and-forget: a caller that was not listening when an
//! export ended - a script that reconnected, an agent that asks in turns
//! rather than holding a stream open - would otherwise never learn how
//! it went. The book is fed by the same events every caller is sent, so
//! [`crate::Request::ExportStatus`] and the event stream cannot disagree.
//!
//! It is also how a server that is stopping cancels the API's own jobs
//! without touching anybody else's: the export slot can be shared with a
//! window, so "cancel whatever is in the slot" could stop the window's
//! export; the flags kept here are only the API's.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::message::{ApiError, ErrorCode, Event, JobState, JobStatus};

/// How many finished jobs are remembered, oldest forgotten first.
const FINISHED_KEPT: usize = 32;

/// The running jobs' flags and every job's last known state.
#[derive(Default)]
pub(crate) struct Book {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// Each running job's stop flag, by name.
    running: BTreeMap<String, Arc<AtomicBool>>,
    /// Running jobs' states, by name.
    states: BTreeMap<String, JobStatus>,
    /// Finished jobs, in the order they finished.
    finished: VecDeque<JobStatus>,
}

impl Book {
    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A job has begun, stopped by `cancel`.
    pub(crate) fn start(&self, status: JobStatus, cancel: Arc<AtomicBool>) {
        let mut inner = self.inner();
        inner.running.insert(status.job.clone(), cancel);
        inner.states.insert(status.job.clone(), status);
    }

    /// A job that waited for its turn has it: it is running, stopped by
    /// `cancel` from here on, and stopped already if it was asked to be.
    pub(crate) fn turn(&self, job: &str, cancel: Arc<AtomicBool>) {
        let mut inner = self.inner();
        if let Some(status) = inner.states.get_mut(job) {
            status.state = JobState::Running;
        }
        if let Some(flag) = inner.running.get_mut(job) {
            if flag.load(Ordering::Relaxed) {
                cancel.store(true, Ordering::Relaxed);
            }
            *flag = cancel;
        }
    }

    /// Folds one event into its job's state. The last event of a job
    /// moves it to the finished list and lets its flag go.
    pub(crate) fn record(&self, event: &Event) {
        let mut inner = self.inner();
        let job = event.job().to_owned();
        let Some(status) = inner.states.get_mut(&job) else {
            return;
        };
        match event {
            Event::CutoutProgress { fraction, .. } => {
                status.stage = Some("cutout".to_owned());
                status.fraction = f64::from(*fraction).clamp(0.0, 1.0);
            }
            Event::VoiceProgress { fraction, .. } => {
                status.stage = Some("voice".to_owned());
                status.fraction = f64::from(*fraction).clamp(0.0, 1.0);
            }
            Event::DuckProgress { fraction, .. } => {
                status.stage = Some("listening".to_owned());
                status.fraction = f64::from(*fraction).clamp(0.0, 1.0);
            }
            Event::StabilizeProgress { fraction, .. } => {
                status.stage = Some("stabilize".to_owned());
                status.fraction = f64::from(*fraction).clamp(0.0, 1.0);
            }
            Event::ExportProgress {
                frame,
                total,
                stage,
                ..
            } => {
                status.stage = Some(stage.clone());
                status.frame = *frame;
                status.total = *total;
                status.fraction = if *total > 0 {
                    (*frame as f64 / *total as f64).clamp(0.0, 1.0)
                } else {
                    0.0
                };
            }
            Event::ExportDone {
                output,
                width,
                height,
                codec,
                ..
            } => {
                status.state = JobState::Done;
                status.codec = Some(codec.clone());
                status.output = output.clone();
                status.width = Some(*width);
                status.height = Some(*height);
                // Progress is said at most so often, so the last frame
                // count heard can trail the end; a done job rendered them
                // all (#595).
                status.frame = status.total;
                status.fraction = 1.0;
            }
            Event::ExportFailed { error, .. }
            | Event::CaptionsFailed { error, .. }
            | Event::BeatsFailed { error, .. }
            | Event::HitsFailed { error, .. }
            | Event::ModelsFailed { error, .. }
            | Event::SpeechFailed { error, .. }
            | Event::SmoothFailed { error, .. }
            | Event::CutoutFailed { error, .. }
            | Event::StabilizeFailed { error, .. }
            | Event::VoiceFailed { error, .. }
            | Event::DuckFailed { error, .. }
            | Event::TranscriptFailed { error, .. }
            | Event::SoundsFailed { error, .. }
            | Event::ScenesFailed { error, .. }
            | Event::HeadsFailed { error, .. }
            | Event::BridgeFailed { error, .. }
            | Event::TrackFailed { error, .. }
            | Event::ReverseFailed { error, .. } => {
                status.state = if error.code == ErrorCode::Cancelled {
                    JobState::Cancelled
                } else {
                    JobState::Failed
                };
                status.error = Some(error.clone());
            }
            Event::CaptionsProgress {
                stage, fraction, ..
            }
            | Event::TranscriptProgress {
                stage, fraction, ..
            } => {
                status.stage = Some(stage.clone());
                status.fraction = f64::from(*fraction).clamp(0.0, 1.0);
            }
            Event::CaptionsDone { .. }
            | Event::CutoutDone { .. }
            | Event::StabilizeDone { .. }
            | Event::VoiceDone { .. }
            | Event::DuckDone { .. }
            | Event::TranscriptDone { .. }
            | Event::SoundsListed { .. }
            | Event::ScenesDone { .. }
            | Event::HeadsDone { .. }
            | Event::BridgeDone { .. }
            | Event::BeatsDone { .. }
            | Event::HitsDone { .. }
            | Event::ModelsDone { .. } => {
                status.state = JobState::Done;
                status.fraction = 1.0;
            }
            Event::TrackDone { found, .. } => {
                status.state = JobState::Done;
                status.fraction = 1.0;
                status.track = Some(crate::TrackFound {
                    path: Vec::new(),
                    ..found.clone()
                });
            }
            Event::SpeechDone { file, .. }
            | Event::SoundsDone { file, .. }
            | Event::SmoothDone { file, .. }
            | Event::ReverseDone { file, .. } => {
                status.state = JobState::Done;
                status.output = file.clone();
                status.fraction = 1.0;
            }
            Event::SpeechProgress {
                stage, fraction, ..
            } => {
                status.stage = Some(stage.clone());
                status.fraction = f64::from(*fraction).clamp(0.0, 1.0);
            }
            Event::BeatsProgress {
                stage, fraction, ..
            } => {
                status.stage = Some(stage.clone());
                status.fraction = f64::from(*fraction).clamp(0.0, 1.0);
            }
            Event::HitsProgress { fraction, .. } => {
                status.stage = Some("listening".to_owned());
                status.fraction = f64::from(*fraction).clamp(0.0, 1.0);
            }
            Event::ScenesProgress { fraction, .. } | Event::HeadsProgress { fraction, .. } => {
                status.stage = Some("watching".to_owned());
                status.fraction = f64::from(*fraction).clamp(0.0, 1.0);
            }
            Event::TrackProgress { fraction, .. } => {
                status.stage = Some("following".to_owned());
                status.fraction = f64::from(*fraction).clamp(0.0, 1.0);
            }
            Event::SmoothProgress { fraction, .. } => {
                status.stage = Some("smoothing".to_owned());
                status.fraction = f64::from(*fraction).clamp(0.0, 1.0);
            }
            Event::ReverseProgress { fraction, .. } | Event::BridgeProgress { fraction, .. } => {
                status.stage = Some("reversing".to_owned());
                status.fraction = f64::from(*fraction).clamp(0.0, 1.0);
            }
            Event::ModelsProgress {
                received, total, ..
            }
            | Event::SoundsProgress {
                received, total, ..
            } => {
                status.stage = Some("download".to_owned());
                status.fraction = if *total > 0 {
                    (*received as f64 / *total as f64).clamp(0.0, 1.0)
                } else {
                    0.0
                };
            }
        }
        if !matches!(status.state, JobState::Running | JobState::Queued) {
            inner.running.remove(&job);
            if let Some(done) = inner.states.remove(&job) {
                inner.finished.push_back(done);
                while inner.finished.len() > FINISHED_KEPT {
                    inner.finished.pop_front();
                }
            }
        }
    }

    /// A job's thread ended without saying how - a panic in the render.
    /// Recorded as failed so a caller asking is not told "running" forever.
    pub(crate) fn abandon(&self, job: &str) {
        let running = self.inner().states.contains_key(job);
        if running {
            self.record(&Event::ExportFailed {
                job: job.to_owned(),
                path: String::new(),
                error: ApiError::failed("the job ended without a result"),
            });
        }
    }

    /// The state of `job`, running or finished.
    pub(crate) fn status(&self, job: &str) -> Option<JobStatus> {
        let inner = self.inner();
        inner.states.get(job).cloned().or_else(|| {
            inner
                .finished
                .iter()
                .rev()
                .find(|status| status.job == job)
                .cloned()
        })
    }

    /// How many jobs are running or waiting for their turn: begun and not yet finished.
    pub(crate) fn running(&self) -> usize {
        self.inner().running.len()
    }

    /// Raises `job`'s stop flag, and says whether it is running.
    pub(crate) fn cancel(&self, job: &str) -> bool {
        self.inner()
            .running
            .get(job)
            .map(|flag| flag.store(true, Ordering::Relaxed))
            .is_some()
    }

    /// Raises every running job's stop flag. How many there were.
    pub(crate) fn cancel_all(&self) -> usize {
        let inner = self.inner();
        for flag in inner.running.values() {
            flag.store(true, Ordering::Relaxed);
        }
        inner.running.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn begun(book: &Book, job: &str) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        book.start(JobStatus::running(job, "/p", "/o.mp4"), Arc::clone(&flag));
        flag
    }

    #[test]
    fn a_job_is_followed_from_progress_to_its_end() {
        let book = Book::default();
        begun(&book, "j1");
        book.record(&Event::ExportProgress {
            job: "j1".to_owned(),
            path: "/p".to_owned(),
            frame: 30,
            total: 120,
            stage: "video".to_owned(),
        });
        let running = book.status("j1").expect("known");
        assert_eq!(running.state, JobState::Running);
        assert_eq!((running.frame, running.total), (30, 120));
        assert!((running.fraction - 0.25).abs() < 1e-9);
        book.record(&Event::ExportDone {
            job: "j1".to_owned(),
            path: "/p".to_owned(),
            output: "/o.mp4".to_owned(),
            width: 16,
            height: 9,
            codec: "h264".to_owned(),
        });
        let done = book.status("j1").expect("still known");
        assert_eq!(done.state, JobState::Done);
        assert_eq!((done.width, done.height), (Some(16), Some(9)));
        assert_eq!(book.cancel_all(), 0, "a finished job has no flag to raise");
        assert!(book.status("j2").is_none());
    }

    #[test]
    fn a_finished_job_reports_every_frame_rendered() {
        // Progress is throttled, so the last one said can trail the end:
        // a done job still counts every frame (#595).
        let book = Book::default();
        begun(&book, "j1");
        book.record(&Event::ExportProgress {
            job: "j1".to_owned(),
            path: "/p".to_owned(),
            frame: 135,
            total: 150,
            stage: "rendering".to_owned(),
        });
        book.record(&Event::ExportDone {
            job: "j1".to_owned(),
            path: "/p".to_owned(),
            output: "/o.mp4".to_owned(),
            width: 16,
            height: 9,
            codec: "h264".to_owned(),
        });
        let done = book.status("j1").expect("still known");
        assert_eq!(done.state, JobState::Done);
        assert_eq!((done.frame, done.total), (150, 150));
        assert!((done.fraction - 1.0).abs() < 1e-9);
    }

    #[test]
    fn cancel_all_raises_only_the_running_flags_and_a_cancel_is_its_own_state() {
        let book = Book::default();
        let flag = begun(&book, "j1");
        assert_eq!(book.running(), 1);
        assert_eq!(book.cancel_all(), 1);
        assert!(flag.load(Ordering::Relaxed));
        assert_eq!(book.running(), 1, "running until it says it ended");
        book.record(&Event::ExportFailed {
            job: "j1".to_owned(),
            path: "/p".to_owned(),
            error: ApiError::new(ErrorCode::Cancelled, "The export was cancelled"),
        });
        assert_eq!(book.running(), 0);
        assert_eq!(book.status("j1").expect("known").state, JobState::Cancelled);
    }

    #[test]
    fn a_job_that_vanished_is_failed_and_old_ones_are_forgotten() {
        let book = Book::default();
        begun(&book, "j0");
        book.abandon("j0");
        assert_eq!(book.status("j0").expect("known").state, JobState::Failed);
        for index in 1..=FINISHED_KEPT {
            let job = format!("j{index}");
            begun(&book, &job);
            book.abandon(&job);
        }
        assert!(book.status("j0").is_none(), "the oldest is forgotten");
        assert!(book.status(&format!("j{FINISHED_KEPT}")).is_some());
    }
}
