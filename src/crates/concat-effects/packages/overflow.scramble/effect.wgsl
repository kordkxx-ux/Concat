// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Tile Scramble. Drawn for OverFlow.

struct Params { amount: f32, tiles: f32, speed: f32, settle: f32, gap: f32 }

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
    let n = vec2<f32>(params.tiles, max(floor(params.tiles * frame.size.y / frame.size.x + 0.5), 1.0));
    let b = floor(uv * n);
    let f = fract(uv * n);
    let i = tick(params.speed);
    if (hash(b, i + 1.0) > a) {
        return c;
    }
    let to = floor(vec2<f32>(hash(b, i + 2.0), hash(b, i + 3.0)) * n * 0.999);
    let g = pct(params.gap) * 0.1;
    let on = step(g, f.x) * step(g, f.y) * step(f.x, 1.0 - g) * step(f.y, 1.0 - g);
    return vec4<f32>(sample((to + f) / n).rgb * on, c.a);
}
