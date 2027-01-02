// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Torn Paper. Drawn for OverFlow.

struct Params { way: f32, rough: f32, edge: f32, shadow: f32, angle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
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

fn turned(p: vec2<f32>, w: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(w) + p.y * sin(w), p.y * cos(w) - p.x * sin(w));
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let way = i32(params.way + 0.5);
    let axis = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), way < 2) * select(1.0, -1.0, way == 0 || way == 2);

    let q = (uv - vec2<f32>(0.5)) / unit;
    let w = radians(params.angle);
    let dir = turned(axis, w);
    let along = dot(q, vec2<f32>(-dir.y, dir.x));
    let far = 0.5 * (abs(dir.x) / unit.x + abs(dir.y)) + 0.24;
    let ease = p * p * (3.0 - 2.0 * p);
    // It tears in steps of the hand, twelve to a cut.
    let held = mix(ease, floor(ease * 12.0 + 0.5) / 12.0, 0.5);
    let run = dot(q, dir) - mix(-far, far, held);
    let rough = pct(params.rough);
    let tear = ((cloud(vec2<f32>(along * 5.0, 1.0), 2.0) - 0.5) * 0.14 + (cloud(vec2<f32>(along * 21.0, 2.0), 3.0) - 0.5) * 0.05 + (cloud(vec2<f32>(along * 90.0, 3.0), 4.0) - 0.5) * 0.016) * rough;
    let second = ((cloud(vec2<f32>(along * 8.0, 5.0), 6.0) - 0.5) * 0.05 + (cloud(vec2<f32>(along * 55.0, 6.0), 7.0) - 0.5) * 0.022) * (0.3 + rough);
    let d = run - tear;
    let thick = 0.008 + 0.085 * pct(params.edge);
    let top = d - thick - second;
    let old = from_at(uv);
    let fresh = to_at(uv);
    let soft = 1.2 / frame.size.y;
    let shade = 1.0 - pct(params.shadow) * 0.65 * smoothstep(-0.085, 0.0, d);
    let fibre = 0.86 + 0.14 * cloud(q * 170.0, 8.0);
    let paper = vec3<f32>(0.86, 0.85, 0.81) * fibre * mix(0.72, 1.0, smoothstep(0.0, thick, d));
    let on_paper = smoothstep(-soft, soft, d);
    let on_from = smoothstep(-soft, soft, top);
    let dent = 1.0 - 0.3 * smoothstep(0.014, 0.0, top) * on_from;
    var rgb = mix(fresh.rgb * shade, paper, on_paper);
    rgb = mix(rgb, old.rgb * dent, on_from);
    return vec4<f32>(rgb, mix(mix(fresh.a, 1.0, on_paper), old.a, on_from));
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
