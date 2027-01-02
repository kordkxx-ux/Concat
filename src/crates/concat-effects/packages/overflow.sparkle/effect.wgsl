// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Sparkle. Drawn for OverFlow.

struct Params { amount: f32, size: f32, least: f32, count: f32, speed: f32, colour: f32, angle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn turned(p: vec2<f32>, w: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(w) + p.y * sin(w), p.y * cos(w) - p.x * sin(w));
}

// The grid the stars stand on: one to a cell, and the cells fit the frame.
fn cells() -> vec2<f32> {
    return max(round(frame.size / frame.size.y * 11.0), vec2<f32>(3.0));
}

// The brightest of sixteen places in the cell `uv` is in, and how bright.
fn found(uv: vec2<f32>) -> vec4<f32> {
    let n = cells();
    let b = floor(clamp(uv, vec2<f32>(0.0), vec2<f32>(0.9999)) * n);
    var best = vec3<f32>(0.5, 0.5, -1.0);
    for (var k = 0; k < 16; k++) {
        let at = (b + vec2<f32>(hash(b, f32(k) + 1.0), hash(b, f32(k) + 31.0))) / n;
        let s = sample(at);
        let l = luma(s.rgb) * s.a;
        best = select(best, vec3<f32>(at, l), l > best.z);
    }
    return vec4<f32>(best, 1.0);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let n = cells();
    let b = floor(uv * n);
    let shape = vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let reach = 0.09 * mix(0.35, 1.0, pct(params.size));
    let least = mix(0.15, 0.9, pct(params.least));
    var light = vec3<f32>(0.0);
    for (var k = 0; k < 9; k++) {
        let o = b + vec2<f32>(f32(k % 3) - 1.0, f32(k / 3) - 1.0);
        let here = step(0.0, min(o.x, o.y)) * step(o.x, n.x - 0.5) * step(o.y, n.y - 0.5);
        let star = found_at((o + vec2<f32>(0.5)) / n);
        // Each star its own breath, and some cells none.
        let wave = sin(frame.time * mix(1.0, 9.0, pct(params.speed)) * (0.6 + 0.8 * hash(o, 3.0)) + hash(o, 4.0) * 6.2831853);
        let on = here * step(hash(o, 5.0), mix(0.1, 1.0, pct(params.count))) * smoothstep(least, least + 0.12, star.z) * pow(0.5 + 0.5 * wave, 1.6);
        let d = abs(turned((uv - star.xy) * shape, radians(params.angle))) / (reach * (0.55 + 0.45 * hash(o, 6.0)) * (0.35 + 0.65 * on));
        let rays = exp(-d.x * 22.0) * max(1.0 - d.y, 0.0) * max(1.0 - d.y, 0.0) + exp(-d.y * 22.0) * max(1.0 - d.x, 0.0) * max(1.0 - d.x, 0.0);
        let core = exp(-dot(d, d) * 42.0) * 1.4 + exp(-dot(d, d) * 7.0) * 0.22;
        light += mix(vec3<f32>(1.0), 0.45 + hue(hash(o, 7.0)) * 0.9, pct(params.colour)) * (rays * 2.0 + core * 1.3) * on;
    }
    return vec4<f32>(c.rgb + light * pct(params.amount), c.a);
}
