// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Stutter. Drawn for OverFlow.

struct Params { amount: f32, speed: f32, close: f32, mirror: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// Where the picture under `uv` comes from when it has moved by `offset`
// (in frame heights), turned by `angle` and grown by `zoom`.
fn through(uv: vec2<f32>, offset: vec2<f32>, angle: f32, zoom: f32) -> vec2<f32> {
    let d = (uv - vec2<f32>(0.5)) * frame.size - offset * frame.size.y;
    let t = vec2<f32>(cos(angle), sin(angle));
    let back = vec2<f32>(t.x * d.x + t.y * d.y, t.x * d.y - t.y * d.x) / max(zoom, 0.01);
    return fold(back / frame.size + vec2<f32>(0.5));
}

// Counts `rate` ticks a second from the clip's start.
fn tick(rate: f32) -> f32 {
    return floor(max(frame.clip_time, 0.0) * max(rate, 0.01) + 0.001);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let i = tick(params.speed);
    let step3 = i - 3.0 * floor(i / 3.0);
    let r = hash(vec2<f32>(i, 4.0), 2.0);
    var q = uv;
    if (hash(vec2<f32>(i, 9.0), 2.0) < pct(params.mirror) * 0.6) {
        q.x = 1.0 - q.x;
    }
    let zoom = 1.0 + step3 * 0.5 * pct(params.amount) * (0.4 + pct(params.close));
    return sample(through(q, vec2<f32>(r - 0.5, 0.0) * 0.2 * pct(params.amount) * step3, 0.0, zoom));
}
