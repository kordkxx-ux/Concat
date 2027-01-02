// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Liquid Chrome. Drawn for OverFlow.

struct Params { amount: f32, metal: f32, bands: f32, smooth_by: f32, flow: f32, keep: f32 }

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

// The picture's brightness with the fine detail melted out.
fn height(uv: vec2<f32>) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let r = mix(0.006, 0.045, pct(params.smooth_by)) * unit;
    var sum = 0.0;
    for (var k = 0; k < 20; k++) {
        let w = f32(k) * 2.39996;
        sum += clamp(luma(sample(uv + vec2<f32>(cos(w), sin(w)) * sqrt((f32(k) + 0.5) / 20.0) * r).rgb), 0.0, 1.5) / 20.0;
    }
    return vec4<f32>(sum, sum, sum, 1.0);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let e = 0.008;
    let h = height_at(uv).r;
    let slope = vec2<f32>(height_at(uv + vec2<f32>(e, 0.0) * unit).r - height_at(uv - vec2<f32>(e, 0.0) * unit).r, height_at(uv + vec2<f32>(0.0, e)).r - height_at(uv - vec2<f32>(0.0, e)).r);
    let t = frame.time * pct(params.flow);
    let q = uv / unit;
    let ripple = cloud(q * 2.2 + vec2<f32>(t * 0.5, -t * 0.3), 3.0);
    // What the metal mirrors: a bright sky, a hard horizon, a dark ground.
    let look_up = h * mix(1.0, 4.5, pct(params.bands)) + slope.y * 3.2 + slope.x * 1.4 + ripple * 0.9 + t * 0.25;
    let f = fract(look_up);
    let sky = mix(0.28, 1.05, smoothstep(0.0, 0.46, f));
    let ground = mix(0.03, 0.62, smoothstep(0.54, 1.0, f));
    var v = mix(sky, ground, smoothstep(0.46, 0.52, f));
    v = mix(v, 0.28, smoothstep(0.95, 1.0, f) * 0.6) * (0.55 + 0.6 * h);
    let metal = i32(params.metal + 0.5);
    var tone = mix(vec3<f32>(0.5, 0.58, 0.72), vec3<f32>(1.0, 1.0, 1.02), smoothstep(0.1, 0.8, v));
    if (metal == 1) {
        tone = mix(vec3<f32>(0.62, 0.3, 0.07), vec3<f32>(1.12, 0.9, 0.5), smoothstep(0.05, 0.9, v));
    } else if (metal == 2) {
        tone = mix(vec3<f32>(0.9), 0.35 + hue(look_up * 0.45 + 0.1) * 0.95, 0.75);
    } else if (metal == 3) {
        tone = mix(vec3<f32>(0.55, 0.2, 0.28), vec3<f32>(1.12, 0.84, 0.82), smoothstep(0.05, 0.9, v));
    }
    let glint = smoothstep(0.34, 0.46, f) * smoothstep(0.5, 0.46, f) * smoothstep(0.02, 0.12, length(slope));
    let rgb = tone * v * 1.15 + vec3<f32>(0.6) * glint;
    return vec4<f32>(mix(c.rgb, mix(rgb, rgb * 0.5 + c.rgb * 0.6, pct(params.keep)), pct(params.amount)), c.a);
}
