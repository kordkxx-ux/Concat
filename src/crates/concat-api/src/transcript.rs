// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! `transcript.find`, `transcript.get` and `transcript.cut`: the video cut
//! by what is said in it, as the window's Transcript page does. What a file
//! sounds like and what is said in it are heard once by `concat_footage`
//! and kept with the file; the text and the cuts are worked out from that,
//! quickly, each time they are asked for.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use concat_core::Halt;
use concat_doc::Tick;
use concat_doc::model::{Model, SequenceId};
use concat_footage::edits::{Plan, seconds};
use concat_footage::fillers::Kind;
use concat_footage::pauses::Pauses;
use concat_footage::sound::Sound;
use concat_footage::transcript::{self, Facts, Known, Line, Placed, Source, Spot, What};
use concat_footage::words::{Listener, Said};
use concat_host::AppDirs;
use concat_speech::transcribe::{TranscribeRequest, english_only, hearing};
use concat_speech::{JobStage, Transcriber};

use crate::message::{
    Event, FillerKind, Hearing, PauseLength, Started, TranscriptAsk, TranscriptCut, TranscriptInfo,
    TranscriptLine, TranscriptPiece, TranscriptPieceKind, TranscriptTotal,
};
use crate::{Api, ApiError, halt_error, refused, view_of};

/// The job a transcription is running for, while one is: what tells
/// [`Api::cancel_transcript`] that the transcriber's run is this job's.
pub(crate) type Hears = Arc<Mutex<Option<String>>>;

fn hears(hears: &Hears) -> std::sync::MutexGuard<'_, Option<String>> {
    hears.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Who listens for the words, and what they are told.
struct Ear {
    /// The model asked for.
    model: String,
    /// The one that will hear, which its words are kept under.
    heard_by: String,
    /// Whether it times words well enough to cut by them blindly.
    exact: bool,
    /// The language told; `None` to tell by ear.
    language: Option<String>,
}

impl Ear {
    fn of(dirs: &AppDirs, asked: &Hearing) -> Option<Ear> {
        let model = asked.model.clone().filter(|model| !model.is_empty())?;
        let language = asked
            .language
            .clone()
            .filter(|code| !code.is_empty() && code != "auto");
        let (heard_by, exact) = hearing(dirs, &model, language.as_deref());
        Some(Ear {
            model,
            heard_by,
            exact,
            language,
        })
    }

    /// The language the words are in, as far as anybody knows.
    fn spoken(&self) -> Option<&str> {
        if english_only(&self.heard_by) {
            return Some("en");
        }
        self.language.as_deref()
    }

    /// The words heard of a file before.
    fn known(&self, dirs: &AppDirs, file: &Path, stream: Option<u32>) -> Option<Said> {
        Said::known(dirs, file, stream, &self.heard_by, self.language.as_deref())
    }
}

/// A file to listen to: its sound stream, and the stretches of it that are
/// on the timeline.
struct Heard {
    path: String,
    stream: Option<u32>,
    windows: Vec<(f64, f64)>,
}

/// The files somebody may speak in on a sequence.
fn files(document: &Model, sequence: SequenceId) -> Vec<(Source, Heard)> {
    transcript::files(document, sequence)
        .into_iter()
        .filter_map(|(source, windows)| {
            let path = document.media.get(source.0)?.path.clone();
            Some((
                source,
                Heard {
                    path,
                    stream: source.1,
                    windows,
                },
            ))
        })
        .collect()
}

/// The text of a timeline and what can be cut out of it, from what is
/// known of its files.
struct Page {
    sequence: SequenceId,
    facts: Facts,
    lines: Vec<Line>,
    pauses: Plan,
    /// Files whose sound nobody heard yet.
    unknown: usize,
    /// Seconds of speech nobody listened to for words.
    unheard: f64,
}

impl Page {
    fn of(
        dirs: &AppDirs,
        document: &Model,
        asked: &Hearing,
        pause: &PauseLength,
    ) -> Result<Page, ApiError> {
        let usual = Pauses::default();
        let settings = Pauses {
            shortest: pause.shortest.unwrap_or(usual.shortest),
            keep: pause.keep.unwrap_or(usual.keep),
        };
        if !(0.1..=10.0).contains(&settings.shortest) {
            return Err(ApiError::invalid("shortest is from 0.1 to 10 seconds"));
        }
        if !(0.0..=2.0).contains(&settings.keep) {
            return Err(ApiError::invalid("keep is from 0 to 2 seconds"));
        }
        let sequence = document
            .view
            .showing
            .ok_or_else(|| ApiError::invalid("the project has no timeline"))?;
        let ear = Ear::of(dirs, asked);
        let mut facts = Facts::new();
        let (mut unknown, mut unheard) = (0, 0.0);
        for (source, file) in files(document, sequence) {
            let path = Path::new(&file.path);
            let Some(sound) = Sound::known(dirs, path, file.stream) else {
                unknown += 1;
                continue;
            };
            let said = ear
                .as_ref()
                .and_then(|ear| ear.known(dirs, path, file.stream));
            let known = Known::new(sound, said, ear.as_ref().and_then(Ear::spoken));
            unheard += known.left(&file.windows);
            facts.insert(source, known);
        }
        Ok(Page {
            lines: transcript::lines(document, sequence, &facts),
            pauses: transcript::pauses(document, sequence, &facts, &settings),
            sequence,
            facts,
            unknown,
            unheard,
        })
    }

    /// What a piece said is named: its clip and its place among the words
    /// of the file, and the moment it begins on the timeline. After an edit
    /// moved or changed it the name is nobody's, so an old page never cuts
    /// another word than the one that was read.
    fn name(word: &Placed) -> String {
        let (kind, index) = match word.spot.what {
            What::Word(index) => ('w', index),
            What::Sound(index) => ('s', index),
        };
        format!("{kind}-{}-{index}-{}", word.spot.clip, word.from.get())
    }

    fn name_of_pause((from, to): &(Tick, Tick)) -> String {
        format!("p-{}-{}", from.get(), to.get())
    }

    /// The cut that takes the fillers of `kind` out.
    fn without(&self, document: &Model, kinds: &[Kind]) -> Plan {
        let gone = transcript::fillers(&self.lines, kinds);
        transcript::strike(document, &self.facts, &gone)
    }

    /// The pieces named taken out.
    fn picked(&self, document: &Model, ids: &[String]) -> Result<Plan, ApiError> {
        let words: BTreeMap<String, Spot> = self
            .lines
            .iter()
            .flat_map(|line| &line.words)
            .map(|word| (Page::name(word), word.spot))
            .collect();
        let quiet: BTreeMap<String, (Tick, Tick)> = self
            .pauses
            .spans
            .iter()
            .map(|span| (Page::name_of_pause(span), *span))
            .collect();
        let (mut gone, mut spans) = (Vec::new(), Vec::new());
        for id in ids {
            if let Some(spot) = words.get(id) {
                gone.push(*spot);
            } else if let Some(span) = quiet.get(id) {
                spans.push(*span);
            } else {
                return Err(ApiError::invalid(format!(
                    "no {id} in the text any more: read it again with transcript.get"
                )));
            }
        }
        Ok(
            transcript::strike(document, &self.facts, &gone).with(transcript::quiet(
                document,
                self.sequence,
                &spans,
            )),
        )
    }

    fn told(&self, document: &Model) -> TranscriptInfo {
        let mut lines: Vec<TranscriptLine> = self
            .lines
            .iter()
            .map(|line| TranscriptLine {
                start: line.start().display_seconds(),
                pieces: line.words.iter().map(piece).collect(),
            })
            .collect();
        for span in &self.pauses.spans {
            let pause = TranscriptPiece {
                id: Page::name_of_pause(span),
                kind: TranscriptPieceKind::Pause,
                text: String::new(),
                start: span.0.display_seconds(),
                end: span.1.display_seconds(),
                filler: None,
            };
            // After what was said last before it; one before anything is
            // said begins the first line.
            let line = lines
                .partition_point(|line| line.start <= pause.start)
                .saturating_sub(1);
            if let Some(line) = lines.get_mut(line) {
                let at = line
                    .pieces
                    .partition_point(|piece| piece.start <= pause.start);
                line.start = line.start.min(pause.start);
                line.pieces.insert(at, pause);
            }
        }
        let fillers = [
            FillerKind::Hesitation,
            FillerKind::Repeat,
            FillerKind::Phrase,
        ]
        .into_iter()
        .map(|kind| {
            let kinds = [kind_of(kind)];
            let count = transcript::fillers(&self.lines, &kinds).len();
            let saved = seconds(self.without(document, &kinds).saved());
            (
                kind,
                TranscriptTotal {
                    count,
                    seconds: saved,
                },
            )
        })
        .collect();
        TranscriptInfo {
            lines,
            pauses: TranscriptTotal {
                count: self.pauses.spans.len(),
                seconds: seconds(self.pauses.saved()),
            },
            pause_spans: self
                .pauses
                .spans
                .iter()
                .map(|(from, to)| (from.display_seconds(), to.display_seconds()))
                .collect(),
            fillers,
            sound_known: self.unknown == 0,
            unheard: self.unheard,
            exact: {
                let said = |known: &Known| known.said.as_ref().map(|said| said.exact);
                let mut heard = self.facts.values().filter_map(said).peekable();
                heard.peek().is_some() && heard.all(|exact| exact)
            },
        }
    }
}

fn kind_of(kind: FillerKind) -> Kind {
    match kind {
        FillerKind::Hesitation => Kind::Hesitation,
        FillerKind::Repeat => Kind::Repeat,
        FillerKind::Phrase => Kind::Phrase,
    }
}

fn piece(word: &Placed) -> TranscriptPiece {
    TranscriptPiece {
        id: Page::name(word),
        kind: match word.spot.what {
            What::Word(_) => TranscriptPieceKind::Word,
            What::Sound(_) => TranscriptPieceKind::Sound,
        },
        text: word.text.clone(),
        start: word.from.display_seconds(),
        end: word.to.display_seconds(),
        filler: word.filler.map(|kind| match kind {
            Kind::Hesitation => FillerKind::Hesitation,
            Kind::Repeat => FillerKind::Repeat,
            Kind::Phrase => FillerKind::Phrase,
        }),
    }
}

impl Api {
    /// [`crate::Request::TranscriptGet`].
    pub(crate) fn transcript(
        &mut self,
        path: &str,
        hearing: &Hearing,
        pause: &PauseLength,
    ) -> Result<TranscriptInfo, ApiError> {
        let document = self.session(path)?.document();
        let page = Page::of(&self.dirs, &document, hearing, pause)?;
        Ok(page.told(&document))
    }

    /// [`crate::Request::TranscriptCut`].
    pub(crate) fn cut_transcript(
        &mut self,
        path: &str,
        hearing: &Hearing,
        pause: &PauseLength,
        cut: &TranscriptAsk,
    ) -> Result<TranscriptCut, ApiError> {
        if cut.ids.is_empty() && cut.fillers.is_empty() && !cut.pauses {
            return Err(ApiError::invalid(
                "say what to cut: `ids`, `pauses` or `fillers`",
            ));
        }
        let document = self.session(path)?.document();
        let page = Page::of(&self.dirs, &document, hearing, pause)?;
        // Somebody may speak over a pause in a file nobody heard.
        if page.unknown > 0 && (cut.pauses || !cut.fillers.is_empty()) {
            return Err(ApiError::invalid(
                "nobody has listened to this timeline yet: transcript.find does",
            ));
        }
        if !cut.fillers.is_empty() && page.unheard > 0.0 {
            return Err(ApiError::invalid(
                "nobody has listened for the words yet: transcript.find with a `model` does",
            ));
        }
        let kinds: Vec<Kind> = cut.fillers.iter().copied().map(kind_of).collect();
        let mut plan = page
            .picked(&document, &cut.ids)?
            .with(page.without(&document, &kinds));
        if cut.pauses {
            plan = plan.with(page.pauses);
        }
        let (count, saved) = (plan.spans.len(), seconds(plan.saved()));
        let command = plan
            .command()
            .ok_or_else(|| ApiError::invalid("there is nothing to cut"))?;
        let session = self.session_mut(path)?;
        session.apply(&command).map_err(refused)?;
        Ok(TranscriptCut {
            view: view_of(session, None),
            removed: TranscriptTotal {
                count,
                seconds: saved,
            },
        })
    }

    /// [`crate::Request::TranscriptFind`].
    pub(crate) fn find_transcript(
        &mut self,
        path: &str,
        asked: &Hearing,
    ) -> Result<Started, ApiError> {
        let (document, project) = {
            let session = self.session(path)?;
            (session.document(), session.path().to_owned())
        };
        let files: Vec<Heard> = document
            .view
            .showing
            .map(|sequence| files(&document, sequence))
            .unwrap_or_default()
            .into_iter()
            .map(|(_, file)| file)
            .collect();
        if files.is_empty() {
            return Err(ApiError::invalid(
                "nothing on the timeline has sound to listen to",
            ));
        }
        let started = Started {
            job: self.jobs.mint(),
            path: project.clone(),
            output: String::new(),
        };
        let job = started.job.clone();
        let ear = Ear::of(&self.dirs, asked);
        let dirs = self.dirs.clone();
        let events = Arc::clone(&self.events);
        let transcriber = Arc::clone(&self.transcriber);
        let current = Arc::clone(&self.hears);
        let cancel = Arc::new(AtomicBool::new(false));
        let watched = Arc::clone(&cancel);
        self.stoppable(started, "listening to what is said", cancel, move || {
            let told: Told = {
                let (job, path) = (job.clone(), project.clone());
                Arc::new(move |stage, fraction| {
                    events(Event::TranscriptProgress {
                        job: job.clone(),
                        path: path.clone(),
                        stage: String::from(stage),
                        fraction,
                    });
                })
            };
            let run = Run {
                dirs,
                job: job.clone(),
                transcriber,
                hears: current,
                cancel: watched,
                told,
            };
            match run.sounds(&files).and_then(|sounds| match ear {
                Some(ear) => run.words(&files, &sounds, &ear),
                None => Ok(()),
            }) {
                Ok(()) => Event::TranscriptDone { job, path: project },
                Err(halt) => Event::TranscriptFailed {
                    job,
                    path: project,
                    error: halt_error(halt, "The listening was cancelled"),
                },
            }
        })
    }

    /// [`crate::Request::TranscriptCancel`].
    pub(crate) fn cancel_transcript(&mut self, job: &str) -> Result<(), ApiError> {
        self.stop(job)?;
        // The flag is looked at between stretches and as one goes on; this
        // stops the recogniser at once, if it is this job it hears for.
        if hears(&self.hears).as_deref() == Some(job) {
            self.transcriber.cancel();
        }
        Ok(())
    }
}

/// What hears how far along a stage is.
type Told = Arc<dyn Fn(&'static str, f32) + Send + Sync>;

/// One `transcript.find` as it runs.
struct Run {
    dirs: AppDirs,
    job: String,
    transcriber: Arc<Transcriber>,
    hears: Hears,
    cancel: Arc<AtomicBool>,
    told: Told,
}

impl Run {
    /// How every file sounds, and where somebody speaks in it.
    fn sounds(&self, files: &[Heard]) -> Result<Vec<Sound>, Halt> {
        let mut last = -1.0_f32;
        let mut sounds = Vec::with_capacity(files.len());
        for (index, file) in files.iter().enumerate() {
            let mut progress = |part: f32| {
                let fraction = (index as f32 + part) / files.len() as f32;
                if fraction - last >= 0.01 {
                    last = fraction;
                    (self.told)("listening", fraction);
                }
            };
            sounds.push(Sound::of(
                &self.dirs,
                Path::new(&file.path),
                file.stream,
                &self.cancel,
                &mut progress,
            )?);
        }
        Ok(sounds)
    }

    /// The words of every stretch on the timeline nobody listened to yet.
    fn words(&self, files: &[Heard], sounds: &[Sound], ear: &Ear) -> Result<(), Halt> {
        let left: Vec<f64> = files
            .iter()
            .zip(sounds)
            .map(|(file, sound)| {
                ear.known(&self.dirs, Path::new(&file.path), file.stream)
                    .unwrap_or_default()
                    .left(&file.windows, sound)
            })
            .collect();
        let whole: f64 = left.iter().sum();
        let mut before = 0.0;
        for ((file, sound), left) in files.iter().zip(sounds).zip(left) {
            if left <= 0.0 {
                continue;
            }
            let mut within = 0.0;
            let mut listen = |from: f64, long: f64| {
                let part = ((before + within) / whole, long / whole);
                within += long;
                self.stretch(file, sound, ear, (from, long), part)
            };
            Said::of(
                &self.dirs,
                Path::new(&file.path),
                file.stream,
                sound,
                &file.windows,
                &mut Listener {
                    model: &ear.heard_by,
                    language: ear.language.as_deref(),
                    exact: ear.exact,
                    listen: &mut listen,
                },
                &self.cancel,
            )?;
            before += left;
        }
        Ok(())
    }

    /// One stretch of a file heard, `long` seconds `from` a moment of it.
    /// `part` is where in the whole of the listening it is, and its share.
    fn stretch(
        &self,
        file: &Heard,
        sound: &Sound,
        ear: &Ear,
        (from, long): (f64, f64),
        (low, share): (f64, f64),
    ) -> Result<Vec<concat_speech::transcribe::Segment>, Halt> {
        let request = TranscribeRequest {
            path: file.path.clone(),
            audio_stream: file.stream,
            source_start: from,
            window: long,
            model_id: ear.model.clone(),
            language: (!english_only(&ear.model))
                .then(|| ear.language.clone())
                .flatten(),
            speech: Some(
                sound
                    .speech
                    .iter()
                    .map(|s| (s.0.max(from) - from, s.1.min(from + long) - from))
                    .filter(|(start, end)| start < end)
                    .collect(),
            ),
        };
        let progress = {
            let (told, cancel) = (Arc::clone(&self.told), Arc::clone(&self.cancel));
            let (transcriber, current) = (Arc::clone(&self.transcriber), Arc::clone(&self.hears));
            let job = self.job.clone();
            move |stage: JobStage| {
                // Only a run that has begun says a stage, so the transcriber
                // is this job's from here on.
                hears(&current).get_or_insert_with(|| job.clone());
                if cancel.load(Ordering::Relaxed) {
                    transcriber.cancel();
                }
                let at = |done: f64| (low + share * done).clamp(0.0, 1.0) as f32;
                match stage {
                    JobStage::Working { done, .. } => told("hearing", at(f64::from(done))),
                    JobStage::Reading | JobStage::Loading | JobStage::Fetching { .. } => {
                        told("loading", at(0.0));
                    }
                }
            }
        };
        let heard = self.transcriber.transcribe(&self.dirs, &request, progress);
        hears(&self.hears).take();
        heard
    }
}
