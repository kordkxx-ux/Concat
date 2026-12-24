// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Swing. Drawn for OverFlow.

struct Params { amount: f32, length: f32, swings: f32, zoom: f32, blur: f32, way: f32 }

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

fn effect(uv: vec2<f32>) -> vec4<f32> {
    var sum = vec4<f32>(0.0);
    let way = select(-1.0, 1.0, params.way > 0.5);
    // Without blur every tap is the same one.
    let taps = select(9, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let t = max(frame.clip_time + (f32(k) / 8.0 - 0.5) * pct(params.blur) / 24.0, 0.0);
        let x = clamp(t * 30.0 / max(params.length, 1.0), 0.0, 1.0);
        let fade = (1.0 - x) * (1.0 - x) * pct(params.amount);
        let turn = way * 0.6 * fade * cos(x * params.swings * 6.2831853);
        sum += sample(through(uv, vec2<f32>(0.0), turn, 1.0 + 0.9 * fade * pct(params.zoom)));
    }
    return sum / f32(taps);
}
