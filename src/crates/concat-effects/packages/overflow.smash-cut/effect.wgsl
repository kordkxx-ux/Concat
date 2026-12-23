// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Smash Slide. Drawn for OverFlow.

struct Params { blur: f32, over: f32, way: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn place(p: f32) -> f32 {
    let x = clamp(p, 0.0, 1.0);
    let k = 1.0 + 2.2 * pct(params.over);
    let y = x - 1.0;
    return 1.0 + (k + 1.0) * y * y * y + k * y * y;
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let way = i32(params.way + 0.5);
    let axis = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), way < 2) * select(1.0, -1.0, way == 1 || way == 3);
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(12, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let p = progress + (f32(k) / 11.0 - 0.5) * 0.12 * pct(params.blur) * step(0.001, progress) * step(progress, 0.999);
        let at = uv + axis * (place(p) - 1.0);
        let along = dot(at, abs(axis)) * 1.0;
        let gone = select((along > 1.0), (along < 0.0), (dot(axis, vec2<f32>(1.0)) > 0.0));
        if (gone) {
            sum += from_at(fold(at + axis));
        } else {
            sum += to_at(fold(at));
        }
    }
    return sum / f32(taps);
}
