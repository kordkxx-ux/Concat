// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Colour Strobe. Drawn for OverFlow.

struct Params { amount: f32, speed: f32, hue: f32, spread: f32, hard: f32, settle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

// One at the start of the clip, gone after `frames` thirtieths of a
// second; held at one the whole way when there are none.
fn settle(t: f32, frames: f32) -> f32 {
    if (frames < 0.5) {
        return 1.0;
    }
    let x = clamp(1.0 - max(t, 0.0) * 30.0 / frames, 0.0, 1.0);
    return x * x;
}

// Counts `rate` ticks a second from the clip's start.
fn tick(rate: f32) -> f32 {
    return floor(max(frame.clip_time, 0.0) * max(rate, 0.01) + 0.001);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let i = tick(params.speed);
    let a = pct(params.amount) * settle(frame.clip_time, params.settle);
    let ink = hue(params.hue / 360.0 + i * 0.37 * pct(params.spread));
    let y = luma(c.rgb);
    let v = mix(y, smoothstep(0.32, 0.55, y), pct(params.hard));
    let o = mix(ink * 0.12, mix(ink, vec3<f32>(1.0), 0.55), v);
    return vec4<f32>(mix(c.rgb, o, a), c.a);
}
