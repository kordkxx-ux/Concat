// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Slice Shift. Drawn for OverFlow.

struct Params { amount: f32, count: f32, angle: f32, settle: f32, split: f32, seed: f32 }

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

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let a = pct(params.amount) * settle(frame.clip_time, params.settle);
    let turn = radians(params.angle);
    let along = vec2<f32>(cos(turn), sin(turn));
    let across = vec2<f32>(-along.y, along.x);
    let d = (uv - vec2<f32>(0.5)) * frame.size / frame.size.y;
    let strip = floor(dot(d, across) * clamp(params.count, 2.0, 40.0));
    let r = hash(vec2<f32>(strip, params.seed), 3.0) * 2.0 - 1.0;
    let shove = sign(r) * (0.25 + 0.75 * abs(r)) * 0.7 * a;
    let step_uv = along * frame.size.y / frame.size;
    let split = 0.04 * a * pct(params.split);
    let g = sample(fold(uv - step_uv * shove));
    return vec4<f32>(sample(fold(uv - step_uv * (shove + split))).r, g.g, sample(fold(uv - step_uv * (shove - split))).b, g.a);
}
