// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Shake In. Drawn for OverFlow.

struct Params { amount: f32, length: f32, angle: f32, bounce: f32, blur: f32, zoom: f32, tilt: f32, vary: f32 }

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

fn pose(t: f32) -> vec4<f32> {
    let x = max(t, 0.0) * 30.0 / max(params.length, 1.0);
    let fade = exp(-4.6 * x) * step(x, 1.6);
    let swing = mix(1.0, cos(x * 9.5), pct(params.bounce));
    let a = pct(params.amount) * fade * swing;
    let way = radians(params.angle);
    return vec4<f32>(vec2<f32>(cos(way), sin(way)) * 0.55 * a, a * 0.5 * pct(params.tilt), 1.0 + abs(a) * 0.7 * pct(params.zoom));
}

const TAPS: i32 = 14;

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let open = pct(params.blur) / 26.0;
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(TAPS, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let p = pose(frame.clip_time + (f32(k) / f32(TAPS - 1)) * open);
        sum += sample(through(uv, p.xy, p.z, p.w));
    }
    return sum / f32(taps);
}
