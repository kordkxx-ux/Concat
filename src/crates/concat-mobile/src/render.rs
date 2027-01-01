// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! The thread that owns the preview Surface and the GPU device behind it.
//!
//! The host's rule is that a monitor frame is decoded anywhere and drawn
//! only on the thread that owns the device (`Monitor::texture_of`). With no
//! Slint renderer here, this thread is that owner: it makes the wgpu device
//! on the Surface's ANativeWindow, hands it to a `Monitor::with_gpu_watching`, and
//! draws each frame's texture straight onto the Surface - no readback, which
//! the Slint phone build cannot avoid today (its monitor composites on the
//! CPU, platform.rs). The CPU path (`Monitor::frame` into a locked
//! ANativeWindow buffer) is kept beside it for comparison.
//!
//! Paused, it sleeps until a seek arrives and draws only the newest one: at
//! once from what is quickest to read - the video's light copy, the nearest
//! keyframe - and, when no other seek follows, the exact frame of the video
//! itself. Playing, it draws at the timeline's rate from the audio clock,
//! skipping a frame it is late for rather than queueing it.
// Off Android there is no Surface, so the drawing half is never reached.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use concat_doc::model::Frame;
use concat_export::ExportClip;
use concat_host::copies::Copies;
use concat_host::playback::Playback;
use concat_host::showing::Showing;

use crate::Stats;

enum Msg {
    Attach {
        window: u64,
        width: u32,
        height: u32,
        mode: String,
        /// Set once this window is let go; see [`Handle::detach`].
        gone: Arc<AtomicBool>,
        /// Who waits for the outcome, where somebody does.
        reply: Option<mpsc::Sender<Result<String, String>>>,
    },
    Detach {
        reply: mpsc::Sender<()>,
    },
    Seek {
        at: f64,
        sent: Instant,
    },
    Edit {
        clips: Arc<Vec<ExportClip>>,
        frame: Frame,
    },
    Playing {
        on: bool,
        duration: f64,
    },
    Showing(Showing),
    ResetStats,
}

/// The edit as the monitor draws it.
struct Doc {
    /// The clips as they are drawn now; see [`Showing`].
    clips: Arc<Vec<ExportClip>>,
    /// The clips as the edit has them.
    whole: Arc<Vec<ExportClip>>,
    /// The frame of the sequence showing.
    frame: Frame,
}

impl Doc {
    /// The frame's size in pixels.
    fn size(&self) -> (u32, u32) {
        (self.frame.width.get(), self.frame.height.get())
    }
}

/// The render thread, as the engine holds it.
pub struct Handle {
    tx: Mutex<mpsc::Sender<Msg>>,
    /// Set once the window attached last was let go; a new one for each.
    gone: Mutex<Arc<AtomicBool>>,
    stats: Arc<Mutex<Stats>>,
}

impl Handle {
    /// Starts the thread. `copies` are told when the preview plays.
    pub fn start(playback: Arc<Playback>, copies: Option<Arc<Copies>>) -> Handle {
        let (tx, rx) = mpsc::channel();
        let stats = Arc::new(Mutex::new(Stats::default()));
        let shared = Arc::clone(&stats);
        std::thread::Builder::new()
            .name("spike-render".into())
            .spawn(move || run(rx, playback, copies, shared))
            .expect("could not start the render thread");
        Handle {
            tx: Mutex::new(tx),
            gone: Mutex::default(),
            stats,
        }
    }

    /// The mark of a window attached now.
    fn window_mark(&self) -> Arc<AtomicBool> {
        let mark = Arc::new(AtomicBool::new(false));
        *self
            .gone
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::clone(&mark);
        mark
    }

    fn send(&self, msg: Msg) {
        let _ = self
            .tx
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .send(msg);
    }

    /// Draws on `window` from now on; see `Engine::attach_surface`.
    pub fn attach(
        &self,
        window: u64,
        width: u32,
        height: u32,
        mode: &str,
    ) -> Result<String, String> {
        let (reply, answer) = mpsc::channel();
        self.send(Msg::Attach {
            window,
            width,
            height,
            mode: mode.to_owned(),
            gone: self.window_mark(),
            reply: Some(reply),
        });
        answer
            .recv()
            .unwrap_or_else(|_| Err("the render thread is gone".to_owned()))
    }

    /// [`Handle::attach`] without waiting for it: the phone asks on its main
    /// thread, and the frame being drawn, or a device being made, can take
    /// longer than a phone lets that thread stand still. What comes after it
    /// - a seek, [`Handle::detach`] - still comes after it.
    pub fn attach_soon(&self, window: u64, width: u32, height: u32, mode: &str) {
        self.send(Msg::Attach {
            window,
            width,
            height,
            mode: mode.to_owned(),
            gone: self.window_mark(),
            reply: None,
        });
    }

    /// Stops drawing on the window, and returns once it has - or after
    /// [`PATIENCE`]: the phone asks on its main thread, and a heavy frame on
    /// a slow phone can take longer than the system lets that thread stand
    /// still before it calls the app hung. Such a frame is dropped before it
    /// reaches the window; one already on its way there is refused by the
    /// window, which stays in memory until the render thread lets it go.
    ///
    /// A window let go already is not waited for again: a screen that closes
    /// asks twice, as its surface goes and as the editor does, and two waits
    /// in a row are as long as Android stands.
    pub fn detach(&self) {
        let before = self
            .gone
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .swap(true, Ordering::AcqRel);
        if before {
            return;
        }
        let (reply, answer) = mpsc::channel();
        self.send(Msg::Detach { reply });
        if answer.recv_timeout(PATIENCE) == Err(mpsc::RecvTimeoutError::Timeout) {
            log::warn!("the preview's surface went while a frame was still being drawn");
        }
    }

    /// Shows the frame at `at`.
    pub fn seek(&self, at: f64) {
        self.send(Msg::Seek {
            at,
            sent: Instant::now(),
        });
    }

    /// A new edit to draw.
    pub fn edit(&self, clips: Arc<Vec<ExportClip>>, frame: Frame) {
        self.send(Msg::Edit { clips, frame });
    }

    /// Playback started or stopped.
    pub fn playing(&self, on: bool, duration: f64) {
        self.send(Msg::Playing { on, duration });
    }

    /// What of the edit is drawn, from the next frame on.
    pub fn show(&self, showing: Showing) {
        self.send(Msg::Showing(showing));
    }

    /// The numbers so far.
    pub fn stats(&self) -> Stats {
        self.stats
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Starts the numbers again.
    pub fn reset_stats(&self) {
        self.send(Msg::ResetStats);
    }
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// What the preview is divided by each way: 1 full, 2 half, 3 a third, 4 a
/// quarter. The whole process's, as the setting is the app's.
static SHARE: AtomicU32 = AtomicU32::new(1);

/// Sets [`SHARE`]; the next frame drawn is at it.
pub(crate) fn set_share(share: u32) {
    SHARE.store(share.clamp(1, 8), Ordering::Relaxed);
}

/// Whether the videos' light copies are read where they are there. The whole
/// process's, as [`SHARE`] is.
static COPIES: AtomicBool = AtomicBool::new(true);

/// Sets [`COPIES`]; the next frame drawn goes by it.
pub(crate) fn use_copies(on: bool) {
    COPIES.store(on, Ordering::Relaxed);
}

/// The longest side a playing frame may have and still be drawn from the
/// copies when the person asked for full quality: half as long again as a
/// copy. Larger - the preview over the whole screen - and a copy looks soft,
/// so the videos themselves play there until the phone falls behind.
const COPIES_REACH: u32 = 1440;

/// How a frame's pictures are read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Reading {
    /// Playing; `behind` once the phone did not keep up.
    Moving { behind: bool },
    /// Under a finger: whatever is quickest, the exact frame to follow.
    Scrub,
    /// At rest: the exact frame of the videos themselves.
    Exact,
}

impl Reading {
    /// Whether a frame of `size` is read from the copies.
    fn copies(self, size: (u32, u32)) -> bool {
        let wanted = match self {
            Reading::Moving { behind } => {
                behind || SHARE.load(Ordering::Relaxed) > 1 || size.0.max(size.1) <= COPIES_REACH
            }
            Reading::Scrub => true,
            Reading::Exact => false,
        };
        wanted && COPIES.load(Ordering::Relaxed)
    }
}

/// How long the main thread waits for the frame being drawn when the window
/// goes; Android calls an app hung after five seconds.
const PATIENCE: Duration = Duration::from_secs(2);

/// How long after the last seek the exact frame is drawn.
const SETTLE: Duration = Duration::from_millis(120);

/// The share of the timeline's rate under which the phone is behind.
const KEEPS_UP: f64 = 0.85;

/// The frame size for a surface: the timeline's frame fitted inside it,
/// never larger than the frame itself, even in both directions, and
/// divided as the person's preview quality asks.
pub(crate) fn fit(video: (u32, u32), surface: (u32, u32)) -> (u32, u32) {
    let (vw, vh) = (video.0.max(2) as f64, video.1.max(2) as f64);
    let (sw, sh) = (surface.0.max(2) as f64, surface.1.max(2) as f64);
    let share = SHARE.load(Ordering::Relaxed).max(1);
    let scale = (sw / vw).min(sh / vh).min(1.0) / f64::from(share);
    let even = |value: f64| ((value.round() as u32) & !1).max(2);
    (even(vw * scale), even(vh * scale))
}

fn run(
    rx: mpsc::Receiver<Msg>,
    playback: Arc<Playback>,
    copies: Option<Arc<Copies>>,
    stats: Arc<Mutex<Stats>>,
) {
    let mut target: Option<target::Target> = None;
    let mut doc: Option<Doc> = None;
    let mut playing = false;
    let mut duration = 0.0f64;
    let mut pending: Option<(f64, Instant)> = None;
    let mut next_frame = Instant::now();
    let mut window_start = Instant::now();
    let mut window_frames = 0u32;
    let mut scrub_total = 0.0f64;
    let mut showing = Showing::default();
    // The instant last drawn on this surface, and when and where the exact
    // frame of a scrub is due.
    let mut shown: Option<f64> = None;
    let mut settle: Option<(Instant, f64)> = None;
    let mut behind = false;
    let mut told = false;
    // Draws of a still frame that failed in a row and were tried again.
    let mut retries = 0u32;
    let mut times: Vec<f64> = Vec::new();
    let stat = |with: &dyn Fn(&mut Stats)| {
        with(
            &mut stats
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
    };

    loop {
        if told != playing {
            told = playing;
            if let Some(copies) = copies.as_ref() {
                copies.playing(playing);
            }
        }
        let due = if playing {
            Some(next_frame)
        } else {
            settle.map(|(due, _)| due)
        };
        let message = if let Some(due) = due.filter(|_| target.is_some()) {
            match rx.recv_timeout(due.saturating_duration_since(Instant::now())) {
                Ok(message) => Some(message),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(message) => Some(message),
                Err(_) => return,
            }
        };
        let mut messages: Vec<Msg> = message.into_iter().collect();
        messages.extend(rx.try_iter());
        for message in messages {
            match message {
                Msg::Attach {
                    window,
                    width,
                    height,
                    mode,
                    gone,
                    reply,
                } => {
                    // A new window replaces the old: drop the old surface
                    // first, the device stays.
                    if let Some(old) = target.take() {
                        old.release_surface();
                    }
                    let made = target::Target::attach(window, width, height, &mode, gone);
                    let answer = made
                        .as_ref()
                        .map(|made| made.describe())
                        .map_err(Clone::clone);
                    if let Ok(made) = made {
                        stat(&|stats| {
                            *stats = Stats {
                                renderer: made.describe(),
                                ..Stats::default()
                            }
                        });
                        scrub_total = 0.0;
                        (shown, settle, behind) = (None, None, false);
                        target = Some(made);
                    } else if let Err(error) = &answer {
                        log::error!("could not attach the surface: {error}");
                        stat(&|stats| stats.last_error = error.clone());
                    }
                    if let Ok(described) = &answer {
                        log::info!("the preview is on a {width}x{height} surface: {described}");
                    }
                    retries = 0;
                    if let Some(reply) = reply {
                        let _ = reply.send(answer);
                    }
                }
                Msg::Detach { reply } => {
                    if let Some(old) = target.take() {
                        old.release_surface();
                    }
                    let _ = reply.send(());
                }
                Msg::Seek { at, sent } => {
                    // The newest seek wins; the time it waited counts from
                    // the first one it superseded, as a finger feels it.
                    let since = pending.map_or(sent, |(_, first)| first);
                    pending = Some((at, since));
                }
                Msg::Edit { clips, frame } => {
                    duration = clips
                        .iter()
                        .map(|clip| clip.start + clip.duration)
                        .fold(0.0, f64::max);
                    doc = Some(Doc {
                        clips: showing.of(&clips),
                        whole: clips,
                        frame,
                    });
                    // What was drawn is of the edit before: the frame under
                    // the playhead is drawn again as it is, not as a scrub.
                    shown = shown.and(Some(playback.position_now()));
                    if pending.is_none() {
                        pending = Some((playback.position_now(), Instant::now()));
                    }
                }
                Msg::Playing {
                    on,
                    duration: total,
                } => {
                    playing = on;
                    duration = total;
                    if on {
                        next_frame = Instant::now();
                        window_start = Instant::now();
                        window_frames = 0;
                        settle = None;
                        times.clear();
                        stat(&|stats| stats.late_frames = 0);
                    } else if let Some(target) = target.as_ref() {
                        target.monitor().shrink();
                    }
                }
                Msg::Showing(now) => {
                    showing = now;
                    if let Some(doc) = doc.as_mut() {
                        doc.clips = showing.of(&doc.whole);
                        if pending.is_none() {
                            let at = playback.position_now();
                            shown = shown.and(Some(at));
                            pending = Some((at, Instant::now()));
                        }
                    }
                }
                Msg::ResetStats => {
                    scrub_total = 0.0;
                    stat(&|stats| {
                        *stats = Stats {
                            renderer: stats.renderer.clone(),
                            ..Stats::default()
                        }
                    });
                }
            }
        }

        // A device that is gone, or that refuses every frame, gives the
        // preview to the next rung down on the same window, and the frame
        // under the playhead is drawn again there.
        if let Some(described) = target::recover(&mut target) {
            stat(&|stats| {
                stats.renderer = described.clone();
                stats.fallbacks += 1;
            });
            if !playing && pending.is_none() {
                pending = Some((playback.position_now(), Instant::now()));
            }
        }
        let (Some(drawing), Some(doc)) = (target.as_mut(), doc.as_ref()) else {
            continue;
        };
        let fps = doc.frame.rate.display_per_second().max(1.0);
        let interval = Duration::from_secs_f64(1.0 / fps);

        if playing {
            let now = Instant::now();
            if now < next_frame {
                continue;
            }
            let at = playback.position_now();
            if at >= duration {
                playback.pause();
                playing = false;
                pending = Some((duration, Instant::now()));
                continue;
            }
            let reading = Reading::Moving { behind };
            let begun = Instant::now();
            let drawn = drawing.draw(doc, at, reading);
            times.push(ms(begun.elapsed()));
            shown = Some(at);
            drawing.prefetch(doc, at, reading);
            let (left, right) = playback.take_levels();
            let peak = f64::from(left.max(right));
            stat(&|stats| stats.audio_peak = stats.audio_peak.max(peak));
            window_frames += 1;
            let late;
            (next_frame, late) = after_frame(next_frame, interval, Instant::now());
            let elapsed = window_start.elapsed();
            let window_fps = (elapsed >= Duration::from_secs(1)).then(|| {
                let rate = window_frames as f64 / elapsed.as_secs_f64();
                window_start = Instant::now();
                window_frames = 0;
                rate
            });
            let spread = window_fps.map(|_| spread(&mut times));
            if window_fps.is_some_and(|rate| rate < fps * KEEPS_UP) {
                behind = true;
            }
            stat(&|stats| {
                stats.late_frames += late;
                if let Some(rate) = window_fps {
                    stats.play_fps = rate;
                }
                if let Some((typical, slow)) = spread {
                    stats.typical_frame_ms = typical;
                    stats.slow_frame_ms = slow;
                }
                note(stats, &drawn);
            });
        } else if let Some((at, since)) = pending.take() {
            let scrub = shown.is_some_and(|shown| (shown - at).abs() > 1e-4);
            let reading = if scrub {
                Reading::Scrub
            } else {
                Reading::Exact
            };
            let drawn = drawing.draw(doc, at, reading);
            shown = Some(at);
            settle = scrub.then(|| (Instant::now() + SETTLE, at));
            if again(&drawn, drawing.failing(), &mut retries) {
                settle = Some((Instant::now() + SETTLE, at));
            }
            let waited = ms(since.elapsed());
            if drawn.is_ok() {
                scrub_total += waited;
            }
            let total = scrub_total;
            stat(&|stats| {
                if drawn.is_ok() {
                    stats.scrubs += 1;
                    stats.last_scrub_ms = waited;
                    stats.max_scrub_ms = stats.max_scrub_ms.max(waited);
                    stats.mean_scrub_ms = total / stats.scrubs as f64;
                }
                note(stats, &drawn);
            });
        } else if let Some((_, at)) = settle.take_if(|(due, _)| *due <= Instant::now()) {
            let drawn = drawing.draw(doc, at, Reading::Exact);
            if again(&drawn, drawing.failing(), &mut retries) {
                settle = Some((Instant::now() + SETTLE, at));
            }
            stat(&|stats| note(stats, &drawn));
        }
    }
}

/// When the frame after one that was due at `due` is drawn, and how many
/// frames were missed meanwhile. A late one is followed at once, by whichever
/// frame the sound has come to by then: waiting for the next beat of the
/// timeline's rate would have a phone that takes 35 ms for a frame of 33
/// show every second one.
fn after_frame(due: Instant, interval: Duration, now: Instant) -> (Instant, u64) {
    let next = due + interval;
    if next >= now {
        return (next, 0);
    }
    let missed = ((now - next).as_secs_f64() / interval.as_secs_f64()).floor() as u64;
    (now, missed)
}

/// How often a still frame the surface or the device refused is tried again:
/// once more than makes the device be given up on, so that the next way of
/// drawing gets its turn.
const RETRIES: u32 = 4;

/// Whether a still frame is to be drawn again. Nothing else would draw it:
/// one refused as the surface came - back from the background, turned - left
/// the preview black until the person touched something. A frame whose footage
/// cannot be read is not the device `failing`, and is left.
fn again(drawn: &Drawn, failing: bool, retries: &mut u32) -> bool {
    if drawn.is_ok() {
        *retries = 0;
        return false;
    }
    if !failing || *retries >= RETRIES {
        return false;
    }
    *retries += 1;
    true
}

/// The middle and the slowest twentieth of these frames' times, which are
/// forgotten.
fn spread(times: &mut Vec<f64>) -> (f64, f64) {
    times.sort_by(f64::total_cmp);
    let at = |share: f64| {
        let last = times.len().saturating_sub(1);
        times
            .get((last as f64 * share).round() as usize)
            .copied()
            .unwrap_or(0.0)
    };
    let found = (at(0.5), at(0.95));
    times.clear();
    found
}

/// What one draw took, or why it did not happen.
pub(crate) type Drawn = Result<(Duration, Duration), String>;

fn note(stats: &mut Stats, drawn: &Drawn) {
    match drawn {
        Ok((decode, draw)) => {
            stats.frames += 1;
            stats.last_decode_ms = ms(*decode);
            stats.last_draw_ms = ms(*draw);
        }
        Err(error) => {
            if stats.last_error != *error {
                log::warn!("frame: {error}");
            }
            stats.last_error = error.clone();
        }
    }
}

fn spec(doc: &Doc, at: f64, size: (u32, u32), reading: Reading) -> concat_host::preview::FrameSpec {
    let canvas = doc.frame.canvas;
    concat_host::preview::FrameSpec {
        time: at,
        width: size.0,
        height: size.1,
        moving: matches!(reading, Reading::Moving { .. }),
        proxy: reading.copies(size),
        color_space: concat_export::ColorSpace::of(&doc.frame.color),
        canvas: [canvas.r, canvas.g, canvas.b, canvas.a],
        nearest: reading == Reading::Scrub,
    }
}

#[cfg(target_os = "android")]
pub(crate) use target::set_floor;

#[cfg(target_os = "android")]
mod target {
    use std::ptr::NonNull;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
    use std::time::Instant;

    use concat_host::preview::Monitor;
    use ndk::hardware_buffer_format::HardwareBufferFormat;
    use ndk::native_window::NativeWindow;

    use super::{Doc, Drawn, Reading, fit, spec};

    /// The device, kept across surfaces: a phone backgrounded and brought
    /// back gets a new Surface, not a new GPU.
    struct Device {
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
        monitor: Monitor,
        backend: wgpu::Backends,
        /// Set when the driver says the device is gone; see [`GpuTarget::broken`].
        lost: Arc<AtomicBool>,
    }

    /// The lowest rung a lost device has sent this process to: 0 Vulkan,
    /// 1 OpenGL ES, 2 the CPU. A later attach - the screen back from the
    /// background, another project - starts there rather than handing the
    /// preview to a driver that already failed it.
    static FLOOR: AtomicU8 = AtomicU8::new(0);

    /// Starts this process at `rung` or lower: the GPU guard's answer
    /// (see gpu_guard.rs), for a phone whose driver crashed a run.
    pub fn set_floor(rung: u8) {
        FLOOR.fetch_max(rung, Ordering::Relaxed);
    }

    /// Draws that failed in a row before the device is given up on: a
    /// driver that refuses every frame without saying it is lost.
    const FAILURES: u32 = 3;

    /// Kept between attaches on this thread only.
    static KEPT: std::sync::Mutex<Option<KeptDevice>> = std::sync::Mutex::new(None);
    struct KeptDevice(Device);

    pub enum Target {
        Gpu(Box<GpuTarget>),
        Cpu(CpuTarget),
    }

    pub struct GpuTarget {
        gpu: Device,
        /// Draws that failed in a row; see [`FAILURES`].
        failures: u32,
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
        pipeline: wgpu::RenderPipeline,
        layout: wgpu::BindGroupLayout,
        sampler: wgpu::Sampler,
        described: String,
        /// Whether the window was let go; see [`super::Handle::detach`].
        gone: Arc<AtomicBool>,
        // Last: the surface above must go before the window's reference.
        _window: NativeWindow,
    }

    pub struct CpuTarget {
        window: NativeWindow,
        monitor: Monitor,
        geometry: (u32, u32),
        size: (u32, u32),
        /// Whether the window was let go; see [`super::Handle::detach`].
        gone: Arc<AtomicBool>,
    }

    const BLIT: &str = r#"
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
struct Out { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32> };
// The corners are worked out rather than looked up: Android 11's emulator
// (OpenGL ES) draws nothing from an array indexed by the vertex, and the
// preview stayed black there. The compositor's own passes do the same.
@vertex fn vs(@builtin(vertex_index) index: u32) -> Out {
    let at = vec2<f32>(f32(i32(index & 1u) * 4 - 1), f32(i32(index >> 1u) * 4 - 1));
    var out: Out;
    out.position = vec4(at, 0.0, 1.0);
    out.uv = vec2((at.x + 1.0) * 0.5, 1.0 - (at.y + 1.0) * 0.5);
    return out;
}
@fragment fn fs_plain(in: Out) -> @location(0) vec4<f32> {
    return textureSample(picture, linear_sampler, in.uv);
}
// An sRGB surface encodes on write; the picture is encoded already.
@fragment fn fs_linear(in: Out) -> @location(0) vec4<f32> {
    let c = textureSample(picture, linear_sampler, in.uv);
    return vec4(pow(c.rgb, vec3(2.2)), c.a);
}
"#;

    impl Target {
        pub fn attach(
            window: u64,
            width: u32,
            height: u32,
            mode: &str,
            gone: Arc<AtomicBool>,
        ) -> Result<Target, String> {
            let pointer = NonNull::new(window as *mut ndk_sys::ANativeWindow)
                .ok_or_else(|| "no window".to_owned())?;
            // SAFETY: the Kotlin side hands over the reference
            // ANativeWindow_fromSurface acquired; this owns it now.
            let window = unsafe { NativeWindow::from_ptr(pointer) };
            let floor = FLOOR.load(Ordering::Relaxed);
            let rung = match mode {
                "cpu" => 2,
                "gl" => 1,
                _ => 0,
            }
            .max(floor);
            Ok(Target::from_rung(window, width, height, rung, gone))
        }

        /// The preview on `window` at `rung` or, where that will not draw,
        /// the next one down; the CPU always draws.
        fn from_rung(
            window: NativeWindow,
            width: u32,
            height: u32,
            rung: u8,
            gone: Arc<AtomicBool>,
        ) -> Target {
            for (at, backend) in [(0, wgpu::Backends::VULKAN), (1, wgpu::Backends::GL)] {
                if rung > at {
                    continue;
                }
                match GpuTarget::new(window.clone(), width, height, backend, Arc::clone(&gone)) {
                    Ok(target) => return Target::Gpu(Box::new(target)),
                    Err(error) => log::warn!("{backend:?} would not draw on the surface ({error})"),
                }
            }
            Target::cpu(window, width, height, gone)
        }

        fn cpu(window: NativeWindow, width: u32, height: u32, gone: Arc<AtomicBool>) -> Target {
            Target::Cpu(CpuTarget {
                window,
                monitor: Monitor::new(),
                geometry: (0, 0),
                size: (width, height),
                gone,
            })
        }

        /// Whether the device under the preview is gone or keeps failing,
        /// and the preview has to move to the next rung down.
        fn broken(&self) -> bool {
            match self {
                Target::Gpu(gpu) => gpu.broken(),
                Target::Cpu(_) => false,
            }
        }

        /// Whether the last drawing was refused by the device or the surface.
        pub fn failing(&self) -> bool {
            match self {
                Target::Gpu(gpu) => gpu.failures > 0 || gpu.broken(),
                Target::Cpu(_) => false,
            }
        }

        /// The preview one rung down on the same window, the device given
        /// up rather than kept for the next attach; later attaches in this
        /// process start at that rung too.
        fn fall_back(self) -> Target {
            let Target::Gpu(gpu) = self else {
                return self;
            };
            let rung = if gpu.gpu.backend == wgpu::Backends::VULKAN {
                1
            } else {
                2
            };
            FLOOR.fetch_max(rung, Ordering::Relaxed);
            let (width, height) = (gpu.config.width, gpu.config.height);
            let window = gpu._window.clone();
            let gone = Arc::clone(&gpu.gone);
            drop(gpu);
            let next = Target::from_rung(window, width, height, rung, gone);
            log::warn!(
                "the preview's {} device was lost; it draws on {} now",
                if rung == 1 { "Vulkan" } else { "OpenGL ES" },
                next.describe()
            );
            next
        }

        pub fn describe(&self) -> String {
            match self {
                Target::Gpu(gpu) => gpu.described.clone(),
                Target::Cpu(_) => "cpu: Monitor::frame into ANativeWindow_lock".to_owned(),
            }
        }

        pub fn monitor(&self) -> &Monitor {
            match self {
                Target::Gpu(gpu) => &gpu.gpu.monitor,
                Target::Cpu(cpu) => &cpu.monitor,
            }
        }

        /// Gives the surface up, keeping the device for the next one.
        pub fn release_surface(self) -> Option<()> {
            if let Target::Gpu(gpu) = self {
                let GpuTarget { gpu, surface, .. } = *gpu;
                drop(surface);
                *KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) =
                    Some(KeptDevice(gpu));
            }
            Some(())
        }

        pub fn prefetch(&self, doc: &Doc, at: f64, reading: Reading) {
            let size = match self {
                Target::Gpu(gpu) => fit(doc.size(), (gpu.config.width, gpu.config.height)),
                Target::Cpu(cpu) => fit(doc.size(), cpu.size),
            };
            self.monitor().prefetch(
                Arc::clone(&doc.clips),
                &doc.frame,
                spec(doc, at, size, reading),
                8,
            );
        }

        pub fn draw(&mut self, doc: &Doc, at: f64, reading: Reading) -> Drawn {
            match self {
                Target::Gpu(gpu) => gpu.draw(doc, at, reading),
                Target::Cpu(cpu) => cpu.draw(doc, at, reading),
            }
        }
    }

    /// An error once the window was let go while the frame was being made.
    fn still_there(gone: &AtomicBool) -> Result<(), String> {
        if gone.load(Ordering::Acquire) {
            return Err("the surface went before the frame was done".to_owned());
        }
        Ok(())
    }

    /// When the preview's device is gone or keeps failing, moves it a
    /// rung down on the same window; the new renderer, said, when it did.
    pub fn recover(slot: &mut Option<Target>) -> Option<String> {
        if !slot.as_ref().is_some_and(Target::broken) {
            return None;
        }
        let next = slot.take()?.fall_back();
        let described = next.describe();
        *slot = Some(next);
        Some(described)
    }

    impl GpuTarget {
        fn new(
            window: NativeWindow,
            width: u32,
            height: u32,
            backend: wgpu::Backends,
            gone: Arc<AtomicBool>,
        ) -> Result<GpuTarget, String> {
            use raw_window_handle::{
                AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
            };
            let kept = KEPT
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take()
                .map(|kept| kept.0)
                .filter(|kept| kept.backend == backend);
            let instance = match &kept {
                Some(kept) => kept.instance.clone(),
                None => wgpu::Instance::new(wgpu::InstanceDescriptor {
                    backends: backend,
                    ..wgpu::InstanceDescriptor::new_without_display_handle()
                }),
            };
            // SAFETY: the window outlives the surface - both live in the
            // target, the surface dropped first.
            let surface = unsafe {
                instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_display_handle: Some(
                        RawDisplayHandle::Android(AndroidDisplayHandle::new()),
                    ),
                    raw_window_handle: RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(
                        window.ptr().cast(),
                    )),
                })
            }
            .map_err(|error| format!("no {backend:?} surface: {error}"))?;
            let started = Instant::now();
            let gpu = match kept {
                Some(kept) if kept.adapter.is_surface_supported(&surface) => kept,
                _ => {
                    let adapter = pollster::block_on(instance.request_adapter(
                        &wgpu::RequestAdapterOptions {
                            power_preference: wgpu::PowerPreference::HighPerformance,
                            compatible_surface: Some(&surface),
                            ..Default::default()
                        },
                    ))
                    .map_err(|error| format!("no {backend:?} adapter: {error}"))?;
                    let (device, queue) =
                        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                            label: Some("concat spike"),
                            required_limits: adapter.limits(),
                            ..Default::default()
                        }))
                        .map_err(|error| format!("no device: {error}"))?;
                    // Counted, so the compositor fails a frame drawn under
                    // an error no scope caught; three such in a row send
                    // the preview down the ladder like any failed draw.
                    let uncaught = Arc::new(AtomicU64::new(0));
                    let counted = Arc::clone(&uncaught);
                    device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
                        counted.fetch_add(1, Ordering::Relaxed);
                        log::error!("the preview's GPU refused a drawing: {error}");
                    }));
                    let lost = Arc::new(AtomicBool::new(false));
                    let noting = Arc::clone(&lost);
                    device.set_device_lost_callback(move |reason, message| {
                        log::error!("the preview's GPU device was lost ({reason:?}): {message}");
                        noting.store(true, Ordering::Relaxed);
                    });
                    let monitor = Monitor::with_gpu_watching(
                        device.clone(),
                        queue.clone(),
                        Arc::clone(&lost),
                        uncaught,
                    );
                    Device {
                        instance: instance.clone(),
                        adapter,
                        device,
                        queue,
                        monitor,
                        backend,
                        lost,
                    }
                }
            };
            let info = gpu.adapter.get_info();
            let capabilities = surface.get_capabilities(&gpu.adapter);
            let format = capabilities
                .formats
                .iter()
                .copied()
                .find(|format| !format.is_srgb())
                .or_else(|| capabilities.formats.first().copied())
                .ok_or_else(|| "the surface offers no format".to_owned())?;
            let mut config = surface
                .get_default_config(&gpu.adapter, width.max(1), height.max(1))
                .ok_or_else(|| "the adapter cannot draw on this surface".to_owned())?;
            config.format = format;
            config.present_mode = wgpu::PresentMode::Fifo;
            surface.configure(&gpu.device, &config);

            let device = &gpu.device;
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("spike blit"),
                source: wgpu::ShaderSource::Wgsl(BLIT.into()),
            });
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("spike blit"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("spike blit"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("spike blit"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(if format.is_srgb() {
                        "fs_linear"
                    } else {
                        "fs_plain"
                    }),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });
            let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("spike blit"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });
            let described = format!(
                "gpu: {} ({:?}, {:?}, {:?}) surface {}x{} up in {:.0} ms",
                info.name,
                info.backend,
                info.device_type,
                format,
                config.width,
                config.height,
                started.elapsed().as_secs_f64() * 1000.0
            );
            log::info!("{described}");
            Ok(GpuTarget {
                gpu,
                failures: 0,
                surface,
                config,
                pipeline,
                layout,
                sampler,
                described,
                gone,
                _window: window,
            })
        }

        fn broken(&self) -> bool {
            self.gpu.lost.load(Ordering::Relaxed) || self.failures >= FAILURES
        }

        fn draw(&mut self, doc: &Doc, at: f64, reading: Reading) -> Drawn {
            lose_when_asked(&self.gpu.device);
            // The driver's word that the device is gone arrives when the
            // device is polled; without this a draw on a lost device fails
            // in whichever step touches it first and never says why.
            let _ = self.gpu.device.poll(wgpu::PollType::Poll);
            if self.gpu.lost.load(Ordering::Relaxed) {
                return Err("the GPU device was lost".to_owned());
            }
            let size = fit(doc.size(), (self.config.width, self.config.height));
            let spec = spec(doc, at, size, reading);
            let started = Instant::now();
            // A frame that cannot be read is the footage's failure, not
            // the device's, and does not count against it.
            let sources =
                self.gpu
                    .monitor
                    .frame_sources(Arc::clone(&doc.clips), &doc.frame, spec)?;
            let decoded = started.elapsed();
            let drawing = Instant::now();
            let drawn = self.blit(doc, &sources, spec);
            match &drawn {
                Ok(()) => self.failures = 0,
                Err(_) => self.failures += 1,
            }
            drawn.map(|()| (decoded, drawing.elapsed()))
        }

        /// Draws the frame `sources` make onto the surface.
        fn blit(
            &mut self,
            doc: &Doc,
            sources: &concat_export::PreviewSources,
            spec: concat_host::preview::FrameSpec,
        ) -> Result<(), String> {
            let texture = self.gpu.monitor.texture_of(sources, spec)?;
            still_there(&self.gone)?;
            let mut current = self.surface.get_current_texture();
            // The surface changed under it: set up anew, it takes the frame.
            if matches!(
                current,
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost
            ) {
                self.surface.configure(&self.gpu.device, &self.config);
                current = self.surface.get_current_texture();
            }
            let frame = match current {
                wgpu::CurrentSurfaceTexture::Success(frame)
                | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
                other => return Err(format!("no surface texture: {other:?}")),
            };
            let view = frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            let picture = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind = self
                .gpu
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("spike blit"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&picture),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                });
            let mut encoder =
                self.gpu
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("spike blit"),
                    });
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("spike blit"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                // Letterboxed: the frame's shape, centred in the surface.
                let (sw, sh) = (self.config.width as f32, self.config.height as f32);
                let (width, height) = doc.size();
                let aspect = width as f32 / height as f32;
                let (w, h) = if sw / sh > aspect {
                    (sh * aspect, sh)
                } else {
                    (sw, sw / aspect)
                };
                pass.set_viewport((sw - w) / 2.0, (sh - h) / 2.0, w, h, 0.0, 1.0);
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &bind, &[]);
                pass.draw(0..3, 0..1);
            }
            self.gpu.queue.submit([encoder.finish()]);
            self.gpu.queue.present(frame);
            Ok(())
        }
    }

    /// For trying the fall back on a phone or an emulator: each new value
    /// of the system property `debug.concat.lose_gpu`
    /// (`adb shell setprop debug.concat.lose_gpu 1`, then 2, ...) destroys
    /// the preview's device once, as a driver that gives up would. Only the
    /// shell may set a `debug.` property.
    fn lose_when_asked(device: &wgpu::Device) {
        unsafe extern "C" {
            /// Bionic's reader of a system property: the value's length,
            /// at most PROP_VALUE_MAX - 1 bytes and a nul.
            fn __system_property_get(
                name: *const std::ffi::c_char,
                value: *mut std::ffi::c_char,
            ) -> std::ffi::c_int;
        }
        static SEEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
        let name = c"debug.concat.lose_gpu";
        let mut value = [0u8; 92];
        // SAFETY: the buffer is PROP_VALUE_MAX (92) bytes, as the call needs.
        let length = unsafe { __system_property_get(name.as_ptr(), value.as_mut_ptr().cast()) };
        if length <= 0 {
            return;
        }
        let value = String::from_utf8_lossy(&value[..length as usize]).into_owned();
        let mut seen = SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if seen.as_deref() == Some(value.as_str()) {
            return;
        }
        let first = seen.is_none();
        *seen = Some(value);
        // The value there at start is the one before this process, not a
        // request of its own.
        if !first {
            log::warn!("debug.concat.lose_gpu: destroying the preview's device as asked");
            device.destroy();
        }
    }

    impl CpuTarget {
        fn draw(&mut self, doc: &Doc, at: f64, reading: Reading) -> Drawn {
            let size = fit(doc.size(), self.size);
            let spec = spec(doc, at, size, reading);
            let started = Instant::now();
            let rgba = self
                .monitor
                .frame(Arc::clone(&doc.clips), &doc.frame, spec)?;
            still_there(&self.gone)?;
            let decoded = started.elapsed();
            let drawing = Instant::now();
            if self.geometry != size {
                self.window
                    .set_buffers_geometry(
                        size.0 as i32,
                        size.1 as i32,
                        Some(HardwareBufferFormat::R8G8B8A8_UNORM),
                    )
                    .map_err(|error| format!("set geometry: {error}"))?;
                self.geometry = size;
            }
            let mut buffer = self
                .window
                .lock(None)
                .map_err(|error| format!("lock: {error}"))?;
            let (width, height, stride) = (buffer.width(), buffer.height(), buffer.stride());
            let row = (size.0 as usize).min(width) * 4;
            let bits = buffer.bits().cast::<u8>();
            for y in 0..(size.1 as usize).min(height) {
                let from = &rgba[y * size.0 as usize * 4..][..row];
                // SAFETY: the locked buffer is stride * height pixels of
                // four bytes; `row` is at most `width` pixels of a line.
                unsafe {
                    std::ptr::copy_nonoverlapping(from.as_ptr(), bits.add(y * stride * 4), row);
                }
            }
            drop(buffer);
            Ok((decoded, drawing.elapsed()))
        }
    }
}

/// Off Android there is no Surface to draw on; the engine still opens,
/// imports and plays, which is what the host tests exercise.
#[cfg(not(target_os = "android"))]
mod target {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use concat_host::preview::Monitor;

    use super::{Doc, Drawn, Reading};

    pub enum Target {}

    impl Target {
        pub fn attach(
            _: u64,
            _: u32,
            _: u32,
            _: &str,
            _: Arc<AtomicBool>,
        ) -> Result<Target, String> {
            Err("there is no Surface to draw on off Android".to_owned())
        }
        pub fn describe(&self) -> String {
            match *self {}
        }
        pub fn monitor(&self) -> &Monitor {
            match *self {}
        }
        pub fn failing(&self) -> bool {
            match *self {}
        }
        pub fn release_surface(self) -> Option<()> {
            match self {}
        }
        pub fn prefetch(&self, _: &Doc, _: f64, _: Reading) {
            match *self {}
        }
        pub fn draw(&mut self, _: &Doc, _: f64, _: Reading) -> Drawn {
            match *self {}
        }
    }

    /// Nothing to recover off Android.
    pub fn recover(slot: &mut Option<Target>) -> Option<String> {
        match slot {
            Some(target) => match *target {},
            None => None,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_window_let_go_during_a_long_frame_does_not_hold_the_app() {
        use std::sync::atomic::Ordering;
        // A render thread in the middle of a frame: it reads nothing.
        let (tx, busy) = std::sync::mpsc::channel();
        let handle = super::Handle {
            tx: std::sync::Mutex::new(tx),
            gone: Default::default(),
            stats: Default::default(),
        };
        handle.attach_soon(1, 2, 2, "");
        let begun = std::time::Instant::now();
        handle.detach();
        assert!(begun.elapsed() < std::time::Duration::from_secs(4));
        // Asked again, as a closing editor does, it waits no second time.
        let again = std::time::Instant::now();
        handle.detach();
        assert!(again.elapsed() < std::time::Duration::from_secs(1));
        handle.attach_soon(2, 2, 2, "");
        let marks: Vec<bool> = busy
            .try_iter()
            .filter_map(|message| match message {
                super::Msg::Attach { gone, .. } => Some(gone.load(Ordering::Acquire)),
                _ => None,
            })
            .collect();
        assert_eq!(marks, [true, false], "only the window let go is marked");
    }

    #[test]
    fn a_frame_fits_its_surface_without_growing() {
        assert_eq!(super::fit((1920, 1080), (1080, 2000)), (1080, 608));
        assert_eq!(super::fit((1080, 1920), (1080, 1200)), (674, 1200));
        assert_eq!(super::fit((640, 360), (1080, 2000)), (640, 360));
    }

    #[test]
    fn a_frame_a_little_late_does_not_cost_the_next_one() {
        use std::time::{Duration, Instant};
        let begun = Instant::now();
        let ms = Duration::from_millis;
        let on_time = super::after_frame(begun, ms(33), begun + ms(20));
        assert_eq!(on_time, (begun + ms(33), 0));
        // 35 ms a frame is 28 frames a second, not 15.
        let (mut due, mut now, mut drawn) = (begun, begun, 0);
        while now < begun + ms(1000) {
            now = now.max(due) + ms(35);
            (due, _) = super::after_frame(due, ms(33), now);
            drawn += 1;
        }
        assert!(drawn >= 28, "{drawn}");
        let (_, missed) = super::after_frame(begun, ms(33), begun + ms(100));
        assert_eq!(missed, 2);
    }

    #[test]
    fn the_copies_are_read_only_while_the_picture_moves() {
        use super::Reading;
        let (small, whole_screen) = ((608, 1080), (1920, 1080));
        let playing = Reading::Moving { behind: false };
        assert!(playing.copies(small) && !playing.copies(whole_screen));
        assert!(Reading::Moving { behind: true }.copies(whole_screen));
        assert!(Reading::Scrub.copies(whole_screen));
        assert!(
            !Reading::Exact.copies(small),
            "at rest it is the video itself"
        );
    }

    #[test]
    fn a_still_frame_the_surface_refused_is_drawn_again_but_not_for_ever() {
        let refused: super::Drawn = Err("no surface texture".to_owned());
        let drawn: super::Drawn = Ok(Default::default());
        let mut retries = 0;
        for _ in 0..super::RETRIES {
            assert!(super::again(&refused, true, &mut retries));
        }
        assert!(!super::again(&refused, true, &mut retries));
        assert!(!super::again(&drawn, false, &mut retries) && retries == 0);
        assert!(
            !super::again(&refused, false, &mut retries),
            "footage that cannot be read stays so"
        );
    }

    #[test]
    fn a_spread_is_the_middle_and_the_slow_end() {
        let mut times: Vec<f64> = (0..=100).rev().map(f64::from).collect();
        assert_eq!(super::spread(&mut times), (50.0, 95.0));
        assert_eq!(super::spread(&mut times), (0.0, 0.0));
    }
}
