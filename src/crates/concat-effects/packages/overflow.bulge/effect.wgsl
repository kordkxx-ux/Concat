// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Bulge. Drawn for OverFlow.

struct Params { amount: f32, radius: f32, settle: f32, across: f32, down: f32 }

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
    let at = vec2<f32>(params.across, params.down) / 100.0;
    let d = (uv - at) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let r = mix(0.1, 1.0, pct(params.radius));
    let f = clamp(length(d) / r, 0.0, 1.0);
    let k = params.amount / 100.0 * settle(frame.clip_time, params.settle);
    let s = 1.0 - k * 0.75 * (1.0 - f * f) * (1.0 - f * f);
    return sample(fold(at + d * s * vec2<f32>(frame.size.y / frame.size.x, 1.0)));
}
