// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! The thing under a brush stroke.
//!
//! The smart brush and smart eraser do not paint a disc: they name a
//! thing, and the whole of it is kept or dropped. The model that reads
//! the thing is SlimSAM, a small Segment Anything, in two halves. The
//! encoder turns a frame into embeddings once, a few hundred milliseconds
//! on a laptop's cores and a few tens with an accelerator; the decoder
//! turns the stroke's points into the mask of what they lie on, in a few
//! milliseconds, so a second stroke on the same frame costs almost
//! nothing. A frame's embedding is therefore worth keeping between
//! strokes, and [`Embedding`] is what a host caches.
//!
//! The model works on a 1024 square: the frame is scaled to fit by its
//! long edge and the rest is padding. The mask it answers with covers
//! that square; [`Brush::region`] reads it back as a mask over the source
//! picture alone, in the fractions every other mask here uses.
//!
//! Footage moves. A stroke names the thing in one frame; [`Brush::track`]
//! finds the same thing in a later one, prompting the model with points
//! from deep inside the region, moved there first (see `carry`), and keeping
//! the candidate that overlaps it most, so a region follows its thing along
//! the clip rather than staying where the stroke was.

use std::path::Path;
use std::sync::Mutex;

use concat_core::frame::{BYTES_PER_PIXEL, Frame};

use crate::Mask;
use crate::runtime::{Input, Model, Output};

/// The model's square.
const SAM_SIZE: usize = 1024;
/// The decoder's answer is a quarter the size of the square.
const SAM_MASK: usize = 256;
/// The region is stored at this size over the source picture.
const REGION_SIZE: u32 = 256;
/// ImageNet's mean and deviation per channel, the model's normalisation.
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const STD: [f32; 3] = [0.229, 0.224, 0.225];

/// A frame as the encoder saw it: its embeddings, and how much of the
/// square the picture filled.
pub struct Embedding {
    image: Output,
    positional: Output,
    /// The picture's width and height inside the square, in pixels.
    scaled: (f32, f32),
}

/// The two halves of the brush model, loaded.
pub struct Brush {
    encoder: Mutex<Model>,
    decoder: Mutex<Model>,
}

impl Brush {
    /// Loads the encoder and decoder from their downloaded files.
    pub fn load(encoder: &Path, decoder: &Path) -> Result<Brush, String> {
        Ok(Brush {
            encoder: Mutex::new(Model::from_file(encoder)?),
            decoder: Mutex::new(Model::from_file(decoder)?),
        })
    }

    /// The size to decode a source of `width` × `height` to for the
    /// encoder: fitted inside the square by its long edge.
    pub fn input_size(width: u32, height: u32) -> (u32, u32) {
        let (w, h) = (width.max(1) as f64, height.max(1) as f64);
        let scale = SAM_SIZE as f64 / w.max(h);
        (
            ((w * scale).round() as u32).clamp(1, SAM_SIZE as u32),
            ((h * scale).round() as u32).clamp(1, SAM_SIZE as u32),
        )
    }

    /// Reads a frame. The expensive half.
    pub fn embed(&self, frame: &Frame) -> Result<Embedding, String> {
        if frame.width() == 0 || frame.height() == 0 {
            return Err("brush: an empty frame".to_owned());
        }
        let (width, height) = Brush::input_size(frame.width(), frame.height());
        let (width, height) = (width as usize, height as usize);
        let (fw, fh) = (frame.width() as usize, frame.height() as usize);
        let pixels = frame.pixels();
        // Normalised picture in the top-left of the square, zero beyond.
        let mut data = vec![0f32; 3 * SAM_SIZE * SAM_SIZE];
        for c in 0..3 {
            for y in 0..height {
                let sy = (y * fh / height).min(fh - 1);
                for x in 0..width {
                    let sx = (x * fw / width).min(fw - 1);
                    let value = f32::from(pixels[(sy * fw + sx) * BYTES_PER_PIXEL + c]) / 255.0;
                    data[(c * SAM_SIZE + y) * SAM_SIZE + x] = (value - MEAN[c]) / STD[c];
                }
            }
        }
        let input = Input {
            name: "pixel_values",
            dims: vec![1, 3, SAM_SIZE, SAM_SIZE],
            data: data.into(),
        };
        let mut outputs = self
            .encoder
            .lock()
            .map_err(|_| "brush encoder poisoned".to_owned())?
            .run(
                vec![input],
                &["image_embeddings", "image_positional_embeddings"],
            )?;
        let positional = outputs.pop().ok_or("brush: no positional embeddings")?;
        let image = outputs.pop().ok_or("brush: no image embeddings")?;
        Ok(Embedding {
            image,
            positional,
            scaled: (width as f32, height as f32),
        })
    }

    /// The thing under `points`, which are source fractions along the
    /// stroke, as a mask over the source picture. The cheap half.
    pub fn region(&self, embedding: &Embedding, points: &[[f64; 2]]) -> Result<Mask, String> {
        // A stroke has as many points as the pointer reported; the model
        // wants a handful. Sixteen spread along the path say where the
        // stroke went without drowning the prompt.
        const PROMPTS: usize = 16;
        let picked: Vec<[f64; 2]> = if points.len() <= PROMPTS {
            points.to_vec()
        } else {
            (0..PROMPTS)
                .map(|i| points[i * (points.len() - 1) / (PROMPTS - 1)])
                .collect()
        };
        // Three candidates, scored; the model's own best guess wins.
        let candidates = self.candidates(embedding, &picked)?;
        candidates
            .into_iter()
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, mask)| mask)
            .ok_or_else(|| "brush: the model answered nothing".to_owned())
    }

    /// The thing `previous` covers, found again in another frame, where
    /// `previous` was moved to it as well as could be: the model is prompted
    /// with points from deep inside that region and the
    /// candidate that overlaps it most is the answer. `None` when nothing
    /// overlaps enough - the thing has left, or changed past knowing.
    pub fn track(&self, embedding: &Embedding, previous: &Mask) -> Result<Option<Mask>, String> {
        /// Below this much overlap with the region before, the thing is
        /// lost rather than moved.
        const STILL_IT: f32 = 0.25;
        let prompts = interior_points(previous);
        if prompts.is_empty() {
            return Ok(None);
        }
        let candidates = self.candidates(embedding, &prompts)?;
        let best = candidates
            .into_iter()
            .map(|(_, mask)| (overlap(&mask, previous), mask))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        Ok(best
            .filter(|(iou, _)| *iou >= STILL_IT)
            .map(|(_, mask)| mask))
    }

    /// The model's three answers for `picked` points, each with the
    /// score it gives itself, as masks over the source picture.
    fn candidates(
        &self,
        embedding: &Embedding,
        picked: &[[f64; 2]],
    ) -> Result<Vec<(f32, Mask)>, String> {
        if picked.is_empty() {
            return Err("brush: a stroke with no points".to_owned());
        }
        let (sw, sh) = embedding.scaled;
        let coords: Vec<f32> = picked
            .iter()
            .flat_map(|[x, y]| {
                [
                    (*x as f32).clamp(0.0, 1.0) * sw,
                    (*y as f32).clamp(0.0, 1.0) * sh,
                ]
            })
            .collect();
        let labels = vec![1i64; picked.len()];
        let inputs = vec![
            Input {
                name: "input_points",
                dims: vec![1, 1, picked.len(), 2],
                data: coords.into(),
            },
            Input {
                name: "input_labels",
                dims: vec![1, 1, picked.len()],
                data: labels.into(),
            },
            Input {
                name: "image_embeddings",
                dims: embedding.image.dims.clone(),
                data: embedding.image.data.clone().into(),
            },
            Input {
                name: "image_positional_embeddings",
                dims: embedding.positional.dims.clone(),
                data: embedding.positional.data.clone().into(),
            },
        ];
        let outputs = self
            .decoder
            .lock()
            .map_err(|_| "brush decoder poisoned".to_owned())?
            .run(inputs, &["iou_scores", "pred_masks"])?;
        let scores = &outputs[0].data;
        let masks = &outputs[1].data;
        let plane = SAM_MASK * SAM_MASK;
        let count = scores.len().min(masks.len() / plane.max(1));
        if count == 0 {
            return Err("brush: the model's answer is the wrong size".to_owned());
        }
        // Each answer covers the square; the picture is its top-left
        // corner. Read the region over the picture alone.
        let size = REGION_SIZE as usize;
        (0..count)
            .map(|index| {
                let logits = &masks[index * plane..(index + 1) * plane];
                let mut bytes = Vec::with_capacity(size * size);
                for y in 0..size {
                    let py =
                        ((y as f32 + 0.5) / size as f32) * sh / SAM_SIZE as f32 * SAM_MASK as f32;
                    for x in 0..size {
                        let px = ((x as f32 + 0.5) / size as f32) * sw / SAM_SIZE as f32
                            * SAM_MASK as f32;
                        let logit = bilinear(logits, SAM_MASK, px - 0.5, py - 0.5);
                        let probability = 1.0 / (1.0 + (-logit).exp());
                        bytes.push((probability.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                    }
                }
                Mask::from_bytes(REGION_SIZE, REGION_SIZE, bytes)
                    .map(|mask| (scores[index], mask))
                    .ok_or_else(|| "brush: the region is the wrong size".to_owned())
            })
            .collect()
    }
}

/// Points deep inside a region, as source fractions: a handful spread over
/// it, to prompt the model with where the thing was. Deep, because near the
/// edge a small error puts a point on what is beside the thing, and the
/// model then takes both for one.
fn interior_points(region: &Mask) -> Vec<[f64; 2]> {
    /// The region's box is cut into this many cells each way, a point from
    /// each, so the points cover the thing rather than cluster.
    const CELLS: usize = 3;
    /// A cell whose deepest pixel is under this share of the region's
    /// deepest only touches its edge, and is passed over.
    const DEEP: f32 = 0.5;
    let (width, height) = (region.width() as usize, region.height() as usize);
    let depth = depths(region);
    let inside = || (0..depth.len()).filter(|&at| depth[at] > 0.0);
    let Some(x0) = inside().map(|at| at % width).min() else {
        return Vec::new();
    };
    let x1 = inside().map(|at| at % width).max().unwrap_or(x0) + 1;
    let y0 = inside().map(|at| at / width).min().unwrap_or(0);
    let y1 = inside().map(|at| at / width).max().unwrap_or(y0) + 1;
    let least = (depth.iter().copied().fold(0.0, f32::max) * DEEP).max(1.0);
    let mut out = Vec::new();
    for cy in 0..CELLS {
        let rows = y0 + (y1 - y0) * cy / CELLS..y0 + (y1 - y0) * (cy + 1) / CELLS;
        for cx in 0..CELLS {
            let columns = x0 + (x1 - x0) * cx / CELLS..x0 + (x1 - x0) * (cx + 1) / CELLS;
            let deepest = rows
                .clone()
                .flat_map(|y| columns.clone().map(move |x| (x, y)))
                .max_by(|a, b| depth[a.1 * width + a.0].total_cmp(&depth[b.1 * width + b.0]));
            if let Some((x, y)) = deepest.filter(|(x, y)| depth[y * width + x] >= least) {
                out.push([
                    (x as f64 + 0.5) / width as f64,
                    (y as f64 + 0.5) / height as f64,
                ]);
            }
        }
    }
    out
}

/// How deep in the region each pixel is: about how many pixels to the
/// nearest outside it, the picture's own edge counting as outside. Zero
/// outside.
fn depths(region: &Mask) -> Vec<f32> {
    /// A step to the side, and one across the corner.
    const SIDE: f32 = 1.0;
    const CORNER: f32 = 1.4;
    let (width, height) = (region.width() as usize, region.height() as usize);
    let mut depth: Vec<f32> = region
        .bytes()
        .iter()
        .map(|&value| if value >= 128 { f32::MAX } else { 0.0 })
        .collect();
    // Two sweeps, each taking the nearest way out through the neighbours it
    // has been over already.
    let mut sweep = |at: usize, back: bool| {
        if depth[at] == 0.0 {
            return;
        }
        let (x, y) = ((at % width) as isize, (at / width) as isize);
        let sign = if back { 1 } else { -1 };
        let ways = [
            (sign, 0, SIDE),
            (0, sign, SIDE),
            (sign, sign, CORNER),
            (-sign, sign, CORNER),
        ];
        for (dx, dy, step) in ways {
            let (nx, ny) = (x + dx, y + dy);
            let on = (0..width as isize).contains(&nx) && (0..height as isize).contains(&ny);
            let beyond = if on {
                depth[ny as usize * width + nx as usize]
            } else {
                0.0
            };
            depth[at] = depth[at].min(beyond + step);
        }
    };
    (0..width * height).for_each(|at| sweep(at, false));
    (0..width * height).rev().for_each(|at| sweep(at, true));
    depth
}

/// Intersection over union of two regions' sure halves, sampled on the
/// first's grid.
fn overlap(a: &Mask, b: &Mask) -> f32 {
    let (width, height) = (a.width(), a.height());
    let (mut both, mut either) = (0u32, 0u32);
    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let in_a = a.at(i64::from(x), i64::from(y)) >= 128;
            let in_b = b.sample(u, v) >= 0.5;
            both += u32::from(in_a && in_b);
            either += u32::from(in_a || in_b);
        }
    }
    if either == 0 {
        0.0
    } else {
        both as f32 / either as f32
    }
}

/// A value from a square plane, bilinear between the four around it,
/// clamped to the edge.
fn bilinear(plane: &[f32], edge: usize, x: f32, y: f32) -> f32 {
    let at = |x: i64, y: i64| {
        let x = x.clamp(0, edge as i64 - 1) as usize;
        let y = y.clamp(0, edge as i64 - 1) as usize;
        plane[y * edge + x]
    };
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (x0, y0) = (x0 as i64, y0 as i64);
    let top = at(x0, y0) * (1.0 - fx) + at(x0 + 1, y0) * fx;
    let bottom = at(x0, y0 + 1) * (1.0 - fx) + at(x0 + 1, y0 + 1) * fx;
    top * (1.0 - fy) + bottom * fy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_fits_the_square_by_its_long_edge() {
        assert_eq!(Brush::input_size(1920, 1080), (1024, 576));
        assert_eq!(Brush::input_size(1080, 1920), (576, 1024));
        assert_eq!(Brush::input_size(500, 500), (1024, 1024));
    }

    #[test]
    fn interior_points_lie_inside_the_region_and_overlap_is_one_with_itself() {
        let mut region = Mask::filled(32, 32, 0);
        for y in 8..24 {
            for x in 8..24 {
                region.bytes_mut()[y * 32 + x] = 255;
            }
        }
        let points = interior_points(&region);
        assert!(!points.is_empty() && points.len() <= 9);
        for [x, y] in &points {
            assert!(
                (0.25..0.75).contains(x) && (0.25..0.75).contains(y),
                "{x} {y}"
            );
        }
        assert_eq!(overlap(&region, &region), 1.0);
        let empty = Mask::filled(32, 32, 0);
        assert!(interior_points(&empty).is_empty());
        assert_eq!(overlap(&region, &empty), 0.0);
    }

    #[test]
    fn bilinear_reads_between_pixels_and_clamps_at_the_edge() {
        let plane = [0.0, 1.0, 2.0, 3.0];
        assert_eq!(bilinear(&plane, 2, 0.0, 0.0), 0.0);
        assert_eq!(bilinear(&plane, 2, 0.5, 0.0), 0.5);
        assert_eq!(bilinear(&plane, 2, 0.5, 0.5), 1.5);
        assert_eq!(bilinear(&plane, 2, 5.0, 5.0), 3.0);
    }
}
