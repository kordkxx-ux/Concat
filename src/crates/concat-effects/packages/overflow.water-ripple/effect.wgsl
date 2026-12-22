// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Water Ripple. Drawn for OverFlow.

struct Params { amount: f32, size: f32, speed: f32, settle: f32, across: f32, down: f32, shine: f32, split: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let t = max(frame.clip_time, 0.0);
    let shape = vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let d = (uv - vec2<f32>(params.across, params.down) / 100.0) * shape;
    let r = length(d);
    let long = mix(0.04, 0.3, pct(params.size));
    let pace = mix(0.25, 2.2, pct(params.speed));
    var a = pct(params.amount);
    // One stone: the rings go no further than they have had time to, and
    // die away. None and the water never stops.
    var front = 1.0;
    if (params.settle > 0.5) {
        let left = clamp(1.0 - t * 30.0 / params.settle, 0.0, 1.0);
        a *= left * left;
        front = smoothstep(0.0, long, t * pace * 1.4 + long * 0.5 - r);
    }
    let crest = sin(6.2831853 * (r - t * pace) / long) * front / (1.0 + r * 1.5);
    let way = d / max(r, 0.001) / shape * smoothstep(0.0, long * 0.4, r);
    let push = way * crest * a * 0.05;
    let lag = pct(params.split) * 0.35;
    let c = sample(fold(uv - push));
    let rgb = vec3<f32>(sample(fold(uv - push * (1.0 + lag))).r, c.g, sample(fold(uv - push * (1.0 - lag))).b);
    let light = max(crest, 0.0) * max(crest, 0.0) * a * pct(params.shine) * 0.55;
    return vec4<f32>(rgb + vec3<f32>(light) * c.a, c.a);
}
