// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Mosh Cut. Drawn for OverFlow.

struct Params { size: f32, drag: f32 }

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
    let p = clamp(progress, 0.0, 1.0);
    let cell = mix(16.0, 110.0, pct(params.size)) * frame.size.y / 1080.0;
    let b = floor(uv * frame.size / cell);
    let r = hash(b, 1.0) * 0.6 + hash(floor(b / 4.0), 2.0) * 0.4;
    let d = (vec2<f32>(hash(floor(b / 3.0), 3.0), hash(floor(b / 3.0), 4.0)) - vec2<f32>(0.5)) * 0.4 * pct(params.drag) * bell(p);
    if (r < p * 1.15 - 0.08) {
        return to_at(fold(uv + d * (1.0 - p)));
    }
    return from_at(fold(uv - d));
}
