// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Impact Cut. Drawn for OverFlow.

struct Params { shake: f32, flash: f32, split: f32 }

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

// Smooth noise in -1..1.
fn wobble(t: f32, seed: f32) -> f32 {
    let i = floor(t);
    let f = t - i;
    let a = hash(vec2<f32>(i, seed), 5.0) * 2.0 - 1.0;
    let b = hash(vec2<f32>(i + 1.0, seed), 5.0) * 2.0 - 1.0;
    return mix(a, b, f * f * (3.0 - 2.0 * f));
}

fn bell(p: f32) -> f32 {
    return sin(3.14159265 * clamp(p, 0.0, 1.0));
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    let k = pow(bell(p), 0.7);
    let q = p * 14.0;
    let off = vec2<f32>(wobble(q, 1.0), wobble(q + 9.0, 2.0)) * 0.2 * k * pct(params.shake);
    let at = through(uv, off, wobble(q + 5.0, 3.0) * 0.16 * k * pct(params.shake), 1.0 + 0.3 * k);
    let s = vec2<f32>(0.03 * k * pct(params.split), 0.0);
    var c = vec4<f32>(0.0);
    if (p < 0.5) {
        let g = from_at(at);
        c = vec4<f32>(from_at(fold(at + s)).r, g.g, from_at(fold(at - s)).b, g.a);
    } else {
        let g = to_at(at);
        c = vec4<f32>(to_at(fold(at + s)).r, g.g, to_at(fold(at - s)).b, g.a);
    }
    let white = smoothstep(0.3, 0.5, p) * (1.0 - smoothstep(0.5, 0.85, p)) * pct(params.flash);
    return vec4<f32>(mix(c.rgb, vec3<f32>(1.0), white), c.a);
}
