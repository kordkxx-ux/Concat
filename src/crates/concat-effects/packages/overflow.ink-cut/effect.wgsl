// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Ink Bleed. Drawn for OverFlow.

struct Params { size: f32, edge: f32 }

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

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    let q = uv * vec2<f32>(frame.size.x / frame.size.y, 1.0) * mix(9.0, 2.0, pct(params.size));
    let n = cloud(q, 1.0) * 0.55 + cloud(q * 2.3, 2.0) * 0.28 + cloud(q * 6.0, 3.0) * 0.17;
    let at = p * 1.25 - 0.12 - n;
    let c = mix(from_at(uv), to_at(uv), smoothstep(-0.02, 0.02, at));
    let rim = (1.0 - smoothstep(0.0, 0.07, abs(at))) * pct(params.edge) * step(0.001, p) * step(p, 0.999);
    return vec4<f32>(c.rgb * (1.0 - rim * 0.85), c.a);
}
