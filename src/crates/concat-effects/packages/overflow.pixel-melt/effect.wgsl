// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Pixel Melt. Drawn for OverFlow.

struct Params { amount: f32, length: f32, width: f32, ragged: f32, way: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let x = clamp(frame.clip_time * 30.0 / max(params.length, 1.0), 0.0, 1.0);
    let go = select(x, 1.0 - x, params.way > 0.5);
    let columns = mix(420.0, 24.0, pct(params.width));
    let col = floor(uv.x * columns);
    let rough = hash(vec2<f32>(col, 1.0), 3.0) * 0.55 + hash(vec2<f32>(floor(col / 5.0), 2.0), 3.0) * 0.45;
    let late = rough * 0.5 * pct(params.ragged);
    let p = clamp((go - late) / max(1.0 - late, 0.01), 0.0, 1.0);
    let drop = p * p * 1.3 * pct(params.amount) * (0.5 + rough);
    let y = uv.y - drop;
    let top = hash(vec2<f32>(col, 5.0), 7.0) * 0.04;
    return sample(vec2<f32>(uv.x, max(y, top)));
}
