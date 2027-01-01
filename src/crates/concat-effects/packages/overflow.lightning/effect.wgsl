// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Lightning. Drawn for OverFlow.

struct Params { amount: f32, bolts: f32, rate: f32, hue: f32, jag: f32, flash: f32, settle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Smooth noise over a plane, 0..1.
fn cloud(p: vec2<f32>, seed: f32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let a = hash(i, seed);
    let b = hash(i + vec2<f32>(1.0, 0.0), seed);
    let c = hash(i + vec2<f32>(0.0, 1.0), seed);
    let d = hash(i + vec2<f32>(1.0, 1.0), seed);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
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

// How far a bolt strays at height `y`.
fn stray(y: f32, seed: f32) -> f32 {
    return (cloud(vec2<f32>(y * 3.0, seed), 1.0) - 0.5) * 0.9 + (cloud(vec2<f32>(y * 9.0, seed), 2.0) - 0.5) * 0.36 + (cloud(vec2<f32>(y * 27.0, seed), 3.0) - 0.5) * 0.15 + (cloud(vec2<f32>(y * 80.0, seed), 4.0) - 0.5) * 0.05;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let wide = frame.size.x / frame.size.y;
    let x = uv.x * wide;
    let t = frame.clip_time * params.rate;
    let beat = floor(t);
    let age = fract(t);
    // It strikes, dims, strikes again and dies.
    let live = (exp(-age * 5.0) + 0.7 * step(0.3, age) * exp(-(age - 0.3) * 9.0)) * settle(frame.clip_time, params.settle);
    let tone = hue(params.hue / 360.0);
    var light = vec3<f32>(0.0);
    for (var k = 0; k < 4; k++) {
        if (f32(k) >= params.bolts) {
            break;
        }
        let seed = beat * 5.0 + f32(k) * 1.37;
        let root = wide * (0.12 + 0.76 * fract(hash(vec2<f32>(beat, f32(k)), 6.0) + f32(k) * 0.37));
        let bend = pct(params.jag);
        let d = abs(x - root - stray(uv.y, seed) * bend * 0.7);
        // A branch leaves the bolt part of the way down.
        let fork = 0.15 + 0.5 * hash(vec2<f32>(beat, f32(k)), 7.0);
        let lean = (hash(vec2<f32>(beat, f32(k)), 8.0) - 0.5) * 1.6;
        let below = max(uv.y - fork, 0.0);
        let e = abs(x - root - stray(fork, seed) * bend * 0.7 - lean * below - (stray(uv.y, seed + 2.5) - stray(fork, seed + 2.5)) * bend * 0.6) + 10.0 * step(uv.y, fork) + below * 0.006;
        let thick = 0.0032 * (1.15 - 0.6 * uv.y);
        let core = thick / (d + thick * 0.4) * smoothstep(0.05, 0.0, d) + 0.5 * thick / (e + thick * 0.5) * smoothstep(0.04, 0.0, e);
        light += mix(tone, vec3<f32>(1.0), 0.8) * min(core, 2.0) * 0.9 + tone * (exp(-d * 11.0) * 0.4 + exp(-e * 16.0) * 0.16);
    }
    let a = pct(params.amount) * live;
    let flash = pct(params.flash) * a;
    return vec4<f32>(c.rgb * (1.0 + 0.5 * flash) + light * a + tone * 0.13 * flash, c.a);
}
