// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Bad TV. Drawn for OverFlow.

struct Params { amount: f32, roll: f32, bend: f32, snow: f32, lines: f32, split: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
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
    let a = pct(params.amount);
    let t = frame.clip_time;
    var p = uv;
    p.y = fract(p.y + t * pct(params.roll) * 1.4 * a);
    let line = floor(p.y * 270.0);
    let gust = smoothstep(0.25, 0.9, abs(wobble(t * 5.0 + p.y * 3.0, 2.0)));
    p.x += (wobble(line * 0.06 + t * 22.0, 4.0) * 0.02 + (hash(vec2<f32>(line, floor(t * 30.0)), 1.0) - 0.5) * 0.12 * gust) * a * pct(params.bend) * 1.6;
    let s = 0.012 * a * pct(params.split) * (1.0 + 2.0 * gust);
    let g = sample(fract(p));
    var c = vec3<f32>(sample(fract(p + vec2<f32>(s, 0.0))).r, g.g, sample(fract(p - vec2<f32>(s, 0.0))).b);
    let n = hash(floor(uv * frame.size * 540.0 / frame.size.y), floor(t * 30.0) + 2.0);
    c = mix(c, vec3<f32>(n), a * pct(params.snow) * (0.12 + 0.7 * gust));
    c *= 1.0 - a * pct(params.lines) * 0.5 * (0.5 + 0.5 * cos(uv.y * 270.0 * 6.2831853));
    let bar = smoothstep(0.03, 0.0, abs(fract(uv.y + t * pct(params.roll) * 1.4 * a) - 0.002));
    return vec4<f32>(c * (1.0 - bar * a * step(0.01, params.roll)), g.a);
}
