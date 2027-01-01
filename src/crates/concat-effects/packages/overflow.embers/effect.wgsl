// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Embers. Drawn for OverFlow.

struct Params { amount: f32, count: f32, size: f32, speed: f32, wind: f32, hue: f32, haze: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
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

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let q = vec2<f32>((uv.x - 0.5) * frame.size.x / frame.size.y, uv.y);
    let t = frame.time + 20.0;
    let tone = hue(params.hue / 360.0);
    var light = vec3<f32>(0.0);
    for (var k = 0; k < 7; k++) {
        let f = f32(k);
        let near = (f + 1.0) / 7.0;
        let n = mix(15.0, 4.5, near);
        let up = t * mix(0.05, 0.5, pct(params.speed)) * (0.5 + near);
        var p = q + vec2<f32>(-params.wind * 0.01 * up, up);
        p.x += sin(p.y * 5.0 + f * 2.1 + t * 0.7) * 0.03;
        let g = p * n + vec2<f32>(f * 17.3, f * 9.1);
        let b = floor(g);
        let on = step(hash(b, f + 1.0), mix(0.04, 0.75, pct(params.count)));
        let at = vec2<f32>(0.3) + 0.4 * vec2<f32>(hash(b, f + 11.0), hash(b, f + 21.0));
        // A little longer the way it flies.
        let d = (g - b - at) * vec2<f32>(1.0, 0.55);
        let r = mix(0.03, 0.13, pct(params.size)) * (0.5 + hash(b, f + 31.0));
        let burn = 0.55 + 0.45 * sin(t * (5.0 + 9.0 * hash(b, f + 41.0)) + hash(b, f + 51.0) * 6.28);
        let edge = smoothstep(0.5, 0.25, max(abs(g.x - b.x - 0.5), abs(g.y - b.y - 0.5)));
        let core = smoothstep(r, r * 0.4, length(d));
        let halo = exp(-dot(d, d) / (r * r * 5.0)) * 0.45 * edge;
        light += (mix(tone, vec3<f32>(1.0, 0.95, 0.8), 0.6) * core * 1.4 + tone * halo) * burn * on * (0.25 + 0.75 * uv.y + 0.3 * near);
    }
    let haze = tone * cloud(q * 2.0 + vec2<f32>(t * 0.1, t * 0.35), 3.0) * uv.y * uv.y * 0.5 * pct(params.haze);
    return vec4<f32>(c.rgb + (light + haze) * pct(params.amount), c.a);
}
