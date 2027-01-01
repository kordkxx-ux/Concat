// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Fog. Drawn for OverFlow.

struct Params { amount: f32, height: f32, size: f32, speed: f32, tone: f32, wisps: f32 }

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

// Four sizes of it laid over one another.
fn billow(p: vec2<f32>, seed: f32) -> f32 {
    return cloud(p, seed) * 0.5 + cloud(p * 2.03 + vec2<f32>(7.1, 3.7), seed) * 0.27 + cloud(p * 4.1 + vec2<f32>(1.9, 8.3), seed) * 0.15 + cloud(p * 8.3, seed) * 0.08;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let q = vec2<f32>((uv.x - 0.5) * frame.size.x / frame.size.y, uv.y) * mix(5.0, 1.3, pct(params.size));
    let t = frame.time * mix(0.05, 0.9, pct(params.speed));
    let bend = vec2<f32>(billow(q + vec2<f32>(t * 0.4, 0.0), 3.0), billow(q + vec2<f32>(4.0, t * 0.3), 5.0));
    let n = billow(q * vec2<f32>(0.8, 1.3) + bend * 1.6 + vec2<f32>(-t, t * 0.15), 9.0);
    let wisps = mix(0.5, smoothstep(0.28, 0.72, n), pct(params.wisps));
    let low = smoothstep(1.0 - 1.25 * pct(params.height), 1.05, uv.y + (n - 0.5) * 0.3);
    let tone = i32(params.tone + 0.5);
    var ink = vec3<f32>(0.88, 0.9, 0.93);
    if (tone == 1) {
        ink = vec3<f32>(0.07, 0.07, 0.08);
    } else if (tone == 2) {
        ink = vec3<f32>(0.35, 0.6, 1.0);
    } else if (tone == 3) {
        ink = vec3<f32>(0.95, 0.15, 0.12);
    } else if (tone == 4) {
        ink = vec3<f32>(0.62, 0.3, 1.0);
    }
    let m = wisps * mix(0.15, 1.0, low) * pct(params.amount);
    return vec4<f32>(mix(c.rgb, ink * (0.8 + 0.3 * n), m), c.a);
}
