// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Comic Print. Drawn for OverFlow.

struct Params { amount: f32, size: f32, slip: f32, ink: f32, paper: f32 }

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

fn turned(p: vec2<f32>, w: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(w) + p.y * sin(w), p.y * cos(w) - p.x * sin(w));
}

// How much of one plate's ink lies at `q`: 0 cyan, 1 magenta, 2 yellow, 3 black.
fn plate(q: vec2<f32>, which: i32, size: f32) -> f32 {
    let w = vec4<f32>(0.262, 1.309, 0.0, 0.785)[which];
    let off = vec2<f32>(cos(f32(which) * 2.1 + 0.6), sin(f32(which) * 2.1 + 0.6)) * 0.007 * pct(params.slip) * select(1.0, 0.0, which == 3);
    let p = turned(q + off, w) / size;
    let b = floor(p) + vec2<f32>(0.5);
    let at = turned(b * size, -w);
    let s = clamp(sample(at * vec2<f32>(frame.size.y / frame.size.x, 1.0) + vec2<f32>(0.5)).rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let dark = 1.0 - max(s.r, max(s.g, s.b));
    let black = smoothstep(0.25, 1.0, dark);
    let most = vec3<f32>(1.0) - s - vec3<f32>(dark * 0.55);
    let wet = select(clamp(vec4<f32>(most, 0.0)[which] * 1.25, 0.0, 1.0), black, which == 3);
    let r = sqrt(wet * mix(0.45, 0.95, pct(params.ink))) * 0.74;
    let soft = 0.9 / (size * frame.size.y);
    return smoothstep(r + soft, r - soft, length(p - b)) * step(0.004, wet);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let q = (uv - vec2<f32>(0.5)) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let size = mix(0.005, 0.03, pct(params.size));
    let fibre = (cloud(q * 240.0, 4.0) - 0.5) * 0.1 * pct(params.paper);
    var rgb = mix(vec3<f32>(1.0), vec3<f32>(0.97, 0.93, 0.83), pct(params.paper)) + vec3<f32>(fibre);
    rgb = rgb * mix(vec3<f32>(1.0), vec3<f32>(0.0, 0.63, 0.88), plate(q, 0, size));
    rgb = rgb * mix(vec3<f32>(1.0), vec3<f32>(0.91, 0.07, 0.5), plate(q, 1, size));
    rgb = rgb * mix(vec3<f32>(1.0), vec3<f32>(1.0, 0.9, 0.05), plate(q, 2, size));
    rgb = rgb * mix(vec3<f32>(1.0), vec3<f32>(0.1, 0.1, 0.12), plate(q, 3, size));
    return vec4<f32>(mix(c.rgb, rgb, pct(params.amount)), c.a);
}
