// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Shake Cut. Drawn for OverFlow.

struct Params { amount: f32, speed: f32, zoom: f32, flash: f32 }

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
    var sum = vec4<f32>(0.0);
    let rate = mix(5.0, 22.0, pct(params.speed));
    for (var k = 0; k < 9; k++) {
        let p = clamp(progress + (f32(k) / 8.0 - 0.5) * 0.09 * bell(progress), 0.0, 1.0);
        let b = bell(p) * bell(p) * pct(params.amount);
        let off = vec2<f32>(wobble(p * rate, 1.0), wobble(p * rate + 30.0, 2.0)) * 0.28 * b;
        let at = through(uv, off, wobble(p * rate + 60.0, 3.0) * 0.32 * b, 1.0 + 0.9 * b * pct(params.zoom));
        sum += select(from_at(at), to_at(at), p >= 0.5);
    }
    let c = sum / 9.0;
    let lit = pow(bell(progress), 6.0) * pct(params.flash);
    return vec4<f32>(c.rgb * (1.0 + lit) + vec3<f32>(0.5 * lit) * c.a, c.a);
}
