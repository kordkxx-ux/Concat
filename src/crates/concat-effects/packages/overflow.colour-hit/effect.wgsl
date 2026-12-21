// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// RGB Hit. Drawn for OverFlow.

struct Params { amount: f32, angle: f32, round: f32, settle: f32, ghost: f32 }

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
    let a = pct(params.amount) * settle(frame.clip_time, params.settle);
    let turn = radians(params.angle);
    let side = vec2<f32>(cos(turn), sin(turn)) * frame.size.y / frame.size;
    let out = (uv - vec2<f32>(0.5)) * 2.0;
    let dir = mix(side, out, pct(params.round)) * 0.09 * a;
    let g = sample(uv);
    var c = vec3<f32>(sample(fold(uv - dir)).r, g.g, sample(fold(uv + dir)).b);
    let w = pct(params.ghost) * min(a * 2.0, 1.0) * 0.5;
    let far = vec3<f32>(sample(fold(uv - dir * 2.0)).r, g.g, sample(fold(uv + dir * 2.0)).b);
    c = mix(c, max(c, far), w * 2.0);
    return vec4<f32>(c, g.a);
}
