// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Signal Loss. Drawn for OverFlow.

struct Params { amount: f32, speed: f32, bars: f32, noise: f32, settle: f32 }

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

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let a = pct(params.amount) * settle(frame.clip_time, params.settle);
    let i = tick(params.speed);
    let row = floor(uv.y * mix(3.0, 14.0, hash(vec2<f32>(i, 1.0), 1.0)));
    let r = hash(vec2<f32>(row, i), 2.0);
    if (r > a * 0.8) {
        return vec4<f32>(sample(fract(uv + vec2<f32>((hash(vec2<f32>(row, i), 3.0) - 0.5) * 0.12 * a, 0.0))).rgb, c.a);
    }
    let kind = hash(vec2<f32>(row, i), 4.0);
    let n = hash(floor(uv * frame.size / max(frame.size.y / 360.0, 1.0)), i + 5.0);
    let k = floor(uv.x * 7.0);
    let bar = vec3<f32>(step(k, 0.5) + step(0.5, k) * step(k, 1.5) + step(3.5, k) * step(k, 5.5), step(k, 3.5), step(k, 0.5) + step(1.5, k) * step(k, 2.5) + step(3.5, k) * step(k, 4.5) + step(5.5, k));
    var o = vec3<f32>(0.02);
    if (kind < pct(params.bars) * 0.6) {
        o = bar * 0.85;
    } else if (kind > 1.0 - pct(params.noise) * 0.6) {
        o = vec3<f32>(n);
    }
    return vec4<f32>(o, c.a);
}
