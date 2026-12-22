// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Silhouette. Drawn for OverFlow.

struct Params { amount: f32, hue: f32, tint: f32, light: f32, second: f32, blend: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let one = mix(vec3<f32>(1.0), hue(params.hue / 360.0), pct(params.tint)) * pct(params.light);
    let two = hue(params.second / 360.0);
    let ink = mix(one, two, pct(params.blend) * uv.y);
    return vec4<f32>(mix(c.rgb, ink, pct(params.amount)), c.a);
}
