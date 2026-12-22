// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Cartoon. Drawn for OverFlow.

struct Params { amount: f32, levels: f32, line: f32, colour: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let u = 1.0 / frame.size * max(frame.size.y / 720.0, 0.75);
    var avg = vec3<f32>(0.0);
    var all = 0.0;
    for (var j = -2; j <= 2; j++) {
        for (var i = -2; i <= 2; i++) {
            let s = sample(uv + vec2<f32>(f32(i), f32(j)) * u * 1.6).rgb;
            let d = s - c.rgb;
            let w = exp(-dot(d, d) * 40.0);
            avg += s * w;
            all += w;
        }
    }
    avg /= all;
    let y = luma(avg);
    let q = (floor(y * params.levels) + smoothstep(0.35, 0.65, fract(y * params.levels))) / params.levels;
    var o = avg * (q + 0.02) / (y + 0.02);
    o = vec3<f32>(luma(o)) + (o - vec3<f32>(luma(o))) * (1.0 + pct(params.colour));
    let gx = luma(sample(uv + vec2<f32>(u.x, 0.0) * 1.4).rgb) - luma(sample(uv - vec2<f32>(u.x, 0.0) * 1.4).rgb);
    let gy = luma(sample(uv + vec2<f32>(0.0, u.y) * 1.4).rgb) - luma(sample(uv - vec2<f32>(0.0, u.y) * 1.4).rgb);
    let line = smoothstep(mix(0.5, 0.06, pct(params.line)), mix(0.7, 0.2, pct(params.line)), length(vec2<f32>(gx, gy)));
    return vec4<f32>(mix(c.rgb, max(o, vec3<f32>(0.0)) * (1.0 - line), pct(params.amount)), c.a);
}
