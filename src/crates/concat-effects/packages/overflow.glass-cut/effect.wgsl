// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Ribbed Glass. Drawn for OverFlow.

struct Params { ribs: f32, bend: f32, split: f32, lag: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn rib(uv: vec2<f32>, f: f32, bend: f32, next: bool) -> vec4<f32> {
    let at = fold(vec2<f32>(uv.x + f * (0.5 + 3.0 * f * f) * bend, uv.y));
    return select(from_at(at), to_at(at), next);
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let x = uv.x * params.ribs;
    let f = fract(x) - 0.5;
    let lag = pct(params.lag) * 0.7;
    // Each rib turns in its own time, from left to right.
    let t = clamp((p - (floor(x) + 0.5) / params.ribs * lag) / (1.0 - lag), 0.0, 1.0);
    let strong = sin(t * 3.14159265);
    let bend = 0.75 * pct(params.bend) * strong;
    let s = 0.3 * pct(params.split);
    // Within a rib the next shot comes in from its side.
    let next = f + 0.5 < smoothstep(0.3, 0.7, t) * 1.001 && t > 0.3;
    let g = rib(uv, f, bend, next);
    let rgb = vec3<f32>(rib(uv, f, bend * (1.0 + s), next).r, g.g, rib(uv, f, bend * (1.0 - s), next).b);
    let shine = 1.0 + strong * (f * 0.5 - 0.6 * pow(abs(f) * 2.0, 8.0));
    return vec4<f32>(rgb * shine + vec3<f32>(0.1) * strong * smoothstep(0.08, 0.0, abs(f - 0.3)), g.a);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    var drawn = from_at(uv);
    if (progress >= 1.0) {
        drawn = to_at(uv);
    } else if (progress > 0.0) {
        drawn = crossing(uv, progress);
    }
    return drawn;
}
