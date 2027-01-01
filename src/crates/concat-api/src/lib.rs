// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! The Concat API: the one dispatcher every way of driving the editor
//! without its window goes through.
//!
//! The command line, a daemon on a socket, an MCP server, a plugin: each is
//! a transport, and a transport is a loop that reads a [`Request`], hands
//! it to [`Api::dispatch`], and writes the [`Response`] back, forwarding
//! the [`Event`]s the API's jobs raise as they come. Nothing about what a
//! request *means* lives in a transport, so two of them cannot disagree,
//! and a method added here reaches all of them. What a line transport puts
//! around the three is the JSON-RPC 2.0 envelope in [`rpc`].
//!
//! The crate decides nothing about the edit either. Edits are
//! `concat_doc` commands, as [`Command`] carries them; projects, media,
//! templates, titles, cutouts and exports are `concat_host`'s. What this
//! crate owns is the choreography the window performs by hand - probe then
//! add, find masks and paint titles before rendering, save through the
//! session - stated once so a file exported here is the file the window
//! would have written.
//!
//! One [`Api`] holds one session per open project folder. It is not
//! thread-safe by design: a transport that serves several callers owns the
//! one `Api` and serialises through it, the way the window's event loop
//! does. A method that would keep everyone waiting - an export - runs as a
//! job on its own thread instead: [`Api::dispatch`] returns its name at
//! once and the job reports through the [`EventSink`] the API was made
//! with, from that thread, which is why the sink must be `Send + Sync`.

mod apart;
mod beats;
pub mod bridge;
mod brush;
#[cfg(test)]
mod brush_tests;
#[cfg(feature = "schema")]
mod contract;
mod doodle;
mod duck;
mod exports;
mod football;
#[cfg(test)]
mod football_tests;
pub mod hands;
pub mod heads;
mod insight;
mod job;
mod lettering;
mod lively;
#[cfg(test)]
mod lively_tests;
mod loudness;
pub mod message;
mod mixtape;
#[cfg(test)]
mod project_close_tests;
mod ramps;
mod react;
pub mod rpc;
#[cfg(test)]
mod sound_tests;
mod sounds;
mod steady;
#[cfg(test)]
mod steady_tests;
pub mod summary;
pub mod track;
mod transcript;
#[cfg(test)]
mod transcript_tests;
mod twin;
mod voice;
pub mod wire;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use concat_core::Halt;
use concat_doc::commands::Command as DocCommand;
use concat_doc::model::{self as dm, ItemId, Model};
use concat_doc::{AnyId, Document};
use concat_effects::Catalogue;
use concat_effects::manifest::Kind;
use concat_export::{ExportClip, ExportRequest};
pub use concat_host::AppDirs;
use concat_host::cutout::{self, AnalyseRequest, Cutouts};
use concat_host::export::{self, Exporter};
use concat_host::preview::{FrameSpec, Monitor};
use concat_host::stabilize::{StabilizeRequest, Stabilizers};
use concat_host::templates::{self, SlotFill};
use concat_host::versions;
use concat_host::{Brushes, RegionRequest};
use concat_host::{ProjectInfo, Session, Titles, lock, media, projects};
use concat_speech::split::{Split, Splitters};
pub use wire::{Command, VideoSettings};

pub use message::{
    API_VERSION, ApiError, CaptionEditOp, CaptionInfo, CaptionLayoutChange, CaptionLayoutInfo,
    CaptionSegment, CaptionStyleInfo, CaptionWord, CaptionWordInfo, CaptionsEdited, ClipBounds,
    CodecInfo, CodecsInfo, Dirs, Done, EditorView, ErrorCode, Event, ExportNote, ExportPlan,
    ExportSpec, Fill, FontInfo, FontSource, JobState, JobStatus, Landing, LandingUnit, LookTool,
    ModelInfo, ModelsInfo, NoteCode, PackageInfo, ParamInfo, PeaksInfo, Picture, Reply, Request,
    Response, SettingsView, ShapeCard, SoundInfo, SoundsInfo, Started, SteadyClip, SteadyInfo,
    Suggestion, TargetInfo, TitlePreset, VersionInfo, VoiceItem, Written,
};
pub use message::{TrackFix, TrackFound, TrackGap, TrackPoint, TrackSpace, TrackTarget};

/// The export sheet's middle quality, and what an export gets when the
/// caller says nothing.
const DEFAULT_CRF: u8 = 20;
/// The x264 preset every export uses unless told otherwise.
const DEFAULT_PRESET: &str = "medium";

/// What every build of the API serves, before what is decided by the
/// build or the embedder is added; see [`VersionInfo::capabilities`].
const CAPABILITIES: &[&str] = &["events", "captions", "models", "speech"];

/// The JSON Schema of [`Request`]: one alternative per method, each the
/// object its params are with `method` naming it, and every type a request
/// carries - an edit [`Command`] and all it holds - under `$defs`. The
/// descriptions are this crate's and `concat_doc`'s doc comments, so
/// what a caller is told about a field is what its maintainer wrote next
/// to it. Generated, never written by hand: a method or a command field
/// added to the types is in the schema on the next build.
#[cfg(feature = "schema")]
pub use contract::contract_schema;

/// The JSON Schema of [`Request`] alone; see [`contract_schema`] for the
/// whole contract.
#[cfg(feature = "schema")]
pub fn request_schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Request)).unwrap_or_default()
}

/// Where a job's events go. Called from the job's thread, so a transport
/// that writes them to a caller locks its writer inside.
pub type EventSink = Arc<dyn Fn(Event) + Send + Sync>;

/// The largest frame a preview or an export may ask for, a side: 8K, the
/// engine's own ceiling. A caller with the token is trusted to edit, not
/// to ask the machine for seventeen gigabytes of pixels (audit 2026-09-23,
/// #4).
pub const MAX_SIDE: u32 = concat_core::frame::MAX_SIDE;
/// The highest constant rate factor any codec here takes.
const MAX_CRF: u8 = 63;
/// The fastest frame rate an export may ask for.
const MAX_RATE: f64 = 240.0;

/// Who holds a project folder open on this machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// The window, on screen.
    Window,
    /// The API, for a caller on a socket.
    Api,
}

impl std::fmt::Display for Holder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Holder::Window => "the window",
            Holder::Api => "the API",
        })
    }
}

/// Why a project folder could not be claimed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The other side of this process has it: the window, or the API it
    /// serves.
    Here(Holder),
    /// Another process has it - a second window, `concat --mcp`, the CLI -
    /// as its lock file says.
    Elsewhere(lock::Owner),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Here(holder) => write!(f, "open in {holder}"),
            Refusal::Elsewhere(owner) => {
                let what = if owner.role == "window" {
                    "a Concat window"
                } else {
                    "another Concat process"
                };
                match owner.pid {
                    Some(pid) => write!(f, "open in {what} (process {pid})"),
                    None => write!(f, "open in {what}"),
                }
            }
        }
    }
}

/// One claimed folder: who has it in this process, and the lock that
/// keeps every other process off it.
struct Claim {
    holder: Holder,
    /// `None` where the folder would not take a lock file - one that
    /// cannot be written - which costs the guard, not the open.
    _lock: Option<lock::ProjectLock>,
}

/// The project folders open on this machine and who has each, shared
/// between a window and the API it embeds, so neither opens a folder the
/// other is editing and saves over its work (audit 2026-09-23, #5). Cheap
/// to clone; every clone is the same register.
///
/// Each claimed folder is also locked against every other process
/// ([`lock::ProjectLock`]): a second window, `concat --mcp` working on its
/// own, the CLI. The lock goes with the claim, and with the process if it
/// dies, so a crash leaves a folder the next opener takes over.
#[derive(Clone, Default)]
pub struct OpenProjects(Arc<Mutex<BTreeMap<String, Claim>>>);

impl OpenProjects {
    /// Claims `path` for `holder`. Refused, naming who has it, when the
    /// other side of this process does or another process does; claiming
    /// again what one already holds is fine.
    pub fn claim(&self, path: &str, holder: Holder) -> Result<(), Refusal> {
        let key = key_of(path);
        let mut open = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match open.get(&key) {
            Some(claim) if claim.holder != holder => Err(Refusal::Here(claim.holder)),
            Some(_) => Ok(()),
            None => {
                let role = match holder {
                    Holder::Window => "window",
                    Holder::Api => "api",
                };
                let lock = match lock::ProjectLock::acquire(Path::new(path), role) {
                    Ok(lock) => Some(lock),
                    Err(lock::LockError::Held(owner)) => return Err(Refusal::Elsewhere(owner)),
                    // A folder that will not take the file: a read-only
                    // one, which nobody can save over anyway.
                    Err(lock::LockError::Io(_)) => None,
                };
                open.insert(
                    key,
                    Claim {
                        holder,
                        _lock: lock,
                    },
                );
                Ok(())
            }
        }
    }

    /// Gives `path` back, whoever had it.
    pub fn release(&self, path: &str) {
        let key = key_of(path);
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&key);
    }

    /// Who has `path` open, if anyone.
    pub fn holder(&self, path: &str) -> Option<Holder> {
        let key = key_of(path);
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&key)
            .map(|claim| claim.holder)
    }
}

/// The dispatcher: the open sessions and the services behind them.
pub struct Api {
    dirs: AppDirs,
    /// Open projects by canonical folder path.
    sessions: BTreeMap<String, Session>,
    /// Where this API may write: a created project, an instantiated
    /// template, an export or a preview file lands under one of these.
    /// Empty means anywhere, for the process's own owner at a terminal.
    roots: Vec<PathBuf>,
    /// Which project folders are open on this machine, across this API
    /// and a window it is embedded in.
    open: OpenProjects,
    titles: Titles,
    cutouts: Arc<Cutouts>,
    brushes: Arc<Brushes>,
    stabilizers: Arc<Stabilizers>,
    monitor: Monitor,
    exporter: Exporter,
    /// The exports waiting for that slot.
    queue: Arc<exports::Queue>,
    /// Raised while a thread asks the encoders what they take.
    asking_codecs: Arc<std::sync::atomic::AtomicBool>,
    events: EventSink,
    jobs: Jobs,
    /// Every job's last known state and each running one's stop flag, fed
    /// by the events on their way to `events`.
    book: Arc<job::Book>,
    /// [`VersionInfo::capabilities`], in the order they were added.
    capabilities: Vec<String>,
    /// The speech model, kept loaded between transcriptions.
    transcriber: Arc<concat_speech::Transcriber>,
    /// Which `transcript.find` it hears for just now.
    hears: transcript::Hears,
    /// The reading-aloud model, kept loaded between readings.
    speech: Arc<concat_speech::Speech>,
    /// The one-at-a-time slot reversed copies are written through.
    reversers: Arc<concat_host::Reversers>,
    /// The same for copies with the frames between.
    smoothers: Arc<concat_host::Smoothers>,
    /// The one-at-a-time slot voices are set apart through.
    splitters: Arc<Splitters>,
    /// The job each sound was last fetched by, so asking for one that is
    /// still coming joins it rather than writing the same file twice.
    fetching: BTreeMap<String, Started>,
    /// The stop flags of the looks for heads and of the followings.
    looking: BTreeMap<String, Arc<std::sync::atomic::AtomicBool>>,
}

/// A way to stop the jobs of one [`Api`] from any thread, without waiting
/// for its thread to be free: what a server that is shutting down calls
/// before it waits for that thread. Cheap to clone.
#[derive(Clone)]
pub struct Stopper {
    book: Arc<job::Book>,
    cutouts: Arc<Cutouts>,
    brushes: Arc<Brushes>,
}

impl Stopper {
    /// How many jobs this API started are running now: what a stop would
    /// cancel, for a front end that asks before it stops them.
    pub fn running(&self) -> usize {
        self.book.running()
    }

    /// Asks every job this API started to stop at its next frame - its
    /// own and no other, even where the export slot is shared with a
    /// window. Each then ends with [`ErrorCode::Cancelled`]. How many
    /// were running.
    pub fn cancel_all(&self) -> usize {
        let running = self.book.cancel_all();
        if running > 0 {
            // A job still finding masks is in the analysis, not the
            // render; the analysis is this API's own.
            self.cutouts.cancel();
            self.brushes.cancel();
        }
        running
    }
}

impl Api {
    /// An API over this machine's app directories, reporting its jobs
    /// through `events`.
    pub fn new(events: EventSink) -> Result<Api, String> {
        Ok(Api::with_dirs(AppDirs::locate()?, events))
    }

    /// An API over the given directories: a test's scratch, or an embedder
    /// with a home of its own.
    pub fn with_dirs(dirs: AppDirs, events: EventSink) -> Api {
        let book = Arc::new(job::Book::default());
        let events: EventSink = {
            let book = Arc::clone(&book);
            Arc::new(move |event: Event| {
                book.record(&event);
                events(event);
            })
        };
        Api {
            book,
            titles: Titles::new(&dirs),
            cutouts: Arc::new(Cutouts::new(&dirs.data)),
            brushes: Arc::new(Brushes::new(&dirs.data)),
            stabilizers: Arc::new(Stabilizers::new()),
            monitor: Monitor::new(),
            exporter: Exporter::new(),
            queue: Arc::default(),
            asking_codecs: Arc::default(),
            sessions: BTreeMap::new(),
            roots: Vec::new(),
            open: OpenProjects::default(),
            events,
            jobs: Jobs::default(),
            dirs,
            capabilities: CAPABILITIES.iter().map(|name| (*name).to_owned()).collect(),
            transcriber: Arc::new(concat_speech::Transcriber::new()),
            hears: transcript::Hears::default(),
            speech: Arc::new(concat_speech::Speech::new()),
            reversers: Arc::new(concat_host::Reversers::new()),
            smoothers: Arc::new(concat_host::Smoothers::new()),
            splitters: Arc::new(Splitters::new()),
            fetching: BTreeMap::new(),
            looking: BTreeMap::new(),
        }
    }

    /// Puts the packages the person imported beside the built-in ones, for
    /// the whole process: for a transport with no window to have done it.
    /// The ones that would not load come back, in words.
    pub fn install_packages(&self) -> Vec<String> {
        Catalogue::install(&concat_effects::Sources {
            own: &self.dirs.effects(),
            library: &concat_host::packs::effects(&self.dirs),
            carried: None,
            recalled: &concat_host::packs::recalled(&self.dirs),
        })
        .all()
        .map(ToString::to_string)
        .collect()
    }

    /// The directories this API works under.
    pub fn dirs(&self) -> &AppDirs {
        &self.dirs
    }

    /// Adds a name to [`VersionInfo::capabilities`]: what the transport
    /// or embedder around this API serves that the API cannot know of
    /// itself, such as the sockets it is listening on. A name already
    /// there is not repeated.
    pub fn add_capability(&mut self, name: &str) {
        if !self.capabilities.iter().any(|known| known == name) {
            self.capabilities.push(name.to_owned());
        }
    }

    /// What stops this API's jobs from another thread; see [`Stopper`].
    pub fn stopper(&self) -> Stopper {
        Stopper {
            book: Arc::clone(&self.book),
            cutouts: Arc::clone(&self.cutouts),
            brushes: Arc::clone(&self.brushes),
        }
    }

    /// [`Request::ExportStatus`].
    pub fn job_status(&mut self, job: &str) -> Result<JobStatus, ApiError> {
        self.jobs.reap(&self.book);
        self.book.status(job).ok_or_else(|| {
            ApiError::new(
                ErrorCode::NotFound,
                format!("no job {job}: it never ran, or ended long ago"),
            )
        })
    }

    /// The export slot, for an embedder that shares it with a window.
    pub fn exporter(&self) -> Exporter {
        self.exporter.clone()
    }

    /// Takes an embedder's export slot in place of its own, so "one export
    /// at a time" holds across a window and this API together.
    pub fn share_exporter(&mut self, exporter: Exporter) {
        self.exporter = exporter;
    }

    /// Takes an embedder's register of open projects in place of its own,
    /// so a folder the window has open is refused here, and the other way
    /// round.
    pub fn share_open_projects(&mut self, open: OpenProjects) {
        self.open = open;
    }

    /// Confines every write to `roots`: from here on a created project, an
    /// instantiated template, an export and a preview file must land under
    /// one of them, and any other path is `refused`. Reads - a probe, a
    /// project opened by path - are not confined. An empty list confines
    /// nothing, which is right for the process's own owner at a terminal
    /// and wrong for a socket.
    pub fn restrict_writes_to(&mut self, roots: Vec<PathBuf>) {
        self.roots = roots
            .into_iter()
            .map(|root| root.canonicalize().unwrap_or(root))
            .collect();
    }

    /// The roots writes are confined to; empty when they are not.
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// `path` as somewhere this API may write, or why not.
    fn writable(&self, path: &str) -> Result<(), ApiError> {
        if self.roots.is_empty() {
            return Ok(());
        }
        let outside = || {
            let roots = self
                .roots
                .iter()
                .map(|root| root.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            ApiError::new(
                ErrorCode::Refused,
                format!("{path} is outside where this API writes ({roots})"),
            )
        };
        let given = Path::new(path);
        // A `..` past the part of the path that exists cannot be resolved
        // and would walk out of a root on paper while staying under it in
        // this check; there is no reason a caller needs one.
        if given
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
        {
            return Err(outside());
        }
        let target = resolved(given);
        if self.roots.iter().any(|root| target.starts_with(root)) {
            Ok(())
        } else {
            Err(outside())
        }
    }

    /// How many jobs are still running.
    pub fn running(&mut self) -> usize {
        self.jobs.reap(&self.book);
        self.jobs.running.len()
    }

    /// Waits for every running job to end. A transport calls this before
    /// it exits, so an export begun on its last line still finishes.
    pub fn finish(&mut self) {
        self.jobs.finish();
    }

    /// Runs one request. The response is what the request is worth; a job
    /// it begins reports through the sink from then on.
    pub fn dispatch(&mut self, request: Request) -> Response {
        match self.begin(request) {
            Begun::Ended(response) => response,
            Begun::Rest(rest) => rest(),
        }
    }

    /// [`Api::dispatch`] for an embedder that shares one API between
    /// threads behind a lock. A request that only reads a file or draws a
    /// frame can take seconds; it comes back as [`Begun::Rest`], to be done
    /// with the API already let go, so an edit never waits behind the
    /// timeline's pictures. Every other request is done here.
    pub fn begin(&mut self, request: Request) -> Begun {
        self.jobs.reap(&self.book);
        if !stands_apart(&request) {
            return Begun::Ended(self.run(request).into());
        }
        match self.apart(request) {
            Ok(work) => Begun::Rest(Box::new(move || work().into())),
            Err(error) => Begun::Ended(Response::Error(error)),
        }
    }

    /// What is left of a request that [`stands_apart`] once the API has said
    /// what it knows: work that owns all it needs.
    fn apart(&self, request: Request) -> Result<Work, ApiError> {
        Ok(match request {
            Request::MediaProbe { path } => {
                Box::new(move || Ok(Reply::Media(media::probe(&path).map_err(ApiError::failed)?)))
            }
            Request::MediaFilmstrip {
                file,
                from,
                to,
                count,
                height,
            } => Box::new(move || Ok(Reply::Picture(filmstrip(&file, from, to, count, height)?))),
            Request::MediaPeaks {
                path,
                file,
                stream,
                per_second,
            } => {
                let project = match path.as_deref() {
                    Some(path) => Some(self.session(path)?.path().to_owned()),
                    None => None,
                };
                Box::new(move || {
                    Ok(Reply::Peaks(peaks(
                        &file,
                        stream,
                        project.as_deref(),
                        per_second,
                    )?))
                })
            }
            Request::ClipsLoudness { path, clip_ids } => {
                let work = self.loudness_work(&path, &clip_ids)?;
                Box::new(move || Ok(Reply::Loudness(work()?)))
            }
            Request::PreviewFrame {
                path,
                time,
                output,
                width,
                height,
            } => {
                let size = width.zip(height);
                match output {
                    Some(output) => {
                        let work = self.frame_work(&path, time, output, size)?;
                        Box::new(move || Ok(Reply::Written(work()?)))
                    }
                    None => {
                        let shot = self.shot(&path, time, size)?;
                        Box::new(move || Ok(Reply::Picture(shot.picture()?)))
                    }
                }
            }
            Request::ProjectCover {
                path,
                output,
                width,
                height,
            } => {
                let work = self.cover_work(&path, output, width.zip(height))?;
                Box::new(move || Ok(Reply::Written(work()?)))
            }
            _ => return Err(ApiError::failed("this request is not one to do apart")),
        })
    }

    fn run(&mut self, request: Request) -> Result<Reply, ApiError> {
        let view = |view: EditorView| Ok(Reply::View(Box::new(view)));
        match request {
            Request::Version => Ok(Reply::Version(self.version())),
            Request::ProjectCreate {
                location,
                name,
                video,
            } => view(self.create(&location, &name, video.unwrap_or_default())?),
            Request::ProjectOpen { path } => view(self.open(&path)?),
            Request::ProjectClose { path, save } => {
                self.close(&path, save)?;
                Ok(Reply::Done(Done {}))
            }
            Request::ProjectList => Ok(Reply::Projects(self.recents())),
            Request::ProjectGet { path } => view(view_of(self.session(&path)?, None)),
            Request::ProjectDocument { path } => Ok(Reply::Document(document_json(
                &self.session(&path)?.document(),
            ))),
            Request::ProjectSave { path, name } => {
                self.save(&path, name.as_deref())?;
                Ok(Reply::Done(Done {}))
            }
            Request::VersionsKeep { path, name } => {
                let session = self.session(&path)?;
                keep_version(session, &name, false)?;
                Ok(Reply::Versions(versions::list(Path::new(session.path()))))
            }
            Request::VersionsList { path } => {
                let session = self.session(&path)?;
                Ok(Reply::Versions(versions::list(Path::new(session.path()))))
            }
            Request::VersionsRestore { path, id } => {
                let session = self.session_mut(&path)?;
                let root = PathBuf::from(session.path());
                let kept = versions::read(&root, &id).map_err(ApiError::failed)?;
                let already = versions::list(&root).first().is_some_and(|newest| {
                    versions::read(&root, &newest.id)
                        .is_ok_and(|newest| newest.same_content(&session.document()))
                });
                if !already && !kept.same_content(&session.document()) {
                    keep_version(session, "", true)?;
                }
                session.go_back_to(&kept).map_err(ApiError::failed)?;
                view(view_of(session, None))
            }
            Request::VersionsRemove { path, id } => {
                let root = PathBuf::from(self.session(&path)?.path());
                versions::remove(&root, &id).map_err(ApiError::failed)?;
                Ok(Reply::Versions(versions::list(&root)))
            }
            Request::ProjectSetVideo { path, video } => {
                let frame = video.doc().map_err(ApiError::invalid)?;
                let session = self.session(&path)?;
                let sequence = session.showing().ok_or_else(|| {
                    ApiError::new(ErrorCode::Refused, "There is no timeline open")
                })?;
                view(self.apply_doc(&path, DocCommand::SetTimelineVideo { sequence, frame })?)
            }
            Request::EditApply {
                path,
                command,
                gesture,
            } => view(self.apply_within(&path, gesture.as_deref(), *command)?),
            Request::EditUndo { path } => {
                let session = self.session_mut(&path)?;
                session.undo();
                view(view_of(session, None))
            }
            Request::EditRedo { path } => {
                let session = self.session_mut(&path)?;
                session.redo();
                view(view_of(session, None))
            }
            Request::MediaImport { path, file } => view(self.import(&path, &file)?),
            Request::CatalogueList { kind } => Ok(Reply::Packages(catalogue(kind.as_deref())?)),
            Request::TemplateList => Ok(Reply::Templates(templates::list(&self.dirs.config))),
            Request::FontsList { text } => Ok(Reply::Fonts(self.fonts(text.as_deref()))),
            Request::FontsImport { file } => Ok(Reply::Fonts(self.import_font(&file)?)),
            Request::TitlesPresets { text } => {
                Ok(Reply::TitlePresets(self.title_presets(text.as_deref())))
            }
            Request::TitlesCard { style, clear } => {
                Ok(Reply::Written(self.title_card(&style, clear)?))
            }
            Request::TitlesBeats { path, clip_id, by } => {
                Ok(Reply::Landing(Box::new(self.landing(&path, &clip_id, by)?)))
            }
            Request::ShapesList => Ok(Reply::Shapes(shape_cards())),
            Request::ProjectLook { path, tool, id } => {
                Ok(Reply::Look(self.look(&path, tool, id.as_deref())?))
            }
            Request::ProjectCheck { path } => Ok(Reply::Suggestions(self.check(&path)?)),
            Request::ClipsBounds { path } => Ok(Reply::Bounds(self.bounds(&path)?)),
            Request::TemplateInstantiate {
                template,
                location,
                name,
                fills,
            } => view(self.instantiate(&template, &location, &name, fills)?),
            Request::TemplateSave { path, name } => {
                Ok(Reply::Template(self.save_template(&path, &name)?))
            }
            Request::ExportRun { path, spec } => Ok(Reply::Started(self.export(&path, &spec)?)),
            Request::ExportPlan { path, spec } => Ok(Reply::Plan(self.plan(&path, &spec)?.said)),
            Request::ExportTargets => Ok(Reply::Targets(exports::targets())),
            Request::ExportCodecs {
                width,
                height,
                rate_num,
                rate_den,
            } => {
                let size = checked_size(width.unwrap_or(1080), height.unwrap_or(1920))?;
                let (num, den) = (rate_num.unwrap_or(30), rate_den.unwrap_or(1));
                checked_rate(num, den)?;
                let rate = concat_core::time::FrameRate::checked(num, den)
                    .ok_or_else(|| ApiError::invalid(format!("{num}/{den} is no frame rate")))?;
                Ok(Reply::Codecs(exports::codecs(
                    size,
                    rate,
                    self.exporter.is_busy(),
                    &self.asking_codecs,
                )))
            }
            Request::ExportList => Ok(Reply::Jobs(self.exports())),
            Request::CaptionsTranscribe {
                path,
                clip_id,
                model,
                language,
            } => Ok(Reply::Started(
                self.transcribe(&path, &clip_id, model, language)?,
            )),
            Request::BeatsFind {
                path,
                clip_id,
                watch,
            } => Ok(Reply::Started(self.find_beats(&path, &clip_id, watch)?)),
            Request::HitsFind { path, clip_id } => {
                Ok(Reply::Started(self.find_hits(&path, &clip_id)?))
            }
            Request::EffectsReact {
                path,
                clip_id,
                entry,
                key,
                react,
            } => view(self.react(&path, &clip_id, entry, &key, &react)?),
            Request::ClipsBoomerang {
                path,
                clip_id,
                file,
                source_start,
                covered,
                out,
                back,
            } => {
                view(self.boomerang(&path, &clip_id, &file, source_start, covered, &out, &back)?)
            }
            Request::LooksImport { file } => {
                concat_effects::looks::import(&self.dirs.effects(), Path::new(&file))
                    .map_err(ApiError::invalid)?;
                if let Some(refused) = self.install_packages().first() {
                    return Err(ApiError::invalid(refused.clone()));
                }
                Ok(Reply::Packages(catalogue(Some("filter"))?))
            }
            Request::ClipsScenes { path, clip_id } => {
                Ok(Reply::Started(self.find_scenes(&path, &clip_id)?))
            }
            Request::ClipsHeads { path, clip_id } => {
                Ok(Reply::Started(self.find_heads(&path, &clip_id)?))
            }
            Request::HeadsCancel { job } => {
                self.cancel_heads(&job)?;
                Ok(Reply::Done(Done {}))
            }
            Request::ClipsTrack {
                path,
                clip_id,
                target,
                at,
                fixes,
                space,
            } => Ok(Reply::Started(
                self.track_clip(&path, &clip_id, &target, at, &fixes, space)?,
            )),
            Request::TrackCancel { job } => {
                self.cancel_heads(&job)?;
                Ok(Reply::Done(Done {}))
            }
            Request::BridgeRun {
                path,
                actions,
                dry_run,
            } => Ok(Reply::Bridge(self.bridge(&path, &actions, dry_run)?)),
            Request::CutoutPaint {
                path,
                clip_id,
                tool,
                size,
                points,
                at,
                subject,
            } => view(self.paint_cutout(
                &path,
                &clip_id,
                &brush::Dab {
                    tool,
                    size,
                    points,
                    at,
                    subject,
                },
            )?),
            Request::CutoutTune {
                path,
                clip_id,
                strokes,
                feather,
                subject,
            } => view(self.tune_cutout(&path, &clip_id, strokes, feather, subject)?),
            Request::CutoutPrepare { path } => Ok(Reply::Started(self.prepare_cutouts(&path)?)),
            Request::CutoutCancel { job } => {
                self.cancel_cutouts(&job)?;
                Ok(Reply::Done(Done {}))
            }
            Request::StabilizePrepare { path, retry } => {
                Ok(Reply::Started(self.prepare_steadies(&path, retry)?))
            }
            Request::StabilizeStatus { path } => Ok(Reply::Steadies(self.steadies(&path)?)),
            Request::VoicePrepare { path } => Ok(Reply::Started(self.prepare_voices(&path)?)),
            Request::BridgePrepare { path, actions } => {
                Ok(Reply::Started(self.prepare_bridge(&path, &actions)?))
            }
            Request::BridgeCancel { job }
            | Request::StabilizeCancel { job }
            | Request::VoiceCancel { job }
            | Request::SoundsCancel { job }
            | Request::DuckCancel { job }
            | Request::HitsCancel { job } => {
                self.stop(&job)?;
                Ok(Reply::Done(Done {}))
            }
            Request::SoundsList => Ok(Reply::Sounds(self.sounds())),
            Request::SoundsKeep { file, name } => Ok(Reply::Sounds(self.keep_sound(&file, name)?)),
            Request::SoundsDrop { id } => Ok(Reply::Sounds(self.drop_sound(&id)?)),
            Request::SoundsRefresh => Ok(Reply::Started(self.refresh_sounds()?)),
            Request::SoundsFetch { id } => Ok(Reply::Started(self.fetch_sound(&id)?)),
            Request::SoundsPlace {
                path,
                id,
                start,
                track_id,
            } => view(self.place_sound(&path, &id, start, track_id.as_deref())?),
            Request::DuckFind {
                path,
                clip_ids,
                voice_ids,
            } => Ok(Reply::Started(
                self.find_speech(&path, &clip_ids, &voice_ids)?,
            )),
            Request::DuckLay {
                path,
                clip_ids,
                voice_ids,
                level,
                fade,
            } => view(self.duck(&path, &clip_ids, &voice_ids, level, fade)?),
            Request::ClipsSeparate {
                path,
                clip_ids,
                subject,
                front,
                back,
            } => view(self.separate(&path, &clip_ids, subject, &front, &back)?),
            Request::ClipsSmooth { path, clip_id } => {
                Ok(Reply::Started(self.smooth(&path, &clip_id)?))
            }
            Request::ClipsUseSmooth {
                path,
                clip_id,
                file,
                source_start,
                covered,
            } => view(self.use_smooth(&path, &clip_id, &file, source_start, covered)?),
            Request::SmoothCancel { job } => {
                self.cancel_smooth(&job)?;
                Ok(Reply::Done(Done {}))
            }
            Request::ClipsShapeSpeed {
                path,
                clip_ids,
                curve,
            } => view(self.shape_speed(&path, &clip_ids, &curve)?),
            Request::BeatsLay {
                path,
                clip_id,
                beats,
                plan,
            } => view(self.lay_beats(&path, &clip_id, &beats, &plan)?),
            Request::CaptionsPlace {
                path,
                clip_id,
                segments,
                placement,
                size,
                style,
                layout,
            } => view(self.place_captions(
                &path,
                &clip_id,
                &segments,
                CaptionLayout {
                    placement: placement.as_deref(),
                    size: size.as_deref(),
                    style: style.as_deref(),
                    layout,
                },
            )?),
            Request::CaptionsStyles { language } => Ok(Reply::CaptionStyles(
                self.caption_styles(language.as_deref().unwrap_or("en")),
            )),
            Request::CaptionsImport {
                path,
                file,
                placement,
                size,
            } => view(self.import_captions(&path, &file, placement.as_deref(), size.as_deref())?),
            Request::CaptionsList { path, lane_id } => Ok(Reply::Captions(
                self.list_captions(&path, lane_id.as_deref())?,
            )),
            Request::CaptionsEdit { path, edits } => Ok(Reply::CaptionsEdited(Box::new(
                self.edit_captions(&path, &edits)?,
            ))),
            Request::TranscriptFind { path, hearing } => {
                Ok(Reply::Started(self.find_transcript(&path, &hearing)?))
            }
            Request::TranscriptCancel { job } => {
                self.cancel_transcript(&job)?;
                Ok(Reply::Done(Done {}))
            }
            Request::TranscriptGet {
                path,
                hearing,
                pause,
            } => Ok(Reply::Transcript(Box::new(
                self.transcript(&path, &hearing, &pause)?,
            ))),
            Request::TranscriptCut {
                path,
                hearing,
                pause,
                cut,
            } => Ok(Reply::TranscriptCut(Box::new(
                self.cut_transcript(&path, &hearing, &pause, &cut)?,
            ))),
            Request::CaptionsCancel { job } => {
                self.cancel_transcription(&job)?;
                Ok(Reply::Done(Done {}))
            }
            Request::ModelsList => Ok(Reply::Models(self.models()?)),
            Request::ModelsDownload { kind, id } => {
                Ok(Reply::Started(self.download_model(&kind, id)?))
            }
            Request::ModelsDelete { kind, id } => {
                self.delete_model(&kind, &id)?;
                Ok(Reply::Done(Done {}))
            }
            Request::SpeechSpeak {
                path,
                text,
                model,
                voice,
                speed,
            } => Ok(Reply::Started(
                self.speak(&path, text, model, voice, speed)?,
            )),
            Request::SpeechCancel { job } => {
                self.cancel_reading(&job)?;
                Ok(Reply::Done(Done {}))
            }
            Request::ClipsFreeze {
                path,
                clip_id,
                time,
                duration,
            } => view(self.freeze(&path, &clip_id, time, duration)?),
            Request::ClipsReplace {
                path,
                clip_id,
                file,
            } => view(self.replace(&path, &clip_id, &file)?),
            Request::ClipsReverse { path, clip_id } => {
                Ok(Reply::Started(self.reverse(&path, &clip_id)?))
            }
            Request::ClipsUseReversed {
                path,
                clip_id,
                file,
                source_start,
                covered,
            } => view(self.use_reversed(&path, &clip_id, &file, source_start, covered)?),
            Request::ReverseCancel { job } => {
                self.cancel_reverse(&job)?;
                Ok(Reply::Done(Done {}))
            }
            Request::ExportCancel { job } => {
                self.cancel(&job)?;
                Ok(Reply::Done(Done {}))
            }
            Request::ExportStatus { job } => Ok(Reply::Job(self.job_status(&job)?)),
            request @ (Request::MediaProbe { .. }
            | Request::MediaFilmstrip { .. }
            | Request::MediaPeaks { .. }
            | Request::ClipsLoudness { .. }
            | Request::PreviewFrame { .. }
            | Request::ProjectCover { .. }) => self.apart(request)?(),
        }
    }

    /// [`Request::Version`].
    pub fn version(&self) -> VersionInfo {
        VersionInfo {
            api_version: API_VERSION.to_owned(),
            concat: env!("CARGO_PKG_VERSION").to_owned(),
            dirs: Dirs::from(&self.dirs),
            capabilities: {
                let mut capabilities = self.capabilities.clone();
                if self.monitor.has_gpu() {
                    capabilities.push("gpu".to_owned());
                }
                capabilities
            },
        }
    }

    /// [`Request::ProjectCreate`]: the folder, its manifest, and a session
    /// on it, remembered in recents like a project the window made.
    pub fn create(
        &mut self,
        location: &str,
        name: &str,
        video: VideoSettings,
    ) -> Result<EditorView, ApiError> {
        self.writable(location)?;
        let frame = video.doc().map_err(ApiError::invalid)?;
        let info = projects::create(
            location,
            name,
            video.width,
            video.height,
            video.rate_num,
            video.rate_den,
            video.canvas_rgba().map_err(ApiError::invalid)?,
        )
        .map_err(ApiError::failed)?;
        let path = info.path.clone();
        let view = self.adopt(info)?;
        // The colour the timeline is output in is the document's, not the
        // manifest's.
        if frame.color != dm::ColorSpace::Sdr
            && let Some(sequence) = self.session(&path)?.showing()
        {
            return self.apply_doc(&path, DocCommand::SetTimelineVideo { sequence, frame });
        }
        Ok(view)
    }

    /// [`Request::ProjectOpen`].
    pub fn open(&mut self, path: &str) -> Result<EditorView, ApiError> {
        let key = key_of(path);
        if let Some(session) = self.sessions.get(&key) {
            return Ok(view_of(session, None));
        }
        let info = projects::open(path).map_err(ApiError::failed)?;
        self.adopt(info)
    }

    /// Opens a session on a project the host just described and puts it at
    /// the front of the recents list.
    fn adopt(&mut self, info: ProjectInfo) -> Result<EditorView, ApiError> {
        if let Err(refusal) = self.open.claim(&info.path, Holder::Api) {
            // A window holding it is the case an agent meets: say how to
            // go through that window instead of around it.
            let how = match &refusal {
                Refusal::Elsewhere(owner) if owner.role == "window" => {
                    ". To work on it from an agent, turn on Settings > Automation in that window and run the agent with `concat --mcp window`; the project on screen stays the window's until live mode lands"
                }
                Refusal::Elsewhere(_) => ". Close it there first",
                Refusal::Here(_) => "",
            };
            return Err(ApiError::new(
                ErrorCode::Refused,
                format!("{} is {refusal}{how}", info.path),
            ));
        }
        let session = match Session::open_info(&info) {
            Ok(session) => session,
            Err(error) => {
                self.open.release(&info.path);
                return Err(ApiError::failed(error));
            }
        };
        // Recents are a convenience for the launch screen; a machine whose
        // config folder cannot be written still edits.
        let _ = projects::remember(&self.dirs.config, &info);
        let view = view_of(&session, None);
        self.sessions.insert(key_of(&info.path), session);
        Ok(view)
    }

    /// [`Request::ProjectClose`].
    pub fn close(&mut self, path: &str, save: bool) -> Result<(), ApiError> {
        if save {
            self.save(path, None)?;
        }
        let closed = self
            .sessions
            .remove(&key_of(path))
            .map(drop)
            .ok_or_else(|| not_open(path));
        if closed.is_ok() {
            self.open.release(path);
        }
        closed
    }

    /// The graphics adapter `preview.frame` draws on, as its back end and
    /// its name, or None when it draws on the processor.
    pub fn adapter(&self) -> Option<(String, String)> {
        self.monitor.adapter()
    }

    /// [`Request::ProjectList`].
    pub fn recents(&self) -> Vec<ProjectInfo> {
        projects::list(&self.dirs.config)
    }

    /// [`Request::ProjectSave`].
    pub fn save(&mut self, path: &str, name: Option<&str>) -> Result<(), ApiError> {
        self.session_mut(path)?.save(name).map_err(ApiError::failed)
    }

    /// [`Request::EditApply`], as a step of its own.
    pub fn apply(&mut self, path: &str, command: Command) -> Result<EditorView, ApiError> {
        self.apply_within(path, None, command)
    }

    /// [`Request::EditApply`]: one move of `gesture`, when it names one.
    pub fn apply_within(
        &mut self,
        path: &str,
        gesture: Option<&str>,
        command: Command,
    ) -> Result<EditorView, ApiError> {
        // A cover of a picture is a still of the bin: added first, when it
        // is not there, then named.
        if let Command::SetCover {
            cover: Some(wire::Cover::Picture { path: file }),
        } = &command
        {
            let held = self
                .session(path)?
                .document()
                .media
                .iter()
                .any(|(_, media)| media.path == *file);
            if !held {
                let media = media::probe(file).map_err(ApiError::failed)?.to_new_media();
                self.apply_doc(path, DocCommand::AddMedia { media })?;
            }
        }
        let document = self.session(path)?.document();
        let command = wire::to_doc(&document, &command).map_err(ApiError::invalid)?;
        let session = self.session_mut(path)?;
        let change = session.apply_within(gesture, &command).map_err(refused)?;
        Ok(view_of(session, change.applied.created))
    }

    /// Applies one of the document's own commands.
    pub fn apply_doc(&mut self, path: &str, command: DocCommand) -> Result<EditorView, ApiError> {
        let session = self.session_mut(path)?;
        let change = session.apply(&command).map_err(refused)?;
        Ok(view_of(session, change.applied.created))
    }

    /// Probes `file` and adds it to the bin of the project at `path`.
    pub fn import(&mut self, path: &str, file: &str) -> Result<EditorView, ApiError> {
        let media = media::probe(file).map_err(ApiError::failed)?.to_new_media();
        self.apply_doc(path, DocCommand::AddMedia { media })
    }

    /// [`Request::TemplateInstantiate`].
    pub fn instantiate(
        &mut self,
        template: &str,
        location: &str,
        name: &str,
        fills: Vec<Fill>,
    ) -> Result<EditorView, ApiError> {
        self.writable(location)?;
        // Every file is probed before anything is made, so a bad path
        // refuses the whole request rather than leaving a folder behind.
        let fills = fills
            .into_iter()
            .map(|fill| {
                Ok(SlotFill {
                    media_id: fill.media_id.parse().map_err(|error| {
                        ApiError::invalid(format!("{:?} is no file's id: {error}", fill.media_id))
                    })?,
                    item: media::probe(&fill.file)
                        .map_err(ApiError::failed)?
                        .to_new_media(),
                })
            })
            .collect::<Result<Vec<SlotFill>, ApiError>>()?;
        let info =
            templates::instantiate(template, location, name, fills).map_err(ApiError::failed)?;
        self.adopt(info)
    }

    /// [`Request::TemplateSave`].
    pub fn save_template(
        &mut self,
        path: &str,
        name: &str,
    ) -> Result<concat_host::templates::TemplateInfo, ApiError> {
        let session = self.session(path)?;
        templates::save(
            &self.dirs.config,
            &session.document(),
            &session.frame(),
            session.path(),
            name,
        )
        .map_err(ApiError::failed)
    }

    /// [`Request::ExportRun`]: what the window's Export sheet does, in its
    /// order, on a thread of its own. Masks first, because the frame loop
    /// reads whatever is in the project's cache and draws the picture as
    /// shot where there is none; then the render, with the titles already
    /// painted here and rejoining the clip list as stills.
    pub fn export(&mut self, path: &str, spec: &ExportSpec) -> Result<Started, ApiError> {
        self.writable(&spec.output)?;
        let session = self.session(path)?;
        let document = session.document();
        if document.showing_end().display_seconds() <= 0.0 {
            return Err(ApiError::new(
                ErrorCode::Refused,
                "There is nothing on the timeline to export",
            ));
        }
        let exports::Planned {
            host: host_spec,
            said,
        } = self.plan(path, spec)?;
        let (width, height) = (said.width, said.height);
        let (rate_num, rate_den) = (said.rate_num, said.rate_den);

        let project_path = session.path().to_owned();
        let project_dir = PathBuf::from(&project_path);
        let masks: Vec<(String, AnalyseRequest)> = Cutouts::requests(&document, &project_dir)
            .into_iter()
            .filter(|(_, request)| Cutouts::outstanding(request) != 0)
            .collect();
        let regions: Vec<(String, RegionRequest)> = RegionRequest::all(&document, &project_dir)
            .into_iter()
            .filter(|(_, request)| request.outstanding())
            .collect();
        let steadies: Vec<(String, StabilizeRequest)> =
            Stabilizers::requests(&document, &project_dir)
                .into_iter()
                .filter(|(_, request)| !Stabilizers::outstanding(request).is_empty())
                .collect();
        let voices: Vec<Split> = voice::outstanding(&document, &project_dir);
        // In a worker where this program serves them, as the window's own
        // exports are: a crash there is an `export.failed` for the caller,
        // not this process gone (#762). The worker paints the titles.
        let render = match concat_host::export_apart::program() {
            Some(_) => Render::Apart(Box::new(concat_host::export_apart::Order::new(
                &document,
                project_dir.clone(),
                &host_spec,
                width,
                height,
                rate_num,
                rate_den,
            ))),
            None => {
                let titles = self.title_clips(session, width, height);
                let flattened = move || {
                    let mut request =
                        export::request_for(&document, &project_dir, &host_spec, titles.clone());
                    request.width = width;
                    request.height = height;
                    request.rate_num = rate_num;
                    request.rate_den = rate_den;
                    request
                };
                Render::Here(Box::new(flattened))
            }
        };

        // In the slot now, or in the line for it. An export begun as the one
        // before it is only putting its things away joins the line too, and
        // so has its turn at once.
        let queue = Arc::clone(&self.queue);
        let mut line = queue.line();
        let waits = spec.queue.unwrap_or(false);
        let behind = line.runner.is_some() && (waits || !self.exporter.is_busy());
        let slot = if behind {
            None
        } else {
            match self.exporter.begin() {
                Ok(slot) => Some(slot),
                Err(_) if waits => None,
                Err(message) => return Err(ApiError::new(ErrorCode::Busy, message)),
            }
        };
        let started = Started {
            job: self.jobs.mint(),
            path: project_path,
            output: spec.output.clone(),
        };
        let cancel = slot
            .as_ref()
            .map_or_else(Arc::default, concat_host::jobs::Job::cancel_handle);
        let status = if slot.is_some() {
            JobStatus::running
        } else {
            JobStatus::queued
        };
        self.book.start(
            status(&started.job, &started.path, &started.output),
            Arc::clone(&cancel),
        );
        line.asked.push(started.job.clone());
        let job = ExportJob {
            name: started.job.clone(),
            path: started.path.clone(),
            render,
            width,
            height,
            codec: said.codec,
            masks,
            cutouts: Arc::clone(&self.cutouts),
            regions,
            brushes: Arc::clone(&self.brushes),
            steadies,
            stabilizers: Arc::clone(&self.stabilizers),
            voices,
            splitters: Arc::clone(&self.splitters),
            data: self.dirs.data.clone(),
            events: Arc::clone(&self.events),
        };
        let waiting = exports::Waiting { job, cancel };
        if behind && let Some(runner) = &line.runner {
            let ticket = runner.clone();
            line.waiting.push_back(waiting);
            drop(line);
            self.jobs.running.push((started.job.clone(), ticket));
            return Ok(started);
        }
        // On the scheduler's foreground lane, across the cores it grants:
        // the export takes its turn with whatever else in the process
        // computes, the window's jobs included when the API is the
        // window's own. The line is held until the ticket is in it, so the
        // runner cannot find it empty and leave before then.
        use concat_host::jobs::sched::{End, Job, Lane};
        let ticket = concat_host::jobs::scheduler().submit_then(
            Job::infallible(Lane::Foreground, {
                let (queue, exporter) = (Arc::clone(&self.queue), self.exporter.clone());
                let book = Arc::clone(&self.book);
                move |_| exports::run_line(&queue, &exporter, &book, waiting, slot)
            })
            .label("export")
            .wide(),
            |_| {},
        );
        if let Some(End::Refused(why)) = ticket.end() {
            self.book.abandon(&started.job);
            return Err(ApiError::failed(format!(
                "could not start the export: {why:?}"
            )));
        }
        line.runner = Some(ticket.clone());
        drop(line);
        self.jobs.running.push((started.job.clone(), ticket));
        Ok(started)
    }

    /// [`Request::ExportCancel`].
    pub fn cancel(&mut self, job: &str) -> Result<(), ApiError> {
        self.jobs.reap(&self.book);
        if !self.jobs.running.iter().any(|(name, _)| name == job) {
            return Err(ApiError::new(
                ErrorCode::NotFound,
                format!("no job {job} is running"),
            ));
        }
        // One still waiting ends here and now, and disturbs nothing.
        if let Some(waiting) = self.queue.leave(job) {
            waiting.job.failed(Halt::Cancelled);
            return Ok(());
        }
        // Whichever phase it is in: the analysis ahead of the render, or
        // the render itself. The job's own flag, not the slot's: the slot may
        // be a window's, with this job the next for it. The shake is measured
        // under that flag too, so a clip being measured for the preview goes on.
        self.cutouts.cancel();
        self.brushes.cancel();
        self.book.cancel(job);
        Ok(())
    }

    /// `spec` settled for the timeline of the project at `path`.
    fn plan(&self, path: &str, spec: &ExportSpec) -> Result<exports::Planned, ApiError> {
        let session = self.session(path)?;
        let length = session.document().showing_end().display_seconds();
        if length <= 0.0 {
            return Err(ApiError::new(
                ErrorCode::Refused,
                "There is nothing on the timeline to export",
            ));
        }
        exports::plan(spec, &session.frame(), length)
    }

    /// [`Request::ExportList`].
    fn exports(&mut self) -> Vec<JobStatus> {
        self.jobs.reap(&self.book);
        let mut line = self.queue.line();
        let mut known = Vec::new();
        // The ones the book has forgotten are forgotten here too.
        line.asked.retain(|job| match self.book.status(job) {
            Some(status) => {
                known.push(status);
                true
            }
            None => false,
        });
        known
    }

    /// [`Request::ClipsBounds`]: each title's and shape's block as the
    /// painter left it at the timeline's own size, in fractions of it.
    fn bounds(&self, path: &str) -> Result<Vec<ClipBounds>, ApiError> {
        let session = self.session(path)?;
        let frame = session.frame();
        let (width, height) = checked_size(frame.width.get(), frame.height.get())?;
        let (w, h) = (f64::from(width), f64::from(height));
        Ok(self
            .titles
            .clips_live(&session.document(), width, height)
            .into_iter()
            // A caption drawn a word at a time is a painting a word, all
            // the one block: it is said once.
            .filter({
                let mut seen = std::collections::HashSet::new();
                move |title| seen.insert(title.clip_id)
            })
            .map(|title| ClipBounds {
                clip_id: title.clip_id.to_string(),
                width: f64::from(title.block.0) / w,
                height: f64::from(title.block.1) / h,
                offset_x: f64::from(title.offset.0) / w,
                offset_y: f64::from(title.offset.1) / h,
            })
            .collect())
    }

    /// The timeline's titles painted for a `width` × `height` frame, as
    /// the stills that stand in for them.
    fn title_clips(&self, session: &Session, width: u32, height: u32) -> Vec<ExportClip> {
        self.titles
            .clips(&session.document(), width, height)
            .into_iter()
            .map(|title| title.clip)
            .collect()
    }

    /// [`Request::PreviewFrame`] with an output: the paused monitor's true
    /// frame, to a file.
    pub fn frame(
        &mut self,
        path: &str,
        time: f64,
        output: &str,
        size: Option<(u32, u32)>,
    ) -> Result<Written, ApiError> {
        self.frame_work(path, time, output.to_owned(), size)?()
    }

    fn frame_work(
        &self,
        path: &str,
        time: f64,
        output: String,
        size: Option<(u32, u32)>,
    ) -> Result<impl FnOnce() -> Result<Written, ApiError> + Send + 'static, ApiError> {
        self.writable(&output)?;
        let shot = self.shot(path, time, size)?;
        Ok(move || {
            let pixels = shot.pixels()?;
            written(output, shot.spec.width, shot.spec.height, &pixels)
        })
    }

    /// [`Request::ProjectCover`]: the cover, to a file.
    pub fn cover(
        &mut self,
        path: &str,
        output: &str,
        size: Option<(u32, u32)>,
    ) -> Result<Written, ApiError> {
        self.cover_work(path, output.to_owned(), size)?()
    }

    fn cover_work(
        &self,
        path: &str,
        output: String,
        size: Option<(u32, u32)>,
    ) -> Result<impl FnOnce() -> Result<Written, ApiError> + Send + 'static, ApiError> {
        /// What the cover is made of.
        enum Of {
            Picture(String),
            Frame(Shot),
        }
        self.writable(&output)?;
        let session = self.session(path)?;
        let frame = session.frame();
        let (width, height) = size.unwrap_or((frame.width.get(), frame.height.get()));
        let (width, height) = checked_size(width, height)?;
        let document = session.document();
        let length = document.showing_end().display_seconds();
        let of = match document.cover.clone() {
            Some(dm::Cover::Picture { media }) => Of::Picture(
                document
                    .media
                    .get(media)
                    .map(|media| media.path.clone())
                    .ok_or_else(|| ApiError::failed("the cover's picture is not in the bin"))?,
            ),
            Some(dm::Cover::Frame { into }) => Of::Frame(self.shot(
                path,
                into.display_seconds().min(length),
                Some((width, height)),
            )?),
            _ => Of::Frame(self.shot(path, early_frame(length), Some((width, height)))?),
        };
        Ok(move || {
            let pixels = match of {
                Of::Picture(file) => picture_cover(&file, width, height)?,
                Of::Frame(shot) => shot.pixels()?,
            };
            written(output, width, height, &pixels)
        })
    }

    /// [`Request::PreviewFrame`] without one: the same frame, inline.
    pub fn picture(
        &mut self,
        path: &str,
        time: f64,
        size: Option<(u32, u32)>,
    ) -> Result<Picture, ApiError> {
        self.shot(path, time, size)?.picture()
    }

    /// The composited RGBA frame at `time`.
    #[cfg(test)]
    fn pixels(
        &self,
        path: &str,
        time: f64,
        size: Option<(u32, u32)>,
    ) -> Result<(u32, u32, Vec<u8>), ApiError> {
        let shot = self.shot(path, time, size)?;
        Ok((shot.spec.width, shot.spec.height, shot.pixels()?))
    }

    /// The frame at `time` as the edit is now, to be drawn whenever.
    fn shot(&self, path: &str, time: f64, size: Option<(u32, u32)>) -> Result<Shot, ApiError> {
        let session = self.session(path)?;
        let settings = session.frame();
        let (width, height) = size.unwrap_or((settings.width.get(), settings.height.get()));
        let (width, height) = checked_size(width, height)?;
        let mut clips = session.flattened_clips();
        // Painted at the timeline's size in memory, whatever size this
        // frame is: the compositor scales them as it scales any picture.
        clips.extend(self.title_pictures(path)?);
        Ok(Shot {
            monitor: self.monitor.clone(),
            clips: Arc::new(clips),
            spec: FrameSpec {
                time,
                width,
                height,
                moving: false,
                proxy: false,
                color_space: concat_export::ColorSpace::of(&settings.color),
                canvas: [
                    settings.canvas.r,
                    settings.canvas.g,
                    settings.canvas.b,
                    settings.canvas.a,
                ],
                nearest: false,
            },
            settings,
        })
    }

    fn session(&self, path: &str) -> Result<&Session, ApiError> {
        self.sessions
            .get(&key_of(path))
            .ok_or_else(|| not_open(path))
    }

    /// [`Request::CaptionsTranscribe`]: the clip's sound heard on the
    /// scheduler's background lane, its words coming back as an event.
    fn transcribe(
        &mut self,
        path: &str,
        clip_id: &str,
        model: String,
        language: Option<String>,
    ) -> Result<Started, ApiError> {
        let (request, project_path) = {
            let session = self.session(path)?;
            let clip = facts(&session.document(), clip_id)?;
            let media = clip
                .media
                .as_ref()
                .ok_or_else(|| ApiError::invalid(format!("clip {clip_id} has no file to hear")))?;
            let request = concat_speech::transcribe::TranscribeRequest {
                path: media.path.clone(),
                audio_stream: clip.stream,
                source_start: clip.source_start,
                window: clip.duration * clip.speed,
                language: (!concat_speech::transcribe::english_only(&model))
                    .then_some(language)
                    .flatten(),
                model_id: model,
                speech: None,
            };
            (request, session.path().to_owned())
        };
        let started = Started {
            job: self.jobs.mint(),
            path: project_path.clone(),
            output: String::new(),
        };
        let job = started.job.clone();
        let clip_id = clip_id.to_owned();
        let transcriber = Arc::clone(&self.transcriber);
        let dirs = self.dirs.clone();
        let events = Arc::clone(&self.events);
        self.background(started, "transcription", move || {
            let said = {
                let (job, path, events) = (job.clone(), project_path.clone(), Arc::clone(&events));
                move |stage: concat_speech::JobStage| {
                    let (stage, fraction) = match stage {
                        concat_speech::JobStage::Reading => ("reading", 0.0),
                        concat_speech::JobStage::Loading
                        | concat_speech::JobStage::Fetching { .. } => ("loading", 0.0),
                        concat_speech::JobStage::Working { done, .. } => ("hearing", done),
                    };
                    events(Event::CaptionsProgress {
                        job: job.clone(),
                        path: path.clone(),
                        stage: stage.to_owned(),
                        fraction,
                    });
                }
            };
            match transcriber.transcribe(&dirs, &request, said) {
                Ok(segments) => Event::CaptionsDone {
                    job,
                    path: project_path,
                    clip_id,
                    segments: segments
                        .into_iter()
                        .map(|segment| CaptionSegment {
                            start: segment.start,
                            end: segment.end,
                            text: segment.text,
                            words: (!segment.words.is_empty()).then(|| {
                                segment
                                    .words
                                    .into_iter()
                                    .map(|word| CaptionWord {
                                        start: word.start,
                                        end: word.end,
                                        text: word.text,
                                        keyword: word.keyword,
                                    })
                                    .collect()
                            }),
                        })
                        .collect(),
                },
                Err(halt) => Event::CaptionsFailed {
                    job,
                    path: project_path,
                    error: halt_error(halt, "The transcription was cancelled"),
                },
            }
        })
    }

    /// [`Request::CaptionsPlace`]: one title a caption, over the clip it
    /// was heard in, each with its words timed, in one undo step. The
    /// segments' words, where they have them, are laid into captions
    /// afresh in the style's layout, or the one asked for over it.
    fn place_captions(
        &mut self,
        path: &str,
        clip_id: &str,
        segments: &[CaptionSegment],
        layout: CaptionLayout<'_>,
    ) -> Result<EditorView, ApiError> {
        use concat_host::captions::{Heard, HeardWord, heard_cues, place_captions};
        let (offset, font_size) = caption_look(layout.placement, layout.size)?;
        let style = match layout.style {
            None => concat_host::caption_styles::classic().clone(),
            Some(id) => concat_host::caption_styles::find(&self.dirs, id).ok_or_else(|| {
                ApiError::invalid(format!(
                    "unknown caption style {id:?}: captions.styles lists them"
                ))
            })?,
        };
        let split = style.layout.with(caption_layout_change(layout.layout)?);
        let base = style.title(font_size);
        let (start, speed) = {
            let session = self.session(path)?;
            let clip = facts(&session.document(), clip_id)?;
            (clip.start, clip.speed)
        };
        // `facts` has read the id: the captions are heard in that clip.
        let clip: Option<ItemId> = clip_id.parse().ok();
        let heard: Vec<Heard> = resplit(segments, split)
            .into_iter()
            .map(|segment| Heard {
                start: segment.start,
                end: segment.end,
                text: segment.text,
                words: segment
                    .words
                    .into_iter()
                    .map(|word| HeardWord {
                        start: word.start,
                        end: word.end,
                        text: word.text,
                        keyword: word.keyword,
                    })
                    .collect(),
            })
            .collect();
        let look = (offset, font_size * style.size);
        let Some(command) =
            place_captions(heard_cues(&heard, clip, start, speed), look, Some(&base))
        else {
            return Err(ApiError::invalid("there are no words to place"));
        };
        self.apply_doc(path, command)
    }

    /// [`Request::CaptionsList`]: every caption of the timeline showing,
    /// or of one caption lane.
    fn list_captions(
        &self,
        path: &str,
        lane_id: Option<&str>,
    ) -> Result<Vec<CaptionInfo>, ApiError> {
        let document = self.session(path)?.document();
        let lane = lane_id.map(|id| lane_of(&document, id)).transpose()?;
        let Some(sequence) = document.view.showing else {
            return Ok(Vec::new());
        };
        let rows = concat_host::captions::caption_rows(&document, sequence, lane);
        Ok(rows
            .into_iter()
            .map(|row| CaptionInfo {
                id: row.id.to_string(),
                lane_id: row.lane.to_string(),
                start: row.start,
                end: row.end,
                text: row.text,
                words: row
                    .words
                    .into_iter()
                    .map(|word| CaptionWordInfo {
                        text: word.text,
                        start: word.start,
                        end: word.end,
                        keyword: word.keyword,
                    })
                    .collect(),
                keyword_color: document.items.get(row.id).and_then(|item| {
                    let dm::Content::Title(title) = &item.content else {
                        return None;
                    };
                    title.word_looks.as_ref()?.keyword.color.map(wire::hex)
                }),
                heard_in: row.heard_in.map(|clip| clip.to_string()),
            })
            .collect())
    }

    /// [`Request::CaptionsEdit`]: the edits as one undo step.
    fn edit_captions(
        &mut self,
        path: &str,
        edits: &[CaptionEditOp],
    ) -> Result<CaptionsEdited, ApiError> {
        use concat_doc::commands::CaptionEdit as E;
        let document = self.session(path)?.document();
        let one = |id: &str| -> Result<ItemId, ApiError> {
            id.parse()
                .map_err(|_| ApiError::invalid(format!("no caption {id} on the timeline")))
        };
        let many = |ids: &[String]| ids.iter().map(|id| one(id)).collect::<Result<Vec<_>, _>>();
        let edits = edits
            .iter()
            .map(|edit| {
                Ok(match edit {
                    CaptionEditOp::SetText { id, text } => E::SetText {
                        item: one(id)?,
                        text: text.clone(),
                    },
                    CaptionEditOp::Split { id, at_word } => E::Split {
                        item: one(id)?,
                        at_word: *at_word,
                    },
                    CaptionEditOp::Merge { id } => E::Merge { item: one(id)? },
                    CaptionEditOp::Shift { ids, seconds } => E::Shift {
                        items: many(ids)?,
                        by: concat_doc::TickDur::from_display_seconds(*seconds)
                            .filter(|_| seconds.is_finite())
                            .ok_or_else(|| ApiError::invalid("a shift is a number of seconds"))?,
                    },
                    CaptionEditOp::SetKeyword { id, word, on } => E::SetKeyword {
                        item: one(id)?,
                        word: *word,
                        on: *on,
                    },
                    CaptionEditOp::SetKeywordColor { color, lane_id } => E::SetKeywordColor {
                        color: color
                            .as_deref()
                            .map(wire::colour)
                            .transpose()
                            .map_err(ApiError::invalid)?,
                        lane: lane_id
                            .as_deref()
                            .map(|id| lane_of(&document, id))
                            .transpose()?,
                    },
                    CaptionEditOp::Replace {
                        find,
                        with,
                        match_case,
                        whole_word,
                        lane_id,
                    } => E::Replace {
                        find: find.clone(),
                        with: with.clone(),
                        match_case: *match_case,
                        whole_word: *whole_word,
                        lane: lane_id
                            .as_deref()
                            .map(|id| lane_of(&document, id))
                            .transpose()?,
                    },
                    CaptionEditOp::Delete { ids } => E::Delete { items: many(ids)? },
                })
            })
            .collect::<Result<Vec<_>, ApiError>>()?;
        let session = self.session_mut(path)?;
        let change = session
            .apply(&DocCommand::EditCaptions { edits })
            .map_err(refused)?;
        Ok(CaptionsEdited {
            replaced: change.applied.count.unwrap_or(0),
            view: view_of(session, change.applied.created),
        })
    }

    /// [`Request::CaptionsImport`]: a SubRip file's cues as captions where
    /// the file times them, in one undo step.
    fn import_captions(
        &mut self,
        path: &str,
        file: &str,
        placement: Option<&str>,
        size: Option<&str>,
    ) -> Result<EditorView, ApiError> {
        let look = caption_look(placement, size)?;
        let bytes = std::fs::read(file)
            .map_err(|error| ApiError::invalid(format!("could not read the subtitles: {error}")))?;
        let cues = concat_host::srt::parse(&concat_host::srt::decode(&bytes));
        let Some(command) =
            concat_host::captions::place_captions(concat_host::srt::to_captions(cues), look, None)
        else {
            return Err(ApiError::invalid("there are no subtitles in the file"));
        };
        self.apply_doc(path, command)
    }

    fn models(&self) -> Result<ModelsInfo, ApiError> {
        let heard = concat_speech::Transcriber::status(&self.dirs).map_err(ApiError::failed)?;
        let read = concat_speech::Speech::status(&self.dirs).map_err(ApiError::failed)?;
        let family = |family: concat_speech::tts::Family| match family {
            concat_speech::tts::Family::Chatterbox => "chatterbox".to_owned(),
            concat_speech::tts::Family::Kokoro => "kokoro".to_owned(),
            concat_speech::tts::Family::System => "system".to_owned(),
            concat_speech::tts::Family::Pocket => "pocket".to_owned(),
        };
        Ok(ModelsInfo {
            transcribers: heard
                .models
                .into_iter()
                .map(|model| ModelInfo {
                    id: model.id,
                    label: model.label,
                    blurb: model.blurb,
                    family: String::new(),
                    english_only: model.english_only,
                    size_bytes: model.size_bytes,
                    downloaded: model.downloaded,
                })
                .collect(),
            speech: read
                .models
                .into_iter()
                .map(|model| ModelInfo {
                    id: model.id,
                    label: model.label,
                    blurb: model.blurb,
                    family: family(model.family),
                    english_only: false,
                    size_bytes: model.size_bytes,
                    downloaded: model.downloaded,
                })
                .collect(),
            voices: read
                .voices
                .into_iter()
                .map(|voice| VoiceItem {
                    id: voice.id,
                    name: voice.name,
                    family: family(voice.family),
                })
                .collect(),
        })
    }

    /// Starts `work` on the scheduler's background lane as job `started`,
    /// its outcome the event `work` hands back.
    fn background(
        &mut self,
        started: Started,
        label: &'static str,
        work: impl FnOnce() -> Event + Send + 'static,
    ) -> Result<Started, ApiError> {
        self.stoppable(started, label, Arc::default(), work)
    }

    /// [`Api::background`] for work that watches `cancel`, which
    /// [`Api::stop`] and a [`Stopper`] raise.
    fn stoppable(
        &mut self,
        started: Started,
        label: &'static str,
        cancel: Arc<std::sync::atomic::AtomicBool>,
        work: impl FnOnce() -> Event + Send + 'static,
    ) -> Result<Started, ApiError> {
        self.book
            .start(JobStatus::running(&started.job, &started.path, ""), cancel);
        let events = Arc::clone(&self.events);
        use concat_host::jobs::sched::{End, Job, Lane};
        let ticket = concat_host::jobs::scheduler().submit_then(
            Job::infallible(Lane::Background, move |_| events(work())).label(label),
            |_| {},
        );
        if let Some(End::Refused(why)) = ticket.end() {
            self.book.abandon(&started.job);
            return Err(ApiError::failed(format!(
                "could not start the {label}: {why:?}"
            )));
        }
        self.jobs.running.push((started.job.clone(), ticket));
        Ok(started)
    }

    /// Asks a job begun with [`Api::stoppable`] to stop; it then ends in
    /// its failed event, as cancelled.
    fn stop(&mut self, job: &str) -> Result<(), ApiError> {
        self.jobs.reap(&self.book);
        if self.book.cancel(job) {
            return Ok(());
        }
        Err(ApiError::new(
            ErrorCode::NotFound,
            format!("no job {job} is running"),
        ))
    }

    /// [`Request::ModelsDownload`].
    fn download_model(&mut self, kind: &str, id: String) -> Result<Started, ApiError> {
        let speech = match kind {
            "transcriber" => false,
            "speech" => true,
            other => {
                return Err(ApiError::invalid(format!(
                    "unknown kind {other:?}: transcriber or speech"
                )));
            }
        };
        let started = Started {
            job: self.jobs.mint(),
            path: String::new(),
            output: String::new(),
        };
        let job = started.job.clone();
        let dirs = self.dirs.clone();
        let events = Arc::clone(&self.events);
        let transcriber = Arc::clone(&self.transcriber);
        let reader = Arc::clone(&self.speech);
        self.background(started, "model download", move || {
            let progress = {
                let (job, events) = (job.clone(), Arc::clone(&events));
                move |step: concat_speech::DownloadProgress| {
                    events(Event::ModelsProgress {
                        job: job.clone(),
                        id: step.id,
                        received: step.received,
                        total: step.total,
                        unpacking: step.unpacking,
                    });
                }
            };
            let outcome = if speech {
                reader.download_model(&dirs, &id, progress)
            } else {
                transcriber.download_model(&dirs, &id, progress)
            };
            match outcome {
                Ok(()) => Event::ModelsDone { job, id },
                Err(halt) => Event::ModelsFailed {
                    job,
                    id,
                    error: halt_error(halt, "The download was cancelled"),
                },
            }
        })
    }

    /// [`Request::ModelsDelete`].
    fn delete_model(&mut self, kind: &str, id: &str) -> Result<(), ApiError> {
        match kind {
            "transcriber" => self.transcriber.delete_model(&self.dirs, id),
            "speech" => self.speech.delete_model(&self.dirs, id),
            other => {
                return Err(ApiError::invalid(format!(
                    "unknown kind {other:?}: transcriber or speech"
                )));
            }
        }
        .map_err(ApiError::failed)
    }

    /// [`Request::SpeechSpeak`].
    fn speak(
        &mut self,
        path: &str,
        text: String,
        model: String,
        voice: i32,
        speed: Option<f32>,
    ) -> Result<Started, ApiError> {
        if text.trim().is_empty() {
            return Err(ApiError::invalid("there is no text to read"));
        }
        let project = self.session(path)?.path().to_owned();
        let request = concat_speech::tts::SpeakRequest {
            model_id: model,
            voice,
            reference: None,
            text,
            speed: speed.unwrap_or(1.0),
            project: project.clone(),
        };
        let started = Started {
            job: self.jobs.mint(),
            path: project.clone(),
            output: String::new(),
        };
        let job = started.job.clone();
        let dirs = self.dirs.clone();
        let events = Arc::clone(&self.events);
        let reader = Arc::clone(&self.speech);
        self.background(started, "reading", move || {
            let progress = {
                let (job, path, events) = (job.clone(), project.clone(), Arc::clone(&events));
                move |stage: concat_speech::JobStage| {
                    let (stage, fraction) = match stage {
                        concat_speech::JobStage::Reading
                        | concat_speech::JobStage::Loading
                        | concat_speech::JobStage::Fetching { .. } => ("loading", 0.0),
                        concat_speech::JobStage::Working { done, .. } => ("reading", done),
                    };
                    events(Event::SpeechProgress {
                        job: job.clone(),
                        path: path.clone(),
                        stage: stage.to_owned(),
                        fraction,
                    });
                }
            };
            match reader.speak(&dirs, &request, progress) {
                Ok(said) => Event::SpeechDone {
                    job,
                    path: project,
                    file: said.path,
                    duration: said.duration,
                },
                Err(halt) => Event::SpeechFailed {
                    job,
                    path: project,
                    error: halt_error(halt, "The reading was cancelled"),
                },
            }
        })
    }

    /// [`Request::SpeechCancel`].
    fn cancel_reading(&mut self, job: &str) -> Result<(), ApiError> {
        self.jobs.reap(&self.book);
        if !self.jobs.running.iter().any(|(name, _)| name == job) {
            return Err(ApiError::new(
                ErrorCode::NotFound,
                format!("no job {job} is running"),
            ));
        }
        self.speech.cancel();
        Ok(())
    }

    /// [`Request::ClipsFreeze`]: what the window's Freeze does - the still
    /// written through the same `concat_host::media::freeze_still`, then
    /// the command that splits and holds.
    fn freeze(
        &mut self,
        path: &str,
        clip_id: &str,
        time: f64,
        duration: Option<f64>,
    ) -> Result<EditorView, ApiError> {
        let (item, still) = {
            let session = self.session(path)?;
            let clip = facts(&session.document(), clip_id)?;
            let still = match clip.kind {
                Some(ClipKind::Image) => None,
                Some(ClipKind::Video) => {
                    if time <= clip.start || time >= clip.start + clip.duration {
                        return Err(ApiError::invalid(format!(
                            "{time} s is not inside clip {clip_id}"
                        )));
                    }
                    let media = clip.media.as_ref().ok_or_else(|| {
                        ApiError::invalid(format!("clip {clip_id} has no file to hold"))
                    })?;
                    let seconds = clip.source_start + (time - clip.start) * clip.speed;
                    let range = media.range.as_ref().and_then(concat_export::engine_range);
                    Some(
                        media::freeze_still(session.path(), &media.path, clip_id, seconds, range)
                            .map_err(ApiError::failed)?,
                    )
                }
                _ => {
                    return Err(ApiError::invalid(format!(
                        "clip {clip_id} is not a picture: only a video or an image holds"
                    )));
                }
            };
            (clip.id, still)
        };
        let at = concat_doc::Tick::from_display_seconds(time)
            .ok_or_else(|| ApiError::invalid("the time is out of range"))?;
        let len = concat_doc::Tick::from_display_seconds(duration.unwrap_or(1.0).max(0.0))
            .and_then(|end| concat_doc::TickLen::try_from(end.get()).ok());
        self.apply_doc(
            path,
            DocCommand::FreezeFrame {
                item,
                at,
                len,
                still,
            },
        )
    }

    /// [`Request::ClipsReplace`].
    fn replace(&mut self, path: &str, clip_id: &str, file: &str) -> Result<EditorView, ApiError> {
        let (item, start, covered) = {
            let clip = facts(&self.session(path)?.document(), clip_id)?;
            (clip.id, clip.source_start, clip.duration * clip.speed)
        };
        let summary = media::probe(file).map_err(ApiError::failed)?;
        // A still has no in-point; a file too short to show the clip's
        // span from its in-point shows it from its start.
        let from = match summary.duration {
            Some(length) if start + covered > length => 0.0,
            _ => start,
        };
        self.apply_doc(
            path,
            DocCommand::ReplaceClipMedia {
                item,
                file: summary.to_new_media(),
                enhanced: false,
                copy_start: concat_doc::TickDur::ZERO,
                source_start: concat_doc::Tick::from_display_seconds(from.max(0.0)),
            },
        )
    }

    /// [`Request::ClipsReverse`]: the span the clip shows of its file -
    /// its in-point, and its length at its rate - written backwards on the
    /// scheduler's background lane, as the window's Reverse does.
    fn reverse(&mut self, path: &str, clip_id: &str) -> Result<Started, ApiError> {
        if self.reversers.is_busy() {
            return Err(ApiError::failed("a reverse is already running"));
        }
        let (request, project_path) = {
            let session = self.session(path)?;
            let clip = facts(&session.document(), clip_id)?;
            let audio_only = match clip.kind {
                Some(ClipKind::Video) => false,
                Some(ClipKind::Audio) => true,
                _ => {
                    return Err(ApiError::invalid(format!(
                        "clip {clip_id} is neither video nor sound: nothing to reverse"
                    )));
                }
            };
            let media = clip.media.as_ref().ok_or_else(|| {
                ApiError::invalid(format!("clip {clip_id} has no file to reverse"))
            })?;
            let start = clip.source_start;
            let covered = clip.duration * clip.speed;
            let target = concat_host::reverse::target_for(
                Path::new(session.path()),
                &media.path,
                start,
                covered,
                audio_only,
            )
            .ok_or_else(|| ApiError::failed(format!("could not read {}", media.path)))?;
            let request = concat_host::ReverseRequest {
                media_path: media.path.clone(),
                audio_only,
                start,
                duration: covered,
                target,
            };
            (request, session.path().to_owned())
        };
        let started = Started {
            job: self.jobs.mint(),
            path: project_path.clone(),
            output: String::new(),
        };
        let job = started.job.clone();
        let clip_id = clip_id.to_owned();
        let events = Arc::clone(&self.events);
        let reversers = Arc::clone(&self.reversers);
        self.background(started, "reverse", move || {
            let mut last = -1.0f32;
            let mut progress = |fraction: f32| {
                if fraction - last >= 0.01 {
                    last = fraction;
                    events(Event::ReverseProgress {
                        job: job.clone(),
                        path: project_path.clone(),
                        clip_id: clip_id.clone(),
                        fraction,
                    });
                }
            };
            match reversers.reverse(&request, &mut progress) {
                Ok(file) => Event::ReverseDone {
                    job,
                    path: project_path,
                    clip_id,
                    file: file.to_string_lossy().into_owned(),
                    source_start: request.start,
                    covered: request.duration,
                },
                Err(halt) => Event::ReverseFailed {
                    job,
                    path: project_path,
                    error: halt_error(halt, "The reverse was cancelled"),
                },
            }
        })
    }

    /// [`Request::ClipsUseReversed`]: the clip re-pointed at its reversed
    /// copy, unless it has moved on its file since the copy was asked for.
    fn use_reversed(
        &mut self,
        path: &str,
        clip_id: &str,
        file: &str,
        source_start: f64,
        covered: f64,
    ) -> Result<EditorView, ApiError> {
        let (clip_item, mut item) = {
            let session = self.session(path)?;
            let clip = facts(&session.document(), clip_id)?;
            if (clip.source_start - source_start).abs() > 1e-6
                || (clip.duration * clip.speed - covered).abs() > 1e-6
            {
                return Err(ApiError::invalid(format!(
                    "clip {clip_id} changed while it was being reversed: reverse it again"
                )));
            }
            let mut item = media::probe(file).map_err(ApiError::failed)?.to_new_media();
            if let Some(original) = &clip.media {
                item.name = format!("{} (reversed)", original.name);
            }
            (clip.id, item)
        };
        item.origin = Some(dm::MediaOrigin::Processed);
        self.apply_doc(
            path,
            DocCommand::ReplaceClipMedia {
                item: clip_item,
                file: item,
                enhanced: false,
                copy_start: concat_doc::TickDur::ZERO,
                source_start: Some(concat_doc::Tick::ZERO),
            },
        )
    }

    /// [`Request::ReverseCancel`].
    fn cancel_reverse(&mut self, job: &str) -> Result<(), ApiError> {
        self.jobs.reap(&self.book);
        if !self.jobs.running.iter().any(|(name, _)| name == job) {
            return Err(ApiError::new(
                ErrorCode::NotFound,
                format!("no job {job} is running"),
            ));
        }
        self.reversers.cancel();
        Ok(())
    }

    /// [`Request::CaptionsCancel`].
    fn cancel_transcription(&mut self, job: &str) -> Result<(), ApiError> {
        self.jobs.reap(&self.book);
        if !self.jobs.running.iter().any(|(name, _)| name == job) {
            return Err(ApiError::new(
                ErrorCode::NotFound,
                format!("no job {job} is running"),
            ));
        }
        self.transcriber.cancel();
        Ok(())
    }

    /// The open project at `path`, read-only: for an embedder that shows it
    /// as well as editing it through requests - the phone app's preview,
    /// which draws and plays the edit this API holds, so the two never open
    /// the folder twice. An error when it is not open here.
    pub fn open_session(&self, path: &str) -> Result<&Session, ApiError> {
        self.session(path)
    }

    /// The open project's titles, captions and shapes as the pictures the
    /// compositor draws, for an embedder that shows the edit itself: each
    /// painted in memory at the timeline's own size - once, whatever size
    /// the preview is drawn at - and held in the process's reader pool
    /// under a name no file has, which any monitor of this process reads.
    /// Only the ones not painted yet are painted; an edit to one caption
    /// paints that one. Add them to [`Session::flattened_clips`], which
    /// leaves them out.
    pub fn title_pictures(&self, path: &str) -> Result<Vec<ExportClip>, ApiError> {
        let session = self.session(path)?;
        let frame = session.frame();
        let (width, height) = checked_size(frame.width.get(), frame.height.get())?;
        Ok(self
            .titles
            .clips_live(&session.document(), width, height)
            .into_iter()
            .map(|title| {
                if let Some(held) = title.held {
                    self.monitor.hold_sparse(Path::new(&title.clip.path), held);
                }
                title.clip
            })
            .collect())
    }

    fn session_mut(&mut self, path: &str) -> Result<&mut Session, ApiError> {
        self.sessions
            .get_mut(&key_of(path))
            .ok_or_else(|| not_open(path))
    }
}

/// What [`Api::begin`] came to.
// One is made per request and taken apart at once: a box around the answer
// would only be one more allocation.
#[allow(clippy::large_enum_variant)]
pub enum Begun {
    /// Done: its answer.
    Ended(Response),
    /// The rest of it, which needs the API no more.
    Rest(Box<dyn FnOnce() -> Response + Send>),
}

/// The part of a request that is done without the API.
type Work = Box<dyn FnOnce() -> Result<Reply, ApiError> + Send>;

/// Whether a request changes nothing of the API's and takes its time over a
/// file or a drawing: the ones [`Api::apart`] knows.
fn stands_apart(request: &Request) -> bool {
    matches!(
        request,
        Request::MediaProbe { .. }
            | Request::MediaFilmstrip { .. }
            | Request::MediaPeaks { .. }
            | Request::ClipsLoudness { .. }
            | Request::PreviewFrame { .. }
            | Request::ProjectCover { .. }
    )
}

/// One frame of an edit as it was when asked for, not drawn yet.
struct Shot {
    monitor: Monitor,
    clips: Arc<Vec<ExportClip>>,
    settings: dm::Frame,
    spec: FrameSpec,
}

impl Shot {
    /// The composited RGBA frame.
    fn pixels(&self) -> Result<Vec<u8>, ApiError> {
        self.monitor
            .frame(Arc::clone(&self.clips), &self.settings, self.spec)
            .map_err(ApiError::failed)
    }

    /// The frame as a PNG, inline.
    fn picture(&self) -> Result<Picture, ApiError> {
        let (width, height) = (self.spec.width, self.spec.height);
        let pixels = self.pixels()?;
        let mut png = Vec::new();
        encode_png(&mut png, width, height, &pixels)
            .map_err(|error| ApiError::failed(format!("could not encode the frame: {error}")))?;
        Ok(Picture {
            width,
            height,
            png: base64::engine::general_purpose::STANDARD.encode(png),
        })
    }
}

/// `pixels` written to `output` as a PNG.
fn written(output: String, width: u32, height: u32, pixels: &[u8]) -> Result<Written, ApiError> {
    write_png(Path::new(&output), width, height, pixels)?;
    Ok(Written {
        path: output,
        width,
        height,
    })
}

/// [`Request::MediaFilmstrip`].
fn filmstrip(
    file: &str,
    from: Option<f64>,
    to: Option<f64>,
    count: u32,
    height: u32,
) -> Result<Picture, ApiError> {
    let strip = media::filmstrip_between(
        file,
        from.unwrap_or(0.0),
        to.unwrap_or(f64::INFINITY),
        count,
        height,
    )
    .map_err(ApiError::failed)?;
    let mut png = Vec::new();
    encode_png(&mut png, strip.width(), strip.height(), strip.pixels())
        .map_err(|error| ApiError::failed(format!("could not encode the strip: {error}")))?;
    Ok(Picture {
        width: strip.width(),
        height: strip.height(),
        png: base64::engine::general_purpose::STANDARD.encode(png),
    })
}

/// [`Request::MediaPeaks`]: the file's outline, gathered down to
/// `per_second` slices a second.
fn peaks(
    file: &str,
    stream: Option<u32>,
    project: Option<&str>,
    per_second: Option<f32>,
) -> Result<PeaksInfo, ApiError> {
    let peaks = media::peaks(file, stream, project).map_err(ApiError::failed)?;
    Ok(gather_peaks(
        &peaks.min,
        &peaks.max,
        peaks.buckets_per_second,
        per_second.unwrap_or(20.0),
    ))
}

/// Slices of `own` a second gathered into `wanted` a second, each the
/// lowest and highest of the slices it covers. Never finer than `own`.
fn gather_peaks(min: &[f32], max: &[f32], own: f32, wanted: f32) -> PeaksInfo {
    let wanted = wanted.clamp(1.0, own.max(1.0));
    let step = (own / wanted).max(1.0) as f64;
    let total = min.len().min(max.len());
    let slices = ((total as f64) / step).ceil() as usize;
    let mut out_min = Vec::with_capacity(slices);
    let mut out_max = Vec::with_capacity(slices);
    for slice in 0..slices {
        let first = (slice as f64 * step) as usize;
        let last = (((slice + 1) as f64 * step) as usize)
            .min(total)
            .max(first + 1);
        let low = min[first..last].iter().copied().fold(0.0_f32, f32::min);
        let high = max[first..last].iter().copied().fold(0.0_f32, f32::max);
        out_min.push(low);
        out_max.push(high);
    }
    PeaksInfo {
        min: out_min,
        max: out_max,
        per_second: (own as f64 / step) as f32,
    }
}

/// A job's halt as the error its failed event carries.
fn halt_error(halt: Halt, cancelled: &str) -> ApiError {
    match halt {
        Halt::Cancelled => ApiError::new(ErrorCode::Cancelled, cancelled),
        Halt::Failed(message) => ApiError::failed(message),
    }
}

/// The jobs the API has begun, by name, with the scheduler's ticket for
/// each.
#[derive(Default)]
struct Jobs {
    minted: u64,
    running: Vec<(String, concat_host::jobs::sched::Ticket)>,
}

impl Jobs {
    /// The next name.
    fn mint(&mut self) -> String {
        self.minted += 1;
        format!("j{}", self.minted)
    }

    /// Forgets the jobs that have ended. One that ended without its last
    /// event - a panic in the render - is booked as failed.
    fn reap(&mut self, book: &job::Book) {
        self.running.retain(|(name, ticket)| {
            let ended = ticket.is_finished();
            if ended {
                book.abandon(name);
            }
            !ended
        });
    }

    /// Waits for the rest.
    fn finish(&mut self) {
        for (_, ticket) in self.running.drain(..) {
            while ticket.wait(std::time::Duration::from_secs(60)).is_none() {}
        }
    }
}

/// Where an export is drawn.
enum Render {
    /// In this process, from the request this makes: once the voices are
    /// set apart, since the flattening is what finds their files.
    Here(Box<dyn Fn() -> ExportRequest + Send + Sync>),
    /// In a worker of [`concat_host::export_apart::program`], from the
    /// order it makes its request from; in this process if none starts.
    Apart(Box<concat_host::export_apart::Order>),
}

/// An export in flight: everything its thread needs, owned.
struct ExportJob {
    name: String,
    path: String,
    render: Render,
    width: u32,
    height: u32,
    /// The codec asked for, by name.
    codec: String,
    masks: Vec<(String, AnalyseRequest)>,
    cutouts: Arc<Cutouts>,
    regions: Vec<(String, RegionRequest)>,
    brushes: Arc<Brushes>,
    steadies: Vec<(String, StabilizeRequest)>,
    stabilizers: Arc<Stabilizers>,
    voices: Vec<Split>,
    splitters: Arc<Splitters>,
    /// The app's data folder, where the voices' networks are.
    data: PathBuf,
    events: EventSink,
}

impl ExportJob {
    /// The whole job, start to end, on the thread it is called from. The
    /// slot is held until this returns, so the next export waits its turn.
    fn run(&self, slot: concat_host::jobs::Job) {
        // Raised once the renderer says it writes H.264 in the codec's place.
        let mut fell_back = false;
        let outcome = self
            .masks(&slot)
            .and_then(|()| self.regions(&slot))
            .and_then(|()| self.steadies(&slot))
            .and_then(|()| self.voices(&slot))
            .and_then(|()| self.draw(&slot, &mut fell_back));
        match outcome {
            Ok(output) => (self.events)(Event::ExportDone {
                job: self.name.clone(),
                path: self.path.clone(),
                output,
                width: self.width,
                height: self.height,
                codec: if fell_back {
                    export::VideoCodec::H264.name().to_owned()
                } else {
                    self.codec.clone()
                },
            }),
            Err(halt) => self.failed(halt),
        }
    }

    /// Says the job ended without its file. Which of the two it was is the
    /// job's own answer: the flag may be raised a moment after a failure,
    /// and a failure's words may say anything.
    fn failed(&self, halt: Halt) {
        (self.events)(Event::ExportFailed {
            job: self.name.clone(),
            path: self.path.clone(),
            error: halt_error(halt, "The export was cancelled"),
        });
    }

    /// The render itself, where [`Render`] says.
    fn draw(&self, slot: &concat_host::jobs::Job, fell_back: &mut bool) -> Result<String, Halt> {
        let mut progress = |progress: export::Progress| {
            *fell_back |= progress.stage == export::RENDERING_IN_H264;
            (self.events)(Event::progress(&self.name, &self.path, progress));
        };
        let order = match &self.render {
            Render::Here(request) => {
                return export::run(&request(), slot.cancel_flag(), progress);
            }
            Render::Apart(order) => order,
        };
        // The idle preview decoders let go first, as the window's export
        // does: the chip has few decoder sessions, and the worker's own
        // decoders need them.
        concat_host::scheduler()
            .pool()
            .close_idle(std::time::Duration::ZERO);
        if let Some(program) = concat_host::export_apart::program()
            && let Some(result) =
                concat_host::export_apart::run(program, order, slot.cancel_flag(), &mut progress)
        {
            return result;
        }
        concat_host::export_apart::run_here(order, slot.cancel_flag(), &mut progress)
    }

    /// Runs every cutout analysis the timeline still needs, one after the
    /// other, so the render that follows cuts every clip it should.
    fn masks(&self, slot: &concat_host::jobs::Job) -> Result<(), Halt> {
        for (media_id, request) in &self.masks {
            if slot.cancelled() {
                return Err(Halt::Cancelled);
            }
            // An export before this one may have found them meanwhile.
            if Cutouts::outstanding(request) == 0 {
                continue;
            }
            self.cutouts.analyse(request, &mut |progress| {
                self.cutting(media_id, progress);
            })?;
        }
        Ok(())
    }

    /// Reads what every smart brush stroke the timeline still needs lies
    /// on, once the masks they are painted over are there.
    fn regions(&self, slot: &concat_host::jobs::Job) -> Result<(), Halt> {
        for (media_id, request) in &self.regions {
            if slot.cancelled() {
                return Err(Halt::Cancelled);
            }
            if request.outstanding() {
                self.brushes.read(request, &mut |progress| {
                    self.cutting(media_id, progress);
                })?;
            }
        }
        Ok(())
    }

    fn cutting(&self, media_id: &str, progress: cutout::Progress) {
        let (fetching, fraction) = match progress {
            cutout::Progress::Fetching { received, total } => {
                (true, received as f32 / total.max(1) as f32)
            }
            cutout::Progress::Analysing(fraction) => (false, fraction),
        };
        (self.events)(Event::CutoutProgress {
            job: self.name.clone(),
            path: self.path.clone(),
            media_id: media_id.to_owned(),
            fetching,
            fraction,
        });
    }
}

impl ExportJob {
    /// Measures every stabilized clip's media the timeline still needs,
    /// one after the other, so the render that follows steadies every
    /// clip it should.
    fn steadies(&self, slot: &concat_host::jobs::Job) -> Result<(), Halt> {
        for (media_id, request) in &self.steadies {
            if slot.cancelled() {
                return Err(Halt::Cancelled);
            }
            // After a measurement for the preview still running, which may
            // be of the same clip.
            let flag = slot.cancel_flag();
            self.stabilizers
                .analyse_in_turn(request, flag, &mut |fraction| {
                    (self.events)(Event::StabilizeProgress {
                        job: self.name.clone(),
                        path: self.path.clone(),
                        media_id: media_id.clone(),
                        fraction,
                    });
                })?;
        }
        Ok(())
    }
}

impl ExportJob {
    /// Sets apart every voice the timeline still needs, so the render that
    /// follows mixes each clip as it asks to be.
    fn voices(&self, slot: &concat_host::jobs::Job) -> Result<(), Halt> {
        voice::set_apart(
            &self.splitters,
            &self.voices,
            &self.data,
            slot.cancel_flag(),
            &mut |file, fetching, fraction| {
                (self.events)(Event::VoiceProgress {
                    job: self.name.clone(),
                    path: self.path.clone(),
                    file,
                    fetching,
                    fraction,
                });
            },
        )
    }
}

/// The frame a project is shown by when it names no cover: a quarter of
/// the way in, and never past two seconds, so a long edit is known by its
/// opening rather than by some middle.
fn early_frame(length: f64) -> f64 {
    (length * 0.25).clamp(0.0, 2.0)
}

/// A picture from disk as a `width` × `height` cover: fitted to fill it,
/// cut at the edges that spill, as a card crops.
fn picture_cover(file: &str, width: u32, height: u32) -> Result<Vec<u8>, ApiError> {
    let summary = media::probe(file).map_err(ApiError::failed)?;
    let video = summary
        .video
        .ok_or_else(|| ApiError::invalid(format!("{file} has no picture")))?;
    let aspect = f64::from(video.width.max(1)) / f64::from(video.height.max(1));
    // Decoded just wide enough that its height covers the frame's too.
    let across = (f64::from(height) * aspect).ceil().max(f64::from(width)) as u32;
    let still = media::still_at(file, 0.0, across).map_err(ApiError::failed)?;
    let (sw, sh) = (still.width(), still.height());
    let scale = (f64::from(sw) / f64::from(width)).min(f64::from(sh) / f64::from(height));
    let left = (f64::from(sw) - f64::from(width) * scale) / 2.0;
    let top = (f64::from(sh) - f64::from(height) * scale) / 2.0;
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        let sy = ((top + (f64::from(y) + 0.5) * scale) as u32).min(sh - 1);
        for x in 0..width {
            let sx = ((left + (f64::from(x) + 0.5) * scale) as u32).min(sw - 1);
            pixels.extend_from_slice(&still.pixel(sx, sy).unwrap_or([0, 0, 0, 255]));
        }
    }
    Ok(pixels)
}

/// [`Request::ShapesList`]: every Stickers card with the look it places.
fn shape_cards() -> Vec<ShapeCard> {
    wire::shape_cards()
        .into_iter()
        .map(|(id, style)| ShapeCard { id, style })
        .collect()
}

/// The view a reply carries: the document as its file writes it, the
/// history's state, the settings, and the id an edit made.
/// A caption lane of the document, by its id.
fn lane_of(document: &Model, id: &str) -> Result<dm::LaneId, ApiError> {
    let no_lane = || ApiError::invalid(format!("no caption lane {id}"));
    let lane: dm::LaneId = id.parse().map_err(|_| no_lane())?;
    document
        .lanes
        .get(lane)
        .filter(|l| l.captions.is_some())
        .map(|_| lane)
        .ok_or_else(no_lane)
}

fn view_of(session: &Session, created: Option<AnyId>) -> EditorView {
    let frame = session.frame();
    EditorView {
        project: document_json(&session.document()),
        can_undo: session.can_undo(),
        can_redo: session.can_redo(),
        undo_depth: session.undo_depth(),
        settings: SettingsView {
            name: session.name().to_owned(),
            width: frame.width.get(),
            height: frame.height.get(),
            rate_num: i64::from(frame.rate.num()),
            rate_den: i64::from(frame.rate.den()),
        },
        created_id: created.map(|id| id.to_string()),
    }
}

/// Keeps the edit of `session` as a version of its project.
fn keep_version(
    session: &Session,
    name: &str,
    unasked: bool,
) -> Result<versions::Version, ApiError> {
    let document = session.document();
    let seconds = document.showing_end().display_seconds();
    versions::keep(Path::new(session.path()), &document, seconds, name, unasked)
        .map_err(ApiError::failed)
}

/// A document as the JSON its file is.
fn document_json(document: &Document<Model>) -> serde_json::Value {
    serde_json::from_str(&concat_doc::file::write(document)).unwrap_or_default()
}

/// What a clip is, as a file's clip: video, sound or still.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ClipKind {
    Video,
    Audio,
    Image,
}

/// A clip, in the seconds the API speaks.
struct Facts {
    id: ItemId,
    kind: Option<ClipKind>,
    media: Option<dm::Media>,
    stream: Option<u32>,
    start: f64,
    duration: f64,
    source_start: f64,
    speed: f64,
}

/// How [`Request::CaptionsPlace`] lays its captions out, as asked.
struct CaptionLayout<'a> {
    placement: Option<&'a str>,
    size: Option<&'a str>,
    style: Option<&'a str>,
    layout: Option<message::CaptionLayoutChange>,
}

/// [`Request::CaptionsPlace`]'s layout, as the engine takes it over a
/// style's; a count out of reason is refused.
fn caption_layout_change(
    layout: Option<message::CaptionLayoutChange>,
) -> Result<concat_host::captions::LayoutChange, ApiError> {
    let layout = layout.unwrap_or_default();
    let check = |name: &str, value: Option<u32>, low: u32, high: u32| match value {
        Some(value) if !(low..=high).contains(&value) => Err(ApiError::invalid(format!(
            "layout.{name} is {value}: from {low} to {high}"
        ))),
        _ => Ok(value),
    };
    Ok(concat_host::captions::LayoutChange {
        chars_per_line: check("charsPerLine", layout.chars_per_line, 1, 200)?,
        lines: check("linesPerScreen", layout.lines_per_screen, 1, 6)?,
        words_per_line: check("wordsPerLine", layout.words_per_line, 0, 50)?,
    })
}

impl Api {
    /// [`Request::CaptionsStyles`]: every caption style at the medium
    /// size, built-in first, each with its card, in `language`.
    fn caption_styles(&self, language: &str) -> Vec<CaptionStyleInfo> {
        let size = concat_host::captions::CAPTION_SIZES[1];
        let path = |path: &std::path::Path| path.to_string_lossy().into_owned();
        concat_host::caption_styles::all(&self.dirs)
            .iter()
            .map(|style| {
                let sample = style
                    .sample(language)
                    .unwrap_or(concat_host::titles::CARD_LINE);
                // A card that cannot be painted is left out; the style
                // is still there to place.
                let card = self.titles.caption_card(style, sample).ok();
                let motion = style
                    .look
                    .word_looks
                    .as_ref()
                    .and_then(|looks| looks.motion.as_ref());
                CaptionStyleInfo {
                    id: style.id.clone(),
                    name: style.name(language).to_owned(),
                    name_key: style.name_key.clone(),
                    layout: message::CaptionLayoutInfo {
                        chars_per_line: style.layout.chars_per_line,
                        lines_per_screen: style.layout.lines,
                        words_per_line: style.layout.words_per_line,
                        max_seconds: style.layout.max_seconds,
                    },
                    look: wire::TextStyle::of(&style.title(size)),
                    sample: sample.to_owned(),
                    preview: card.as_ref().map(|card| path(&card.still)),
                    frames: card
                        .map(|card| {
                            card.frames
                                .iter()
                                .map(|frame| message::CaptionCardFrame {
                                    base: path(&frame.base),
                                    word: frame.word.as_deref().map(path),
                                    focus: frame.focus,
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    motion: motion.and_then(|motion| match motion.kind {
                        concat_doc::model::WordMotionKind::Pop => Some("pop".to_owned()),
                        concat_doc::model::WordMotionKind::Bounce => Some("bounce".to_owned()),
                        concat_doc::model::WordMotionKind::Rise => Some("rise".to_owned()),
                        concat_doc::model::WordMotionKind::Fade => Some("fade".to_owned()),
                        concat_doc::model::WordMotionKind::Unknown(_) => None,
                    }),
                    motion_seconds: motion.map(|motion| motion.seconds),
                }
            })
            .collect()
    }
}

/// The segments as captions in `layout`: each run of segments with words
/// laid out afresh from the words, each without placed as it is. A
/// segment's words are its text's: a word corrected or added since it was
/// heard is timed between the words either side of it.
fn resplit(
    segments: &[CaptionSegment],
    split: concat_speech::words::Layout,
) -> Vec<concat_speech::transcribe::Segment> {
    use concat_speech::transcribe::Segment;
    use concat_speech::words::captions;
    let mut out = Vec::new();
    let mut words = Vec::new();
    for segment in segments {
        match segment.words.as_deref() {
            Some(heard) if !heard.is_empty() => words.extend(segment_words(segment, heard)),
            _ => {
                out.extend(captions(&std::mem::take(&mut words), split));
                out.push(Segment {
                    start: segment.start,
                    end: segment.end,
                    text: segment.text.clone(),
                    words: Vec::new(),
                });
            }
        }
    }
    out.extend(captions(&words, split));
    out
}

/// A segment's text as words timed by those heard: a word as it was heard
/// keeps its times, and the rest share out the time between the kept
/// words either side - the segment's ends, past the first or last - by
/// their length.
fn segment_words(
    segment: &CaptionSegment,
    heard: &[CaptionWord],
) -> Vec<concat_speech::words::Word> {
    use concat_doc::model::{TimedWord, realign_words, word_spans};
    let mut joined = String::new();
    let mut timed = Vec::with_capacity(heard.len());
    let mut count = 0u32;
    for word in heard {
        let text = word.text.trim();
        if text.is_empty() || !word.start.is_finite() || !word.end.is_finite() {
            continue;
        }
        if !joined.is_empty() {
            joined.push(' ');
            count += 1;
        }
        let from = count;
        joined.push_str(text);
        count += text.chars().count() as u32;
        timed.push(TimedWord {
            start: word.start,
            end: word.end.max(word.start),
            from,
            to: count,
            keyword: word.keyword,
        });
    }
    let kept = realign_words(&joined, &timed, &segment.text);
    let tokens = word_spans(&segment.text);
    // Each of the text's words with its times, where it kept them.
    let times: Vec<Option<(f64, f64)>> = tokens
        .iter()
        .map(|(_, from, _)| {
            kept.iter()
                .find(|word| word.from == *from)
                .map(|word| (word.start, word.end))
        })
        .collect();
    let mut out: Vec<concat_speech::words::Word> = Vec::with_capacity(tokens.len());
    let mut at = 0;
    while at < tokens.len() {
        if let Some((start, end)) = times[at] {
            let keyword = kept
                .iter()
                .find(|word| word.from == tokens[at].1)
                .is_some_and(|word| word.keyword);
            out.push(concat_speech::words::Word {
                start,
                end,
                text: tokens[at].0.clone(),
                confidence: 1.0,
                keyword,
            });
            at += 1;
            continue;
        }
        // A run of words without times, between the kept ones around it.
        let gap_end = (at..tokens.len())
            .find(|&next| times[next].is_some())
            .unwrap_or(tokens.len());
        let from = out.last().map_or(segment.start, |word| word.end);
        let to = times
            .get(gap_end)
            .copied()
            .flatten()
            .map_or(segment.end, |(start, _)| start)
            .max(from);
        let lengths: Vec<usize> = tokens[at..gap_end]
            .iter()
            .map(|(text, _, _)| text.chars().count())
            .collect();
        let total = lengths.iter().sum::<usize>().max(1) as f64;
        let mut start = from;
        for (token, length) in tokens[at..gap_end].iter().zip(lengths) {
            let end = start + (to - from) * length as f64 / total;
            out.push(concat_speech::words::Word {
                start,
                end,
                text: token.0.clone(),
                confidence: 0.0,
                keyword: false,
            });
            start = end;
        }
        at = gap_end;
    }
    out
}

/// [`Request::CaptionsPlace`] and [`Request::CaptionsImport`]'s look: where
/// the captions sit and how big they are, as the sheet names them.
fn caption_look(placement: Option<&str>, size: Option<&str>) -> Result<(f64, f64), ApiError> {
    use concat_host::captions::{CAPTION_OFFSETS, CAPTION_SIZES};
    let offset = match placement.unwrap_or("bottom") {
        "bottom" => CAPTION_OFFSETS[0],
        "middle" => CAPTION_OFFSETS[1],
        "top" => CAPTION_OFFSETS[2],
        other => {
            return Err(ApiError::invalid(format!(
                "unknown placement {other:?}: top, middle or bottom"
            )));
        }
    };
    let font_size = match size.unwrap_or("medium") {
        "small" => CAPTION_SIZES[0],
        "medium" => CAPTION_SIZES[1],
        "large" => CAPTION_SIZES[2],
        other => {
            return Err(ApiError::invalid(format!(
                "unknown size {other:?}: small, medium or large"
            )));
        }
    };
    Ok((offset, font_size))
}

/// The clip `clip_id` names, in seconds.
fn facts(document: &Model, clip_id: &str) -> Result<Facts, ApiError> {
    let no_clip = || ApiError::invalid(format!("no clip {clip_id} on the timeline"));
    let id: ItemId = clip_id.parse().map_err(|_| no_clip())?;
    let item = document.items.get(id).ok_or_else(no_clip)?;
    let start = item.start.display_seconds();
    let duration = concat_doc::TickDur::from(item.len).display_seconds();
    let (mut kind, mut media, mut stream, mut source_start, mut speed) =
        (None, None, None, 0.0, 1.0);
    if let dm::Content::Media(cut) = &item.content {
        let file = document
            .media
            .get(cut.media)
            .map(|file| file.as_ref().clone());
        kind = file
            .as_ref()
            .and_then(|file| match (&file.kind, &cut.take) {
                (dm::MediaKind::Audio, _) | (_, dm::Take::Sound) => Some(ClipKind::Audio),
                (dm::MediaKind::Image, _) => Some(ClipKind::Image),
                (dm::MediaKind::Video, _) => Some(ClipKind::Video),
                _ => None,
            });
        media = file;
        stream = cut.stream;
        let from = cut
            .time
            .source_of(item.offset)
            .map_or(0.0, |t| t.display_seconds());
        let to = cut
            .time
            .source_of(item.offset + item.len)
            .map_or(from, |t| t.display_seconds());
        source_start = from.min(to);
        if duration > 0.0 {
            speed = ((to - from) / duration).abs();
        }
    }
    Ok(Facts {
        id,
        kind,
        media,
        stream,
        start,
        duration,
        source_start,
        speed,
    })
}

/// [`Request::CatalogueList`]: the built-in packages plus whatever
/// [`Catalogue::install`] added, in id order.
fn catalogue(kind: Option<&str>) -> Result<Vec<PackageInfo>, ApiError> {
    let kind = match kind {
        None => None,
        Some("effect") => Some(Kind::Effect),
        Some("filter") => Some(Kind::Filter),
        Some("audio") => Some(Kind::Audio),
        Some("transition") => Some(Kind::Transition),
        Some("generator") => Some(Kind::Generator),
        Some(other) => {
            return Err(ApiError::invalid(format!(
                "{other:?} is not a kind: effect, filter, audio, transition or generator"
            )));
        }
    };
    let mut packages: Vec<PackageInfo> = Catalogue::builtin()
        .packages()
        .filter(|package| kind.is_none_or(|kind| package.kind() == kind))
        .map(|package| {
            let meta = &package.manifest.effect;
            PackageInfo {
                id: meta.id.clone(),
                name: meta.name.clone(),
                kind: format!("{:?}", meta.kind).to_ascii_lowercase(),
                category: meta.category.clone(),
                description: meta.description.clone(),
                intensity: meta.intensity.clone(),
                params: package
                    .manifest
                    .params
                    .iter()
                    .map(|param| ParamInfo {
                        key: param.key.clone(),
                        label: param.label.clone(),
                        kind: format!("{:?}", param.kind).to_ascii_lowercase(),
                        min: param.min,
                        max: param.max,
                        default: param.default,
                        step: param.step,
                        unit: param.unit.clone(),
                        animate: param.animate,
                        values: param.values.clone(),
                        labels: param.labels.clone(),
                    })
                    .collect(),
            }
        })
        .collect();
    packages.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(packages)
}

/// The key a project folder is held under: its canonical path where the
/// folder exists, so `.` and an absolute spelling of it are one session,
/// and the path as given where it does not yet.
impl Drop for Api {
    /// The register is shared with an embedder that outlives this API:
    /// what it held open is given back.
    fn drop(&mut self) {
        for key in self.sessions.keys() {
            self.open.release(key);
        }
    }
}

/// A frame size a caller may ask for, or why not.
fn checked_size(width: u32, height: u32) -> Result<(u32, u32), ApiError> {
    if width == 0 || height == 0 {
        return Err(ApiError::invalid("A frame needs a width and a height"));
    }
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(ApiError::invalid(format!(
            "{width}×{height} is over {MAX_SIDE} a side"
        )));
    }
    Ok((width, height))
}

/// A frame rate a caller may ask for, or why not.
fn checked_rate(num: i64, den: i64) -> Result<(), ApiError> {
    if num <= 0 || den <= 0 {
        return Err(ApiError::invalid(
            "A frame rate needs a positive numerator and denominator",
        ));
    }
    if num as f64 / den as f64 > MAX_RATE {
        return Err(ApiError::invalid(format!(
            "{num}/{den} is over {MAX_RATE} frames a second"
        )));
    }
    Ok(())
}

/// `path` with its symlinks resolved as far as it exists: the deepest
/// ancestor that is there, canonicalised, with the rest appended. A file
/// not written yet still says where it would land.
fn resolved(path: &Path) -> PathBuf {
    let mut existing = path;
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(real) = existing.canonicalize() {
            let mut out = real;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => {
                rest.push(name.to_owned());
                existing = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

fn key_of(path: &str) -> String {
    std::fs::canonicalize(path)
        .map(|canonical| canonical.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_owned())
}

fn not_open(path: &str) -> ApiError {
    ApiError::new(
        ErrorCode::NotOpen,
        format!("{path} is not open - open it first"),
    )
}

/// The edit layer's no, as the code that says so.
fn refused(message: String) -> ApiError {
    ApiError::new(ErrorCode::Refused, message)
}

/// Writes RGBA pixels as a PNG, creating the folder above the file.
fn write_png(output: &Path, width: u32, height: u32, pixels: &[u8]) -> Result<(), ApiError> {
    let could_not = |error: &dyn std::fmt::Display| {
        ApiError::failed(format!("could not write {}: {error}", output.display()))
    };
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| {
            ApiError::failed(format!("could not create {}: {error}", parent.display()))
        })?;
    }
    let file = std::fs::File::create(output).map_err(|error| could_not(&error))?;
    encode_png(std::io::BufWriter::new(file), width, height, pixels)
        .map_err(|error| could_not(&error))
}

/// Encodes RGBA pixels as a PNG into `sink`.
fn encode_png(
    sink: impl std::io::Write,
    width: u32,
    height: u32,
    pixels: &[u8],
) -> Result<(), png::EncodingError> {
    let mut encoder = png::Encoder::new(sink, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{MediaKind, NewMedia};
    use serde_json::json;
    use std::sync::Mutex;

    /// The document of the open project at `path`.
    fn doc(api: &Api, path: &str) -> Document<Model> {
        api.open_session(path).expect("open").document()
    }

    /// The items of the timeline showing, in order of their starts.
    fn clips(api: &Api, path: &str) -> Vec<(ItemId, dm::Item)> {
        let document = doc(api, path);
        let mut out: Vec<(ItemId, dm::Item)> = document
            .items
            .iter()
            .map(|(id, item)| (id, item.as_ref().clone()))
            .collect();
        out.sort_by_key(|(_, item)| item.start);
        out
    }

    fn secs(t: concat_doc::Tick) -> f64 {
        t.display_seconds()
    }

    fn long(l: concat_doc::TickLen) -> f64 {
        concat_doc::TickDur::from(l).display_seconds()
    }

    /// An API whose config and data live in a scratch folder that goes
    /// away with the test, and whose events pile up where a test can read
    /// them.
    pub(crate) fn api() -> (Api, tempfile::TempDir, Arc<Mutex<Vec<Event>>>) {
        let scratch = tempfile::tempdir().expect("scratch");
        let dirs = AppDirs {
            config: scratch.path().join("config"),
            data: scratch.path().join("data"),
        };
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        let api = Api::with_dirs(
            dirs,
            Arc::new(move |event| sink.lock().expect("events").push(event)),
        );
        (api, scratch, events)
    }

    pub(crate) fn ok(response: Response) -> Reply {
        match response {
            Response::Result(reply) => reply,
            Response::Error(error) => panic!("refused: {error}"),
        }
    }

    pub(crate) fn err(response: Response) -> ApiError {
        match response {
            Response::Result(_) => panic!("worked, unexpectedly"),
            Response::Error(error) => error,
        }
    }

    pub(crate) fn view(reply: Reply) -> EditorView {
        match reply {
            Reply::View(view) => *view,
            _ => panic!("not a view"),
        }
    }

    pub(crate) fn still(path: &str) -> NewMedia {
        NewMedia {
            path: path.to_owned(),
            name: "still.png".to_owned(),
            duration: None,
            kind: MediaKind::Image,
            width: Some(640),
            height: Some(360),
            frame_rate: None,
            frame_rate_fraction: None,
            video_codec: None,
            audio_codec: None,
            has_audio: false,
            audio_tracks: Vec::new(),
            origin: None,
            color_space: Default::default(),
        }
    }

    /// A project named `name` under the scratch folder, open.
    pub(crate) fn project(api: &mut Api, scratch: &tempfile::TempDir, name: &str) -> String {
        let location = scratch.path().to_string_lossy().into_owned();
        ok(api.dispatch(Request::ProjectCreate {
            location: location.clone(),
            name: name.to_owned(),
            video: None,
        }));
        scratch.path().join(name).to_string_lossy().into_owned()
    }

    /// Slices gather to the asked resolution, each keeping the extremes of
    /// what it covers, and never finer than the file's own.
    #[test]
    fn peaks_gather_to_the_resolution_asked() {
        let min = [-0.1, -0.5, -0.2, -0.9, -0.3];
        let max = [0.2, 0.1, 0.8, 0.3, 0.4];
        let gathered = gather_peaks(&min, &max, 100.0, 50.0);
        assert_eq!(gathered.per_second, 50.0);
        assert_eq!(gathered.min, vec![-0.5, -0.9, -0.3]);
        assert_eq!(gathered.max, vec![0.2, 0.8, 0.4]);
        let same = gather_peaks(&min, &max, 100.0, 400.0);
        assert_eq!(same.min.len(), 5, "never finer than the file's own");
    }

    #[test]
    fn version_names_what_the_build_serves() {
        let (mut api, _scratch, _events) = api();
        let base = api.version();
        assert_eq!(base.api_version, API_VERSION);
        assert_eq!(
            base.capabilities,
            ["events", "captions", "models", "speech"].map(str::to_owned)
        );
        assert!(!base.capabilities.iter().any(|name| name == "gpu"));

        api.add_capability("json-rpc");
        api.add_capability("json-rpc");
        api.add_capability("unix-socket");
        let served = serde_json::to_value(ok(api.dispatch(Request::Version))).expect("JSON");
        assert_eq!(
            served["capabilities"],
            json!([
                "events",
                "captions",
                "models",
                "speech",
                "json-rpc",
                "unix-socket"
            ]),
            "each name once, in the order added"
        );
    }

    #[test]
    fn a_request_parses_by_method_and_carries_a_command_verbatim() {
        let request: Request = serde_json::from_value(json!({
            "method": "edit.apply",
            "path": "/p",
            "command": { "op": "addTextClip", "start": 1.5 }
        }))
        .expect("parses");
        assert_eq!(
            request,
            Request::EditApply {
                path: "/p".to_owned(),
                gesture: None,
                command: Box::new(Command::AddTextClip {
                    above: false,
                    track_id: None,
                    start: 1.5,
                    style: None,
                    duration: None,
                    offset_y: None,
                }),
            }
        );
    }

    #[test]
    fn a_response_is_a_result_or_an_error_object() {
        let worked = serde_json::to_value(Response::Result(Reply::Done(Done {}))).expect("json");
        assert_eq!(worked, json!({ "result": {} }));
        let refused =
            serde_json::to_value(Response::Error(ApiError::new(ErrorCode::Refused, "no")))
                .expect("json");
        assert_eq!(
            refused,
            json!({ "error": { "code": "refused", "message": "no" } })
        );
    }

    /// What the phone's Transform panel writes: a placement, an anchor and
    /// keys with their easing, all still there after the project is closed,
    /// each undone as one step.
    #[test]
    fn a_placement_with_an_anchor_and_eased_keys_is_kept() {
        let (mut api, scratch, _) = api();
        let location = scratch.path().join("projects");
        std::fs::create_dir_all(&location).expect("location");
        let location = location.to_string_lossy().into_owned();
        ok(api.dispatch(Request::ProjectCreate {
            location: location.clone(),
            name: "Placed".to_owned(),
            video: None,
        }));
        let path = format!("{location}/Placed");
        let run = |api: &mut Api, command: serde_json::Value| {
            view(ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                gesture: None,
                command: Box::new(serde_json::from_value(command).expect("a command")),
            })))
        };
        let media = run(
            &mut api,
            serde_json::to_value(Command::AddMedia {
                item: still("/nowhere/still.png"),
            })
            .expect("json"),
        )
        .created_id
        .expect("minted");
        let clip = run(
            &mut api,
            serde_json::json!({"op": "addClipAtFirstFree", "mediaId": media, "start": 0.0}),
        )
        .created_id
        .expect("minted");
        run(
            &mut api,
            serde_json::json!({"op": "batch", "commands": [
                {"op": "updateClip", "clipId": clip, "patch": {"anchor": {"x": -0.5, "y": 7.0}}},
                {"op": "setClipTransform", "clipId": clip, "stretchX": 1.5},
                {"op": "setClipKey", "clipId": clip, "property": "rotation", "at": 0.0, "value": 0.0},
                {"op": "setClipKey", "clipId": clip, "property": "rotation", "at": 0.5, "value": 90.0,
                 "ease": [0.34, 1.56, 0.64, 1.0]},
            ]}),
        );
        let check = |api: &Api| {
            let held = clips(api, &path);
            let picture = &held[0].1.picture;
            assert_eq!(
                (picture.anchor_x, picture.anchor_y),
                (-0.5, 1.0),
                "held to the picture"
            );
            assert_eq!(picture.stretch_x.value, 1.5);
            assert_eq!(picture.rotation.keys.len(), 2);
            assert_eq!(picture.rotation.keys[1].value, 90.0);
            assert_eq!(
                picture.rotation.keys[1].ease,
                concat_doc::model::Ease::Bezier {
                    x1: 0.34,
                    y1: 1.56,
                    x2: 0.64,
                    y2: 1.0
                }
            );
        };
        check(&api);
        ok(api.dispatch(Request::ProjectClose {
            path: path.clone(),
            save: true,
        }));
        ok(api.dispatch(Request::ProjectOpen { path: path.clone() }));
        check(&api);
        // One batch, one step.
        ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(
                serde_json::from_value(serde_json::json!({
                    "op": "batch", "commands": [
                        {"op": "clearClipKeys", "clipId": clip, "property": "rotation"},
                        {"op": "updateClip", "clipId": clip, "patch": {"anchor": {"x": 0.0, "y": 0.0}}},
                    ]
                }))
                .expect("a command"),
            ),
        }));
        assert_eq!(clips(&api, &path)[0].1.picture.anchor_x, 0.0);
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        check(&api);
    }

    /// What the phone does with a group: made, opened, titled inside, tied
    /// and filmed, kept through a closing, and drawn as it was before it was
    /// one.
    #[test]
    fn a_group_with_a_title_a_child_and_a_camera_is_drawn_and_kept() {
        let (mut api, scratch, _) = api();
        let location = scratch.path().join("projects");
        std::fs::create_dir_all(&location).expect("location");
        let location = location.to_string_lossy().into_owned();
        ok(api.dispatch(Request::ProjectCreate {
            location: location.clone(),
            name: "Grouped".to_owned(),
            video: None,
        }));
        let path = format!("{location}/Grouped");
        let run = |api: &mut Api, command: serde_json::Value| {
            view(ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                gesture: None,
                command: Box::new(serde_json::from_value(command).expect("a command")),
            })))
            .created_id
        };
        let make = |api: &mut Api, command| run(api, command).expect("minted");
        let square = make(
            &mut api,
            serde_json::json!({"op": "addShapeClip", "start": 0.0, "name": "Square", "duration": 4.0}),
        );
        let words = make(
            &mut api,
            serde_json::json!({"op": "addTextClip", "start": 1.0, "duration": 2.0, "above": true}),
        );
        run(
            &mut api,
            serde_json::json!({"op": "batch", "commands": [
                {"op": "setClipTransform", "clipId": square, "offsetX": -0.2, "scale": 0.8, "rotation": 20.0},
                {"op": "setClipTransform", "clipId": words, "offsetX": 0.1, "offsetY": 0.2},
                {"op": "setClipParent", "clipIds": [words], "parent": square, "time": 1.0},
                {"op": "setClipTransform", "clipId": square, "offsetX": -0.1},
            ]}),
        );
        let camera = run(
            &mut api,
            serde_json::json!({"op": "addCamera", "start": 0.0, "duration": 4.0, "name": "Camera"}),
        )
        .expect("minted");
        run(
            &mut api,
            serde_json::json!({"op": "batch", "commands": [
                {"op": "setClipTransform", "clipId": camera, "scale": 1.2},
                {"op": "updateClip", "clipId": square, "patch": {"depth": 0.5}},
            ]}),
        );
        let seen = |api: &mut Api| -> Option<Vec<Vec<u8>>> {
            [0.5, 1.5, 3.5]
                .into_iter()
                .map(|time| Some(api.pixels(&path, time, Some((320, 180))).ok()?.2))
                .collect()
        };
        let before = seen(&mut api);
        let near = |what: &str, a: &Option<Vec<Vec<u8>>>, b: &Option<Vec<Vec<u8>>>| {
            let (Some(a), Some(b)) = (a, b) else {
                return; // nothing here draws frames
            };
            for (a, b) in a.iter().zip(b) {
                assert!(
                    a.iter().any(|level| *level > 200),
                    "{what}: nothing is drawn"
                );
                let far = a
                    .iter()
                    .zip(b)
                    .filter(|(a, b)| a.abs_diff(**b) > 24)
                    .count();
                assert!(far * 200 < a.len(), "{what}: {far} of {} are off", a.len());
            }
        };
        let group = run(
            &mut api,
            serde_json::json!({"op": "groupClips", "clipIds": [square, words, camera], "name": "Group"}),
        )
        .expect("minted");
        near("grouped", &before, &seen(&mut api));
        let showing = |api: &Api| -> Vec<dm::Item> {
            let document = doc(api, &path);
            let on = document.view.showing.expect("a timeline");
            (document.items.iter())
                .filter(|(_, item)| {
                    (document.lanes.get(item.lane)).is_some_and(|lane| lane.sequence == on)
                })
                .map(|(_, item)| item.as_ref().clone())
                .collect()
        };
        let one = showing(&api);
        assert_eq!(one.len(), 1);
        let nested = one[0].nests().expect("a group").to_string();
        let outer = doc(&api, &path).view.showing.expect("it").to_string();

        ok(api.dispatch(Request::ProjectClose {
            path: path.clone(),
            save: true,
        }));
        ok(api.dispatch(Request::ProjectOpen { path: path.clone() }));
        near("opened again", &before, &seen(&mut api));

        run(
            &mut api,
            serde_json::json!({"op": "selectTimeline", "timelineId": nested}),
        );
        near("gone into", &before, &seen(&mut api));
        let held = showing(&api);
        assert_eq!(held.len(), 3);
        assert!(held.iter().any(|item| item.picture.depth == 0.5));
        run(
            &mut api,
            serde_json::json!({"op": "selectTimeline", "timelineId": outer}),
        );
        run(
            &mut api,
            serde_json::json!({"op": "ungroupClips", "clipId": group}),
        );
        assert_eq!(showing(&api).len(), 3);
        near("taken apart", &before, &seen(&mut api));
    }

    /// A curve pulled about under a finger: every move shows, and one undo
    /// puts back what was there before the finger came down. The next drag
    /// is a step of its own.
    #[test]
    fn the_moves_of_one_gesture_are_one_step() {
        let (mut api, scratch, _) = api();
        let location = scratch.path().join("projects");
        std::fs::create_dir_all(&location).expect("location");
        let location = location.to_string_lossy().into_owned();
        ok(api.dispatch(Request::ProjectCreate {
            location: location.clone(),
            name: "Dragged".to_owned(),
            video: None,
        }));
        let path = format!("{location}/Dragged");
        let run = |api: &mut Api, gesture: Option<&str>, command: serde_json::Value| {
            let request = serde_json::json!({
                "method": "edit.apply", "path": path, "gesture": gesture, "command": command
            });
            view(ok(api.dispatch(
                serde_json::from_value(request).expect("a request"),
            )))
        };
        let media = run(
            &mut api,
            None,
            serde_json::json!({"op": "addMedia", "item": still("/nowhere/still.png")}),
        )
        .created_id
        .expect("minted");
        let clip = run(
            &mut api,
            None,
            serde_json::json!({"op": "addClipAtFirstFree", "mediaId": media, "start": 0.0}),
        )
        .created_id
        .expect("minted");
        let key = |at: f64, ease: [f64; 4]| {
            serde_json::json!({"op": "setClipKey", "clipId": clip, "property": "scale",
                "at": at, "value": 1.0 + at, "ease": ease})
        };
        let straight = [0.0, 0.0, 1.0, 1.0];
        let keys = serde_json::json!({"op": "batch", "commands": [key(0.0, straight), key(1.0, straight)]});
        run(&mut api, None, keys);
        let ease = |api: &Api| match clips(api, &path)[0].1.picture.scale.keys[1].ease {
            concat_doc::model::Ease::Bezier { x1, y1, x2, y2 } => [x1, y1, x2, y2],
            ref other => panic!("not a curve: {other:?}"),
        };
        for x1 in [0.1, 0.2, 0.3] {
            run(&mut api, Some("first"), key(1.0, [x1, 0.0, 1.0, 1.0]));
            assert_eq!(ease(&api)[0], x1, "each move shows");
        }
        run(&mut api, Some("second"), key(1.0, [0.3, 0.0, 0.5, 1.4]));
        run(&mut api, Some("second"), key(1.0, [0.3, 0.0, 0.6, 1.5]));
        let undo = |api: &mut Api| ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        undo(&mut api);
        assert_eq!(ease(&api), [0.3, 0.0, 1.0, 1.0], "the second drag, whole");
        undo(&mut api);
        assert_eq!(ease(&api), straight, "the first drag, whole");
        ok(api.dispatch(Request::EditRedo { path: path.clone() }));
        assert_eq!(ease(&api), [0.3, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn create_edit_save_and_reopen_round_trip() {
        let (mut api, scratch, _) = api();
        let location = scratch.path().join("projects");
        std::fs::create_dir_all(&location).expect("location");
        let location = location.to_string_lossy().into_owned();

        let created = view(ok(api.dispatch(Request::ProjectCreate {
            location: location.clone(),
            name: "Round trip".to_owned(),
            video: Some(VideoSettings {
                canvas: None,
                width: 1080,
                height: 1920,
                rate_num: 60,
                rate_den: 1,
                color_space: Default::default(),
            }),
        })));
        assert_eq!(created.settings.width, 1080);
        assert_eq!(created.settings.height, 1920);
        assert_eq!(created.settings.rate_num, 60);
        let path = format!("{location}/Round trip");
        assert!(projects::is_project(Path::new(&path)));

        let added = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddMedia {
                item: still("/nowhere/still.png"),
            }),
        })));
        let media_id = added.created_id.expect("minted");
        let placed = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddClipAtFirstFree {
                media_id,
                start: 2.0,
            }),
        })));
        assert!(placed.can_undo);
        assert_eq!(clips(&api, &path).len(), 1);

        ok(api.dispatch(Request::ProjectClose {
            path: path.clone(),
            save: true,
        }));
        assert_eq!(
            err(api.dispatch(Request::ProjectGet { path: path.clone() })),
            not_open(&path)
        );

        let reopened = view(ok(api.dispatch(Request::ProjectOpen { path: path.clone() })));
        let held = clips(&api, &path);
        assert_eq!(held.len(), 1);
        assert_eq!(secs(held[0].1.start), 2.0);
        assert!(!reopened.can_undo, "history does not survive a save");

        let recents = match ok(api.dispatch(Request::ProjectList)) {
            Reply::Projects(list) => list,
            _ => panic!("not a list"),
        };
        assert_eq!(recents.len(), 1);
        assert_eq!(recents[0].name, "Round trip");
    }

    /// A clip's mask over the wire, as a caller writes it: put on through
    /// `updateClip`'s patch, its numbers keyed through `setClipKey`, and
    /// read back in the project the reply carries (#239).
    #[test]
    fn a_mask_is_set_and_keyed_through_the_api() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Masked");
        let added = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddMedia {
                item: still("/nowhere/still.png"),
            }),
        })));
        let placed = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddClipAtFirstFree {
                media_id: added.created_id.expect("minted"),
                start: 0.0,
            }),
        })));
        let _ = placed;
        let clip_id = clips(&api, &path)[0].0.to_string();
        let command = json!({ "op": "updateClip", "clipId": clip_id,
                "patch": { "masks": [{ "source": { "kind": "shape", "shape": "star" },
                                       "feather": 0.3, "invert": true }] } });
        let request: Request = serde_json::from_value(json!({
            "method": "edit.apply", "path": path, "command": command
        }))
        .expect("parses");
        ok(api.dispatch(request));
        let mask_id = clips(&api, &path)[0]
            .1
            .masks
            .iter()
            .find_map(dm::Entry::known)
            .expect("a mask")
            .id
            .to_string();
        for (at, value) in [(0.0, 0.2), (1.0, 1.2)] {
            let request: Request = serde_json::from_value(json!({
                "method": "edit.apply", "path": path, "command": {
                    "op": "setMaskKey", "clipId": clip_id, "maskId": mask_id,
                    "number": "width", "at": at, "value": value }
            }))
            .expect("parses");
            ok(api.dispatch(request));
        }
        let (_, clip) = clips(&api, &path).remove(0);
        let mask = clip
            .masks
            .iter()
            .find_map(dm::Entry::known)
            .expect("a mask");
        let dm::MaskSource::Shape { shape, width, .. } = &mask.source else {
            panic!("a shape");
        };
        assert_eq!(*shape, dm::MaskShape::Star);
        assert!(mask.invert && (mask.feather.value - 0.3).abs() < 1e-12);
        let width = concat_export::flatten::value_at(&clip, width, 0.5);
        assert!((width - 0.7).abs() < 1e-9, "the key rides: {width}");
    }

    /// A SubRip file's subtitles go on the timeline where the file times
    /// them, in one undo step; a file with none is refused (#918).
    #[test]
    fn a_subtitles_file_is_placed_as_captions_where_it_times_them() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Subtitled");
        let file = scratch.path().join("words.srt");
        std::fs::write(
            &file,
            "1\n00:00:01,000 --> 00:00:02,500\nHello\n\n2\n00:00:04,000 --> 00:00:05,000\nAgain\n",
        )
        .unwrap();
        let request: Request = serde_json::from_value(json!({
            "method": "captions.import", "path": path, "file": file.to_string_lossy(),
            "placement": "bottom", "size": "large"
        }))
        .expect("parses");
        ok(api.dispatch(request));
        let mut starts: Vec<f64> = clips(&api, &path)
            .into_iter()
            .filter(|(_, item)| matches!(item.content, dm::Content::Title(_)))
            .map(|(_, item)| secs(item.start))
            .collect();
        starts.sort_by(f64::total_cmp);
        assert_eq!(starts.len(), 2);
        assert!(
            (starts[0] - 1.0).abs() < 1e-9 && (starts[1] - 4.0).abs() < 1e-9,
            "{starts:?}"
        );
        let empty = scratch.path().join("empty.srt");
        std::fs::write(&empty, "not subtitles").unwrap();
        err(api.dispatch(Request::CaptionsImport {
            path: path.clone(),
            file: empty.to_string_lossy().into_owned(),
            placement: None,
            size: None,
        }));
    }

    /// Heard words go on the timeline as one title each, where they were
    /// said over their clip, in one undo step; a request with no words, or
    /// for a clip that is not there, is refused.
    #[test]
    fn heard_words_are_placed_as_captions_over_their_clip() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Captioned");
        let added = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddMedia {
                item: still("/nowhere/still.png"),
            }),
        })));
        let placed = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddClipAtFirstFree {
                media_id: added.created_id.expect("minted"),
                start: 2.0,
            }),
        })));
        let _ = placed;
        let clip_id = clips(&api, &path)[0].0.to_string();
        let request: Request = serde_json::from_value(json!({
            "method": "captions.place", "path": path, "clipId": clip_id,
            "segments": [
                { "start": 0.0, "end": 1.5, "text": " Hello there " },
                { "start": 1.5, "end": 1.6, "text": "   " },
                { "start": 2.0, "end": 3.0, "text": "again" }
            ],
            "placement": "top"
        }))
        .expect("parses");
        ok(api.dispatch(request));
        let titles: Vec<dm::Item> = clips(&api, &path)
            .into_iter()
            .map(|(_, item)| item)
            .filter(|item| matches!(item.content, dm::Content::Title(_)))
            .collect();
        assert_eq!(titles.len(), 2, "the silent stretch is left out");
        let first = titles
            .iter()
            .find(|clip| (secs(clip.start) - 2.0).abs() < 1e-9)
            .expect("the first caption where it was said");
        assert!((long(first.len) - 1.5).abs() < 1e-9);
        assert!(
            first.picture.offset_y.value < 0.0,
            "top is above the middle (offsets run down): {}",
            first.picture.offset_y.value
        );
        // One undo takes every caption away.
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        assert!(
            clips(&api, &path)
                .iter()
                .all(|(_, clip)| !matches!(clip.content, dm::Content::Title(_)))
        );
        err(api.dispatch(Request::CaptionsPlace {
            path: path.clone(),
            clip_id: clip_id.clone(),
            segments: Vec::new(),
            placement: None,
            size: None,
            style: None,
            layout: None,
        }));
        err(api.dispatch(Request::CaptionsPlace {
            path,
            clip_id: "no-such-clip".to_owned(),
            segments: vec![CaptionSegment {
                start: 0.0,
                end: 1.0,
                text: "hi".to_owned(),
                words: None,
            }],
            placement: None,
            size: None,
            style: None,
            layout: None,
        }));
    }

    /// The captions are listed with their words, their times and the clip
    /// they were heard in, and a list's edits are one undo step: new text
    /// keeping the words' times, a split where a word is said, a join, a
    /// move that leaves the clip, a keyword, a replace that counts, and a
    /// delete.
    #[test]
    fn captions_are_listed_and_edited_as_one_step() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Listed");
        let added = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddMedia {
                item: still("/nowhere/still.png"),
            }),
        })));
        ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddClipAtFirstFree {
                media_id: added.created_id.expect("minted"),
                start: 2.0,
            }),
        }));
        let clip_id = clips(&api, &path)[0].0.to_string();
        let request: Request = serde_json::from_value(json!({
            "method": "captions.place", "path": path, "clipId": clip_id,
            "segments": [
                { "start": 0.0, "end": 1.5, "text": "the cat sat",
                  "words": [
                    { "start": 0.0, "end": 0.4, "text": "the" },
                    { "start": 0.5, "end": 0.9, "text": "cat" },
                    { "start": 1.0, "end": 1.4, "text": "sat" }
                  ] },
                { "start": 2.0, "end": 3.0, "text": "a cat",
                  "words": [
                    { "start": 2.0, "end": 2.4, "text": "a" },
                    { "start": 2.5, "end": 2.9, "text": "cat" }
                  ] }
            ],
            "layout": { "wordsPerLine": 3, "lines": 1 }
        }))
        .expect("parses");
        ok(api.dispatch(request));
        let list = |api: &mut Api| -> Vec<CaptionInfo> {
            match ok(api.dispatch(Request::CaptionsList {
                path: path.clone(),
                lane_id: None,
            })) {
                Reply::Captions(list) => list,
                _ => panic!("not a list"),
            }
        };
        let before = list(&mut api);
        let texts: Vec<&str> = before.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["the cat sat", "a cat"]);
        assert!(
            before
                .iter()
                .all(|c| c.heard_in.as_deref() == Some(&clip_id))
        );
        assert_eq!(before[0].words[1].text, "cat");
        assert!((before[0].words[1].start.expect("timed") - 2.5).abs() < 1e-6);
        let edit = |api: &mut Api, edits: serde_json::Value| -> CaptionsEdited {
            let request: Request = serde_json::from_value(json!({
                "method": "captions.edit", "path": path, "edits": edits
            }))
            .expect("parses");
            match ok(api.dispatch(request)) {
                Reply::CaptionsEdited(edited) => *edited,
                _ => panic!("not an edit"),
            }
        };
        let (first, second) = (before[0].id.clone(), before[1].id.clone());
        let edited = edit(
            &mut api,
            json!([
                { "op": "replace", "find": "CAT", "with": "dog", "wholeWord": true },
                { "op": "setKeyword", "id": first, "word": 1, "on": true },
                { "op": "split", "id": first, "atWord": 1 }
            ]),
        );
        assert_eq!(edited.replaced, 2);
        let after = list(&mut api);
        let texts: Vec<&str> = after.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["the", "dog sat", "a dog"]);
        // The second part starts where its first word is said, the word
        // keeping its time and its mark, and both stay with the clip.
        assert!((after[1].start - 2.5).abs() < 1e-6, "{}", after[1].start);
        assert!((after[1].words[0].start.expect("timed") - 2.5).abs() < 1e-6);
        assert!(after[1].words[0].keyword);
        assert!(
            after
                .iter()
                .all(|c| c.heard_in.as_deref() == Some(&clip_id))
        );
        // One undo takes it all back.
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        assert_eq!(list(&mut api), before);
        edit(
            &mut api,
            json!([
                { "op": "setText", "id": first, "text": "the cats sat" },
                { "op": "merge", "id": first }
            ]),
        );
        let merged = list(&mut api);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].text, "the cats sat a cat");
        assert!((merged[0].end - 4.9).abs() < 1e-6, "to the second's end");
        let times: Vec<Option<f64>> = merged[0].words.iter().map(|w| w.start).collect();
        assert_eq!(times.len(), 5);
        assert!(times.iter().all(Option::is_some), "{times:?}");
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        edit(
            &mut api,
            json!([
                { "op": "shift", "ids": [second], "seconds": 0.5 },
                { "op": "delete", "ids": [first] }
            ]),
        );
        let moved = list(&mut api);
        assert_eq!(moved.len(), 1);
        assert!((moved[0].start - 4.5).abs() < 1e-6);
        assert_eq!(moved[0].heard_in, None, "moved by hand");
        // Edits that cannot be made are refused, and change nothing.
        let request: Request = serde_json::from_value(json!({
            "method": "captions.edit", "path": path,
            "edits": [{ "op": "split", "id": second, "atWord": 0 }]
        }))
        .expect("parses");
        err(api.dispatch(request));
        assert_eq!(list(&mut api), moved);
    }

    /// Heard words are laid into captions afresh in the style's layout or
    /// the one asked for over it, each caption holding its words timed
    /// from its own start and the style's word looks; a word corrected
    /// since is timed between its neighbours. An unknown style or a layout
    /// out of reason is refused.
    #[test]
    fn heard_words_are_laid_out_and_styled_as_asked() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Worded");
        let added = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddMedia {
                item: still("/nowhere/still.png"),
            }),
        })));
        ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddClipAtFirstFree {
                media_id: added.created_id.expect("minted"),
                start: 2.0,
            }),
        }));
        let clip_id = clips(&api, &path)[0].0.to_string();
        let segment = |text: &str| {
            json!({
                "start": 0.0, "end": 2.5, "text": text,
                "words": [
                    { "start": 0.0, "end": 0.5, "text": "one" },
                    { "start": 0.625, "end": 1.125, "text": "two", "keyword": true },
                    { "start": 1.25, "end": 1.75, "text": "three" },
                    { "start": 1.875, "end": 2.375, "text": "four" }
                ]
            })
        };
        let titles = |api: &Api| -> Vec<(f64, dm::Title)> {
            let mut titles: Vec<(f64, dm::Title)> = clips(api, &path)
                .into_iter()
                .filter_map(|(_, item)| match item.content {
                    dm::Content::Title(title) => Some((secs(item.start), title)),
                    _ => None,
                })
                .collect();
            titles.sort_by(|a, b| a.0.total_cmp(&b.0));
            titles
        };
        // A word at a time, asked for over the style's own layout.
        let request: Request = serde_json::from_value(json!({
            "method": "captions.place", "path": path, "clipId": clip_id,
            "segments": [segment("one two three four")],
            "style": "concat.highlight",
            "layout": { "wordsPerLine": 1 }
        }))
        .expect("parses");
        ok(api.dispatch(request));
        let placed = titles(&api);
        let texts: Vec<&str> = placed.iter().map(|(_, t)| t.content.as_str()).collect();
        assert_eq!(texts, ["one", "two", "three", "four"]);
        assert!((placed[1].0 - 2.625).abs() < 1e-6, "where it was said");
        let (_, two) = &placed[1];
        assert_eq!(two.words.len(), 1);
        assert_eq!(
            (two.words[0].start, two.words[0].from, two.words[0].to),
            (0.0, 0, 3)
        );
        assert!(two.words[0].keyword, "the keyword is kept");
        assert_eq!(
            two.word_looks.as_ref().and_then(|looks| looks.spoken.color),
            Some(dm::Color::rgb(0xff, 0xd6, 0x0a))
        );
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));

        // Two lines a screen of twelve characters each: one screen.
        let request: Request = serde_json::from_value(json!({
            "method": "captions.place", "path": path, "clipId": clip_id,
            "segments": [segment("one two three four")],
            "layout": { "charsPerLine": 12, "linesPerScreen": 2 }
        }))
        .expect("parses");
        ok(api.dispatch(request));
        let placed = titles(&api);
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[0].1.content, "one two\nthree four");
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));

        // Classic, with a word corrected: one caption, its words timed.
        let request: Request = serde_json::from_value(json!({
            "method": "captions.place", "path": path, "clipId": clip_id,
            "segments": [segment("one two tree four")]
        }))
        .expect("parses");
        ok(api.dispatch(request));
        let placed = titles(&api);
        assert_eq!(placed.len(), 1);
        let (at, caption) = &placed[0];
        assert!((at - 2.0).abs() < 1e-6);
        assert_eq!(caption.content, "one two tree four");
        let times: Vec<(f64, u32)> = caption.words.iter().map(|w| (w.start, w.from)).collect();
        assert_eq!(times, [(0.0, 0), (0.625, 4), (1.125, 8), (1.875, 13)]);
        assert!(caption.word_looks.is_none(), "classic has none");
        assert!(caption.stroke_width > 0.0, "classic is outlined");

        let layouts = [
            (Some("neon"), None),
            (
                None,
                Some(CaptionLayoutChange {
                    lines_per_screen: Some(40),
                    ..CaptionLayoutChange::default()
                }),
            ),
        ];
        for (style, layout) in layouts {
            err(api.dispatch(Request::CaptionsPlace {
                path: path.clone(),
                clip_id: clip_id.clone(),
                segments: vec![CaptionSegment {
                    start: 0.0,
                    end: 1.0,
                    text: "hi".to_owned(),
                    words: None,
                }],
                placement: None,
                size: None,
                style: style.map(str::to_owned),
                layout,
            }));
        }
    }

    /// The caption styles are data: an id, a name and its key, a layout,
    /// a look with its words' looks in it, and a card.
    #[test]
    fn the_caption_styles_are_listed_with_their_looks() {
        let (mut api, _scratch, _) = api();
        let request: Request =
            serde_json::from_value(json!({ "method": "captions.styles" })).expect("parses");
        let styles = serde_json::to_value(ok(api.dispatch(request))).expect("serialises");
        let styles = styles.as_array().expect("a list");
        let ids: Vec<&str> = styles.iter().filter_map(|s| s["id"].as_str()).collect();
        assert_eq!(
            ids,
            [
                "concat.classic",
                "concat.highlight",
                "concat.karaoke",
                "concat.pop",
                "concat.flash",
                "concat.box",
                "concat.subtle"
            ]
        );
        assert_eq!(styles[1]["name"], "Highlight");
        assert_eq!(styles[1]["nameKey"], "captionStyle.highlight");
        assert_eq!(styles[1]["look"]["wordLooks"]["spoken"]["color"], "#ffd60a");
        assert!(styles[0]["look"].get("wordLooks").is_none());
        assert_eq!(styles[3]["look"]["wordLooks"]["motion"]["kind"], "pop");
        assert_eq!(styles[3]["layout"]["wordsPerLine"], 3);
        assert_eq!(styles[3]["motion"], "pop");
        assert_eq!(styles[4]["layout"]["wordsPerLine"], 1);
        assert_eq!(styles[6]["layout"]["linesPerScreen"], 2);
        assert_eq!(styles[0]["look"]["content"], "");
        assert_eq!(styles[3]["sample"], "Every word\npops in");
        for style in styles {
            let preview = style["preview"].as_str().expect("a card");
            assert!(std::path::Path::new(preview).is_file(), "{preview}");
            let frames = style["frames"].as_array().expect("its line played");
            assert!(!frames.is_empty(), "{}", style["id"]);
            let moves = style.get("motion").is_some();
            for frame in frames {
                assert!(std::path::Path::new(frame["base"].as_str().unwrap()).is_file());
                assert_eq!(frame.get("word").is_some(), moves, "{}", style["id"]);
            }
        }
        // In the language asked for, a region or script after it or not.
        let request: Request =
            serde_json::from_value(json!({ "method": "captions.styles", "language": "fr-CA" }))
                .expect("parses");
        let french = serde_json::to_value(ok(api.dispatch(request))).expect("serialises");
        assert_eq!(french[3]["sample"], "Chaque mot\njaillit");
        let request: Request = serde_json::from_value(
            json!({ "method": "captions.styles", "language": "zh-Hant-TW" }),
        )
        .expect("parses");
        let chinese = serde_json::to_value(ok(api.dispatch(request))).expect("serialises");
        assert_eq!(chinese[3]["sample"], "每個詞\n跳出來");
    }

    /// Freeze splits a picture and holds it in one undo step; reverse and
    /// replace refuse what they cannot do before touching anything.
    #[test]
    fn a_clip_is_frozen_and_reverse_and_replace_refuse_what_they_cannot_do() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Held");
        let added = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddMedia {
                item: still("/nowhere/still.png"),
            }),
        })));
        let placed = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddClipAtFirstFree {
                media_id: added.created_id.expect("minted"),
                start: 0.0,
            }),
        })));
        let _ = placed;
        let (clip_id, item) = clips(&api, &path).remove(0);
        let clip = facts(&doc(&api, &path), &clip_id.to_string()).expect("facts");
        let half = long(item.len) / 2.0;
        let request: Request = serde_json::from_value(json!({
            "method": "clips.freeze", "path": path, "clipId": clip_id.to_string(),
            "time": half, "duration": 2.0
        }))
        .expect("parses");
        ok(api.dispatch(request));
        let held = clips(&api, &path);
        assert_eq!(held.len(), 3, "the clip, the hold, the rest of the clip");
        let hold = held
            .iter()
            .find(|(_, held)| (secs(held.start) - half).abs() < 1e-9)
            .expect("a hold where the playhead was");
        assert!((long(hold.1.len) - 2.0).abs() < 1e-9);
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        assert_eq!(clips(&api, &path).len(), 1, "one undo step");
        let clip_id = clip_id.to_string();

        let refused = err(api.dispatch(Request::ClipsReverse {
            path: path.clone(),
            clip_id: clip_id.clone(),
        }));
        assert!(refused.message.contains("nothing to reverse"), "{refused}");
        let moved = err(api.dispatch(Request::ClipsUseReversed {
            path: path.clone(),
            clip_id: clip_id.clone(),
            file: "/nowhere/reversed.mp4".to_owned(),
            source_start: clip.source_start + 1.0,
            covered: clip.duration * clip.speed,
        }));
        assert!(moved.message.contains("changed"), "{moved}");
        err(api.dispatch(Request::ClipsReplace {
            path: path.clone(),
            clip_id: clip_id.clone(),
            file: "/nowhere/else.mp4".to_owned(),
        }));
        err(api.dispatch(Request::ClipsFreeze {
            path,
            clip_id: "no-such-clip".to_owned(),
            time: 0.5,
            duration: None,
        }));
    }

    #[test]
    fn a_refusal_is_the_command_layers_sentence_with_its_code() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Refused");
        let document = doc(&api, &path);
        let showing = document.view.showing.expect("a timeline");
        let track_id = document
            .lanes
            .index()
            .of(showing)
            .next()
            .expect("a lane")
            .0
            .to_string();
        let refused = err(api.dispatch(Request::EditApply {
            path,
            gesture: None,
            command: Box::new(Command::AddClip {
                media_id: "m999".to_owned(),
                track_id,
                start: 0.0,
                ripple: false,
            }),
        }));
        assert_eq!(refused.code, ErrorCode::Refused);
        assert!(refused.message.contains("m999"), "{}", refused.message);
    }

    #[test]
    fn creating_over_a_project_is_refused() {
        let (mut api, scratch, _) = api();
        let location = scratch.path().to_string_lossy().into_owned();
        let create = || Request::ProjectCreate {
            location: location.clone(),
            name: "Twice".to_owned(),
            video: None,
        };
        ok(api.dispatch(create()));
        let again = err(api.dispatch(create()));
        assert_eq!(again.code, ErrorCode::Failed);
        assert!(again.message.contains("already exists"));
    }

    #[test]
    fn the_catalogue_lists_packages_with_their_knobs() {
        let packages = catalogue(Some("filter")).expect("kind");
        assert!(!packages.is_empty());
        assert!(packages.iter().all(|package| package.kind == "filter"));
        assert!(packages.windows(2).all(|pair| pair[0].id < pair[1].id));
        assert_eq!(
            catalogue(Some("look")).expect_err("not a kind").code,
            ErrorCode::Invalid
        );
        let all = catalogue(None).expect("all");
        assert!(all.len() > packages.len());
        assert!(all.iter().any(|package| !package.params.is_empty()));
    }

    #[test]
    fn a_method_on_a_closed_project_says_so() {
        let (mut api, _scratch, _) = api();
        let refused = err(api.dispatch(Request::EditUndo {
            path: "/never".to_owned(),
        }));
        assert_eq!(refused, not_open("/never"));
        assert_eq!(refused.code, ErrorCode::NotOpen);
    }

    #[test]
    fn undo_and_redo_step_the_history() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "History");
        ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddTextClip {
                above: false,
                track_id: None,
                start: 0.0,
                style: None,
                duration: Some(3.0),
                offset_y: None,
            }),
        }));
        let undone = view(ok(api.dispatch(Request::EditUndo { path: path.clone() })));
        assert!(clips(&api, &path).is_empty());
        assert!(undone.can_redo);
        ok(api.dispatch(Request::EditRedo { path: path.clone() }));
        assert_eq!(clips(&api, &path).len(), 1);
    }

    #[test]
    fn the_document_is_what_a_save_writes() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Doc");
        let document = match ok(api.dispatch(Request::ProjectDocument { path: path.clone() })) {
            Reply::Document(document) => document,
            _ => panic!("not a document"),
        };
        ok(api.dispatch(Request::ProjectSave {
            path: path.clone(),
            name: None,
        }));
        let saved = std::fs::read_to_string(concat_host::session::document_path(Path::new(&path)))
            .expect("saved");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&saved).expect("JSON"),
            document
        );
    }

    #[test]
    fn an_empty_timeline_has_nothing_to_export_and_no_job_to_cancel() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Empty");
        let refused = err(api.dispatch(Request::ExportRun {
            path,
            spec: ExportSpec {
                output: scratch
                    .path()
                    .join("out.mp4")
                    .to_string_lossy()
                    .into_owned(),
                ..ExportSpec::default()
            },
        }));
        assert_eq!(refused.code, ErrorCode::Refused);
        let missing = err(api.dispatch(Request::ExportCancel {
            job: "j1".to_owned(),
        }));
        assert_eq!(missing.code, ErrorCode::NotFound);
        assert_eq!(api.running(), 0);
    }

    #[test]
    fn an_export_is_a_job_that_reports_how_it_ended() {
        let (mut api, scratch, events) = api();
        let path = project(&mut api, &scratch, "Job");
        // A still that does not exist: the job starts, since the timeline
        // has a clip, and fails in the render, which is an event.
        let added = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddMedia {
                item: still("/nowhere/still.png"),
            }),
        })));
        ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddClipAtFirstFree {
                media_id: added.created_id.expect("minted"),
                start: 0.0,
            }),
        }));
        let started = match ok(api.dispatch(Request::ExportRun {
            path: path.clone(),
            spec: ExportSpec {
                output: scratch
                    .path()
                    .join("out.mp4")
                    .to_string_lossy()
                    .into_owned(),
                ..ExportSpec::default()
            },
        })) {
            Reply::Started(started) => started,
            _ => panic!("not a job"),
        };
        assert_eq!(started.job, "j1");
        api.finish();
        let events = events.lock().expect("events");
        let last = events.last().expect("the job said how it ended");
        assert_eq!(last.job(), "j1");
        match last {
            Event::ExportFailed {
                path: at, error, ..
            } => {
                assert_eq!(at, &path);
                assert_eq!(error.code, ErrorCode::Failed);
            }
            other => panic!("ended with {other:?}"),
        }
        drop(events);
        assert_eq!(api.running(), 0);
        // Asked afterwards, by a caller who was not listening, the job
        // says the same.
        let status = match ok(api.dispatch(Request::ExportStatus {
            job: "j1".to_owned(),
        })) {
            Reply::Job(status) => status,
            _ => panic!("not a job's status"),
        };
        assert_eq!(status.state, JobState::Failed);
        assert_eq!(status.path, path);
        assert_eq!(
            status.error.map(|error| error.code),
            Some(ErrorCode::Failed)
        );
        let unknown = err(api.dispatch(Request::ExportStatus {
            job: "j9".to_owned(),
        }));
        assert_eq!(unknown.code, ErrorCode::NotFound);
        assert_eq!(api.stopper().cancel_all(), 0, "nothing left to stop");
    }

    #[test]
    fn an_export_that_fails_on_a_file_under_a_folder_named_cancelled_ends_as_failed() {
        let (mut api, scratch, events) = api();
        let path = project(&mut api, &scratch, "Word");
        let added = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddMedia {
                item: still("/nowhere/cancelled/still.png"),
            }),
        })));
        ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddClipAtFirstFree {
                media_id: added.created_id.expect("minted"),
                start: 0.0,
            }),
        }));
        ok(api.dispatch(Request::ExportRun {
            path,
            spec: ExportSpec {
                output: scratch
                    .path()
                    .join("out.mp4")
                    .to_string_lossy()
                    .into_owned(),
                ..ExportSpec::default()
            },
        }));
        api.finish();
        let events = events.lock().expect("events");
        match events.last().expect("the job said how it ended") {
            Event::ExportFailed { error, .. } => {
                assert_eq!(error.code, ErrorCode::Failed, "{error}");
                assert!(
                    error.message.contains("/nowhere/cancelled/still.png"),
                    "the failure names the file, folder and all: {error}"
                );
            }
            other => panic!("ended with {other:?}"),
        }
    }

    /// A spoken word's move, drawn: captions in a popping and a rising
    /// style over a plain grey picture, composited as the monitor and an
    /// export composite them, a moment apart from the word's start. The
    /// word moves at first and has settled once its move is over. With
    /// `CONCAT_FRAMES_OUT` set, every frame is written there as a PNG to
    /// be looked at.
    #[test]
    fn a_spoken_word_s_move_is_drawn_frame_by_frame() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Moving");
        let grey = scratch.path().join("grey.png");
        write_png(&grey, 640, 360, &[0x60, 0x60, 0x60, 0xff].repeat(640 * 360)).expect("grey");
        let added = view(ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddMedia {
                item: still(&grey.to_string_lossy()),
            }),
        })));
        ok(api.dispatch(Request::EditApply {
            path: path.clone(),
            gesture: None,
            command: Box::new(Command::AddClipAtFirstFree {
                media_id: added.created_id.expect("minted"),
                start: 0.0,
            }),
        }));
        let clip_id = clips(&api, &path)[0].0.to_string();
        let out = std::env::var_os("CONCAT_FRAMES_OUT").map(std::path::PathBuf::from);
        // "two" is said 1.5 s in.
        let said = 1.5;
        for (style, name) in [("concat.pop", "pop"), ("concat.box", "rise")] {
            let request: Request = serde_json::from_value(json!({
                "method": "captions.place", "path": path, "clipId": clip_id,
                "style": style,
                "segments": [{
                    "start": 0.5, "end": 3.3, "text": "one two three",
                    "words": [
                        { "start": 0.5, "end": 1.3, "text": "one" },
                        { "start": 1.5, "end": 2.3, "text": "two" },
                        { "start": 2.5, "end": 3.3, "text": "three" }
                    ]
                }]
            }))
            .expect("parses");
            ok(api.dispatch(request));
            let mut frames = Vec::new();
            for after in [0.0, 0.05, 0.10, 0.20, 0.40, 0.60] {
                let (width, height, pixels) = api
                    .pixels(&path, said + after, Some((640, 360)))
                    .expect("a frame");
                if let Some(out) = &out {
                    std::fs::create_dir_all(out).expect("the folder");
                    let file = out.join(format!("{name}-{:03}ms.png", (after * 1000.0) as u32));
                    write_png(&file, width, height, &pixels).expect("written");
                }
                frames.push(pixels);
            }
            assert_ne!(frames[0], frames[4], "{name}: the word moves");
            assert_eq!(frames[4], frames[5], "{name}: and has settled");
            ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        }
    }

    /// The phone shares one API between its threads: a request that reads a
    /// file or draws lets it go first, and an edit made meanwhile goes in.
    #[test]
    fn an_edit_goes_in_while_a_picture_is_still_to_be_drawn() {
        let (mut api, scratch, _) = api();
        ok(api.dispatch(Request::ProjectCreate {
            location: scratch.path().to_string_lossy().into_owned(),
            name: "Apart".to_owned(),
            video: None,
        }));
        let path = scratch.path().join("Apart").to_string_lossy().into_owned();
        let missing = scratch
            .path()
            .join("none.mp4")
            .to_string_lossy()
            .into_owned();
        let output = scratch.path().join("cover.png");
        let cover = api.begin(Request::ProjectCover {
            path: path.clone(),
            output: output.to_string_lossy().into_owned(),
            width: Some(32),
            height: Some(18),
        });
        let strip = api.begin(Request::MediaFilmstrip {
            file: missing.clone(),
            from: None,
            to: None,
            count: 4,
            height: 32,
        });
        let peaks = api.begin(Request::MediaPeaks {
            path: Some(path.clone()),
            file: missing,
            stream: None,
            per_second: None,
        });
        // The edit, and the project closed, with all three still to do.
        assert!(matches!(
            api.begin(Request::EditUndo { path: path.clone() }),
            Begun::Ended(Response::Result(_))
        ));
        api.close(&path, true).expect("closes");
        for rest in [strip, peaks] {
            let Begun::Rest(rest) = rest else {
                panic!("a file is read with the API let go");
            };
            err(rest());
        }
        let Begun::Rest(cover) = cover else {
            panic!("a cover is drawn with the API let go");
        };
        ok(cover());
        assert!(output.is_file());
        // What it needs of a project is asked at once.
        assert!(matches!(
            api.begin(Request::PreviewFrame {
                path,
                time: 0.0,
                output: None,
                width: None,
                height: None,
            }),
            Begun::Ended(Response::Error(_))
        ));
    }

    #[test]
    fn a_frame_comes_back_inline_when_no_output_is_named() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Frame");
        let picture = match ok(api.dispatch(Request::PreviewFrame {
            path: path.clone(),
            time: 0.0,
            output: None,
            width: Some(16),
            height: Some(9),
        })) {
            Reply::Picture(picture) => picture,
            _ => panic!("not a picture"),
        };
        assert_eq!((picture.width, picture.height), (16, 9));
        let png = base64::engine::general_purpose::STANDARD
            .decode(picture.png)
            .expect("base64");
        let decoder = png::Decoder::new(std::io::Cursor::new(png));
        let reader = decoder.read_info().expect("a PNG");
        assert_eq!((reader.info().width, reader.info().height), (16, 9));

        let refused = err(api.dispatch(Request::PreviewFrame {
            path,
            time: 0.0,
            output: None,
            width: Some(0),
            height: Some(9),
        }));
        assert_eq!(refused.code, ErrorCode::Invalid);
    }

    /// Every blend mode the engine draws is taken by its name through
    /// `updateClip`, kept by the project's file, and drawn: no two of them
    /// alike over the same two colours.
    #[test]
    fn every_blend_mode_is_kept_and_drawn() {
        let (mut api, scratch, _) = api();
        let path = project(&mut api, &scratch, "Blends");
        let run = |api: &mut Api, command: serde_json::Value| {
            view(ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                command: Box::new(serde_json::from_value(command).expect("a command")),
                gesture: None,
            })))
            .created_id
        };
        let lane = run(&mut api, json!({ "op": "addTrack" })).expect("minted");
        let mut top = String::new();
        for (name, colour) in [("under", [100, 150, 200]), ("over", [200, 100, 50])] {
            let file = scratch.path().join(format!("{name}.png"));
            let out = std::fs::File::create(&file).expect("a file");
            let mut encoder = png::Encoder::new(out, 64, 36);
            encoder.set_color(png::ColorType::Rgb);
            encoder
                .write_header()
                .and_then(|mut writer| writer.write_image_data(&colour.repeat(64 * 36)))
                .expect("a PNG");
            let mut item = still(&file.to_string_lossy());
            (item.width, item.height) = (Some(64), Some(36));
            let add = serde_json::to_value(Command::AddMedia { item }).expect("json");
            let media = run(&mut api, add).expect("minted");
            let place = if name == "under" {
                json!({ "op": "addClipAtFirstFree", "mediaId": media, "start": 0.0 })
            } else {
                json!({ "op": "addClip", "mediaId": media, "trackId": lane, "start": 0.0 })
            };
            top = run(&mut api, place).expect("minted");
        }
        let mut seen = std::collections::HashMap::new();
        for mode in concat_core::Blend::ALL {
            let name = mode.name();
            run(
                &mut api,
                json!({ "op": "updateClip", "clipId": top, "patch": { "blend": name } }),
            );
            ok(api.dispatch(Request::ProjectClose {
                path: path.clone(),
                save: true,
            }));
            ok(api.dispatch(Request::ProjectOpen { path: path.clone() }));
            let (_, item) = clips(&api, &path)
                .into_iter()
                .find(|(id, _)| id.to_string() == top)
                .expect("the clip");
            assert_eq!(
                concat_export::flatten::blend_name(&item.picture.blend),
                name,
                "kept by its name"
            );
            let picture = match ok(api.dispatch(Request::PreviewFrame {
                path: path.clone(),
                time: 0.5,
                output: None,
                width: Some(64),
                height: Some(36),
            })) {
                Reply::Picture(picture) => picture,
                _ => panic!("not a picture"),
            };
            let png = base64::engine::general_purpose::STANDARD
                .decode(picture.png)
                .expect("base64");
            let mut reader = png::Decoder::new(std::io::Cursor::new(png))
                .read_info()
                .expect("a PNG");
            let mut pixels = vec![0; reader.output_buffer_size()];
            let info = reader.next_frame(&mut pixels).expect("its pixels");
            let at = (18 * 64 + 32) * info.color_type.samples();
            let drawn = [pixels[at], pixels[at + 1], pixels[at + 2]];
            if let Some(other) = seen.insert(drawn, name) {
                panic!("{name} and {other} both draw {drawn:?}");
            }
        }
    }

    #[test]
    fn writes_stay_under_the_roots() {
        let (mut api, scratch, _events) = api();
        let allowed = scratch.path().join("allowed");
        std::fs::create_dir_all(&allowed).expect("allowed");
        api.restrict_writes_to(vec![allowed.clone()]);
        let outside = scratch
            .path()
            .join("elsewhere")
            .to_string_lossy()
            .into_owned();
        let refused = err(api.dispatch(Request::ProjectCreate {
            location: outside.clone(),
            name: "Out".to_owned(),
            video: None,
        }));
        assert_eq!(refused.code, ErrorCode::Refused);
        assert!(!scratch.path().join("elsewhere").exists(), "nothing made");
        let inside = allowed.to_string_lossy().into_owned();
        ok(api.dispatch(Request::ProjectCreate {
            location: inside.clone(),
            name: "In".to_owned(),
            video: None,
        }));
        let path = format!("{inside}/In");
        for output in [
            format!("{inside}/../elsewhere/frame.png"),
            format!("{outside}/frame.png"),
        ] {
            let refused = err(api.dispatch(Request::PreviewFrame {
                path: path.clone(),
                time: 0.0,
                output: Some(output.clone()),
                width: None,
                height: None,
            }));
            assert_eq!(refused.code, ErrorCode::Refused, "{output}");
        }
        // Under the root, into a folder not there yet, is fine.
        let written = serde_json::to_value(ok(api.dispatch(Request::PreviewFrame {
            path,
            time: 0.0,
            output: Some(format!("{inside}/frames/first.png")),
            width: Some(16),
            height: Some(9),
        })))
        .expect("JSON");
        assert!(
            written["path"]
                .as_str()
                .is_some_and(|written| written.ends_with("first.png"))
        );
    }

    #[test]
    fn a_frame_over_8k_a_side_is_invalid() {
        let (mut api, scratch, _events) = api();
        let path = project(&mut api, &scratch, "Big");
        let refused = err(api.dispatch(Request::PreviewFrame {
            path,
            time: 0.0,
            output: None,
            width: Some(65_535),
            height: Some(65_535),
        }));
        assert_eq!(refused.code, ErrorCode::Invalid);
    }

    #[test]
    fn a_project_the_window_holds_is_refused_and_the_other_way_round() {
        let (mut api, scratch, _events) = api();
        let path = project(&mut api, &scratch, "Mine");
        ok(api.dispatch(Request::ProjectClose {
            path: path.clone(),
            save: false,
        }));
        let open = OpenProjects::default();
        api.share_open_projects(open.clone());
        open.claim(&path, Holder::Window)
            .expect("the window has it");
        let refused = err(api.dispatch(Request::ProjectOpen { path: path.clone() }));
        assert_eq!(refused.code, ErrorCode::Refused);
        open.release(&path);
        ok(api.dispatch(Request::ProjectOpen { path: path.clone() }));
        assert_eq!(open.holder(&path), Some(Holder::Api));
        assert_eq!(
            open.claim(&path, Holder::Window),
            Err(Refusal::Here(Holder::Api)),
            "and the window is refused in turn"
        );
        assert!(
            Path::new(&path).join(lock::FILE).exists(),
            "and every other process by the lock"
        );
        ok(api.dispatch(Request::ProjectClose {
            path: path.clone(),
            save: false,
        }));
        assert_eq!(open.holder(&path), None, "closing gives it back");
        assert!(!Path::new(&path).join(lock::FILE).exists(), "lock and all");
    }

    /// Two registers are two processes as far as the lock goes: an API
    /// that does not share the window's register - `concat --mcp` on its
    /// own - is kept off a folder the window has, and told the way in.
    #[test]
    fn a_project_another_process_holds_is_refused_with_the_way_in() {
        let (mut other, _other_scratch, _other_events) = api();
        let (mut api, scratch, _events) = api();
        let path = project(&mut api, &scratch, "Held");
        ok(api.dispatch(Request::ProjectClose {
            path: path.clone(),
            save: false,
        }));
        let window = lock::ProjectLock::acquire(Path::new(&path), "window").expect("the window");
        let refused = err(api.dispatch(Request::ProjectOpen { path: path.clone() }));
        assert_eq!(refused.code, ErrorCode::Refused);
        assert!(
            refused.message.contains("a Concat window (process"),
            "{}",
            refused.message
        );
        assert!(
            refused.message.contains("concat --mcp window"),
            "{}",
            refused.message
        );
        drop(window);
        ok(api.dispatch(Request::ProjectOpen { path: path.clone() }));

        let refused = err(other.dispatch(Request::ProjectOpen { path: path.clone() }));
        assert!(
            refused.message.contains("another Concat process"),
            "{}",
            refused.message
        );
    }

    /// Follows a thing in a clip and says what was found.
    fn track(
        api: &mut Api,
        events: &Mutex<Vec<Event>>,
        ask: serde_json::Value,
    ) -> Result<TrackFound, ApiError> {
        let request: Request = serde_json::from_value(ask).expect("parses");
        let Reply::Started(started) = ok(api.dispatch(request)) else {
            panic!("not a job");
        };
        api.finish();
        let all = events.lock().expect("events");
        all.iter()
            .rev()
            .find_map(|event| match event {
                Event::TrackDone { job, found, .. } if *job == started.job => {
                    Some(Ok(found.clone()))
                }
                Event::TrackFailed { job, error, .. } if *job == started.job => {
                    Some(Err(error.clone()))
                }
                _ => None,
            })
            .expect("it ended")
    }

    /// A file made with ffmpeg in the test's folder, or None on a machine
    /// without it.
    fn made(scratch: &tempfile::TempDir, name: &str, args: &[&str]) -> Option<String> {
        let file = scratch.path().join(name).to_string_lossy().into_owned();
        std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y"])
            .args(args)
            .arg(&file)
            .status()
            .is_ok_and(|status| status.success())
            .then_some(file)
    }

    /// `file` brought in and laid at the start: its clip.
    fn laid(api: &mut Api, path: &str, file: &str) -> String {
        let item = media::probe(file).expect("probes").to_new_media();
        api.apply_doc(path, DocCommand::AddMedia { media: item })
            .expect("added");
        let media = doc(api, path)
            .media
            .iter()
            .find(|(_, media)| media.path == file)
            .map(|(id, _)| id.to_string())
            .expect("in the bin");
        ok(api.dispatch(Request::EditApply {
            path: path.to_owned(),
            command: Box::new(Command::AddClipAtFirstFree {
                media_id: media.clone(),
                start: 0.0,
            }),
            gesture: None,
        }));
        clips(api, path)
            .into_iter()
            .find(|(_, item)| matches!(&item.content, dm::Content::Media(cut) if cut.media.to_string() == media))
            .map(|(id, _)| id.to_string())
            .expect("on the timeline")
    }

    /// Runs the bridge's actions, all of which must go through.
    fn bridged(api: &mut Api, path: &str, actions: serde_json::Value) {
        let Reply::Bridge(report) = ok(api.dispatch(Request::BridgeRun {
            path: path.to_owned(),
            actions: actions.as_array().expect("a list").clone(),
            dry_run: false,
        })) else {
            panic!("not a report");
        };
        assert!(report.actions.iter().all(|a| a.ok), "{:?}", report.actions);
    }

    /// The size [`middle`] looks at frames in.
    const SEEN: (u32, u32) = (640, 360);

    /// The middle of everything magenta, or green, in the frame at a time,
    /// and how many pixels that is.
    fn middle(api: &mut Api, path: &str, time: f64, magenta: bool) -> Option<(f64, f64, usize)> {
        let (_, _, px) = api.pixels(path, time, Some(SEEN)).expect("draws");
        let (mut x, mut y, mut n) = (0.0, 0.0, 0);
        for (k, p) in px.chunks_exact(4).enumerate() {
            let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
            let hit = if magenta {
                r - g > 70 && b - g > 40
            } else {
                g - r > 120 && g - b > 120
            };
            if hit {
                x += f64::from(k as u32 % SEEN.0);
                y += f64::from(k as u32 / SEEN.0);
                n += 1;
            }
        }
        (n > 0).then(|| (x / n as f64, y / n as f64, n))
    }

    /// A picture of a thing with a magenta middle.
    const THING: &str = "nullsrc=s=64x64:r=30:d=0.03,format=yuv444p,geq=lum='if(lt(hypot(X-32,Y-32),7),110,120+100*sin(X/4+Y/9)*sin(Y/5))':cb='if(lt(hypot(X-32,Y-32),7),200,128)':cr='if(lt(hypot(X-32,Y-32),7),220,128)',loop=-1:1,trim=duration=3,setpts=N/30/TB";
    /// And of a green square to put on it.
    const DOT: [&str; 6] = [
        "-f",
        "lavfi",
        "-i",
        "color=0x00ff00:s=60x60",
        "-frames:v",
        "1",
    ];

    /// Moments of [`crossing`], in all of which the thing is in sight.
    const TIMES: [f64; 7] = [0.0, 0.3, 0.6, 0.8, 1.5, 1.8, 2.0];

    /// A thing with a magenta middle crossing a film, whose clip is cropped,
    /// mirrored, turned, grown and moved by keys; out of sight from 0.9 to
    /// 1.2 seconds when it is `hidden`. None without ffmpeg.
    fn crossing(
        api: &mut Api,
        scratch: &tempfile::TempDir,
        path: &str,
        hidden: bool,
    ) -> Option<String> {
        let shown = if hidden {
            ":enable='not(between(t,0.89,1.19))'"
        } else {
            ""
        };
        let film = made(
            scratch,
            "film.mp4",
            &[
                "-f",
                "lavfi",
                "-i",
                "nullsrc=s=320x180:r=30:d=0.03,format=yuv444p,geq=lum='120+30*sin(X/11)*cos(Y/8)':cb=128:cr=128,loop=-1:1,trim=duration=2.1,setpts=N/30/TB",
                "-f",
                "lavfi",
                "-i",
                THING,
                "-filter_complex",
                &format!(
                    "[0][1]overlay=x='70+60*t':y='58+22*sin(4*t)'{shown}:shortest=1,format=yuv420p"
                ),
                "-crf",
                "12",
            ],
        )?;
        let film = laid(api, path, &film);
        let id: ItemId = film.parse().expect("an id");
        api.apply_doc(
            path,
            DocCommand::UpdateClip {
                item: id,
                patch: concat_doc::commands::ItemPatch {
                    crop: Some(Some(dm::Crop {
                        left: 0.1,
                        top: 0.0,
                        right: 0.0,
                        bottom: 0.05,
                    })),
                    ..Default::default()
                },
            },
        )
        .expect("cropped");
        bridged(
            api,
            path,
            json!([
                { "do": "set_transform", "clip": film, "scale": 1.15, "rotation": 12.0, "mirror": true, "anchor_x": 0.2 },
                { "do": "set_keys", "clip": film, "property": "x", "keys": [{ "time": 0.0, "value": -0.05 }, { "time": 1.8, "value": 0.08, "curve": "ease_out" }] }
            ]),
        );
        Some(film)
    }

    /// A green sticker put on the thing covers its middle in the frames the
    /// renderer draws, is hidden while the thing is, and is one step to undo.
    #[test]
    fn a_sticker_goes_along_with_what_was_followed() {
        let (mut api, scratch, events) = api();
        let path = project(&mut api, &scratch, "Followed");
        let Some(film) = crossing(&mut api, &scratch, &path, true) else {
            return; // no ffmpeg on this machine
        };
        let dot = made(&scratch, "dot.png", &DOT).expect("a picture");
        let (w, h) = (f64::from(SEEN.0), f64::from(SEEN.1));
        let times = TIMES;
        let truth: Vec<(f64, f64, usize)> = times
            .iter()
            .map(|t| middle(&mut api, &path, *t, true).expect("it shows"))
            .collect();

        // Pointed at on the frame, as on a preview, half a second in.
        let there = middle(&mut api, &path, 0.5, true).expect("it shows");
        let point = json!({ "kind": "point", "x": there.0 / w, "y": there.1 / h, "size": 0.3 });
        let ask = json!({ "method": "clips.track", "path": path, "clipId": film, "at": 0.5, "target": point, "space": "frame" });
        let found = track(&mut api, &events, ask.clone()).expect("followed");
        assert!((0.8..0.95).contains(&found.seen), "{}", found.seen);
        assert_eq!(found.lost.len(), 1, "{:?}", found.lost);
        assert!((found.lost[0].from - 0.9).abs() < 0.07 && (found.lost[0].to - 1.2).abs() < 0.2);
        let said = found.path.iter().find(|p| (p.time - 1.8).abs() < 0.02);
        let said = said.expect("seen then");
        assert!((said.x * w - truth[5].0).abs() < 4.0, "{said:?}");
        assert!((said.y * h - truth[5].1).abs() < 4.0, "{said:?}");
        // Asked again, it is known.
        assert_eq!(track(&mut api, &events, ask).expect("kept"), found);

        let sticker = laid(&mut api, &path, &dot);
        bridged(
            &mut api,
            &path,
            json!([
                { "do": "set_transform", "clip": sticker, "scale": 0.12, "anchor_x": 0.3 },
                { "do": "attach", "clip": sticker, "to": film, "track": found.id, "snap": true, "scale": false, "lost": "hide" }
            ]),
        );
        let off = |api: &mut Api| -> Vec<f64> {
            times
                .iter()
                .zip(&truth)
                .map(|(t, was)| {
                    let now = middle(api, &path, *t, false).expect("the sticker shows");
                    (now.0 - was.0).hypot(now.1 - was.1)
                })
                .collect()
        };
        // Its fixed point is on the thing: a little to the side of its own
        // middle, and by as much all through.
        let away = 0.3 * 0.12 * h;
        for off in off(&mut api) {
            assert!((off - away).abs() < 4.0, "{off} and not {away}");
        }
        assert!(
            middle(&mut api, &path, 1.05, false).is_none(),
            "hidden while gone"
        );
        let keyed = |api: &Api| {
            let item: ItemId = sticker.parse().expect("an id");
            doc(api, &path)
                .items
                .get(item)
                .expect("there")
                .picture
                .offset_x
                .keys
                .len()
        };
        assert!((3..60).contains(&keyed(&api)), "{} keys", keyed(&api));
        // One step to undo.
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        assert_eq!(keyed(&api), 0);

        // Where it is, it stays by the thing, through the gap too.
        bridged(
            &mut api,
            &path,
            json!([
                { "do": "set_transform", "clip": sticker, "scale": 0.12, "anchor_x": 0.0, "x": 0.2, "y": 0.05 },
                { "do": "attach", "clip": sticker, "to": film, "track": found.id }
            ]),
        );
        let off = off(&mut api);
        assert!(off.iter().all(|one| (one - off[0]).abs() < 5.0), "{off:?}");
        assert!(middle(&mut api, &path, 1.05, false).is_some());
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
    }

    /// An effect put on the thing takes it out wherever it is, and nothing
    /// else. Big pixels and not a blur: a wide blur does not finish on
    /// Windows' software adapter (see `heavy_gpu` in concat-render).
    #[test]
    fn an_effect_goes_where_the_thing_goes() {
        let (mut api, scratch, events) = api();
        let path = project(&mut api, &scratch, "Hidden");
        let Some(film) = crossing(&mut api, &scratch, &path, false) else {
            return; // no ffmpeg on this machine
        };
        let there = middle(&mut api, &path, 1.8, true).expect("it shows");
        let (x, y) = (there.0 / f64::from(SEEN.0), there.1 / f64::from(SEEN.1));
        let ask = json!({ "method": "clips.track", "path": path, "clipId": film, "at": 1.8, "target": { "kind": "point", "x": x, "y": y, "size": 0.3 }, "space": "frame" });
        let found = track(&mut api, &events, ask).expect("followed");

        // It takes the magenta out where it is, and only there.
        let plain = api.pixels(&path, 1.8, Some(SEEN)).expect("draws").2;
        bridged(
            &mut api,
            &path,
            json!([{ "do": "attach_effect", "clip": film, "track": found.id, "effect": "concat.pixelate", "params": { "size": 64 }, "grow": 1.6 }]),
        );
        let hidden = api.pixels(&path, 1.8, Some(SEEN)).expect("draws").2;
        let (mut near, mut far) = (0, 0);
        for (k, (a, b)) in plain
            .chunks_exact(4)
            .zip(hidden.chunks_exact(4))
            .enumerate()
        {
            let (x, y) = (f64::from(k as u32 % SEEN.0), f64::from(k as u32 / SEEN.0));
            let away = (x - there.0).hypot(y - there.1);
            if (0..3).any(|c| a[c].abs_diff(b[c]) > 12) {
                if away < 80.0 {
                    near += 1;
                } else if away > 140.0 {
                    far += 1;
                }
            }
        }
        assert!(near > 500 && far == 0, "{near} near and {far} far");
        for t in TIMES {
            let left = middle(&mut api, &path, t, true).map_or(0, |found| found.2);
            assert!(left < 30, "{left} still magenta at {t}");
        }

        // A chain sent back whole keeps it there: with one laid before it,
        // moved, or left alone, and also from a caller that says no masks.
        let film: ItemId = film.parse().expect("an id");
        let sent = |api: &mut Api, links: serde_json::Value| -> Vec<(String, bool)> {
            let command = json!({ "op": "updateClip", "clipId": film.to_string(), "patch": { "videoEffects": links } });
            ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                command: Box::new(serde_json::from_value(command).expect("a command")),
                gesture: None,
            }));
            let document = doc(api, &path);
            let item = document.items.get(film).expect("there");
            item.effects
                .iter()
                .filter_map(dm::Entry::known)
                .map(|effect| (effect.package.clone(), effect.mask.is_some()))
                .collect()
        };
        let pixels = |masked: bool| ("concat.pixelate".to_owned(), masked);
        let glow = ("concat.glow".to_owned(), false);
        let unsaid = json!({ "id": "concat.pixelate", "params": { "size": 32 } });
        assert_eq!(
            sent(&mut api, json!([unsaid, { "id": "concat.glow" }])),
            [pixels(true), glow.clone()]
        );
        let document = doc(&api, &path);
        let mask = document
            .items
            .get(film)
            .and_then(|item| item.effects.iter().find_map(dm::Entry::known)?.mask)
            .expect("a mask")
            .to_string();
        let said = json!({ "id": "concat.pixelate", "mask": mask });
        assert_eq!(
            sent(&mut api, json!([{ "id": "concat.glow" }, said, unsaid])),
            [glow, pixels(true), pixels(false)]
        );
        assert_eq!(sent(&mut api, json!([said])), [pixels(true)]);
        // One of a mask this clip has not is better missing than everywhere.
        assert!(
            sent(
                &mut api,
                json!([{ "id": "concat.pixelate", "mask": "mk9999" }])
            )
            .is_empty()
        );
    }

    /// What cannot be followed or attached is refused in words, and a
    /// following that is stopped says so.
    #[test]
    fn a_following_that_cannot_be_says_why() {
        let (mut api, scratch, events) = api();
        let path = project(&mut api, &scratch, "Refused");
        let Some(film) = crossing(&mut api, &scratch, &path, false) else {
            return; // no ffmpeg on this machine
        };
        let point = json!({ "kind": "point", "x": 0.5, "y": 0.5, "size": 0.3 });
        // What cannot be is said.
        let refused =
            |api: &mut Api, action: serde_json::Value| match ok(api.dispatch(Request::BridgeRun {
                path: path.clone(),
                actions: vec![action],
                dry_run: true,
            })) {
                Reply::Bridge(report) => report.actions[0].error.is_some(),
                _ => panic!("not a report"),
            };
        assert!(refused(
            &mut api,
            json!({ "do": "attach", "clip": film, "to": film, "track": "nothing" })
        ));
        assert!(refused(
            &mut api,
            json!({ "do": "attach_effect", "clip": film, "track": "nothing", "effect": "concat.gaussian-blur" })
        ));
        let nobody = json!({ "method": "clips.track", "path": path, "clipId": film, "target": { "kind": "head", "index": 9 } });
        let error = track(&mut api, &events, nobody).expect_err("nobody there");
        assert!(error.message.contains("no head"), "{error}");

        // A following that is stopped says so and leaves nothing behind.
        let other = json!({ "method": "clips.track", "path": path, "clipId": film, "at": 0.5, "target": point, "space": "frame" });
        let Reply::Started(started) =
            ok(api.dispatch(serde_json::from_value(other).expect("parses")))
        else {
            panic!("not a job");
        };
        ok(api.dispatch(Request::TrackCancel {
            job: started.job.clone(),
        }));
        api.finish();
        let all = events.lock().expect("events");
        assert!(all.iter().any(|event| matches!(event,
            Event::TrackFailed { job, error, .. } if *job == started.job && error.code == ErrorCode::Cancelled)));
    }

    /// The picture of a stabilized clip is not where the file has it; what
    /// is put on a thing in it is where the renderer shows the thing.
    #[test]
    fn a_sticker_goes_along_in_a_stabilized_clip() {
        let (mut api, scratch, events) = api();
        let path = project(&mut api, &scratch, "Steadied");
        let film = made(
            &scratch,
            "film.mp4",
            &[
                "-f",
                "lavfi",
                "-i",
                "nullsrc=s=400x240:r=30:d=0.03,format=yuv444p,geq=lum='120+50*sin(X/11)*cos(Y/8)+30*sin(X*Y/900)':cb=128:cr=128,loop=-1:1,trim=duration=3,setpts=N/30/TB",
                "-f",
                "lavfi",
                "-i",
                THING,
                "-filter_complex",
                "[0][1]overlay=x='90+40*t':y=90,crop=320:180:x='40+12*sin(9*t)':y='30+10*cos(7*t)',format=yuv420p",
                "-crf",
                "12",
            ],
        );
        let (Some(film), Some(dot)) = (film, made(&scratch, "dot.png", &DOT)) else {
            return; // no ffmpeg on this machine
        };
        let film = laid(&mut api, &path, &film);
        api.apply_doc(
            &path,
            DocCommand::SetClipStabilize {
                item: film.parse().expect("an id"),
                stabilize: Some(dm::Stabilize {
                    smoothness: 0.8,
                    max_zoom: 1.3,
                    keep_rotation: false,
                    tripod: false,
                }),
            },
        )
        .expect("to be stabilized");
        let project_dir = std::path::PathBuf::from(&path);
        for (_, request) in Stabilizers::requests(&doc(&api, &path), &project_dir) {
            api.stabilizers
                .analyse(&request, &mut |_| {})
                .expect("measured");
        }
        let times = [0.0, 0.4, 0.8, 1.3, 1.7, 2.2, 2.6, 2.9];
        let truth: Vec<(f64, f64, usize)> = times
            .iter()
            .map(|t| middle(&mut api, &path, *t, true).expect("it shows"))
            .collect();
        let (x, y) = (
            truth[2].0 / f64::from(SEEN.0),
            truth[2].1 / f64::from(SEEN.1),
        );
        let ask = json!({ "method": "clips.track", "path": path, "clipId": film, "at": 0.8, "target": { "kind": "point", "x": x, "y": y, "size": 0.3 } });
        let found = track(&mut api, &events, ask).expect("followed");
        assert!(found.seen > 0.98, "{}", found.seen);
        let sticker = laid(&mut api, &path, &dot);
        bridged(
            &mut api,
            &path,
            json!([
                { "do": "set_transform", "clip": sticker, "scale": 0.1 },
                { "do": "attach", "clip": sticker, "to": film, "track": found.id, "snap": true }
            ]),
        );
        for (t, was) in times.iter().zip(&truth) {
            let now = middle(&mut api, &path, *t, false).expect("the sticker shows");
            let off = (now.0 - was.0).hypot(now.1 - was.1);
            assert!(off < 4.0, "{off} off at {t}");
        }
    }

    /// Smart Reframe as the phone does it: the clip looked through as a job,
    /// which can be stopped, then the frame and the crop in one step.
    #[test]
    fn a_reframe_follows_who_is_there_and_is_one_step_to_undo() {
        use concat_footage::people::{Area, Onlooker, People, RATE, Sample, Seen};
        use concat_footage::shots::Shots;
        use concat_footage::store::{Key, Store};

        let (mut api, scratch, events) = api();
        let path = project(&mut api, &scratch, "Reframed");
        let file = scratch.path().join("walk.mp4");
        let ran = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .args(["testsrc=size=320x180:rate=30:duration=8", "-pix_fmt"])
            .args(["yuv420p", &file.to_string_lossy()])
            .status();
        if !ran.is_ok_and(|status| status.success()) {
            return; // no ffmpeg on this machine
        }
        let item = media::probe(&file.to_string_lossy())
            .expect("probes")
            .to_new_media();
        api.apply_doc(&path, DocCommand::AddMedia { media: item })
            .expect("added");
        let media_id = doc(&api, &path)
            .media
            .iter()
            .next()
            .map(|(id, _)| id.to_string())
            .expect("in the bin");
        for start in [0.0, 8.0] {
            ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                command: Box::new(Command::AddClipAtFirstFree {
                    media_id: media_id.clone(),
                    start,
                }),
                gesture: None,
            }));
        }
        let start = |api: &mut Api, width: u32, height: u32| {
            ok(api.dispatch(Request::ProjectSetVideo {
                path: path.clone(),
                video: VideoSettings {
                    width,
                    height,
                    ..VideoSettings::default()
                },
            }));
        };
        start(&mut api, 1920, 1080);
        let on: Vec<String> = clips(&api, &path)
            .iter()
            .map(|(id, _)| id.to_string())
            .collect();
        let run =
            |api: &mut Api, action: serde_json::Value| match ok(api.dispatch(Request::BridgeRun {
                path: path.clone(),
                actions: vec![action],
                dry_run: false,
            })) {
                Reply::Bridge(mut report) => (report.changed, report.actions.remove(0)),
                _ => panic!("not a report"),
            };
        let before = doc(&api, &path);
        let frame = |document: &Document<Model>| {
            let showing = document.view.showing.expect("a timeline");
            let frame = &document.sequences.get(showing).expect("it").frame;
            (frame.width.get(), frame.height.get())
        };

        // Not looked through yet: nothing changes, the frame neither.
        let tall = json!({ "do": "reframe", "width": 1080, "height": 1920 });
        let (changed, said) = run(&mut api, tall.clone());
        assert!(!changed && !said.ok);
        assert!(said.error.expect("why").contains("clips.heads"));
        assert!(frame(&doc(&api, &path)) == (1920, 1080));

        // Stopped, the look ends as cancelled and keeps nothing.
        let look = |api: &mut Api, stop: bool| {
            let Reply::Started(started) = ok(api.dispatch(Request::ClipsHeads {
                path: path.clone(),
                clip_id: on[0].clone(),
            })) else {
                panic!("not a job")
            };
            if stop {
                ok(api.dispatch(Request::HeadsCancel {
                    job: started.job.clone(),
                }));
            }
            for _ in 0..1200 {
                let ended = events
                    .lock()
                    .expect("events")
                    .iter()
                    .find_map(|event| match event {
                        Event::HeadsDone { job, .. } if *job == started.job => Some(Ok(())),
                        Event::HeadsFailed { job, error, .. } if *job == started.job => {
                            Some(Err(error.clone()))
                        }
                        _ => None,
                    });
                if let Some(ended) = ended {
                    return ended;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            panic!("the look never ended")
        };
        let stopped = look(&mut api, true).expect_err("stopped");
        assert_eq!(stopped.code, ErrorCode::Cancelled);
        assert!(!run(&mut api, tall.clone()).1.ok);

        // Looked through, both clips are known: they are of one file.
        look(&mut api, false).expect("looked through");
        let (changed, said) = run(&mut api, tall.clone());
        assert!(changed && said.ok, "{said:?}");
        assert_eq!(said.clips.len(), 2);
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        assert!(doc(&api, &path).items == before.items, "one step back");

        // Somebody who walks from the left to the right.
        let key = Key::of(&file).expect("a key");
        let store = Store::open(&api.dirs);
        let samples = (0..(8.0 * RATE) as usize)
            .map(|index| {
                let at = index as f64 / RATE;
                let x = 0.2 + 0.6 * ((at - 3.0) / 2.0).clamp(0.0, 1.0) as f32;
                let head = Area {
                    left: x - 0.03,
                    top: 0.2,
                    right: x + 0.03,
                    bottom: 0.35,
                };
                let body = Area {
                    bottom: 1.0,
                    ..head
                };
                Sample {
                    at,
                    people: vec![Seen {
                        who: 0,
                        body,
                        head,
                        sure: 0.9,
                    }],
                    interest: None,
                }
            })
            .collect();
        let people = People {
            seconds: 8.0,
            samples,
        };
        store.put(&key, Onlooker::NAME, &people);
        store.put(
            &key,
            "0",
            &Shots {
                seconds: 8.0,
                ..Shots::default()
            },
        );
        let (changed, said) = run(
            &mut api,
            json!({ "do": "reframe", "clips": [on[0]], "width": 1080, "height": 1920 }),
        );
        assert!(changed && said.ok, "{said:?}");
        assert_eq!(said.clips, on[..1]);
        let after = doc(&api, &path);
        assert_eq!(frame(&after), (1080, 1920));
        let picture = |document: &Document<Model>, clip: &str| {
            let id: ItemId = clip.parse().expect("an id");
            document.items.get(id).expect("the clip").picture.clone()
        };
        let framed = picture(&after, &on[0]);
        let keys = &framed.offset_x.keys;
        let (first, last) = (keys.first().expect("keys"), keys.last().expect("keys"));
        assert!((framed.scale.value - (16.0_f64 / 9.0).powi(2)).abs() < 0.01);
        // To the left of the picture first, which is the picture to the right.
        assert!(first.value > 0.5 && last.value < -0.5, "{keys:?}");
        assert!(
            !picture(&after, &on[1]).offset_x.is_keyed(),
            "not asked for"
        );

        // A smaller one laid over is left where it is, unless it is named.
        ok(api.dispatch(Request::BridgeRun {
            path: path.clone(),
            actions: vec![json!({ "do": "set_transform", "clip": on[1], "scale": 0.4 })],
            dry_run: false,
        }));
        let (_, said) = run(&mut api, json!({ "do": "reframe" }));
        assert_eq!(said.clips, on[..1]);

        // Back in the footage's own shape it is whole again.
        let (_, said) = run(
            &mut api,
            json!({ "do": "reframe", "clips": [on[0]], "width": 1920, "height": 1080 }),
        );
        assert!(said.ok, "{said:?}");
        let whole = picture(&doc(&api, &path), &on[0]);
        assert!(!whole.offset_x.is_keyed() && (whole.scale.value - 1.0).abs() < 1e-9);

        // What cannot be done says so, and changes nothing.
        for refused in [
            json!({ "do": "reframe", "width": 1080 }),
            json!({ "do": "reframe", "width": 0, "height": 1920 }),
            json!({ "do": "reframe", "clips": ["nobody"] }),
            json!({ "do": "reframe", "clips": [] }),
        ] {
            let (changed, said) = run(&mut api, refused);
            assert!(!changed && said.error.is_some(), "{said:?}");
        }
        ok(api.dispatch(Request::BridgeRun {
            path: path.clone(),
            actions: vec![json!({ "do": "set_transform", "clip": on[0], "rotation": 10.0 })],
            dry_run: false,
        }));
        let (changed, said) = run(&mut api, json!({ "do": "reframe", "clips": [on[0]] }));
        assert!(!changed && said.error.expect("why").contains("turned"));
    }

    /// The bridge: each action on its own, a bad one named and left out,
    /// everything in one step, and the whole mixtape out of one of them.
    #[test]
    fn an_assistant_edits_by_name_and_makes_a_mixtape() {
        let (mut api, scratch, events) = api();
        let path = project(&mut api, &scratch, "Bridged");
        let mut files = Vec::new();
        for (name, args) in [
            (
                "one.png",
                vec![
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc=size=160x160:duration=1",
                    "-frames:v",
                    "1",
                ],
            ),
            (
                "two.png",
                vec![
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=160x160:duration=1",
                    "-frames:v",
                    "1",
                ],
            ),
            (
                "film.mp4",
                vec![
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc=size=160x90:rate=30:duration=9",
                    "-pix_fmt",
                    "yuv420p",
                ],
            ),
            (
                "song.wav",
                vec![
                    "-f",
                    "lavfi",
                    "-i",
                    "aevalsrc='0.9*sin(2*PI*90*t)*exp(-18*mod(t,0.5))+0.4*sin(2*PI*2400*t)*exp(-60*mod(t,0.5))':d=16",
                ],
            ),
        ] {
            let file = scratch.path().join(name).to_string_lossy().into_owned();
            let ran = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y"])
                .args(args)
                .arg(&file)
                .status();
            if !ran.is_ok_and(|status| status.success()) {
                return; // no ffmpeg on this machine
            }
            let item = media::probe(&file).expect("probes").to_new_media();
            api.apply_doc(&path, DocCommand::AddMedia { media: item })
                .expect("added");
            files.push(file);
        }
        let media_of = |api: &Api, file: &str| {
            doc(api, &path)
                .media
                .iter()
                .find(|(_, media)| media.path == file)
                .map(|(id, _)| id.to_string())
                .expect("in the bin")
        };
        let mut at = 0.0;
        for file in &files {
            let media_id = media_of(&api, file);
            ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                gesture: None,
                command: Box::new(Command::AddClipAtFirstFree {
                    media_id,
                    start: if file.ends_with("wav") { 0.0 } else { at },
                }),
            }));
            at = clips(&api, &path)
                .iter()
                .filter(|(_, item)| !matches!(&item.content, dm::Content::Media(cut) if matches!(cut.take, dm::Take::Sound)))
                .map(|(_, item)| secs(item.start) + long(item.len))
                .fold(0.0, f64::max);
        }
        let of = |api: &Api, file: &str| {
            let media = media_of(api, file);
            clips(api, &path)
                .into_iter()
                .find(|(_, item)| matches!(&item.content, dm::Content::Media(cut) if cut.media.to_string() == media))
                .map(|(id, _)| id.to_string())
                .expect("on the timeline")
        };
        let run =
            |api: &mut Api, actions: serde_json::Value| match ok(api.dispatch(Request::BridgeRun {
                path: path.clone(),
                actions: actions.as_array().expect("a list").clone(),
                dry_run: false,
            })) {
                Reply::Bridge(report) => report,
                _ => panic!("not a report"),
            };
        let one = of(&api, &files[0]);
        let song = of(&api, &files[3]);
        let before = clips(&api, &path);

        let place = json!({ "x": 0.5, "y": 0.35, "size": 0.3 });
        let report = run(
            &mut api,
            json!([
                { "do": "set_transform", "clip": one, "scale": 1.2, "rotation": 5.0, "anchor_y": 0.5 },
                { "do": "set_keys", "clip": one, "property": "x", "keys": [{ "time": 0.5, "value": 0.0 }, { "time": 1.0, "value": 0.2, "curve": "ease_out" }] },
                { "do": "move_key", "clip": one, "property": "x", "from": 1.0, "to": 2.0 },
                { "do": "shake", "clip": one, "preset": "mixtape_hard", "intensity": 50.0 },
                { "do": "add_effect", "clip": one, "effect": "overflow.deep-glow", "index": 0 },
                { "do": "move_effect", "clip": one, "index": 0, "to": 1 },
                { "do": "set_effect_keys", "clip": one, "index": 0, "param": "amount", "keys": [{ "time": 0.0, "value": 0.0 }, { "time": 1.0, "value": 80.0 }] },
                { "do": "head_bump", "clip": one, "preset": "aggressive_mixtape", "place": place },
                { "do": "add_effect", "clip": one, "effect": "overflow.no-such-thing" },
                { "do": "set_effect", "clip": one, "index": 0, "params": { "tilt": 400.0 } },
                { "do": "set_keys", "clip": one, "property": "x", "keys": [{ "time": 90.0, "value": 0.0 }] },
                { "do": "set_transform", "clip": one, "x": 0.1 },
                { "do": "dance", "clip": one }
            ]),
        );
        assert!(report.changed);
        let went: Vec<bool> = report.actions.iter().map(|one| one.ok).collect();
        assert_eq!(went[..8], [true; 8], "{:?}", report.actions);
        assert_eq!(went[8..], [false; 5], "{:?}", report.actions);
        assert!(report.actions[8..].iter().all(|one| one.error.is_some()));
        assert!(
            report.actions[7]
                .note
                .as_deref()
                .is_some_and(|note| note.contains("beats.find"))
        );
        let id: ItemId = one.parse().expect("an id");
        let after = doc(&api, &path);
        let item = after.items.get(id).expect("the clip");
        let chain: Vec<&str> = item
            .effects
            .iter()
            .filter_map(dm::Entry::known)
            .map(|fx| fx.package.as_str())
            .collect();
        assert_eq!(
            chain,
            [
                "overflow.head-bump",
                "overflow.mixtape-shake",
                "overflow.deep-glow"
            ]
        );
        assert!((secs(item.picture.offset_x.keys[1].at) - secs(item.offset) - 2.0).abs() < 0.01);
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        assert!(clips(&api, &path) == before, "one step back");

        // A copy over it, cut out; and the second one's character coming in
        // over the first.
        let two = of(&api, &files[1]);
        let film = of(&api, &files[2]);
        let report = run(
            &mut api,
            json!([
                { "do": "duplicate_over", "clip": one, "cutout": true },
                { "do": "cutout_in", "clip": two, "seconds": 0.5, "side": "left", "outline": true },
                { "do": "cutout_in", "clip": film, "seconds": 0.4 },
                { "do": "face_zoom", "clip": two },
                { "do": "cutout_in", "clip": one }
            ]),
        );
        let went: Vec<bool> = report.actions.iter().map(|one| one.ok).collect();
        assert_eq!(
            went,
            [true, true, true, true, false],
            "{:?}",
            report.actions
        );
        let after = doc(&api, &path);
        let get = |id: &str| {
            after
                .items
                .get(id.parse::<ItemId>().expect("an id"))
                .expect("there")
                .clone()
        };
        let (under, copy) = (get(&one), get(&report.actions[0].clips[0]));
        assert!(copy.start == under.start && copy.len == under.len && copy.lane != under.lane);
        assert!(copy.picture.cutout.is_some() && under.picture.cutout.is_none());
        for (clip, lead, long) in [
            (&two, &report.actions[1].clips[0], 0.5),
            (&film, &report.actions[2].clips[0], 0.4),
        ] {
            let (clip, lead) = (get(clip), get(lead));
            let end = secs(lead.start) + self::long(lead.len);
            assert!((end - secs(clip.start)).abs() < 0.02, "it ends on the cut");
            assert!(
                (self::long(lead.len) - long).abs() < 0.02,
                "{}",
                self::long(lead.len)
            );
            assert!(lead.picture.cutout.is_some() && lead.lane != clip.lane);
        }
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));

        // A window that holds its document itself has one edit for all of
        // them, and none for what could not be done.
        let bumps =
            [&one, &two].map(|clip| json!({ "do": "head_bump", "clip": clip, "place": place }));
        let held = doc(&api, &path);
        let (edit, went) = hands::run(api.dirs(), Path::new(&path), &held, &bumps).expect("ran");
        assert!(went.iter().all(|one| one.ok) && edit.is_some());
        let (edit, went) = hands::run(
            api.dirs(),
            Path::new(&path),
            &held,
            &[json!({ "do": "mixtape" })],
        )
        .expect("ran");
        assert!(went[0].error.is_some() && edit.is_none());

        // Not before the song was heard.
        let early = run(&mut api, json!([{ "do": "mixtape" }]));
        assert!(
            !early.changed
                && early.actions[0]
                    .error
                    .as_deref()
                    .is_some_and(|why| why.contains("beats.find"))
        );
        ok(api.dispatch(Request::BeatsFind {
            path: path.clone(),
            clip_id: song.clone(),
            watch: false,
        }));
        api.finish();
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|event| matches!(event, Event::BeatsDone { .. })),
            "heard"
        );

        // The beat the head goes by is the song's.
        let report = run(
            &mut api,
            json!([{ "do": "head_bump", "clip": one, "place": place }]),
        );
        assert!(
            report.actions[0].ok && report.actions[0].note.is_none(),
            "{:?}",
            report.actions
        );
        let bump = clips(&api, &path)
            .into_iter()
            .find(|(id, _)| id.to_string() == one)
            .map(|(_, item)| item)
            .expect("the clip");
        let effect = bump
            .effects
            .iter()
            .find_map(dm::Entry::known)
            .expect("the bump");
        let keys = &effect.params["beat"].keys;
        assert!(keys.len() >= 9, "{} keys", keys.len());
        for pair in keys[1..keys.len() - 1].windows(2) {
            assert!(
                (pair[1].value - pair[0].value - 1.0).abs() < 1e-6,
                "a beat is one"
            );
            assert!((secs(pair[1].at) - secs(pair[0].at) - 0.5).abs() < 0.06);
        }

        let report = run(
            &mut api,
            json!([{ "do": "mixtape", "question": "WHO?", "answer": "YES", "tag": "Team", "length": 12.0, "no_head_bump": true }]),
        );
        assert!(report.actions[0].ok, "{:?}", report.actions);
        let made = clips(&api, &path);
        let shown: Vec<&dm::Item> = {
            let mut shown: Vec<&dm::Item> = made
                .iter()
                .filter(|(id, _)| id.to_string() != song)
                .map(|(_, item)| item)
                .filter(|item| matches!(&item.content, dm::Content::Media(cut) if !matches!(cut.take, dm::Take::Sound)))
                .collect();
            shown.sort_by_key(|item| item.start);
            shown
        };
        assert!(shown.len() > 10, "{} shots", shown.len());
        for two in shown.windows(2) {
            assert!(
                (secs(two[0].start) + long(two[0].len) - secs(two[1].start)).abs() < 0.04,
                "no hole"
            );
        }
        let mut cuts: Vec<(f64, f64, &str)> = made
            .iter()
            .filter_map(|(_, item)| match &item.content {
                dm::Content::Transition(effect) => {
                    Some((secs(item.start), long(item.len), effect.package.as_str()))
                }
                _ => None,
            })
            .collect();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(cuts.iter().any(|cut| cut.2 == "overflow.white-hit"));
        for two in cuts.windows(2) {
            assert!(two[0].0 + two[0].1 <= two[1].0 + 0.01, "{two:?} at once");
            assert!(two[0].2 != two[1].2, "the same cut twice running");
        }
        let words = made
            .iter()
            .filter(|(_, item)| matches!(&item.content, dm::Content::Title(_)))
            .count();
        assert_eq!(words, 5, "the question, three letters and the tag");
        // Motion blur is on every shot after the drop, after what moves it,
        // and no one comes in with an outline.
        let blurred = shown
            .iter()
            .filter(|item| {
                item.effects
                    .iter()
                    .filter_map(dm::Entry::known)
                    .any(|one| one.package == "overflow.live-blur")
            })
            .count();
        assert!(blurred > 3, "{blurred} blurred");
        assert!(shown.iter().all(|item| {
            item.effects
                .iter()
                .filter_map(dm::Entry::known)
                .rev()
                .skip(1)
                .all(|one| one.package != "overflow.live-blur")
        }));
        let blur = run(
            &mut api,
            json!([
                { "do": "motion_blur", "clips": [one], "amount": 80.0 },
                { "do": "shake", "clip": one, "preset": "mixtape_hard" },
                { "do": "motion_blur", "clips": [one], "amount": 40.0 },
                { "do": "add_effect", "clip": one, "effect": "overflow.deep-glow" },
                { "do": "motion_blur", "clips": [one], "amount": 900.0 }
            ]),
        );
        assert_eq!(
            blur.actions.iter().map(|one| one.ok).collect::<Vec<_>>(),
            [true, true, true, true, false]
        );
        let chain: Vec<String> = clips(&api, &path)
            .iter()
            .find(|(id, _)| id.to_string() == one)
            .map(|(_, item)| {
                item.effects
                    .iter()
                    .filter_map(dm::Entry::known)
                    .map(|one| one.package.clone())
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            chain.iter().position(|one| one == "overflow.live-blur"),
            Some(chain.len() - 1),
            "{chain:?}"
        );
        // Again takes the last one's words and cuts off first.
        let again = run(
            &mut api,
            json!([{ "do": "mixtape", "question": "WHO?", "length": 12.0, "no_head_bump": true, "shuffle": 4 }]),
        );
        assert!(again.actions[0].ok, "{:?}", again.actions);
        let words = clips(&api, &path)
            .iter()
            .filter(|(_, item)| matches!(&item.content, dm::Content::Title(_)))
            .count();
        assert_eq!(words, 1);
    }

    /// The second wave and the mirror: a screen, a silhouette, the foe
    /// turned round on every beat and another drop, all one step to undo,
    /// taken away whole by the next mixtape, and exported as previewed.
    #[test]
    fn a_mixtape_drops_twice_and_mirrors_its_pictures_on_the_beat() {
        let (mut api, scratch, events) = api();
        ok(api.dispatch(Request::ProjectCreate {
            location: scratch.path().to_string_lossy().into_owned(),
            name: "Waves".to_owned(),
            video: Some(VideoSettings {
                canvas: None,
                width: 90,
                height: 160,
                rate_num: 30,
                rate_den: 1,
                color_space: Default::default(),
            }),
        }));
        let path = scratch.path().join("Waves").to_string_lossy().into_owned();
        // Red on the left and blue on the right, so a mirror is seen.
        let sides = "color=red:size=90x160:duration=1,drawbox=x=45:w=45:h=160:color=blue:t=fill";
        let film = "testsrc=size=90x160:rate=30:duration=9";
        let click = "aevalsrc='0.9*sin(2*PI*90*t)*exp(-18*mod(t,0.5))+0.4*sin(2*PI*2400*t)*exp(-60*mod(t,0.5))':d=26";
        let mut files = Vec::new();
        for (name, source) in [
            ("one.png", sides),
            ("two.png", sides),
            ("foe.png", sides),
            ("film.mp4", film),
            ("song.wav", click),
        ] {
            let file = scratch.path().join(name).to_string_lossy().into_owned();
            let mut ffmpeg = std::process::Command::new("ffmpeg");
            ffmpeg.args(["-v", "error", "-y", "-f", "lavfi", "-i", source]);
            if name.ends_with("png") {
                ffmpeg.args(["-frames:v", "1"]);
            } else if name.ends_with("mp4") {
                ffmpeg.args(["-pix_fmt", "yuv420p"]);
            }
            if !ffmpeg.arg(&file).status().is_ok_and(|ran| ran.success()) {
                return; // no ffmpeg on this machine
            }
            let item = media::probe(&file).expect("probes").to_new_media();
            api.apply_doc(&path, DocCommand::AddMedia { media: item })
                .expect("added");
            files.push(file);
        }
        // Somebody is in the foe's picture, as far as anybody has looked.
        {
            use concat_footage::people::{Area, Onlooker, People, Sample, Seen};
            use concat_footage::store::{Key, Store};
            let area = |left, top, right, bottom| Area {
                left,
                top,
                right,
                bottom,
            };
            let key = Key::of(std::path::Path::new(&files[2])).expect("a key");
            let store = Store::open(&api.dirs);
            store.put(
                &key,
                Onlooker::NAME,
                &People {
                    seconds: 0.0,
                    samples: vec![Sample {
                        at: 0.0,
                        people: vec![Seen {
                            who: 1,
                            body: area(0.1, 0.1, 0.6, 1.0),
                            head: area(0.1, 0.1, 0.4, 0.4),
                            sure: 0.9,
                        }],
                        interest: None,
                    }],
                },
            );
            store.put(&key, "0", &concat_footage::shots::Shots::default());
        }
        let media_of = |api: &Api, file: &str| {
            doc(api, &path)
                .media
                .iter()
                .find(|(_, media)| media.path == file)
                .map(|(id, _)| id.to_string())
                .expect("in the bin")
        };
        let mut at = 0.0;
        for file in &files {
            let song = file.ends_with("wav");
            ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                command: Box::new(Command::AddClipAtFirstFree {
                    media_id: media_of(&api, file),
                    start: if song { 0.0 } else { at },
                }),
                gesture: None,
            }));
            let end = |(_, item): &(ItemId, dm::Item)| secs(item.start) + long(item.len);
            at = clips(&api, &path).iter().map(end).fold(0.0, f64::max);
        }
        let shows = |item: &dm::Item, media: &str| matches!(&item.content, dm::Content::Media(cut) if cut.media.to_string() == media);
        let (foe, song) = (media_of(&api, &files[2]), media_of(&api, &files[4]));
        let song_clip = clips(&api, &path)
            .into_iter()
            .find(|(_, item)| shows(item, &song))
            .map(|(id, _)| id.to_string())
            .expect("the song");
        ok(api.dispatch(Request::BeatsFind {
            path: path.clone(),
            clip_id: song_clip,
            watch: false,
        }));
        api.finish();
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|event| matches!(event, Event::BeatsDone { .. }))
        );
        let run =
            |api: &mut Api, action: serde_json::Value| match ok(api.dispatch(Request::BridgeRun {
                path: path.clone(),
                actions: vec![action],
                dry_run: false,
            })) {
                Reply::Bridge(report) => {
                    assert!(report.actions[0].ok, "{:?}", report.actions);
                    report.actions[0].note.clone().expect("a note")
                }
                _ => panic!("not a report"),
            };
        let ask = json!({ "do": "mixtape", "length": 20.0, "second_wave": true, "mirror": true, "motion_blur": 0.0 });
        let before = clips(&api, &path);
        let note = run(&mut api, ask.clone());
        assert!(note.contains("a second wave from"), "{note}");

        /// A wave as it was laid.
        struct Laid {
            words: dm::Item,
            /// The black and the light behind the figure, the figure, and
            /// the pieces of the picture.
            curtain: Vec<dm::Item>,
            figure: dm::Item,
            pieces: Vec<dm::Item>,
        }
        let laid = |api: &Api| {
            let made: Vec<dm::Item> = clips(api, &path).into_iter().map(|(_, i)| i).collect();
            let words = made
                .iter()
                .find(|item| matches!(&item.content, dm::Content::Title(title) if title.content == "A new foe has appeared!"))
                .cloned()
                .expect("the words");
            let of: Vec<dm::Item> = made.into_iter().filter(|i| shows(i, &foe)).collect();
            let (named, pieces): (Vec<_>, Vec<_>) =
                of.into_iter().partition(|item| item.name == "Mixtape");
            let (figure, curtain): (Vec<_>, Vec<_>) = named
                .into_iter()
                .partition(|item| item.picture.cutout.is_some());
            assert_eq!((figure.len(), curtain.len()), (1, 2));
            Laid {
                words,
                curtain,
                figure: figure[0].clone(),
                pieces,
            }
        };
        let wave = laid(&api);
        let end = |item: &dm::Item| item.start + item.len;
        let [black, light] = &wave.curtain[..] else {
            panic!("two pieces")
        };
        assert!(wave.words.start == black.start && wave.words.len == black.len);
        assert!(end(black) == light.start && end(light) == wave.pieces[0].start);
        assert!(wave.figure.start == light.start && wave.figure.len == light.len);
        assert!(wave.figure.lane != light.lane);
        for item in [black, light, &wave.figure] {
            let chain: Vec<&str> = item
                .effects
                .iter()
                .filter_map(dm::Entry::known)
                .map(|one| one.package.as_str())
                .collect();
            assert_eq!(chain, ["overflow.silhouette"]);
        }
        // A piece on every beat, each the other way round from the last,
        // and the head goes with it.
        assert!(wave.pieces.len() >= 4, "{} pieces", wave.pieces.len());
        for (index, piece) in wave.pieces.iter().enumerate() {
            assert!((long(piece.len) - 0.5).abs() < 0.07, "a beat");
            assert_eq!(piece.picture.flip_h, index % 2 == 1);
            let bump = piece
                .effects
                .iter()
                .find_map(dm::Entry::known)
                .expect("a head bump");
            assert_eq!(bump.package, "overflow.head-bump");
            let x = bump.params["head_x"].value.expect("a place");
            let wanted = if index % 2 == 1 { 75.0 } else { 25.0 };
            assert!((x - wanted).abs() < 1.0, "{x}");
        }
        for two in wave.pieces.windows(2) {
            assert!(end(&two[0]) == two[1].start, "no hole");
        }
        let again = secs(end(&wave.pieces[wave.pieces.len() - 1]));
        // White on both drops, and shots from the second on.
        let made = clips(&api, &path);
        let drops = made
            .iter()
            .filter(|(_, item)| {
                matches!(&item.content, dm::Content::Transition(effect)
                    if effect.package == "overflow.white-hit" && effect.params.contains_key("fade"))
            })
            .map(|(_, item)| secs(item.start))
            .collect::<Vec<_>>();
        assert_eq!(drops.len(), 2, "{drops:?}");
        assert!((drops[1] - again).abs() < 0.1, "{drops:?} and {again}");
        assert!(
            made.iter()
                .any(|(_, item)| (secs(item.start) - again).abs() < 1e-6
                    && matches!(item.content, dm::Content::Media(_)))
        );

        // The file is what the preview showed, on the screen, over the
        // light, and either way round.
        let moments: Vec<f64> = [black, light, &wave.pieces[0], &wave.pieces[1]]
            .iter()
            .map(|item| secs(item.start) + long(item.len) / 2.0)
            .map(|at| ((at * 30.0).floor() + 0.5) / 30.0)
            .collect();
        let output = scratch
            .path()
            .join("out.mp4")
            .to_string_lossy()
            .into_owned();
        ok(api.dispatch(Request::ExportRun {
            path: path.clone(),
            spec: ExportSpec {
                output: output.clone(),
                ..ExportSpec::default()
            },
        }));
        api.finish();
        assert!(
            matches!(
                events.lock().unwrap().last(),
                Some(Event::ExportDone { .. })
            ),
            "{:?}",
            events.lock().unwrap().last()
        );
        let pixels = |args: &[&str]| {
            let ran = std::process::Command::new("ffmpeg")
                .args(["-v", "error"])
                .args(args)
                .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
                .output()
                .expect("ffmpeg runs");
            assert_eq!(ran.stdout.len(), 90 * 160 * 3, "a frame");
            ran.stdout
        };
        let mut seen = Vec::new();
        for at in moments {
            let shot = scratch
                .path()
                .join("shot.png")
                .to_string_lossy()
                .into_owned();
            ok(api.dispatch(Request::PreviewFrame {
                path: path.clone(),
                time: at,
                output: Some(shot.clone()),
                width: None,
                height: None,
            }));
            let shown = pixels(&["-i", &shot]);
            // From the frame's start, which `-ss` would round up past.
            let from = format!("{:.4}", at - 0.4 / 30.0);
            let file = pixels(&["-ss", &from, "-i", &output]);
            let off = shown
                .iter()
                .zip(&file)
                .map(|(a, b)| f64::from(a.abs_diff(*b)))
                .sum::<f64>()
                / shown.len() as f64;
            assert!(off < 8.0, "{off} apart at {at}");
            let pixel = |x: usize, y: usize| {
                let from = (y * 90 + x) * 3;
                [shown[from], shown[from + 1], shown[from + 2]]
            };
            seen.push((pixel(10, 140), pixel(80, 140)));
        }
        assert_eq!(seen[0], ([0; 3], [0; 3]), "black behind the words");
        let red = |[r, _, b]: [u8; 3]| r > 150 && b < 90;
        let blue = |[r, _, b]: [u8; 3]| b > 150 && r < 90;
        assert!(red(seen[2].0) && blue(seen[2].1), "as it was: {seen:?}");
        assert!(blue(seen[3].0) && red(seen[3].1), "mirrored: {seen:?}");

        // Made again over the last one, it is the same wave, not a wave of
        // its leavings.
        run(&mut api, ask);
        let second = laid(&api);
        assert_eq!(second.pieces.len(), wave.pieces.len());
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        assert!(clips(&api, &path) == before, "a mixtape is one step");

        // Too short for it: one wave, and it says so.
        let note = run(
            &mut api,
            json!({ "do": "mixtape", "length": 10.0, "second_wave": true }),
        );
        assert!(note.contains("no room for a second wave"), "{note}");
        assert!(
            clips(&api, &path)
                .iter()
                .all(|(_, item)| !matches!(item.content, dm::Content::Title(_))
                    && !item.picture.flip_h)
        );
    }

    /// The cutouts: a character rises before every other white cut and
    /// nowhere by the soft oval, over a shot gone black, out of a wide film
    /// whose heads are off its middle; and made again nothing is left over.
    #[test]
    fn a_mixtapes_characters_rise_cut_out_before_the_white() {
        use concat_footage::people::{Area, Onlooker, People, Sample, Seen};
        use concat_footage::store::{Key, Store};
        let (mut api, scratch, _events) = api();
        ok(api.dispatch(Request::ProjectCreate {
            location: scratch.path().to_string_lossy().into_owned(),
            name: "Rises".to_owned(),
            video: Some(VideoSettings {
                canvas: None,
                width: 90,
                height: 160,
                rate_num: 30,
                rate_den: 1,
                color_space: Default::default(),
            }),
        }));
        let path = scratch.path().join("Rises").to_string_lossy().into_owned();
        let click = "aevalsrc='0.9*sin(2*PI*90*t)*exp(-18*mod(t,0.5))+0.4*sin(2*PI*2400*t)*exp(-60*mod(t,0.5))':d=26";
        let mut song = String::new();
        for (name, source) in [
            ("one.mp4", "testsrc=size=320x160:rate=30:duration=9"),
            ("two.mp4", "testsrc2=size=320x160:rate=30:duration=9"),
            ("song.wav", click),
        ] {
            let file = scratch.path().join(name).to_string_lossy().into_owned();
            let ran = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-f", "lavfi", "-i", source])
                .args(if song.is_empty() && name.ends_with("mp4") {
                    vec!["-pix_fmt", "yuv420p"]
                } else {
                    vec![]
                })
                .arg(&file)
                .status();
            if !ran.is_ok_and(|ran| ran.success()) {
                return; // no ffmpeg on this machine
            }
            if name.ends_with("mp4") {
                // Somebody is at the right of it all the way through.
                let area = |left, top, right, bottom| Area {
                    left,
                    top,
                    right,
                    bottom,
                };
                let seen = Seen {
                    who: 1,
                    body: area(0.6, 0.1, 1.0, 1.0),
                    head: area(0.7, 0.2, 0.8, 0.6),
                    sure: 0.9,
                };
                let samples = (0..36)
                    .map(|at| Sample {
                        at: f64::from(at) * 0.25,
                        people: vec![seen],
                        interest: None,
                    })
                    .collect();
                let key = Key::of(Path::new(&file)).expect("a key");
                let store = Store::open(&api.dirs);
                store.put(
                    &key,
                    Onlooker::NAME,
                    &People {
                        seconds: 9.0,
                        samples,
                    },
                );
                store.put(&key, "0", &concat_footage::shots::Shots::default());
            }
            let start = clips(&api, &path)
                .iter()
                .map(|(_, item)| secs(item.start) + long(item.len))
                .fold(0.0, f64::max);
            let item = media::probe(&file).expect("probes").to_new_media();
            api.apply_doc(&path, DocCommand::AddMedia { media: item })
                .expect("added");
            let media_id = doc(&api, &path)
                .media
                .iter()
                .find(|(_, media)| media.path == file)
                .map(|(id, _)| id.to_string())
                .expect("in the bin");
            ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                command: Box::new(Command::AddClipAtFirstFree {
                    media_id: media_id.clone(),
                    start: if name.ends_with("wav") { 0.0 } else { start },
                }),
                gesture: None,
            }));
            song = media_id;
        }
        let of = |item: &dm::Item, media: &str| matches!(&item.content, dm::Content::Media(cut) if cut.media.to_string() == media);
        let clip_id = clips(&api, &path)
            .into_iter()
            .find(|(_, item)| of(item, &song))
            .map(|(id, _)| id.to_string())
            .expect("the song");
        ok(api.dispatch(Request::BeatsFind {
            path: path.clone(),
            clip_id,
            watch: false,
        }));
        api.finish();

        let ask = json!({ "do": "mixtape", "length": 18.0, "cutouts": true, "pace": "beat" });
        let mut made = Vec::new();
        for _ in 0..2 {
            let Reply::Bridge(report) = ok(api.dispatch(Request::BridgeRun {
                path: path.clone(),
                actions: vec![ask.clone()],
                dry_run: false,
            })) else {
                panic!("not a report")
            };
            assert!(report.actions[0].ok, "{:?}", report.actions);
            made.push(clips(&api, &path));
        }
        let end = |item: &dm::Item| secs(item.start) + long(item.len);
        for made in &made {
            let dimmed = |item: &dm::Item| {
                item.effects.iter().filter_map(dm::Entry::known).any(|one| {
                    one.package == "concat.adjust" && one.params["exposure"].keys.len() == 2
                })
            };
            let hits: Vec<(f64, &str)> = made
                .iter()
                .filter_map(|(_, item)| match &item.content {
                    dm::Content::Transition(effect) => {
                        Some((secs(item.start), effect.package.as_str()))
                    }
                    _ => None,
                })
                .collect();
            assert!(hits.iter().all(|hit| hit.1 != "overflow.dark-rise"));
            let (risen, shots): (Vec<_>, Vec<_>) = made
                .iter()
                .map(|(_, item)| item)
                .filter(|item| matches!(item.content, dm::Content::Media(_)) && !of(item, &song))
                .partition(|item| item.picture.cutout.is_some());
            let white = risen
                .iter()
                .filter(|one| {
                    hits.iter().any(|(at, package)| {
                        *package == "overflow.white-hit" && (at - end(one)).abs() < 0.06
                    })
                })
                .count();
            assert!(white >= 2, "{white} before a white cut of {}", risen.len());
            for one in &risen {
                let under = shots
                    .iter()
                    .find(|shot| (end(shot) - end(one)).abs() < 0.02)
                    .expect("a shot they come in over");
                assert!(dimmed(under), "it goes dark");
            }
            assert_eq!(
                shots.iter().filter(|shot| dimmed(shot)).count(),
                risen.len(),
                "and no other does"
            );
            for shot in &shots {
                // The picture is 3.56 frames wide, the head a quarter of it
                // to the right of its middle.
                let x = shot.picture.offset_x.value;
                assert!((x + 0.889).abs() < 0.01, "{x}");
            }
        }
    }

    /// A song's beats, heard and laid: each piece on a beat, the velocity
    /// leaving where it starts and ends alone, a hit on each, and one undo.
    #[test]
    fn the_pictures_are_laid_on_the_beats_with_velocity_and_hits_in_one_step() {
        let (mut api, scratch, events) = api();
        let path = project(&mut api, &scratch, "Beaten");
        let made = |name: &str, args: &[&str]| {
            let file = scratch.path().join(name).to_string_lossy().into_owned();
            let ran = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y"])
                .args(args)
                .arg(&file)
                .status();
            ran.is_ok_and(|status| status.success()).then_some(file)
        };
        // 120 a minute: a click every half second.
        let song = made(
            "song.wav",
            &[
                "-f",
                "lavfi",
                "-i",
                "aevalsrc='0.9*sin(2*PI*90*t)*exp(-18*mod(t,0.5))+0.4*sin(2*PI*2400*t)*exp(-60*mod(t,0.5))':d=12",
            ],
        );
        let video = made(
            "clip.mp4",
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=160x90:rate=30:duration=8",
                "-pix_fmt",
                "yuv420p",
            ],
        );
        let (Some(song), Some(video)) = (song, video) else {
            return; // no ffmpeg on this machine
        };
        for file in [&video, &song] {
            let item = media::probe(file).expect("probes").to_new_media();
            api.apply_doc(&path, DocCommand::AddMedia { media: item })
                .expect("added");
        }
        let media_ids: Vec<(String, String)> = api
            .session(&path)
            .unwrap()
            .document()
            .media
            .iter()
            .map(|(id, media)| (media.path.clone(), id.to_string()))
            .collect();
        let of = |file: &str| media_ids.iter().find(|(p, _)| p == file).unwrap().1.clone();
        for (file, start) in [(&video, 0.0), (&video, 8.0), (&song, 0.0)] {
            ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                gesture: None,
                command: Box::new(Command::AddClipAtFirstFree {
                    media_id: of(file),
                    start,
                }),
            }));
        }
        let held = clips(&api, &path);
        let song_id = held
            .iter()
            .find(|(_, item)| {
                matches!(&item.content, dm::Content::Media(cut) if cut.media.to_string() == of(&song))
            })
            .expect("the song")
            .0
            .to_string();
        ok(api.dispatch(Request::BeatsFind {
            path: path.clone(),
            clip_id: song_id.clone(),
            watch: true,
        }));
        api.finish();
        let (beats, tempo) = events
            .lock()
            .unwrap()
            .iter()
            .find_map(|event| match event {
                Event::BeatsDone { beats, tempo, .. } => Some((beats.clone(), *tempo)),
                Event::BeatsFailed { error, .. } => panic!("{error}"),
                _ => None,
            })
            .expect("heard");
        assert!(beats.len() > 15, "{} beats", beats.len());
        assert!((tempo.expect("steady") - 120.0).abs() < 3.0, "{tempo:?}");
        ok(api.dispatch(Request::BeatsLay {
            path: path.clone(),
            clip_id: song_id.clone(),
            beats: beats.clone(),
            plan: Box::new(message::BeatPlan {
                pace: Some("beat".into()),
                shuffle: 3,
                velocity: 80.0,
                hit: Some("overflow.cut-hit".into()),
                hit_amount: Some(60.0),
                ..message::BeatPlan::default()
            }),
        }));
        let laid: Vec<_> = clips(&api, &path)
            .into_iter()
            .filter(|(id, item)| id.to_string() != song_id && secs(item.start) < 11.5)
            .collect();
        assert!(laid.len() > 15, "{} pieces", laid.len());
        for (_, item) in &laid {
            let start = secs(item.start);
            assert!(
                start < 0.01 || beats.iter().any(|beat| (beat.time - start).abs() < 0.04),
                "{start} is on no beat"
            );
            assert_eq!(item.effects.iter().filter_map(dm::Entry::known).count(), 1);
        }
        let curved = laid.iter().filter(|(_, item)| {
            matches!(&item.content, dm::Content::Media(cut) if !matches!(cut.time, dm::TimeMap::Linear { .. }))
        });
        assert!(curved.count() > 15, "each runs on a curve");
        let mut ends: Vec<(f64, f64)> = laid
            .iter()
            .map(|(_, item)| (secs(item.start), secs(item.start + item.len)))
            .collect();
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        for two in ends.windows(2) {
            assert!((two[0].1 - two[1].0).abs() < 0.04, "a gap: {two:?}");
        }
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        assert_eq!(clips(&api, &path).len(), 3, "one undo takes it all back");

        // A whole style, five seconds long: the song is cut to it, the
        // pictures fill it, and the strong beats have transitions.
        let named = |package: &str| message::PlanEffect {
            package: package.to_owned(),
            ..message::PlanEffect::default()
        };
        ok(api.dispatch(Request::BeatsLay {
            path: path.clone(),
            clip_id: song_id.clone(),
            beats,
            plan: Box::new(message::BeatPlan {
                pace: Some("beat".into()),
                shuffle: 2,
                velocity: 90.0,
                smart: true,
                hits: vec![named("overflow.shake-in"), named("overflow.colour-hit")],
                strong: vec![named("overflow.spin-in")],
                transitions: vec![named("overflow.strips-cut")],
                look: vec![named("overflow.dream-glow")],
                length: Some(5.0),
                clear: vec!["overflow.cut-hit".into()],
                ..message::BeatPlan::default()
            }),
        }));
        let held = clips(&api, &path);
        let end = held
            .iter()
            .map(|(_, item)| secs(item.start + item.len))
            .fold(0.0, f64::max);
        assert!((end - 5.0).abs() < 0.04, "ends at {end}");
        let is_shift = |item: &dm::Item| matches!(item.content, dm::Content::Transition(_));
        assert!(held.iter().any(|(_, item)| is_shift(item)), "a transition");
        let mut spans: Vec<(f64, f64)> = held
            .iter()
            .filter(|(id, item)| id.to_string() != song_id && !is_shift(item))
            .map(|(_, item)| (secs(item.start), secs(item.start + item.len)))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(spans.len() >= 8, "{spans:?}");
        for two in spans.windows(2) {
            assert!((two[0].1 - two[1].0).abs() < 1e-6, "back to back: {two:?}");
        }
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        assert_eq!(clips(&api, &path).len(), 3, "one undo takes it all back");

        // A video that changes shot by itself is cut up where it does.
        let shots = made(
            "shots.mp4",
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=160x90:rate=30:duration=2[a];color=white:size=160x90:rate=30:duration=2,drawgrid=w=20:h=20:color=black[b];[a][b]concat=n=2:v=1:a=0",
                "-pix_fmt",
                "yuv420p",
            ],
        );
        if let Some(shots) = shots {
            let item = media::probe(&shots).expect("probes").to_new_media();
            api.apply_doc(&path, DocCommand::AddMedia { media: item })
                .expect("added");
            let id = api
                .session(&path)
                .unwrap()
                .document()
                .media
                .iter()
                .find(|(_, media)| media.path == shots)
                .expect("in the bin")
                .0
                .to_string();
            ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                gesture: None,
                command: Box::new(Command::AddClipAtFirstFree {
                    media_id: id,
                    start: 20.0,
                }),
            }));
            let clip = clips(&api, &path)
                .into_iter()
                .find(|(_, item)| (secs(item.start) - 20.0).abs() < 0.01)
                .expect("placed")
                .0
                .to_string();
            ok(api.dispatch(Request::ClipsScenes {
                path: path.clone(),
                clip_id: clip.clone(),
            }));
            api.finish();
            let cuts = events
                .lock()
                .unwrap()
                .iter()
                .find_map(|event| match event {
                    Event::ScenesDone { cuts, .. } => Some(cuts.clone()),
                    Event::ScenesFailed { error, .. } => panic!("{error}"),
                    _ => None,
                })
                .expect("looked through");
            assert_eq!(cuts.len(), 1, "{cuts:?}");
            assert!((cuts[0] - 22.0).abs() < 0.05, "{cuts:?}");
            // From the last to the first, one clip's id cuts it all up.
            let split = |at: f64| json!({ "op": "splitClips", "clipIds": [clip], "time": at });
            ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                gesture: None,
                command: Box::new(
                    serde_json::from_value(
                        json!({ "op": "batch", "commands": [split(cuts[0]), split(21.0)] }),
                    )
                    .expect("a command"),
                ),
            }));
            let pieces = clips(&api, &path)
                .iter()
                .filter(|(_, item)| secs(item.start) > 19.9)
                .count();
            assert_eq!(pieces, 3);
            for _ in 0..3 {
                ok(api.dispatch(Request::EditUndo { path: path.clone() }));
            }
        }

        // The check: cuts on the beat but one, a hole, and a song that
        // ends before the picture. Every fix is an edit that takes away
        // what it is for, and looking changes nothing.
        let mut edits = 0;
        let mut edit = |api: &mut Api, command: serde_json::Value| {
            edits += 1;
            ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                gesture: None,
                command: Box::new(serde_json::from_value(command).expect("a command")),
            }))
        };
        for at in [1.0, 2.0, 3.0, 4.1, 5.0, 6.0] {
            let clip = clips(&api, &path)
                .into_iter()
                .find(|(id, item)| {
                    id.to_string() != song_id
                        && secs(item.start) < at
                        && secs(item.start + item.len) > at
                })
                .expect("a clip there");
            edit(
                &mut api,
                json!({ "op": "splitClips", "clipIds": [clip.0.to_string()], "time": at }),
            );
        }
        let fifth = clips(&api, &path)
            .into_iter()
            .find(|(_, item)| (secs(item.start) - 5.0).abs() < 0.01)
            .expect("the clip at five");
        edit(
            &mut api,
            json!({ "op": "removeClips", "clipIds": [fifth.0.to_string()], "ripple": false }),
        );
        let look = |api: &mut Api, tool: LookTool, id: Option<&str>| match ok(api.dispatch(
            Request::ProjectLook {
                path: path.clone(),
                tool,
                id: id.map(str::to_owned),
            },
        )) {
            Reply::Look(value) => value,
            _ => panic!("not a look"),
        };
        let check =
            |api: &mut Api| match ok(api.dispatch(Request::ProjectCheck { path: path.clone() })) {
                Reply::Suggestions(found) => found,
                _ => panic!("not a check"),
            };
        let found = check(&mut api);
        let one =
            |found: &[Suggestion], kind: &str| found.iter().find(|one| one.kind == kind).cloned();
        let off = one(&found, "offBeat").expect("the cut at 4.1");
        assert!((off.time - 4.1).abs() < 0.02, "{off:?}");
        let hole = one(&found, "gap").expect("the hole at five");
        assert!(
            (hole.time - 5.0).abs() < 0.02 && (hole.end - 6.0).abs() < 0.02,
            "{hole:?}"
        );
        assert!(one(&found, "noSound").is_some(), "{found:?}");
        assert_eq!(found, check(&mut api), "it says the same thing twice");
        // A window that holds its document itself is told the same, and has
        // the same edit from a fix.
        let held = doc(&api, &path);
        assert_eq!(found, hands::check(api.dirs(), &held));
        let fix = hole.fix.as_ref().expect("a fix");
        api.apply_doc(&path, hands::fix(&held, fix).expect("an edit"))
            .expect("applied");
        assert!(one(&hands::check(api.dirs(), &doc(&api, &path)), "gap").is_none());
        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        for kind in ["offBeat", "gap"] {
            let fix = one(&check(&mut api), kind)
                .expect("there")
                .fix
                .expect("a fix");
            edit(&mut api, fix);
            assert!(one(&check(&mut api), kind).is_none(), "{kind} is put right");
        }
        // The looks agree with what was laid out.
        let line = look(&mut api, LookTool::GetProjectTimeline, None);
        assert!(
            line["timeline"]["clips"]
                .as_array()
                .is_some_and(|clips| clips.len() >= 7)
        );
        assert!(
            !line.to_string().contains(&video),
            "no paths leave the phone"
        );
        let map = look(&mut api, LookTool::GetAudioBeatMap, Some(&song_id));
        assert_eq!(map["known"], json!(true));
        assert!(
            map["beats"]
                .as_array()
                .is_some_and(|beats| beats.len() > 15)
        );
        let some = clips(&api, &path)
            .into_iter()
            .find(|(id, _)| id.to_string() != song_id)
            .expect("a video")
            .0
            .to_string();
        let clip = look(&mut api, LookTool::GetClipProperties, Some(&some));
        assert_eq!(clip["footage"]["width"], json!(160));
        let moves = look(&mut api, LookTool::GetMotionAnalysis, Some(&some));
        assert_eq!(moves["known"], json!(true));
        assert_eq!(
            look(&mut api, LookTool::GetSceneAnalysis, Some(&some))["known"],
            json!(true)
        );
        edit(
            &mut api,
            json!({ "op": "updateClip", "clipId": some, "patch": {
                "videoEffects": [{ "id": "overflow.pro-shake", "params": { "amount": 33 }, "enabled": true }]
            }}),
        );
        let chain = look(&mut api, LookTool::GetEffectStack, Some(&some));
        assert_eq!(chain[0]["params"]["amount"], json!(33.0));
        assert_eq!(
            chain[0]["params"]["speed"],
            json!(9.0),
            "a default is said too"
        );
        edit(
            &mut api,
            json!({ "op": "setClipKey", "clipId": some, "property": "scale", "at": 0.0, "value": 2.0 }),
        );
        let keys = look(&mut api, LookTool::GetClipKeyframes, Some(&some));
        assert_eq!(keys["scale"][0]["value"], json!(2.0));
        err(api.dispatch(Request::ProjectLook {
            path: path.clone(),
            tool: LookTool::GetClipProperties,
            id: None,
        }));
        for _ in 0..edits {
            ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        }
        assert_eq!(clips(&api, &path).len(), 3, "as it was");

        // There and back: the first video in the time it had.
        let first = clips(&api, &path)
            .into_iter()
            .find(|(id, item)| id.to_string() != song_id && secs(item.start) < 0.01)
            .expect("the first video");
        let length = secs(first.1.start + first.1.len);
        ok(api.dispatch(Request::ClipsReverse {
            path: path.clone(),
            clip_id: first.0.to_string(),
        }));
        api.finish();
        let turned = events.lock().unwrap().iter().find_map(|event| match event {
            Event::ReverseDone {
                file,
                source_start,
                covered,
                ..
            } => Some((file.clone(), *source_start, *covered)),
            _ => None,
        });
        let Some((file, source_start, covered)) = turned else {
            return; // no encoder on this machine
        };
        let point = |at: f64, speed: f64| message::CurvePoint {
            at,
            speed,
            slope: Some(0.0),
        };
        ok(api.dispatch(Request::ClipsBoomerang {
            path: path.clone(),
            clip_id: first.0.to_string(),
            file,
            source_start,
            covered,
            out: vec![point(0.0, 2.0), point(1.0, 0.2)],
            back: vec![point(0.0, 0.2), point(1.0, 2.0)],
        }));
        let halves: Vec<(f64, f64)> = clips(&api, &path)
            .into_iter()
            .filter(|(id, item)| id.to_string() != song_id && secs(item.start) < length - 0.01)
            .map(|(_, item)| (secs(item.start), secs(item.start + item.len)))
            .collect();
        assert_eq!(halves.len(), 2, "{halves:?}");
        let ends = halves.iter().map(|half| half.1).fold(0.0, f64::max);
        assert!((ends - length).abs() < 0.05, "{halves:?} in {length}");

        // The first half with the frames between: the clip as it was, on
        // the copy.
        ok(api.dispatch(Request::ClipsSmooth {
            path: path.clone(),
            clip_id: first.0.to_string(),
        }));
        api.finish();
        let written = events
            .lock()
            .unwrap()
            .iter()
            .find_map(|event| match event {
                Event::SmoothDone {
                    file,
                    source_start,
                    covered,
                    ..
                } => Some((file.clone(), *source_start, *covered)),
                Event::SmoothFailed { error, .. } => panic!("{error}"),
                _ => None,
            })
            .expect("smoothed");
        let before = clips(&api, &path)
            .into_iter()
            .find(|(id, _)| *id == first.0)
            .expect("the clip")
            .1;
        ok(api.dispatch(Request::ClipsUseSmooth {
            path: path.clone(),
            clip_id: first.0.to_string(),
            file: written.0,
            source_start: written.1,
            covered: written.2,
        }));
        let after = clips(&api, &path)
            .into_iter()
            .find(|(id, _)| *id == first.0)
            .expect("the clip")
            .1;
        assert_eq!((before.start, before.len), (after.start, after.len));
        assert!(matches!(
            &after.content,
            dm::Content::Media(cut) if cut.enhanced.as_ref().is_some_and(|copy| copy.on)
        ));
    }

    /// A song's drums, heard, and an effect tied to them: a jump on each
    /// kick that is heard over the clip, wherever the song was cut, seen in
    /// the preview, changed by hand and taken back in one step.
    #[test]
    fn an_effect_follows_the_kick_the_snare_and_the_bass() {
        let (mut api, scratch, events) = api();
        let path = project(&mut api, &scratch, "Tied");
        let file = |name: &str| scratch.path().join(name).to_string_lossy().into_owned();
        let (picture, song) = (file("grey.png"), file("song.wav"));
        write_png(
            Path::new(&picture),
            32,
            18,
            &[60, 60, 60, 255].repeat(32 * 18),
        )
        .expect("drawn");
        // Eight seconds: a kick on every whole one, a snare on every half.
        let rate = 24_000_u32;
        let mut noise = 1_u32;
        let sound: Vec<u8> = (0..8 * rate)
            .flat_map(|n| {
                let t = f64::from(n % rate) / f64::from(rate);
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let hiss = f64::from(noise >> 8) / f64::from(1 << 23) - 1.0;
                let turn = std::f64::consts::TAU;
                let kick = 0.7
                    * (turn * (50.0 * t - 130.0 / 35.0 * (-t * 35.0).exp())).sin()
                    * (-t * 12.0).exp();
                let since = t - 0.5;
                let snare = if since < 0.0 {
                    0.0
                } else {
                    0.35 * hiss * (-since * 18.0).exp()
                        + 0.3 * (turn * 190.0 * since).sin() * (-since * 25.0).exp()
                };
                (((kick + snare) * 32_000.0) as i16).to_le_bytes()
            })
            .collect();
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + sound.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 2).to_le_bytes());
        wav.extend(b"\x02\0\x10\0data");
        wav.extend((sound.len() as u32).to_le_bytes());
        wav.extend(sound);
        std::fs::write(&song, wav).expect("written");

        for file in [&picture, &song] {
            let item = media::probe(file).expect("probes").to_new_media();
            api.apply_doc(&path, DocCommand::AddMedia { media: item })
                .expect("added");
        }
        let media_of = |api: &Api, file: &str| {
            doc(api, &path)
                .media
                .iter()
                .find(|(_, media)| media.path == file)
                .map(|(id, _)| id.to_string())
                .expect("in the bin")
        };
        let of = |api: &Api, file: &str| -> Vec<(String, dm::Item)> {
            let media = media_of(api, file);
            let mut found: Vec<(String, dm::Item)> = clips(api, &path)
                .into_iter()
                .filter(|(_, item)| matches!(&item.content, dm::Content::Media(cut) if cut.media.to_string() == media))
                .map(|(id, item)| (id.to_string(), item))
                .collect();
            found.sort_by_key(|(_, item)| item.start);
            found
        };
        let edit = |api: &mut Api, command: serde_json::Value| {
            ok(api.dispatch(Request::EditApply {
                path: path.clone(),
                command: Box::new(serde_json::from_value(command).expect("a command")),
                gesture: None,
            }));
        };
        for (file, start) in [(&picture, 1.2), (&song, 0.0)] {
            let media = media_of(&api, file);
            edit(
                &mut api,
                json!({ "op": "addClipAtFirstFree", "mediaId": media, "start": start }),
            );
        }
        let clip = of(&api, &picture)[0].0.clone();
        let run =
            |api: &mut Api, actions: serde_json::Value| match ok(api.dispatch(Request::BridgeRun {
                path: path.clone(),
                actions: actions.as_array().expect("a list").clone(),
                dry_run: false,
            })) {
                Reply::Bridge(report) => report,
                _ => panic!("not a report"),
            };
        let added = run(
            &mut api,
            json!([{ "do": "add_effect", "clip": clip, "effect": "concat.exposure" }]),
        );
        assert!(added.actions[0].ok, "{:?}", added.actions);
        let react = |key: &str, react: serde_json::Value| Request::EffectsReact {
            path: path.clone(),
            clip_id: clip.clone(),
            entry: 0,
            key: key.to_owned(),
            react: serde_json::from_value(react).expect("an ask"),
        };
        let early = err(api.dispatch(react("stops", json!({}))));
        assert!(early.message.contains("hits.find"), "{}", early.message);

        let song_id = of(&api, &song)[0].0.clone();
        ok(api.dispatch(Request::HitsFind {
            path: path.clone(),
            clip_id: song_id.clone(),
        }));
        api.finish();
        let (kicks, snares, levels) = events
            .lock()
            .unwrap()
            .iter()
            .find_map(|event| match event {
                Event::HitsDone {
                    kicks,
                    snares,
                    levels,
                    ..
                } => Some((kicks.clone(), snares.clone(), levels.clone())),
                Event::HitsFailed { error, .. } => panic!("{error}"),
                _ => None,
            })
            .expect("heard");
        assert_eq!((kicks.len(), snares.len()), (8, 8), "{kicks:?} {snares:?}");
        assert_eq!(levels.low.len(), 200);

        // The song is cut in two and its second half moved half a second on.
        edit(
            &mut api,
            json!({ "op": "splitClips", "clipIds": [song_id], "time": 3.7 }),
        );
        let second = of(&api, &song)[1].0.clone();
        let moved = run(
            &mut api,
            json!([{ "do": "move_clip", "clip": second, "start": 4.2 }]),
        );
        assert!(moved.actions[0].ok, "{:?}", moved.actions);

        // The timeline's seconds at which the knob is highest.
        let tops = |api: &Api| -> Vec<f64> {
            let (_, item) = &of(api, &picture)[0];
            let effect = item.effects.iter().find_map(dm::Entry::known).expect("on");
            let keys = &effect.params["stops"].keys;
            keys.iter()
                .filter(|key| key.value > 0.5)
                .map(|key| secs(item.start) + (key.at - item.offset).display_seconds())
                .collect()
        };
        let near = |tops: Vec<f64>, wanted: &[f64]| {
            assert_eq!(tops.len(), wanted.len(), "{tops:?} for {wanted:?}");
            for (top, wanted) in tops.iter().zip(wanted) {
                assert!((top - wanted).abs() < 0.02, "{top} for {wanted}");
            }
        };
        ok(api.dispatch(react("stops", json!({ "strength": 50.0, "release": 0.3 }))));
        let end = {
            let (_, item) = &of(&api, &picture)[0];
            secs(item.start) + long(item.len)
        };
        let inside = |all: &[f64]| -> Vec<f64> {
            all.iter()
                .copied()
                .filter(|at| *at > 1.2 && *at < end)
                .collect()
        };
        near(tops(&api), &inside(&[2.0, 3.0, 4.5, 5.5, 6.5, 7.5]));

        // As bright on the kick as asked, as it was between.
        let light = |api: &mut Api, time: f64| -> u8 {
            let (_, _, pixels) = api.pixels(&path, time, Some((32, 18))).expect("drawn");
            pixels[(9 * 32 + 16) * 4]
        };
        let (rest, kick) = (light(&mut api, 1.8), light(&mut api, 2.0));
        assert!(rest.abs_diff(60) <= 2, "{rest}");
        assert!(kick > 85, "{kick}");

        // And the export has the same.
        let output = file("out.mp4");
        ok(api.dispatch(Request::ExportRun {
            path: path.clone(),
            spec: ExportSpec {
                output: output.clone(),
                width: Some(64),
                height: Some(36),
                ..ExportSpec::default()
            },
        }));
        api.finish();
        let shown = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-i", &output, "-vf", "scale=1:1:flags=area"])
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
            .output();
        // No ffmpeg on this machine leaves the preview's word for it.
        if let Ok(shown) = shown {
            let rate = 30.0;
            for time in [1.8, 2.0, 2.1, 3.0, 5.5] {
                let there = shown.stdout[(time * rate + 0.5) as usize * 3];
                let here = light(&mut api, time);
                assert!(there.abs_diff(here) <= 6, "{time}: {there} for {here}");
            }
        }

        ok(api.dispatch(Request::EditUndo { path: path.clone() }));
        let (_, item) = &of(&api, &picture)[0];
        let effect = item.effects.iter().find_map(dm::Entry::known).expect("on");
        assert!(
            effect
                .params
                .get("stops")
                .is_none_or(|knob| knob.keys.is_empty())
        );

        // By name, on the snare; again on it goes from the same rest, and a
        // sound that is not over the clip is said so.
        let report = run(
            &mut api,
            json!([
                { "do": "react", "clip": clip, "index": 0, "param": "stops", "part": "snare", "strength": 50.0 },
                { "do": "react", "clip": clip, "index": 0, "param": "stops", "part": "snare", "strength": 40.0 },
                { "do": "react", "clip": clip, "index": 0, "param": "nothing" },
                { "do": "react", "clip": clip, "index": 3, "param": "stops" },
                { "do": "react", "clip": clip, "index": 0, "param": "stops", "to": 90.0 },
                { "do": "react", "clip": clip, "index": 0, "param": "stops", "song": clip }
            ]),
        );
        let went: Vec<bool> = report.actions.iter().map(|one| one.ok).collect();
        assert_eq!(
            went,
            [true, true, false, false, false, false],
            "{:?}",
            report.actions
        );
        near(tops(&api), &inside(&[1.5, 2.5, 3.5, 5.0, 6.0, 7.0, 8.0]));

        // The low end, from one value to another and back.
        ok(api.dispatch(react(
            "stops",
            json!({ "part": "low", "from": 1.0, "to": -1.0, "strength": 100.0, "threshold": 20.0 }),
        )));
        let (_, item) = &of(&api, &picture)[0];
        let effect = item.effects.iter().find_map(dm::Entry::known).expect("on");
        let knob = &effect.params["stops"];
        assert_eq!(knob.value, Some(1.0));
        let values = || knob.keys.iter().map(|key| key.value);
        assert!(values().all(|value| (-1.0..=1.0).contains(&value)));
        assert!(values().fold(1.0, f64::min) < -0.8 && values().fold(-1.0, f64::max) > 0.95);

        // The clip itself: a quarter larger on the kick, and as it was once
        // the keys are off. An effect's knob and the clip's own at once is
        // neither.
        let report = run(
            &mut api,
            json!([
                { "do": "react", "clip": clip, "property": "scale", "strength": 100.0 },
                { "do": "react", "clip": clip, "property": "scale", "index": 0, "param": "stops" },
                { "do": "react", "clip": clip },
                { "do": "react", "clip": clip, "property": "opacity", "to": 1.5 }
            ]),
        );
        let went: Vec<bool> = report.actions.iter().map(|one| one.ok).collect();
        assert_eq!(went, [true, false, false, false], "{:?}", report.actions);
        let (_, item) = &of(&api, &picture)[0];
        let scale = &item.picture.scale;
        let at = |key: &dm::Key<f64>| secs(item.start) + (key.at - item.offset).display_seconds();
        near(
            scale
                .keys
                .iter()
                .filter(|key| key.value > 1.1)
                .map(at)
                .collect(),
            &inside(&[2.0, 3.0, 4.5, 5.5, 6.5, 7.5]),
        );
        assert!(
            scale
                .keys
                .iter()
                .all(|key| (1.0..=1.25).contains(&key.value))
        );
        assert!(scale.keys.iter().any(|key| key.value > 1.2));
        assert_eq!(scale.value, 1.0);
    }
}
