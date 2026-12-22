// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Colour Match. Drawn for OverFlow.

struct Params { amount: f32, r_from: f32, g_from: f32, b_from: f32, spread_from: f32, r_to: f32, g_to: f32, b_to: f32, spread_to: f32, sat: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let a = vec3<f32>(params.r_from, params.g_from, params.b_from) / 100.0;
    let b = vec3<f32>(params.r_to, params.g_to, params.b_to) / 100.0;
    let k = clamp(params.spread_to / max(params.spread_from, 2.0), 0.55, 1.9);
    var o = (c.rgb - a) * k + b;
    let g = luma(o);
    o = vec3<f32>(g) + (o - vec3<f32>(g)) * clamp(params.sat / 100.0, 0.3, 2.2);
    // Black and white stay where they are, near enough.
    let y = clamp(luma(c.rgb), 0.0, 1.0);
    let hold = smoothstep(0.0, 0.12, y) * (1.0 - smoothstep(0.92, 1.0, y) * 0.6);
    o = mix(c.rgb * (0.5 + 0.5 * b / max(a, vec3<f32>(0.05))), o, hold);
    return vec4<f32>(mix(c.rgb, max(o, vec3<f32>(0.0)), pct(params.amount)), c.a);
}
