// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Face Zoom. Drawn for OverFlow.

struct Params { from_x: f32, from_y: f32, to_x: f32, to_y: f32, grow: f32, sharp: f32, blur: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// A wide lens held close: the middle small, the edges drawn out.
fn wide(uv: vec2<f32>, much: f32, middle: vec2<f32>) -> vec2<f32> {
    let ratio = vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let d = (uv - middle) * ratio;
    let r2 = dot(d, d);
    return middle + d / ratio * (1.0 + much * (0.42 - 0.55 * r2));
}

const LAND: f32 = 0.6;

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    let a = vec2<f32>(params.from_x, params.from_y) / 100.0;
    let b = vec2<f32>(params.to_x, params.to_y) / 100.0;
    let before = p < LAND;
    let power = mix(2.0, 5.5, pct(params.sharp));
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(14, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        var t = p + (f32(k) / 13.0 - 0.5) * 0.09 * pct(params.blur);
        t = select(clamp(t, LAND, 1.0), clamp(t, 0.0, LAND - 0.001), before);
        if (before) {
            let e = pow(t / LAND, power);
            // Even in the eye: the scale grows by shares, not by sums.
            let scale = exp2(log2(max(params.grow, 1.0) * 0.92) * e);
            sum += from_at(fold((uv - mix(a, b, e)) / scale + a));
        } else {
            let y = 1.0 - (t - LAND) / (1.0 - LAND);
            let scale = 1.0 - 0.08 * y * y * y;
            sum += to_at(fold((uv - b) / scale + b));
        }
    }
    return sum / f32(taps);
}
