// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Edit Sharp. Drawn for OverFlow.

struct Params { amount: f32, detail: f32, clarity: f32, vibrance: f32, contrast: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn ring(uv: vec2<f32>, r: vec2<f32>) -> vec3<f32> {
    var s = vec3<f32>(0.0);
    for (var k = 0; k < 8; k++) {
        let t = f32(k) * 0.78539816;
        s += sample(uv + vec2<f32>(cos(t), sin(t)) * r).rgb;
    }
    return s / 8.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = max(frame.size.y / 1080.0, 0.5) / frame.size;
    let a = pct(params.amount);
    let near = ring(uv, unit * 1.3);
    let wide = ring(uv, unit * 16.0) * 0.5 + ring(uv, unit * 30.0) * 0.5;
    let y = luma(c.rgb);
    let fine = clamp(y - luma(near), -0.12, 0.12) * 2.4 * pct(params.detail);
    let mid = 1.0 - abs(2.0 * clamp(y, 0.0, 1.0) - 1.0);
    let broad = clamp(y - luma(wide), -0.25, 0.25) * 0.8 * pct(params.clarity) * (0.35 + 0.65 * mid);
    var o = c.rgb + vec3<f32>(fine + broad) * a;
    let k = 0.35 * pct(params.contrast) * a;
    o = mix(o, o * o * (3.0 - 2.0 * o), vec3<f32>(k) * step(vec3<f32>(0.0), o) * step(o, vec3<f32>(1.0)));
    let g = luma(o);
    let sat = max(o.r, max(o.g, o.b)) - min(o.r, min(o.g, o.b));
    o = vec3<f32>(g) + (o - vec3<f32>(g)) * (1.0 + 1.1 * pct(params.vibrance) * a * (1.0 - clamp(sat, 0.0, 1.0)));
    return vec4<f32>(max(o, vec3<f32>(0.0)), c.a);
}
