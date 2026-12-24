// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Motion Tile. Drawn for OverFlow.

struct Params { zoom: f32, across: f32, down: f32, turn: f32, blur: f32, mirror: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn tile(p: vec2<f32>) -> vec4<f32> {
    return sample(select(fold(p), fract(p), params.mirror > 0.5));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let turn = radians(params.turn);
    let t = vec2<f32>(cos(turn), sin(turn));
    let d = (uv - vec2<f32>(0.5)) * frame.size * (1.0 + 3.0 * pct(params.zoom));
    let p = vec2<f32>(t.x * d.x + t.y * d.y, t.x * d.y - t.y * d.x) / frame.size + vec2<f32>(0.5);
    let run = vec2<f32>(params.across, params.down) / 100.0;
    let at = p - run * frame.clip_time;
    let open = run * pct(params.blur) / 24.0;
    if (dot(open, open) < 1e-8) {
        return tile(at);
    }
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(10, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        sum += tile(at + open * (f32(k) / 9.0 - 0.5));
    }
    return sum / f32(taps);
}
