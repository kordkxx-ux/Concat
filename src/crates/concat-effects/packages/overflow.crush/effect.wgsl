// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Bitrate Crush. Drawn for OverFlow.

struct Params { amount: f32, size: f32, bands: f32, drop: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let a = pct(params.amount);
    let cell = floor(mix(8.0, 44.0, pct(params.size)) * max(frame.size.y / 1080.0, 0.5));
    let b = floor(uv * frame.size / cell);
    let inside = fract(uv * frame.size / cell);
    let o = b * cell / frame.size;
    let s = cell / frame.size;
    // Each block keeps its mean and two slopes, as a starved encoder does.
    let tl = sample(o + s * vec2<f32>(0.2, 0.2)).rgb;
    let tr = sample(o + s * vec2<f32>(0.8, 0.2)).rgb;
    let bl = sample(o + s * vec2<f32>(0.2, 0.8)).rgb;
    let br = sample(o + s * vec2<f32>(0.8, 0.8)).rgb;
    var k = mix(mix(tl, tr, inside.x), mix(bl, br, inside.x), inside.y);
    let q = floor(frame.clip_time * 8.0);
    if (hash(b, q + 1.0) < 0.35 * pct(params.drop) * a) {
        k = sample(fract(o + vec2<f32>(hash(b, q + 2.0) - 0.5, hash(b, q + 3.0) - 0.5) * 0.3)).rgb;
    }
    let steps = mix(64.0, 6.0, pct(params.bands) * a);
    k = floor(k * steps + vec3<f32>(0.5)) / steps;
    let detail = (c.rgb - k) * 0.25 * (1.0 - a * 0.7);
    return vec4<f32>(mix(c.rgb, k + detail, min(a * 1.3, 1.0)), c.a);
}
