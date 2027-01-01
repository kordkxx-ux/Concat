// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Drawings by hand, written as short transparent videos in the project's
//! own folder, so they are clips like any other: moved, trimmed, given
//! effects, exported.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use concat_core::{Frame, FrameRate};
use concat_media::{EncodeOptions, Encoder, FrameSink, VideoCodec};
pub use concat_text::doodle::{Doodle, Ink, Line};
use concat_text::doodle::Sketch;

/// The folder in a project that holds them.
pub const FOLDER: &str = "doodles";

/// Frames a second: a drawing moves like a drawing, and a phone writes half
/// as many.
const RATE: u32 = 15;

/// The picture's longer side. A line is soft enough to be shown larger.
const LONG_SIDE: f64 = 1280.0;

/// Where the drawing would be written for a frame of `frame`: the same
/// drawing is the same file.
pub fn target_for(project: &Path, doodle: &Doodle, frame: (u32, u32)) -> PathBuf {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    frame.hash(&mut hasher);
    for line in &doodle.lines {
        for (x, y) in &line.points {
            (x.to_bits(), y.to_bits()).hash(&mut hasher);
        }
        (line.color, line.width.to_bits()).hash(&mut hasher);
        match line.ink {
            Ink::Marker => 0u8,
            Ink::Neon => 1,
            Ink::Sticker => 2,
        }
        .hash(&mut hasher);
    }
    for number in [doodle.seconds, doodle.draw, doodle.wipe] {
        number.to_bits().hash(&mut hasher);
    }
    doodle.alive.hash(&mut hasher);
    project
        .join(FOLDER)
        .join(format!("{:016x}.mov", hasher.finish()))
}

/// The size a drawing for a frame of this size is written in: its shape,
/// even sides.
fn size((width, height): (u32, u32)) -> (u32, u32) {
    let scale = (LONG_SIDE / f64::from(width.max(height).max(1))).min(1.0);
    let even = |side: u32| ((f64::from(side) * scale / 2.0).round() as u32).max(8) * 2;
    (even(width), even(height))
}

/// Writes the drawing, unless it is there already, and says where it is.
pub fn write(project: &Path, doodle: &Doodle, frame: (u32, u32)) -> Result<PathBuf, String> {
    let target = target_for(project, doodle, frame);
    if target.is_file() {
        return Ok(target);
    }
    let folder = project.join(FOLDER);
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("could not create {}: {error}", folder.display()))?;
    let partial = target.with_extension("part.mov");
    let written = draw(&partial, doodle, size(frame));
    if let Err(error) = written.and_then(|()| {
        std::fs::rename(&partial, &target)
            .map_err(|error| format!("could not write {}: {error}", target.display()))
    }) {
        let _ = std::fs::remove_file(&partial);
        return Err(error);
    }
    Ok(target)
}

fn draw(file: &Path, doodle: &Doodle, (width, height): (u32, u32)) -> Result<(), String> {
    let rate = FrameRate::from_int(RATE);
    let options = EncodeOptions {
        codec: VideoCodec::ProRes4444,
        ..EncodeOptions::default()
    };
    let mut encoder = Encoder::create(file, width, height, rate, &options)
        .map_err(|error| error.to_string())?;
    let sketch = Sketch::new(doodle, width, height);
    let count = (doodle.seconds * RATE as f32).round().max(1.0) as u32;
    for index in 0..count {
        let pixels = sketch
            .frame(index as f32 / RATE as f32)
            .map_err(|error| error.to_string())?;
        let frame = Frame::from_rgba(width, height, pixels).ok_or("the drawing has no size")?;
        encoder
            .write_frame(&frame)
            .map_err(|error| error.to_string())?;
    }
    encoder.finish().map_err(|error| error.to_string())
}
