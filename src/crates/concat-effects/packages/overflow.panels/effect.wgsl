// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Manga Panels. Drawn for OverFlow.

struct Params { amount: f32, count: f32, slant: f32, gutter: f32, length: f32, ink: f32, zoom: f32 }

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
    let n = params.count;
    let lean = pct(params.slant) * 0.35;
    let q = uv.y + (uv.x - 0.5) * lean * frame.size.x / frame.size.y;
    let i = clamp(floor(q * n), 0.0, n - 1.0);
    let f = q * n - i;
    var x = 1.0;
    if (params.length > 0.5) {
        x = clamp(max(frame.clip_time, 0.0) * 30.0 / params.length - i * 0.18, 0.0, 1.0);
    }
    let left = pow(1.0 - x, 3.0);
    let odd = i - 2.0 * floor(i * 0.5);
    let slide = (odd * 2.0 - 1.0) * left * 1.1;
    let g = pct(params.gutter) * 0.07;
    let ink = vec3<f32>(1.0 - params.ink);
    let at = uv.x + slide;
    let on = step(g, f) * step(f, 1.0 - g) * step(0.0, at) * step(at, 1.0);
    let zoom = 1.0 + pct(params.zoom) * (0.6 + 0.5 * i);
    let look = (vec2<f32>(at, uv.y) - vec2<f32>(0.5, (i + 0.5) / n)) / zoom + vec2<f32>(0.5 + (odd - 0.5) * 0.12, 0.42);
    let o = mix(ink, sample(fold(look)).rgb, on);
    return vec4<f32>(mix(c.rgb, o, pct(params.amount)), c.a);
}
