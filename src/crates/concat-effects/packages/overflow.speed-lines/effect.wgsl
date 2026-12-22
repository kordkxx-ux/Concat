// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Speed Lines. Drawn for OverFlow.

struct Params { amount: f32, count: f32, reach: f32, across: f32, down: f32, ink: f32, speed: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// Counts `rate` ticks a second from the clip's start.
fn tick(rate: f32) -> f32 {
    return floor(max(frame.clip_time, 0.0) * max(rate, 0.01) + 0.001);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let d = (uv - vec2<f32>(params.across, params.down) / 100.0) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let n = floor(mix(40.0, 170.0, pct(params.count)));
    let turn = (atan2(d.y, d.x) / 6.2831853 + 0.5) * n;
    let i = floor(turn);
    let q = tick(params.speed);
    let r = hash(vec2<f32>(i, q), 1.0);
    let start = mix(0.05, 0.55, pct(params.reach)) + r * 0.22;
    let f = abs(fract(turn) - 0.5) * 2.0;
    let far = clamp((length(d) - start) / 0.5, 0.0, 1.0);
    let on = step(0.3, hash(vec2<f32>(i, q), 2.0)) * smoothstep(sqrt(far) * 1.05, sqrt(far) * 1.05 - 0.2, f) * step(0.001, far);
    return vec4<f32>(mix(c.rgb, vec3<f32>(1.0 - params.ink), on * pct(params.amount)), max(c.a, on * pct(params.amount)));
}
