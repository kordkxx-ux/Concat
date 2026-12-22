// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// VHS Damage. Drawn for OverFlow.

struct Params { amount: f32, smear: f32, tracking: f32, noise: f32, fade: f32 }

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
    let line = floor(uv.y * 240.0);
    let band = smoothstep(0.1, 0.0, abs(fract(uv.y - t * 0.13) - 0.5)) * pct(params.tracking);
    let foot = smoothstep(0.955, 1.0, uv.y);
    let dx = (wobble(line * 0.4 + t * 30.0, 2.0) * 0.0025 + band * (hash(vec2<f32>(line, floor(t * 30.0)), 1.0) - 0.5) * 0.09 + foot * 0.12 * wobble(t * 20.0 + line, 3.0)) * a;
    let p = clamp(uv + vec2<f32>(dx, 0.0), vec2<f32>(0.001), vec2<f32>(0.999));
    let c = sample(p);
    let y = luma(c.rgb);
    var tint = vec3<f32>(0.0);
    for (var k = 0; k < 7; k++) {
        let s = sample(clamp(p - vec2<f32>(f32(k) * 0.0075 * pct(params.smear) * a, 0.0), vec2<f32>(0.001), vec2<f32>(0.999))).rgb;
        tint += s - vec3<f32>(luma(s));
    }
    var o = vec3<f32>(y) + tint / 7.0 * 1.15;
    let n = hash(vec2<f32>(floor(uv.x * 320.0), line), floor(t * 30.0) + 4.0);
    o += vec3<f32>((n - 0.5) * 0.28 * pct(params.noise) * a) + vec3<f32>(step(0.985, n) * (band + foot) * 0.8);
    o = mix(o, o * vec3<f32>(0.86, 0.9, 0.95) + vec3<f32>(0.075, 0.06, 0.085), pct(params.fade) * a);
    return vec4<f32>(mix(c.rgb, o, min(a * 1.5, 1.0)), c.a);
}
