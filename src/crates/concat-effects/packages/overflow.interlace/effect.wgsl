// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Interlace Rip. Drawn for OverFlow.

struct Params { amount: f32, lines: f32, speed: f32, settle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// One at the start of the clip, gone after `frames` thirtieths of a
// second; held at one the whole way when there are none.
fn settle(t: f32, frames: f32) -> f32 {
    if (frames < 0.5) {
        return 1.0;
    }
    let x = clamp(1.0 - max(t, 0.0) * 30.0 / frames, 0.0, 1.0);
    return x * x;
}

// Smooth noise in -1..1.
fn wobble(t: f32, seed: f32) -> f32 {
    let i = floor(t);
    let f = t - i;
    let a = hash(vec2<f32>(i, seed), 5.0) * 2.0 - 1.0;
    let b = hash(vec2<f32>(i + 1.0, seed), 5.0) * 2.0 - 1.0;
    return mix(a, b, f * f * (3.0 - 2.0 * f));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let a = pct(params.amount) * settle(frame.clip_time, params.settle);
    let line = floor(uv.y * frame.size.y / max(params.lines * frame.size.y / 1080.0, 1.0));
    let odd = line - 2.0 * floor(line * 0.5);
    let d = (0.4 + 0.6 * abs(wobble(frame.clip_time * params.speed, 3.0))) * 0.14 * a;
    return sample(fold(uv + vec2<f32>((odd * 2.0 - 1.0) * d, 0.0)));
}
