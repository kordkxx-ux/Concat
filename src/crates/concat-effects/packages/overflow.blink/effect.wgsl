// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Black Blink. Drawn for OverFlow.

struct Params { amount: f32, length: f32, times: f32, gap: f32, look: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let at = floor(frame.clip_time * 30.0 + 0.01);
    let beat = params.length + params.gap;
    let n = floor(at / beat);
    let on = step(n + 0.5, params.times) * step(at - n * beat + 0.5, params.length);
    return vec4<f32>(mix(c.rgb, vec3<f32>(step(0.5, params.look)), on * pct(params.amount)), c.a);
}
