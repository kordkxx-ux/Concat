// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Hologram. Drawn for OverFlow.

struct Params { amount: f32, hue: f32, lines: f32, slip: f32, glow: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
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
    let line = floor(uv.y * 160.0);
    let gust = step(0.93, hash(vec2<f32>(floor(uv.y * 18.0), floor(t * 14.0)), 1.0));
    let p = uv + vec2<f32>((wobble(t * 9.0 + line * 0.02, 1.0) * 0.004 + gust * 0.05) * pct(params.slip) * a, 0.0);
    let c = sample(p);
    let ghost = sample(p + vec2<f32>(0.018 * a, 0.0));
    let ink = hue(params.hue / 360.0) * 0.85 + vec3<f32>(0.15);
    let y = luma(c.rgb) * 1.15 + luma(ghost.rgb) * 0.3 * pct(params.glow);
    var h = ink * pow(y, 1.1) * 1.35 + ink * 0.06;
    h *= 1.0 - pct(params.lines) * 0.6 * (0.5 + 0.5 * sin(uv.y * frame.size.y * 1.1 - t * 40.0));
    h *= 0.86 + 0.14 * step(0.12, hash(vec2<f32>(floor(t * 24.0), 3.0), 2.0));
    return vec4<f32>(mix(c.rgb, h, a), c.a);
}
