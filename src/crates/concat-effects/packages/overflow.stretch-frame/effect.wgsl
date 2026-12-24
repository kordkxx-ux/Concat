// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Stretch Frame. Drawn for OverFlow.

struct Params { amount: f32, settle: f32, across: f32, down: f32, blur: f32 }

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

fn effect(uv: vec2<f32>) -> vec4<f32> {
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(6, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let t = frame.clip_time + f32(k) / 5.0 * pct(params.blur) / 26.0;
        let a = pct(params.amount) * settle(t, params.settle);
        let size = 1.0 - 0.62 * a;
        let p = (uv - vec2<f32>(0.5) - vec2<f32>(params.across, params.down) / 100.0 * 0.5 * a) / size + vec2<f32>(0.5);
        let half_px = 1.5 / frame.size;
        sum += sample(clamp(p, half_px, vec2<f32>(1.0) - half_px));
    }
    return sum / f32(taps);
}
