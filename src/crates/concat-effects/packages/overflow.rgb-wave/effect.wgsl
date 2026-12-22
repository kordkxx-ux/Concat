// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// RGB Wave. Drawn for OverFlow.

struct Params { amount: f32, speed: f32, size: f32, angle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn at(uv: vec2<f32>, k: f32) -> vec2<f32> {
    let w = radians(params.angle);
    let along = dot(uv, vec2<f32>(-sin(w), cos(w)));
    let d = sin(along * mix(60.0, 7.0, pct(params.size)) + frame.clip_time * params.speed * 3.0 + k * 1.9) * 0.05 * pct(params.amount);
    return fold(uv + vec2<f32>(cos(w), sin(w)) * d * (0.55 + 0.45 * k));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let g = sample(at(uv, 0.0));
    return vec4<f32>(sample(at(uv, 1.0)).r, g.g, sample(at(uv, -1.0)).b, g.a);
}
