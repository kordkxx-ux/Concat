// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! One file's voice set apart, whichever kind was asked for: its networks
//! fetched the first time, the parts written where the flattener looks for
//! them. What the window and the API both run; [`crate::isolate`] and
//! [`crate::vocals`] are the engines.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use concat_core::Halt;
use concat_host::SingleFlight;
use concat_vision::models::ModelId;

use crate::isolate::{self, Stems};
use crate::vocals;

/// A file to split, and where its parts go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Split {
    /// The folder of the parts, `voice.wav` and `rest.wav`.
    pub dir: PathBuf,
    /// The file.
    pub source: PathBuf,
    /// Which of its sound streams; the first when `None`.
    pub stream: Option<usize>,
    /// Singing apart from music, rather than speech apart from noise.
    pub vocals: bool,
}

impl Split {
    /// Where the parts go.
    pub fn stems(&self) -> Stems {
        Stems {
            voice: self.dir.join("voice.wav"),
            rest: self.dir.join("rest.wav"),
        }
    }

    /// Whether the file was split before.
    pub fn is_ready(&self) -> bool {
        let stems = self.stems();
        stems.voice.is_file() && stems.rest.is_file()
    }

    /// Splits the file, on as many cores as the machine can spare. Blocks:
    /// a worker's. `data` is the app's data folder, where the networks are
    /// kept; `progress` hears whether they are still being downloaded, and
    /// how far that or the split has got, 0 to 1.
    pub fn run(
        &self,
        data: &Path,
        cancel: &AtomicBool,
        progress: &mut (dyn FnMut(bool, f32) + Send),
    ) -> Result<(), Halt> {
        std::fs::create_dir_all(&self.dir)
            .map_err(|error| format!("could not create {}: {error}", self.dir.display()))?;
        let memory = concat_host::memory::total();
        if !self.vocals {
            return isolate::isolate(
                &self.source,
                self.stream,
                &self.stems(),
                isolate::workers_for(memory),
                cancel,
                &mut |fraction| progress(false, fraction),
            );
        }
        // The two networks first, the first time: 39 MB.
        let mut fetch = |id| {
            concat_host::cutout::fetch_model(data, id, cancel, &mut |got, total| {
                progress(true, got as f32 / total.max(1) as f32);
            })
        };
        let networks = vocals::Networks {
            vocals: fetch(ModelId::SpleeterVocals)?,
            accompaniment: fetch(ModelId::SpleeterAccompaniment)?,
        };
        vocals::separate(
            &self.source,
            self.stream,
            &networks,
            &self.stems(),
            vocals::workers_for(memory),
            cancel,
            &mut |fraction| progress(false, fraction),
        )
    }
}

/// The one-at-a-time slot files are split through: one is spread over the
/// cores already, and two of the same file would write the same parts.
#[derive(Default)]
pub struct Splitters {
    gate: Arc<SingleFlight>,
}

impl Splitters {
    /// A service with its slot free.
    pub fn new() -> Splitters {
        Splitters::default()
    }

    /// Whether a file is being split.
    pub fn is_busy(&self) -> bool {
        self.gate.is_busy()
    }

    /// Runs `split` unless its parts are there already; refused while
    /// another runs. See [`Split::run`].
    pub fn split(
        &self,
        split: &Split,
        data: &Path,
        cancel: &AtomicBool,
        progress: &mut (dyn FnMut(bool, f32) + Send),
    ) -> Result<(), Halt> {
        if split.is_ready() {
            return Ok(());
        }
        let _slot = self.gate.begin("voice separation")?;
        split.run(data, cancel, progress)
    }
}
