// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Manga Ink. Drawn for OverFlow.

struct Params { amount: f32, level: f32, lines: f32, tone: f32, size: f32, colour: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let px = max(frame.size.y / 1080.0, 0.35) / frame.size;
    let y = luma(c.rgb);
    let r = 1.6;
    let gx = luma(sample(uv + vec2<f32>(px.x * r, 0.0)).rgb) - luma(sample(uv - vec2<f32>(px.x * r, 0.0)).rgb);
    let gy = luma(sample(uv + vec2<f32>(0.0, px.y * r)).rgb) - luma(sample(uv - vec2<f32>(0.0, px.y * r)).rgb);
    let line = smoothstep(0.06, 0.22, length(vec2<f32>(gx, gy)) * 2.0 * pct(params.lines));
    let level = pct(params.level);
    let cell = mix(5.0, 18.0, pct(params.size)) * max(frame.size.y / 1080.0, 0.35);
    let p = uv * frame.size;
    let q = vec2<f32>(p.x + p.y, p.x - p.y) * 0.70710678 / cell;
    let near = length(fract(q) - vec2<f32>(0.5));
    let grey = clamp((level + 0.3 - y) / 0.3, 0.0, 1.0);
    let dot_on = 1.0 - smoothstep(-0.07, 0.07, near - 0.62 * sqrt(grey));
    var ink = smoothstep(-0.02, 0.02, y - level);
    ink = min(ink, 1.0 - dot_on * pct(params.tone) * step(0.02, grey));
    ink = ink * (1.0 - line);
    let paper = mix(vec3<f32>(1.0), clamp(c.rgb / max(y, 0.08), vec3<f32>(0.0), vec3<f32>(1.6)), pct(params.colour));
    return vec4<f32>(mix(c.rgb, paper * ink * c.a, pct(params.amount)), c.a);
}
