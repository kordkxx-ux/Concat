// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Film Light. Drawn for OverFlow.

struct Params { heat: f32, size: f32, hue: f32, grain: f32, way: f32 }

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

// Four sizes of it laid over one another.
fn billow(p: vec2<f32>, seed: f32) -> f32 {
    return cloud(p, seed) * 0.5 + cloud(p * 2.03 + vec2<f32>(7.1, 3.7), seed) * 0.27 + cloud(p * 4.1 + vec2<f32>(1.9, 8.3), seed) * 0.15 + cloud(p * 8.3, seed) * 0.08;
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let way = i32(params.way + 0.5);
    let axis = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), way < 2) * select(1.0, -1.0, way == 0 || way == 2);

    let q = (uv - vec2<f32>(0.5)) / unit;
    let run = dot(q, axis);
    let scale = mix(4.0, 1.1, pct(params.size));
    let a = billow(q * scale - axis * p * 3.0 * scale * 0.5 + vec2<f32>(2.0, p * 1.5), 2.0);
    let b = billow(q * scale * 1.7 - axis * p * 4.0 + vec2<f32>(p * 2.0, 9.0), 5.0);
    let rise = pow(sin(p * 3.14159265), 1.4);
    // A wave of it crosses the frame, and the whole frame glows with it.
    let wave = exp(-pow((run - mix(-1.3, 1.3, p)) * 1.25, 2.0));
    let burn = rise * pct(params.heat) * (wave * 1.35 + 0.16) * (0.35 + 1.5 * a);
    let lines = 0.8 + 0.4 * cloud(vec2<f32>(dot(q, vec2<f32>(axis.y, axis.x)) * 70.0, run * 1.5 + p * 9.0), 7.0);
    let heat = burn * mix(1.0, lines, pct(params.grain)) * (0.7 + 0.6 * b);
    let tone = hue(params.hue / 360.0);
    let warm = hue(params.hue / 360.0 + 0.07);
    let light = tone * tone * smoothstep(0.05, 0.7, heat) + warm * warm * smoothstep(0.6, 1.5, heat) * 0.8 + vec3<f32>(1.0, 0.9, 0.7) * smoothstep(1.3, 2.3, heat) * 1.1;
    // The cut itself is under the thickest of the light.
    let m = smoothstep(0.42, 0.58, p + (heat - 0.5) * 0.12 * rise);
    let base = mix(from_at(uv), to_at(uv), m);
    return vec4<f32>(base.rgb * (1.0 - 0.45 * smoothstep(0.2, 1.0, heat)) + light, base.a);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    var drawn = from_at(uv);
    if (progress >= 1.0) {
        drawn = to_at(uv);
    } else if (progress > 0.0) {
        drawn = crossing(uv, progress);
    }
    return drawn;
}
