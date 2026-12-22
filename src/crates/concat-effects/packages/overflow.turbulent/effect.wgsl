// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Turbulent Displace. Drawn for OverFlow.

struct Params { amount: f32, size: f32, detail: f32, speed: f32 }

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

fn field(p: vec2<f32>, s: f32) -> f32 {
    return cloud(p, s) + cloud(p * 2.1 + vec2<f32>(7.0), s + 1.0) * 0.55 * pct(params.detail) + cloud(p * 4.3 + vec2<f32>(3.0), s + 2.0) * 0.3 * pct(params.detail) - 0.5 - 0.42 * pct(params.detail);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let p = uv * mix(12.0, 1.6, pct(params.size)) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let t = frame.clip_time * pct(params.speed) * 4.0;
    let d = vec2<f32>(field(p + vec2<f32>(t, 0.0), 1.0), field(p + vec2<f32>(0.0, t), 9.0));
    return sample(fold(uv + d * 0.22 * pct(params.amount)));
}
