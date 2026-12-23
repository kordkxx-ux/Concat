// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// RGB Punch. Drawn for OverFlow.

struct Params { zoom: f32, split: f32, blur: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn punch(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let q = clamp(p, 0.0, 1.0);
    if (q < 0.5) {
        let k = pow(q * 2.0, 3.0) * 2.2 * pct(params.zoom);
        return from_at(fold((uv - vec2<f32>(0.5)) / (1.0 + k) + vec2<f32>(0.5)));
    }
    let k = pow(2.0 - q * 2.0, 3.0) * 0.55 * pct(params.zoom);
    return to_at(fold((uv - vec2<f32>(0.5)) / (1.0 - k) + vec2<f32>(0.5)));
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    var sum = vec4<f32>(0.0);
    let on = step(0.001, progress) * step(progress, 0.999);
    let s = 0.09 * pct(params.split) * on;
    // Without blur every tap is the same one.
    let taps = select(9, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let p = progress + (f32(k) / 8.0 - 0.5) * 0.12 * pct(params.blur) * on;
        let g = punch(uv, p);
        sum += vec4<f32>(punch(uv, p + s).r, g.g, punch(uv, p - s).b, g.a);
    }
    return sum / f32(taps);
}
