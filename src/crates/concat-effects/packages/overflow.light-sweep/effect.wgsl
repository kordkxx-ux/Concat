// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Light Sweep. Drawn for OverFlow.

struct Params { amount: f32, width: f32, angle: f32, over: f32, rest: f32, hue: f32, tint: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let wide = frame.size.x / frame.size.y;
    let q = (uv - vec2<f32>(0.5)) * vec2<f32>(wide, 1.0);
    let w = radians(params.angle);
    let x = dot(q, vec2<f32>(cos(w), sin(w)));
    let round = params.over + params.rest;
    let at = max(frame.clip_time, 0.0) * 30.0;
    let p = clamp((at - floor(at / round) * round) / params.over, 0.0, 1.0);
    let thick = mix(0.02, 0.3, pct(params.width));
    let far = 0.5 * (wide * abs(cos(w)) + abs(sin(w))) + thick * 3.0;
    let d = (x - mix(-far, far, p * p * (3.0 - 2.0 * p))) / thick;
    // One wide band and a thin one close behind it.
    let band = exp(-d * d * 2.2) + 0.55 * exp(-pow((d + 2.0) * 3.2, 2.0));
    let tone = mix(vec3<f32>(1.0), hue(params.hue / 360.0) * 1.2, pct(params.tint));
    let m = band * pct(params.amount) * step(p, 0.9999);
    return vec4<f32>(c.rgb * (1.0 + m * 0.8) + tone * m * (0.14 + 0.35 * clamp(luma(c.rgb), 0.0, 1.0)), c.a);
}
