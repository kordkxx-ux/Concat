// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Thermal. Drawn for OverFlow.

struct Params { amount: f32, bands: f32, shift: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    var y = clamp(luma(c.rgb) * 1.1 + params.shift / 100.0, 0.0, 1.0);
    if (params.bands > 0.5) {
        let n = mix(24.0, 5.0, pct(params.bands));
        y = floor(y * n) / n;
    }
    let o = clamp(vec3<f32>(1.6 * y - 0.35 + 0.35 * sin(y * 9.0) * (1.0 - y), 2.2 * y * y - 0.35 * sin(y * 6.2831853), 0.75 * sin(y * 3.4) * (1.0 - y) * 1.9 + smoothstep(0.82, 1.0, y)), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(mix(c.rgb, o, pct(params.amount)), c.a);
}
