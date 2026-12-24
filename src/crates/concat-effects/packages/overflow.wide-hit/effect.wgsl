// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Wide Hit. Drawn for OverFlow.

struct Params { strength: f32, blur: f32 }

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

// The beat falls here.
const LAND: f32 = 0.5;

fn lens(p: f32) -> f32 {
    if (p < LAND) {
        let x = p / LAND;
        return x * x * x;
    }
    let y = 1.0 - (p - LAND) / (1.0 - LAND);
    return y * y * y;
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    let before = p < LAND;
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(12, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        var t = p + (f32(k) / 11.0 - 0.5) * 0.1 * pct(params.blur);
        t = select(clamp(t, LAND, 1.0), clamp(t, 0.0, LAND - 0.001), before);
        let at = fold(wide(uv, lens(t) * 2.1 * pct(params.strength), vec2<f32>(0.5)));
        if (before) {
            sum += from_at(at);
        } else {
            sum += to_at(at);
        }
    }
    return sum / f32(taps);
}
