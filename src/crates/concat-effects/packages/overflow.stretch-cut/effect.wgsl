// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Stretch Cut. Drawn for OverFlow.

struct Params { streak: f32, way: f32, ragged: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn bell(p: f32) -> f32 {
    return sin(3.14159265 * clamp(p, 0.0, 1.0));
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let way = i32(params.way + 0.5);
    let flat = way < 2;
    let along = select(uv.y, uv.x, flat);
    let cross_at = select(uv.x, uv.y, flat);
    let a = select(1.0 - along, along, way == 0 || way == 2);
    let lane = floor(cross_at * 90.0);
    let late = (hash(vec2<f32>(lane, 1.0), 3.0) - 0.5) * 0.35 * pct(params.ragged) * bell(progress);
    let p = clamp(progress + late, 0.0, 1.0);
    let ease = p * p * (3.0 - 2.0 * p);
    let wide = 0.55 * pct(params.streak) * bell(p);
    let front = 1.0 + wide - ease * (1.0 + 2.0 * wide);
    var c: vec4<f32>;
    let old_edge = front - wide;
    if (a < old_edge) {
        let q = select(1.0 - a, a, way == 0 || way == 2);
        c = from_at(select(vec2<f32>(cross_at, q), vec2<f32>(q, cross_at), flat));
    } else if (a < front) {
        let k = (a - old_edge) / max(front - old_edge, 1e-4);
        let e0 = clamp(old_edge, 0.0, 1.0);
        let e1 = clamp(front, 0.0, 1.0);
        let q0 = select(1.0 - e0, e0, way == 0 || way == 2);
        let q1 = select(1.0 - e1, e1, way == 0 || way == 2);
        let one = from_at(select(vec2<f32>(cross_at, q0), vec2<f32>(q0, cross_at), flat));
        let two = to_at(select(vec2<f32>(cross_at, q1), vec2<f32>(q1, cross_at), flat));
        c = mix(one, two, smoothstep(0.2, 0.8, k));
    } else {
        let q = select(1.0 - a, a, way == 0 || way == 2);
        c = to_at(select(vec2<f32>(cross_at, q), vec2<f32>(q, cross_at), flat));
    }
    return c;
}
