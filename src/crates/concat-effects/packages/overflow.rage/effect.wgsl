// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Rage Shake. Drawn for OverFlow.

struct Params { amount: f32, speed: f32, tilt: f32, zoom: f32, settle: f32, blur: f32, split: f32 }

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

fn pose(t: f32) -> vec4<f32> {
    let a = pct(params.amount) * settle(frame.clip_time, params.settle);
    let i = floor(t * params.speed);
    let r = vec4<f32>(hash(vec2<f32>(i, 1.0), 3.0), hash(vec2<f32>(i, 2.0), 3.0), hash(vec2<f32>(i, 3.0), 3.0), hash(vec2<f32>(i, 4.0), 3.0)) * 2.0 - vec4<f32>(1.0);
    return vec4<f32>(r.x * 0.17 * a, r.y * 0.17 * a, r.z * 0.32 * a * pct(params.tilt), 1.0 + (0.25 + 0.3 * r.w) * a * pct(params.zoom));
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
    // Without blur every tap is the same one.
    let taps = select(TAPS, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let t = frame.clip_time + (f32(k) / f32(TAPS - 1) - 0.5) * open;
        let g = sample(seen(uv, t));
        if (lag > 0.0005) {
            sum += vec4<f32>(sample(seen(uv, t - lag)).r, g.g, sample(seen(uv, t + lag)).b, g.a);
        } else {
            sum += g;
        }
    }
    return sum / f32(taps);
}
