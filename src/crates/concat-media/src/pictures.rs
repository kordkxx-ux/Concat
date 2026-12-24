// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! The two files an export writes without a video encoder: an animated GIF
//! and a single PNG.
//!
//! Both are written here in Rust rather than through FFmpeg, whose GIF needs
//! a palette found in a pass of its own and whose phone build carries
//! neither encoder. A GIF is written frame by frame as it is drawn, so a
//! long one holds two pictures in memory and not all of them.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use concat_core::frame::{Depth, Frame};
use concat_core::time::FrameRate;

use crate::encode::FrameSink;
use crate::error::{Error, Result};

/// The fastest rate a GIF plays at. Its frames are timed in hundredths of a
/// second, and players slow a frame shown for one hundredth down to ten, so
/// two is the shortest there is.
pub const GIF_MAX_RATE: f64 = 50.0;

/// Colours in a frame's palette; the one place left is the see-through
/// index a pixel that did not change is written as.
const COLOURS: usize = 255;
/// That index.
const UNCHANGED: u8 = 255;
/// How many pixels the palette's search looks at, one in this many: 1 is
/// every one and slowest, 30 the coarsest. Ten is the gif crate's own.
const SAMPLE: i32 = 10;
/// How far the dither moves a colour, end to end: about the distance
/// between neighbouring colours of a 255-colour palette.
const DITHER: i32 = 20;
/// Bits a channel the table from colours to palette places is kept at.
const TABLE_BITS: u32 = 5;

/// An 8x8 ordered dither. Ordered, not error diffusion: its pattern stays
/// where it is from frame to frame, where diffused error crawls over a
/// still picture and makes every pixel of it a changed one.
const BAYER: [[i32; 8]; 8] = [
    [0, 32, 8, 40, 2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44, 4, 36, 14, 46, 6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [3, 35, 11, 43, 1, 33, 9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47, 7, 39, 13, 45, 5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];

fn io(path: &Path, source: impl std::error::Error + Send + Sync + 'static) -> Error {
    Error::Io {
        path: path.to_path_buf(),
        source: std::io::Error::other(source),
    }
}

/// `frame` as eight-bit RGBA of the size asked for, or why it is not.
fn eight_bits(frame: &Frame, (width, height): (u32, u32), path: &Path) -> Result<()> {
    if frame.width() != width || frame.height() != height {
        return Err(Error::FrameSizeMismatch {
            want_width: width,
            want_height: height,
            got_width: frame.width(),
            got_height: frame.height(),
        });
    }
    if frame.depth() != Depth::Eight {
        return Err(Error::Io {
            path: path.to_path_buf(),
            source: std::io::Error::other("a picture file takes eight-bit frames"),
        });
    }
    Ok(())
}

/// An animated GIF, looping for ever, each frame with a palette of its own.
pub struct GifWriter {
    path: PathBuf,
    encoder: Option<gif::Encoder<BufWriter<File>>>,
    size: (u32, u32),
    rate: f64,
    written: u64,
    /// The last frame's pixels, for telling which changed.
    last: Vec<u8>,
}

impl GifWriter {
    /// Starts the file at `path`. A side past 65,535 or a rate past
    /// [`GIF_MAX_RATE`] is more than the format can say, and is refused.
    pub fn create(path: &Path, width: u32, height: u32, rate: FrameRate) -> Result<Self> {
        let refuse = |why: String| Error::Io {
            path: path.to_path_buf(),
            source: std::io::Error::other(why),
        };
        let fps = rate.fps().as_f64();
        if fps > GIF_MAX_RATE + 1e-9 {
            return Err(refuse(format!(
                "a GIF plays at {GIF_MAX_RATE} frames a second at most, not {fps:.2}"
            )));
        }
        let (Ok(across), Ok(down)) = (u16::try_from(width), u16::try_from(height)) else {
            return Err(refuse(format!("{width}×{height} is too large for a GIF")));
        };
        let file = File::create(path).map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let mut encoder = gif::Encoder::new(BufWriter::new(file), across, down, &[])
            .map_err(|error| io(path, error))?;
        encoder
            .set_repeat(gif::Repeat::Infinite)
            .map_err(|error| io(path, error))?;
        Ok(Self {
            path: path.to_path_buf(),
            encoder: Some(encoder),
            size: (width, height),
            rate: fps,
            written: 0,
            last: Vec::new(),
        })
    }

    /// When frame `index` starts, in hundredths of a second: each frame is
    /// shown until the next one's, so the rounding never adds up.
    fn starts(&self, index: u64) -> u64 {
        (index as f64 * 100.0 / self.rate).round() as u64
    }
}

/// `pixels` in at most [`COLOURS`] colours: the palette, and each pixel's
/// place in it. A pixel `last` had the same is [`UNCHANGED`].
fn paletted(pixels: &[u8], width: usize, last: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let quantiser = color_quant::NeuQuant::new(SAMPLE, COLOURS, pixels);
    let palette = quantiser.color_map_rgb();
    // The nearest colour is a search; pixels ask for the same few thousand.
    let mut table = vec![u16::MAX; 1 << (3 * TABLE_BITS)];
    let known = last.len() == pixels.len();
    let places = pixels
        .chunks_exact(4)
        .enumerate()
        .map(|(at, pixel)| {
            if known && last[at * 4..at * 4 + 3] == pixel[..3] {
                return UNCHANGED;
            }
            let threshold = BAYER[at / width % 8][at % width % 8];
            let nudge = (threshold * 2 - 63) * DITHER / 128;
            let level = |value: u8| (i32::from(value) + nudge).clamp(0, 255) as u32;
            let (r, g, b) = (level(pixel[0]), level(pixel[1]), level(pixel[2]));
            let drop = 8 - TABLE_BITS;
            let key = ((r >> drop) << (2 * TABLE_BITS)) | ((g >> drop) << TABLE_BITS) | (b >> drop);
            let slot = &mut table[key as usize];
            if *slot == u16::MAX {
                // The middle of the cell, so the answer is the cell's and
                // not that of whichever pixel asked first.
                let middle = |value: u32| ((value >> drop << drop) + (1 << (drop - 1))) as u8;
                *slot = quantiser.index_of(&[middle(r), middle(g), middle(b), 255]) as u16;
            }
            *slot as u8
        })
        .collect();
    (palette, places)
}

impl FrameSink for GifWriter {
    fn write_frame(&mut self, frame: &Frame) -> Result<()> {
        eight_bits(frame, self.size, &self.path)?;
        let delay = self.starts(self.written + 1) - self.starts(self.written);
        let (palette, buffer) = paletted(frame.pixels(), self.size.0 as usize, &self.last);
        let picture = gif::Frame {
            delay: delay as u16,
            dispose: gif::DisposalMethod::Keep,
            transparent: Some(UNCHANGED),
            width: self.size.0 as u16,
            height: self.size.1 as u16,
            palette: Some(palette),
            buffer: buffer.into(),
            ..gif::Frame::default()
        };
        let path = &self.path;
        self.encoder
            .as_mut()
            .ok_or_else(|| io(path, std::io::Error::other("the GIF was already finished")))?
            .write_frame(&picture)
            .map_err(|error| io(path, error))?;
        self.last.clear();
        self.last.extend_from_slice(frame.pixels());
        self.written += 1;
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        let Some(encoder) = self.encoder.take() else {
            return Ok(());
        };
        // The trailer is written here; the buffer is flushed by hand, as
        // its drop would swallow a full disk.
        let mut file = encoder
            .into_inner()
            .map_err(|error| io(&self.path, error))?;
        std::io::Write::flush(&mut file).map_err(|error| io(&self.path, error))
    }
}

/// One frame as a PNG, its alpha kept. Frames after the first are refused.
pub struct PngWriter {
    path: PathBuf,
    size: (u32, u32),
    written: bool,
}

impl PngWriter {
    /// A picture to be written to `path` with its one frame.
    pub fn create(path: &Path, width: u32, height: u32) -> Self {
        Self {
            path: path.to_path_buf(),
            size: (width, height),
            written: false,
        }
    }
}

impl FrameSink for PngWriter {
    fn write_frame(&mut self, frame: &Frame) -> Result<()> {
        eight_bits(frame, self.size, &self.path)?;
        if self.written {
            return Err(io(
                &self.path,
                std::io::Error::other("a PNG holds one frame"),
            ));
        }
        self.written = true;
        let file = File::create(&self.path).map_err(|source| Error::Io {
            path: self.path.clone(),
            source,
        })?;
        let mut encoder = png::Encoder::new(BufWriter::new(file), self.size.0, self.size.1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = encoder
            .write_header()
            .map_err(|error| io(&self.path, error))?;
        writer
            .write_image_data(frame.pixels())
            .map_err(|error| io(&self.path, error))?;
        writer.finish().map_err(|error| io(&self.path, error))
    }

    fn finish(&mut self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("concat-pictures-{}-{name}", std::process::id()))
    }

    /// A ramp across the frame with a red square `at` pixels in.
    fn scene(at: usize) -> Frame {
        let mut frame = Frame::transparent(64, 32);
        for (index, pixel) in frame.pixels_mut().chunks_exact_mut(4).enumerate() {
            let (x, y) = (index % 64, index / 64);
            let inside = (at..at + 8).contains(&x) && (8..16).contains(&y);
            let level = (x * 4) as u8;
            pixel.copy_from_slice(&if inside {
                [220, 20, 20, 255]
            } else {
                [level, level, level, 255]
            });
        }
        frame
    }

    /// The file as a viewer shows it: each frame laid over the last.
    fn shown(path: &Path) -> Vec<(u16, Vec<u8>)> {
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options
            .read_info(File::open(path).expect("the file"))
            .expect("a GIF");
        let mut screen = vec![0u8; 64 * 32 * 4];
        let mut frames = Vec::new();
        while let Some(frame) = decoder.read_next_frame().expect("a frame") {
            for (to, from) in screen.chunks_exact_mut(4).zip(frame.buffer.chunks_exact(4)) {
                if from[3] == 255 {
                    to.copy_from_slice(from);
                }
            }
            frames.push((frame.delay, screen.clone()));
        }
        frames
    }

    #[test]
    fn a_gif_shows_the_frames_it_was_given_for_as_long_as_they_last() {
        let path = scratch("moves.gif");
        let rate = FrameRate::new(concat_core::time::Rational::new(15, 1));
        let mut writer = GifWriter::create(&path, 64, 32, rate).expect("starts");
        let frames: Vec<Frame> = (0..15).map(|index| scene(index * 3)).collect();
        for frame in &frames {
            writer.write_frame(frame).expect("writes");
        }
        writer.finish().expect("finishes");
        let shown = shown(&path);
        assert_eq!(shown.len(), 15);
        // Fifteen to a second: sevens and sixes, a second in all.
        let length: u32 = shown.iter().map(|(delay, _)| u32::from(*delay)).sum();
        assert_eq!(length, 100);
        for ((_, picture), frame) in shown.iter().zip(&frames) {
            let off: u64 = picture
                .iter()
                .zip(frame.pixels())
                .map(|(a, b)| u64::from(a.abs_diff(*b)))
                .sum();
            let mean = off as f64 / picture.len() as f64;
            assert!(mean < 6.0, "{mean:.2} levels off on average");
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_still_picture_costs_a_gif_next_to_nothing_a_frame() {
        let size = |count: usize| {
            let path = scratch(&format!("still-{count}.gif"));
            let mut writer = GifWriter::create(&path, 64, 32, FrameRate::THIRTY).expect("starts");
            for _ in 0..count {
                writer.write_frame(&scene(4)).expect("writes");
            }
            writer.finish().expect("finishes");
            let size = std::fs::metadata(&path).expect("written").len();
            let _ = std::fs::remove_file(&path);
            size
        };
        // A palette a frame, and hardly anything besides.
        assert!((size(11) - size(1)) / 10 < 900, "{} {}", size(11), size(1));
    }

    #[test]
    fn a_gif_is_refused_a_rate_it_cannot_play() {
        let path = scratch("fast.gif");
        let sixty = FrameRate::new(concat_core::time::Rational::new(60, 1));
        assert!(GifWriter::create(&path, 64, 32, sixty).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn a_png_keeps_the_frame_exactly_and_takes_one() {
        let path = scratch("one.png");
        let mut frame = scene(4);
        frame.pixels_mut()[..4].copy_from_slice(&[10, 20, 30, 40]);
        let mut writer = PngWriter::create(&path, 64, 32);
        writer.write_frame(&frame).expect("writes");
        assert!(writer.write_frame(&frame).is_err());
        writer.finish().expect("finishes");
        let file = std::io::BufReader::new(File::open(&path).expect("the file"));
        let mut reader = png::Decoder::new(file).read_info().expect("a PNG");
        let mut pixels = vec![0; reader.output_buffer_size().expect("a size")];
        reader.next_frame(&mut pixels).expect("a picture");
        assert_eq!(pixels, frame.pixels());
        let _ = std::fs::remove_file(&path);
    }
}
