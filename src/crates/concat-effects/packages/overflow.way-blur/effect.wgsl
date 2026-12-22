// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Directional Blur. Drawn for OverFlow.

struct Params { amount: f32, angle: f32, settle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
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

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let w = radians(params.angle);
    let way = vec2<f32>(cos(w) * frame.size.y / frame.size.x, sin(w)) * 0.4 * pct(params.amount) * settle(frame.clip_time, params.settle);
    let jump = hash(floor(uv * frame.size), 1.0) - 0.5;
    var sum = vec4<f32>(0.0);
    for (var k = 0; k < 24; k++) {
        sum += sample(fold(uv + way * ((f32(k) + jump + 0.5) / 24.0 - 0.5)));
    }
    return sum / 24.0;
}
