// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Cut Hit. Drawn for OverFlow.

struct Params { amount: f32, length: f32, punch: f32, shake: f32, flash: f32, split: f32, blur: f32 }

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

// Smooth noise in -1..1.
fn wobble(t: f32, seed: f32) -> f32 {
    let i = floor(t);
    let f = t - i;
    let a = hash(vec2<f32>(i, seed), 5.0) * 2.0 - 1.0;
    let b = hash(vec2<f32>(i + 1.0, seed), 5.0) * 2.0 - 1.0;
    return mix(a, b, f * f * (3.0 - 2.0 * f));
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

const TAPS: i32 = 10;

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let d = pct(params.amount) * settle(frame.clip_time, max(params.length, 1.0));
    let q = frame.clip_time * 30.0;
    let off = vec2<f32>(wobble(q, 1.0), wobble(q + 50.0, 2.0)) * 0.1 * d * pct(params.shake);
    let turn = wobble(q + 90.0, 3.0) * 0.1 * d * pct(params.shake);
    let zoom = 1.0 + 0.45 * d * pct(params.punch);
    let reach = 0.25 * d * pct(params.blur);
    let split = 0.035 * d * pct(params.split);
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(TAPS, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let z = zoom * (1.0 + reach * f32(k) / f32(TAPS));
        let at = through(uv, off, turn, z);
        let g = sample(at);
        sum += vec4<f32>(sample(through(uv, off, turn, z * (1.0 + split))).r, g.g, sample(through(uv, off, turn, z * (1.0 - split * 0.7))).b, g.a);
    }
    let c = sum / f32(taps);
    let burst = pct(params.flash) * d * d;
    return vec4<f32>(c.rgb * (1.0 + 1.2 * burst) + vec3<f32>(0.75 * burst) * c.a, c.a);
}
