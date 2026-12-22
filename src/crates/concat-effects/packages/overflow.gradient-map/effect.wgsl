// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Gradient Map. Drawn for OverFlow.

struct Params { amount: f32, dark: f32, light: f32, contrast: f32, white: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let k = mix(1.0, 2.6, pct(params.contrast));
    let y = clamp((luma(c.rgb) - 0.5) * k + 0.5, 0.0, 1.0);
    let one = hue(params.dark / 360.0) * 0.32;
    let two = mix(hue(params.light / 360.0), vec3<f32>(1.0), pct(params.white) * y);
    let o = mix(one * smoothstep(0.0, 0.45, y), two, smoothstep(0.25, 0.95, y));
    return vec4<f32>(mix(c.rgb, o, pct(params.amount)), c.a);
}
