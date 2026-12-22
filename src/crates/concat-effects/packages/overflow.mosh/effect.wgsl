// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Datamosh. Drawn for OverFlow.

struct Params { amount: f32, size: f32, drift: f32, speed: f32, keep: f32, settle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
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

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let a = pct(params.amount) * settle(frame.clip_time, params.settle);
    let cell = mix(12.0, 90.0, pct(params.size)) * frame.size.y / 1080.0;
    var p = uv;
    let q = floor(frame.clip_time * params.speed);
    for (var k = 0; k < 4; k++) {
        let b = floor(p * frame.size / cell);
        let r = hash(b + vec2<f32>(q * 0.37, 0.0), 5.0);
        let flow = vec2<f32>(cloud(b * 0.13 + vec2<f32>(q * 0.4, 1.0), 2.0), cloud(b * 0.13 + vec2<f32>(4.0, q * 0.4), 6.0)) - vec2<f32>(0.5);
        if (r > pct(params.keep)) {
            p = fold(p - flow * 0.16 * a * pct(params.drift) * (1.0 + f32(k) * 0.4));
        }
    }
    let c = sample(p);
    let b = floor(uv * frame.size / cell);
    let bleed = sample(fold((b + vec2<f32>(0.5)) * cell / frame.size));
    let on = step(1.0 - 0.18 * a, hash(b + vec2<f32>(q, 3.0), 8.0));
    return vec4<f32>(mix(c.rgb, bleed.rgb, on * 0.85), c.a);
}
