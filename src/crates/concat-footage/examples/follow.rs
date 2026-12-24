// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! Follows one thing through a file and prints where it was in every
//! frame, for trying the following on real footage:
//!
//! `cargo run --profile quick -p concat-footage --example follow -- film.mp4 1.5 0.4 0.3 0.1 0.15 [head]`
//!
//! The moment in seconds, the thing's middle and its size as shares of the
//! picture. A line a frame: seconds, middle, size, degrees, how sure.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use concat_footage::follow::{Aim, Track};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| args.get(i).and_then(|a| a.parse::<f64>().ok());
    let (Some(path), Some(at), Some(x), Some(y), Some(width), Some(height)) = (
        args.first(),
        number(1),
        number(2),
        number(3),
        number(4),
        number(5),
    ) else {
        eprintln!("follow FILE SECONDS X Y WIDTH HEIGHT [head]");
        std::process::exit(2);
    };
    let aim = Aim {
        at,
        x,
        y,
        width,
        height,
        head: args.get(6).is_some_and(|a| a == "head"),
    };
    let begun = std::time::Instant::now();
    let go = AtomicBool::new(false);
    let span = (0.0, f64::MAX / 4.0);
    match Track::find(Path::new(path), aim, &[], span, 4, &go, &mut |_| {}) {
        Ok(track) => {
            for spot in &track.spots {
                println!(
                    "{:.4} {:.5} {:.5} {:.5} {:.5} {:.2} {:.2}",
                    spot.at,
                    spot.x,
                    spot.y,
                    track.aim.width * spot.scale,
                    track.aim.height * spot.scale,
                    spot.angle.to_degrees(),
                    spot.sure,
                );
            }
            eprintln!(
                "{} frames in {:.2} s",
                track.spots.len(),
                begun.elapsed().as_secs_f64()
            );
        }
        Err(halt) => {
            eprintln!("{halt:?}");
            std::process::exit(1);
        }
    }
}
