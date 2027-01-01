// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! How loud a sound is to an ear: ITU-R BS.1770-4's integrated loudness in
//! LUFS, the number a platform turns a video up or down by, and the largest
//! sample. Fed 16-bit stereo at [`MIX_RATE`], as
//! [`mix_pcm`](crate::audio::mix_pcm) gives it.

use crate::audio::MIX_RATE;

/// A block is 400 ms, and a new one starts every quarter of it.
const STEP: usize = (MIX_RATE / 10) as usize;
/// Blocks under this are silence, whatever else is there.
const ABSOLUTE_GATE: f64 = -70.0;
/// Blocks this far under the mean of the rest are pauses.
const RELATIVE_GATE: f64 = -10.0;

/// One second-order filter, by the recommendation's coefficients at 48 kHz.
#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    const fn new(b: [f64; 3], a: [f64; 2]) -> Biquad {
        Biquad {
            b,
            a,
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// The head's rise over the treble, then the ear's fall under the bass.
const HEAD: Biquad = Biquad::new(
    [1.53512485958697, -2.69169618940638, 1.19839281085285],
    [-1.69065929318241, 0.73248077421585],
);
const EAR: Biquad = Biquad::new([1.0, -2.0, 1.0], [-1.99004745483398, 0.99007225036621]);

/// The meter: fed as the sound comes, read at the end.
pub struct Meter {
    filters: [[Biquad; 2]; 2],
    /// Energy of both sides in each finished tenth of a second.
    steps: Vec<f64>,
    gathered: f64,
    count: usize,
    peak: i32,
}

/// What a [`Meter`] heard.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Loudness {
    /// Integrated loudness in LUFS; none for silence.
    pub lufs: Option<f64>,
    /// The largest sample, linear, 1 full scale.
    pub peak: f64,
}

impl Default for Meter {
    fn default() -> Self {
        Meter {
            filters: [[HEAD, EAR]; 2],
            steps: Vec::new(),
            gathered: 0.0,
            count: 0,
            peak: 0,
        }
    }
}

impl Meter {
    /// Takes whole frames of interleaved 16-bit stereo in this machine's
    /// byte order; a frame cut off at the end is left out.
    pub fn feed(&mut self, bytes: &[u8]) {
        for frame in bytes.chunks_exact(4) {
            for (side, sample) in frame.chunks_exact(2).enumerate() {
                let sample = i16::from_ne_bytes([sample[0], sample[1]]);
                self.peak = self.peak.max(i32::from(sample).abs());
                let [head, ear] = &mut self.filters[side];
                let heard = ear.run(head.run(f64::from(sample) / 32768.0));
                self.gathered += heard * heard;
            }
            self.count += 1;
            if self.count == STEP {
                self.steps.push(self.gathered);
                self.gathered = 0.0;
                self.count = 0;
            }
        }
    }

    /// What was heard, all in all. A sound shorter than one block is taken
    /// as the block it would be part of, the rest of it as loud.
    pub fn read(&self) -> Loudness {
        let blocks: Vec<f64> = if self.steps.len() >= 4 {
            self.steps
                .windows(4)
                .map(|four| four.iter().sum::<f64>() / (4 * STEP) as f64)
                .collect()
        } else {
            let frames = self.steps.len() * STEP + self.count;
            let energy = self.steps.iter().sum::<f64>() + self.gathered;
            if frames == 0 {
                Vec::new()
            } else {
                vec![energy / frames as f64]
            }
        };
        let loud = mean_over(&blocks, ABSOLUTE_GATE);
        let lufs = loud
            .and_then(|mean| mean_over(&blocks, (level(mean) + RELATIVE_GATE).max(ABSOLUTE_GATE)))
            .map(level);
        Loudness {
            lufs,
            peak: f64::from(self.peak) / 32768.0,
        }
    }
}

fn level(energy: f64) -> f64 {
    -0.691 + 10.0 * energy.max(1e-20).log10()
}

/// The mean energy of the blocks louder than `gate`.
fn mean_over(blocks: &[f64], gate: f64) -> Option<f64> {
    let (sum, count) = blocks
        .iter()
        .filter(|energy| level(**energy) > gate)
        .fold((0.0, 0usize), |(sum, count), energy| {
            (sum + energy, count + 1)
        });
    (count > 0).then(|| sum / count as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `seconds` of a tone at `hertz`, `db` under full scale, on both sides.
    fn tone(meter: &mut Meter, hertz: f64, db: f64, seconds: f64) {
        let gain = 10f64.powf(db / 20.0) * 32767.0;
        for n in 0..(seconds * f64::from(MIX_RATE)) as usize {
            let turn = n as f64 * hertz / f64::from(MIX_RATE) * std::f64::consts::TAU;
            let sample = ((turn.sin() * gain).round() as i16).to_ne_bytes();
            meter.feed(&[sample[0], sample[1], sample[0], sample[1]]);
        }
    }

    /// EBU Tech 3341's first cases: a stereo 1 kHz sine at -23 dBFS reads
    /// -23 LUFS, and at -33 reads -33.
    #[test]
    fn a_tone_reads_as_the_broadcasters_say() {
        for db in [-23.0, -33.0] {
            let mut meter = Meter::default();
            tone(&mut meter, 1000.0, db, 5.0);
            let heard = meter.read();
            assert!((heard.lufs.expect("loud") - db).abs() < 0.1, "{heard:?}");
            assert!((heard.peak - 10f64.powf(db / 20.0)).abs() < 1e-3);
        }
    }

    /// Their third: quiet stretches before and after are gated out.
    #[test]
    fn pauses_do_not_make_a_sound_quieter() {
        let mut meter = Meter::default();
        tone(&mut meter, 1000.0, -36.0, 10.0);
        tone(&mut meter, 1000.0, -23.0, 60.0);
        tone(&mut meter, 1000.0, -36.0, 10.0);
        let heard = meter.read().lufs.expect("loud");
        assert!((heard + 23.0).abs() < 0.1, "{heard}");
    }

    #[test]
    fn silence_has_no_loudness_and_a_click_has() {
        let mut meter = Meter::default();
        assert_eq!(meter.read().lufs, None);
        meter.feed(&vec![0; 48_000 * 4]);
        assert_eq!(
            meter.read(),
            Loudness {
                lufs: None,
                peak: 0.0
            }
        );
        let mut short = Meter::default();
        tone(&mut short, 1000.0, -20.0, 0.1);
        assert!((short.read().lufs.expect("loud") + 20.0).abs() < 0.5);
    }
}
