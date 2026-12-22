// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Dither. Drawn for OverFlow.

struct Params { amount: f32, size: f32, levels: f32, colour: f32, hue: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let cell = max(params.size * frame.size.y / 1080.0, 1.0);
    let b = floor(uv * frame.size / cell);
    let s = sample((b + vec2<f32>(0.5)) * cell / frame.size).rgb;
    let x = u32(b.x) & 3u;
    let y = u32(b.y) & 3u;
    let m = x ^ y;
    let v = f32(((m & 1u) << 3u) | ((y & 1u) << 2u) | ((m & 2u) << 0u) | ((y & 2u) >> 1u)) / 16.0 - 0.47;
    let n = max(params.levels - 1.0, 1.0);
    let full = floor(s * n + vec3<f32>(0.5 + v)) / n;
    let one = floor(luma(s) * n + 0.5 + v) / n;
    let ink = mix(hue(params.hue / 360.0) * 0.12, mix(hue(params.hue / 360.0), vec3<f32>(1.0), 0.35), one);
    return vec4<f32>(mix(c.rgb, clamp(mix(ink, full, pct(params.colour)), vec3<f32>(0.0), vec3<f32>(1.0)), pct(params.amount)), c.a);
}
