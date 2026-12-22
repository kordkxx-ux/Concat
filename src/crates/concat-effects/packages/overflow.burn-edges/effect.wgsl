// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Torn Paper. Drawn for OverFlow.

struct Params { amount: f32, size: f32, rough: f32, speed: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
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

// Counts `rate` ticks a second from the clip's start.
fn tick(rate: f32) -> f32 {
    return floor(max(frame.clip_time, 0.0) * max(rate, 0.01) + 0.001);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let ratio = vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let q = tick(params.speed) * 5.3;
    let edge = min(min(uv.x, 1.0 - uv.x) * ratio.x, min(uv.y, 1.0 - uv.y));
    let n = cloud(uv * ratio * 14.0 + vec2<f32>(q), 1.0) * 0.6 + cloud(uv * ratio * 55.0 + vec2<f32>(q), 2.0) * 0.4;
    let at = edge - mix(0.01, 0.13, pct(params.size)) - (n - 0.5) * 0.09 * pct(params.rough);
    let paper = vec3<f32>(0.95, 0.94, 0.91) * (0.86 + 0.14 * cloud(uv * ratio * 120.0, 5.0));
    let on = 1.0 - smoothstep(-0.0015, 0.0015, at);
    let dark = (1.0 - smoothstep(0.0, 0.03, at)) * 0.45;
    return vec4<f32>(mix(c.rgb, mix(c.rgb * (1.0 - dark), paper, on), pct(params.amount)), c.a);
}
