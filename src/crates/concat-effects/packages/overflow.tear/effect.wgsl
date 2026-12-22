// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Screen Tear. Drawn for OverFlow.

struct Params { amount: f32, tears: f32, speed: f32, split: f32, settle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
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

fn slip(y: f32) -> f32 {
    let i = tick(params.speed);
    var d = 0.0;
    for (var k = 0; k < 8; k++) {
        if (f32(k) >= params.tears) {
            break;
        }
        let at = hash(vec2<f32>(f32(k), i), 1.0);
        d += step(at, y) * (hash(vec2<f32>(f32(k), i), 2.0) - 0.5);
    }
    return d;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let a = pct(params.amount) * settle(frame.clip_time, params.settle);
    let d = slip(uv.y) * 0.55 * a;
    let s = pct(params.split) * 0.03 * a;
    let g = sample(fract(uv + vec2<f32>(d, 0.0)));
    return vec4<f32>(sample(fract(uv + vec2<f32>(d + s, 0.0))).r, g.g, sample(fract(uv + vec2<f32>(d - s, 0.0))).b, g.a);
}
