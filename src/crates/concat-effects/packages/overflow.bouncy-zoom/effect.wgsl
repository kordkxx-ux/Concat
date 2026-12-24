// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Bouncy Zoom. Drawn for OverFlow.
//
// The shot's length is a knob, since a shader is not told it, and so is how
// much of it has played before this clip: a shot in two pieces, the way
// there and the way back, moves as one.

struct Params { way: f32, zoom: f32, turn: f32, bend: f32, blur: f32, light: f32, strobe: f32, x: f32, y: f32, length: f32, start: f32 }

const TAPS: i32 = 12;

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// From -1 at the shot's start to 1 at its end, and a little past either: a
// cut comes in the middle of the move, and what is smeared there with it.
fn along(t: f32) -> f32 {
    return clamp(2.0 * (t * 1000.0 + params.start) / max(params.length, 1.0) - 1.0, -1.25, 1.25);
}

// How far from the still middle: 1 at the cuts. Measured between a square
// and a cube.
fn away(v: f32) -> f32 {
    return pow(abs(v), 1.5 + 2.5 * params.bend / 100.0);
}

// The picture's size and turn at a moment.
fn pose(t: f32) -> vec2<f32> {
    let v = along(t);
    let far = away(v);
    let way = i32(params.way + 0.5);
    var near = 1.0 - far;
    if (way == 1) {
        near = far;
    } else if (way == 2) {
        near = 0.5 + 0.5 * sign(v) * far;
    } else if (way == 3) {
        near = 0.5 - 0.5 * sign(v) * far;
    }
    return vec2<f32>(max(1.0 + params.zoom / 100.0 * near, 0.4), radians(params.turn) * far);
}

fn seen(uv: vec2<f32>, t: f32) -> vec2<f32> {
    let p = pose(t);
    let ratio = vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let middle = vec2<f32>(params.x, params.y) / 100.0;
    let d = (uv - middle) * ratio / p.x;
    let c = cos(p.y);
    let s = sin(p.y);
    return fold(middle + vec2<f32>(d.x * c + d.y * s, d.y * c - d.x * s) / ratio);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    // Longer than it was told, the shot stays as it ended.
    let t = clamp(frame.clip_time, -params.start / 1000.0, (params.length - params.start) / 1000.0);
    let open = params.blur / 100.0 / 18.0;
    let a = seen(uv, t - open * 0.5);
    let b = seen(uv, t + open * 0.5);
    var c = vec4<f32>(0.0);
    // Hardly moving, there is nothing to smear.
    if (distance(a * frame.size, b * frame.size) < 0.75) {
        c = sample(seen(uv, t));
    } else {
        for (var k = 0; k < TAPS; k++) {
            let off = (f32(k) + 0.5) / f32(TAPS) - 0.5;
            c += sample(seen(uv, t + off * open));
        }
        c = c / f32(TAPS);
    }
    let v = along(t);
    // Grey every other fifteenth of a second, in the still part.
    let tick = floor((t * 1000.0 + params.start) * 0.015 + 0.001);
    let grey = params.strobe / 100.0 * step(abs(v), 0.7) * (tick - 2.0 * floor(tick * 0.5));
    let rgb = mix(c.rgb, vec3<f32>(luma(c.rgb)), grey);
    let lift = exp2(1.6 * params.light / 100.0 * pow(abs(v), 4.0));
    return vec4<f32>(rgb * lift, c.a);
}
