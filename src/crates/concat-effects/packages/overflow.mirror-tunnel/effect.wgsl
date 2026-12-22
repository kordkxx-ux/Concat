// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Mirror Kaleido. Drawn for OverFlow.

struct Params { amount: f32, sides: f32, spin: f32, zoom: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let d = (uv - vec2<f32>(0.5)) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let part = 6.2831853 / max(params.sides, 1.0);
    var w = atan2(d.y, d.x) + frame.clip_time * params.spin * 0.03;
    w = abs(w - part * floor(w / part + 0.5));
    let q = vec2<f32>(cos(w), sin(w)) * length(d) / (1.0 + pct(params.zoom) * 1.5);
    return mix(c, sample(fold(q * vec2<f32>(frame.size.y / frame.size.x, 1.0) + vec2<f32>(0.5))), pct(params.amount));
}
