// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Negative Flash. Drawn for OverFlow.

struct Params { amount: f32, look: f32, rate: f32, length: f32, level: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let n = floor(frame.clip_time * clamp(params.rate, 1.0, 30.0));
    let live = select(step(frame.clip_time * 30.0, params.length), 1.0, params.length < 0.5);
    let on = live * step(0.5, fract(n * 0.5 + 0.5));
    var kind = i32(params.look + 0.5);
    if (kind == 3) {
        kind = i32(n * 0.5) % 3;
    }
    let y = luma(c.rgb);
    let ink = smoothstep(-0.03, 0.03, y - pct(params.level));
    // The negative of light past white is black, not less than black.
    var o = max(vec3<f32>(1.0) - c.rgb, vec3<f32>(0.0));
    if (kind == 1) {
        o = vec3<f32>(ink);
    }
    if (kind == 2) {
        o = mix(vec3<f32>(0.03, 0.0, 0.01), vec3<f32>(1.0, 0.06, 0.1), ink);
    }
    return vec4<f32>(mix(c.rgb, o * c.a, on * pct(params.amount)), c.a);
}
