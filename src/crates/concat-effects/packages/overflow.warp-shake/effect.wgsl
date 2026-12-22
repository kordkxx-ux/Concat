// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Warp Shake. Drawn for OverFlow.

struct Params { amount: f32, speed: f32, size: f32, split: f32, settle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// Smooth noise over a plane, 0..1.
fn cloud(p: vec2<f32>, seed: f32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let a = hash(i, seed);
    let b = hash(i + vec2<f32>(1.0, 0.0), seed);
    let c = hash(i + vec2<f32>(0.0, 1.0), seed);
    let d = hash(i + vec2<f32>(1.0, 1.0), seed);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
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

fn at(uv: vec2<f32>, k: f32) -> vec2<f32> {
    let a = pct(params.amount) * settle(frame.clip_time, params.settle) * 0.16;
    let p = uv * mix(9.0, 1.6, pct(params.size)) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let q = floor(frame.clip_time * params.speed * 2.0) * 3.7;
    let d = vec2<f32>(cloud(p + vec2<f32>(q, 0.0), 3.0), cloud(p + vec2<f32>(0.0, q), 7.0)) - vec2<f32>(0.5);
    return fold(uv + d * a * (1.0 + k * pct(params.split) * 0.6));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let g = sample(at(uv, 0.0));
    return vec4<f32>(sample(at(uv, -1.0)).r, g.g, sample(at(uv, 1.0)).b, g.a);
}
