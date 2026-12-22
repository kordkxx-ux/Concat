// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Split Tone. Drawn for OverFlow.

struct Params { amount: f32, dark: f32, light: f32, balance: f32, keep: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let y = luma(c.rgb);
    let m = smoothstep(0.1, 0.9, y + params.balance / 250.0);
    let ink = mix(hue(params.dark / 360.0), hue(params.light / 360.0), m);
    var o = c.rgb + (ink - vec3<f32>(luma(ink))) * 0.42 * pct(params.amount) * (0.35 + y);
    o += vec3<f32>(y - luma(o)) * pct(params.keep);
    return vec4<f32>(max(o, vec3<f32>(0.0)), c.a);
}
