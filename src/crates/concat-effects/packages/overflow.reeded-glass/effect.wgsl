// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Fluted Glass. Drawn for OverFlow.

struct Params { amount: f32, ribs: f32, bend: f32, angle: f32, split: f32, shine: f32, drift: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// The picture through the ribs, bent `bend` strong.
fn through(q: vec2<f32>, f: f32, way: vec2<f32>, bend: f32) -> vec4<f32> {
    let s = q + way * f * (0.35 + 2.6 * f * f) * bend;
    return sample(fold(s * vec2<f32>(frame.size.y / frame.size.x, 1.0) + vec2<f32>(0.5)));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let q = (uv - vec2<f32>(0.5)) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let w = radians(params.angle);
    let way = vec2<f32>(cos(w), sin(w));
    let x = dot(q, way) * params.ribs + frame.clip_time * params.drift * 0.03;
    let f = fract(x) - 0.5;
    let bend = 0.3 * pct(params.bend);
    let s = 0.22 * pct(params.split);
    let g = through(q, f, way, bend);
    var rgb = vec3<f32>(through(q, f, way, bend * (1.0 + s)).r, g.g, through(q, f, way, bend * (1.0 - s)).b);
    // Light catches one side of a rib and leaves the other.
    let shine = pct(params.shine);
    rgb = rgb * (1.0 + shine * (f * 0.55 - 0.45 * pow(abs(f) * 2.0, 8.0))) + vec3<f32>(0.22) * shine * smoothstep(0.1, 0.0, abs(f - 0.3));
    return vec4<f32>(mix(c.rgb, rgb, pct(params.amount)), mix(c.a, g.a, pct(params.amount)));
}
