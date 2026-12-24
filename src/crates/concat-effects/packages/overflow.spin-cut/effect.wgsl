// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Spin Cut. Drawn for OverFlow.

struct Params { turn: f32, zoom: f32, blur: f32, way: f32 }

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

fn bell(p: f32) -> f32 {
    return sin(3.14159265 * clamp(p, 0.0, 1.0));
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let way = select(-1.0, 1.0, params.way > 0.5);
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(14, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let p = clamp(progress + (f32(k) / 13.0 - 0.5) * 0.16 * pct(params.blur) * bell(progress), 0.0, 1.0);
        let out = pow(clamp(p * 2.0, 0.0, 1.0), 3.0);
        let home = pow(1.0 - clamp(p * 2.0 - 1.0, 0.0, 1.0), 3.0);
        let first = p < 0.5;
        let angle = way * 3.14159265 * pct(params.turn) * select(home, -out, first);
        let zoom = 1.0 + 0.8 * pct(params.zoom) * select(home, out, first);
        let at = through(uv, vec2<f32>(0.0), angle, zoom);
        sum += select(to_at(at), from_at(at), first);
    }
    return sum / f32(taps);
}
