// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Pro Shake. Drawn for OverFlow.

struct Params { amount: f32, speed: f32, across: f32, down: f32, push: f32, tilt: f32, wave: f32, wild: f32, phase: f32, settle: f32, seed: f32, blur: f32, split: f32 }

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

fn part(q: f32, s: f32) -> f32 {
    return pct(params.wave) * sin(6.2831853 * q * 0.5 + radians(params.phase) + s * 1.7) + pct(params.wild) * wobble(q, s + params.seed * 13.0) * 1.7;
}

fn pose(t: f32) -> vec4<f32> {
    let a = pct(params.amount) * settle(frame.clip_time, params.settle);
    let q = t * params.speed;
    return vec4<f32>(part(q, 1.0) * 0.12 * pct(params.across) * a, part(q * 1.03 + 31.0, 2.0) * 0.12 * pct(params.down) * a, part(q * 0.93 + 67.0, 3.0) * 0.2 * pct(params.tilt) * a, 1.0 + (0.1 + 0.22 * part(q * 0.97 + 11.0, 4.0)) * pct(params.push) * a);
}
const TAPS: i32 = 9;

fn seen(uv: vec2<f32>, t: f32) -> vec2<f32> {
    let p = pose(t);
    return through(uv, p.xy, p.z, max(p.w, 0.2));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let open = pct(params.blur) / 24.0;
    let lag = pct(params.split) * 0.025;
    var sum = vec4<f32>(0.0);
    for (var k = 0; k < TAPS; k++) {
        let t = frame.clip_time + (f32(k) / f32(TAPS - 1) - 0.5) * open;
        let g = sample(seen(uv, t));
        if (lag > 0.0005) {
            sum += vec4<f32>(sample(seen(uv, t - lag)).r, g.g, sample(seen(uv, t + lag)).b, g.a);
        } else {
            sum += g;
        }
    }
    return sum / f32(TAPS);
}
