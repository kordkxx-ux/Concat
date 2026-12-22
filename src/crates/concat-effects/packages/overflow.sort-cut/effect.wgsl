// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Sort Melt. Drawn for OverFlow.

struct Params { lanes: f32, trail: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    let lane = floor(uv.x * mix(24.0, 260.0, pct(params.lanes)));
    let r = hash(vec2<f32>(lane, 1.0), 2.0) * 0.55 + hash(vec2<f32>(floor(lane / 7.0), 3.0), 2.0) * 0.45;
    let fall = clamp(p * 1.7 - r * 0.7, 0.0, 1.0);
    let y = fall * fall * 1.25;
    if (uv.y < y) {
        return to_at(uv);
    }
    let stretch = 1.0 + pct(params.trail) * fall * 5.0;
    return from_at(fold(vec2<f32>(uv.x, y * 0.35 + (uv.y - y) / stretch)));
}
