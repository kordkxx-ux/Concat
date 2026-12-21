// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Negative Cut. Drawn for OverFlow.

struct Params { amount: f32, flickers: f32, zoom: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// Where the picture under `uv` comes from when it has moved by `offset`
// (in frame heights), turned by `angle` and grown by `zoom`.
fn through(uv: vec2<f32>, offset: vec2<f32>, angle: f32, zoom: f32) -> vec2<f32> {
    let d = (uv - vec2<f32>(0.5)) * frame.size - offset * frame.size.y;
    let t = vec2<f32>(cos(angle), sin(angle));
    let back = vec2<f32>(t.x * d.x + t.y * d.y, t.x * d.y - t.y * d.x) / max(zoom, 0.01);
    return fold(back / frame.size + vec2<f32>(0.5));
}

fn bell(p: f32) -> f32 {
    return sin(3.14159265 * clamp(p, 0.0, 1.0));
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    if (p <= 0.0) {
        return from_at(uv);
    }
    if (p >= 1.0) {
        return to_at(uv);
    }
    let n = floor(p * params.flickers);
    let at = through(uv, vec2<f32>(0.0), 0.0, 1.0 + 0.5 * bell(p) * pct(params.zoom) * hash(vec2<f32>(n, 4.0), 2.0));
    let c = select(from_at(at), to_at(at), hash(vec2<f32>(n, 1.0), 9.0) < smoothstep(0.1, 0.9, p));
    let turned = step(0.5, fract(n * 0.5)) * pct(params.amount);
    let light = to_display(clamp(c.rgb, vec3<f32>(0.0), vec3<f32>(1.0)));
    return vec4<f32>(mix(c.rgb, from_display(vec3<f32>(1.0) - light) * c.a, turned), c.a);
}
