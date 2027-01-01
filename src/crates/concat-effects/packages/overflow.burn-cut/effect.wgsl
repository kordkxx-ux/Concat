// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Burn Through. Drawn for OverFlow.

struct Params { start: f32, size: f32, ember: f32, char: f32, hue: f32 }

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
    let q = (uv - vec2<f32>(0.5)) / unit;
    let n = billow(q * mix(9.0, 2.2, pct(params.size)) + vec2<f32>(3.0), 2.0);
    let start = i32(params.start + 0.5);
    var lean = 0.5;
    if (start == 0) {
        lean = length(q) / length(vec2<f32>(0.5) / unit);
    } else if (start == 2) {
        lean = 1.0 - uv.y;
    }
    let field = mix(n, lean, select(0.62, 0.0, start == 1));
    // Under zero it is gone, over it still there.
    let d = field - mix(-0.18, 1.12, p);
    let bright = pct(params.ember);
    let tone = hue(params.hue / 360.0);
    let old = from_at(uv);
    let fresh = to_at(uv);
    let burnt = smoothstep(0.16, 0.02, d) * pct(params.char);
    let flick = 0.6 + 0.8 * cloud(q * 40.0 + vec2<f32>(p * 30.0, 0.0), 5.0);
    let edge = smoothstep(0.035, 0.0, abs(d - 0.008));
    let core = smoothstep(0.012, 0.0, abs(d - 0.006));
    var rgb = mix(old.rgb * (1.0 - burnt * 0.96) * mix(vec3<f32>(1.0), vec3<f32>(1.0, 0.72, 0.45), burnt), fresh.rgb, smoothstep(0.004, -0.004, d));
    // Its light falls on the shot behind, near the edge.
    rgb += tone * tone * smoothstep(-0.13, 0.0, d) * step(d, 0.0) * 0.28 * bright;
    rgb += (tone * tone * edge * 1.8 + vec3<f32>(1.0, 0.75, 0.4) * core * 2.2) * flick * bright;
    return vec4<f32>(rgb, mix(old.a, fresh.a, smoothstep(0.004, -0.004, d)));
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
