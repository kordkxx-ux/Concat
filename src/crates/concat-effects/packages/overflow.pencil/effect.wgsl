// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Pencil Sketch. Drawn for OverFlow.

struct Params { amount: f32, line: f32, hatch: f32, colour: f32, paper: f32, redraw: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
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

fn turned(p: vec2<f32>, w: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(w) + p.y * sin(w), p.y * cos(w) - p.x * sin(w));
}

fn strokes(q: vec2<f32>, w: f32) -> f32 {
    let p = turned(q, w);
    return smoothstep(0.35, 0.75, cloud(vec2<f32>(p.x * 11.0, p.y * 210.0), 3.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let beat = floor(frame.clip_time * params.redraw);
    let q = uv / unit + vec2<f32>(hash(vec2<f32>(beat, 1.0), 1.0), hash(vec2<f32>(beat, 2.0), 1.0)) * 5.0;
    // The hand is never quite steady.
    let p = uv + (vec2<f32>(cloud(q * 14.0, 5.0), cloud(q * 14.0, 6.0)) - vec2<f32>(0.5)) * 0.004 * unit;
    let here = luma(sample(p).rgb);
    var around = 0.0;
    for (var k = 0; k < 16; k++) {
        let w = f32(k) * 2.39996;
        around += luma(sample(p + vec2<f32>(cos(w), sin(w)) * sqrt((f32(k) + 0.5) / 16.0) * 0.009 * unit).rgb) / 16.0;
    }
    let line = smoothstep(0.0, mix(0.3, 0.05, pct(params.line)), around - here) * 0.95;
    let dark = 1.0 - clamp(here, 0.0, 1.0);
    let h = pct(params.hatch);
    let shade = strokes(q, 0.8) * smoothstep(0.35, 0.8, dark) * 0.55 + strokes(q, -0.5) * smoothstep(0.6, 0.95, dark) * 0.5 + 0.18 * smoothstep(0.3, 1.0, dark);
    let grain = (cloud(q * 260.0, 7.0) - 0.5) * 0.16 * pct(params.paper);
    let ink = clamp(1.0 - (1.0 - line) * (1.0 - shade * h), 0.0, 1.0);
    let page = mix(vec3<f32>(1.0), vec3<f32>(0.97, 0.94, 0.87), pct(params.paper)) + vec3<f32>(grain);
    let lead = vec3<f32>(0.13, 0.13, 0.15);
    let tone = mix(page, page * clamp(c.rgb * 0.75 + vec3<f32>(0.35), vec3<f32>(0.0), vec3<f32>(1.0)), pct(params.colour));
    let rgb = mix(tone, lead, ink * (0.88 + grain * 2.0));
    return vec4<f32>(mix(c.rgb, rgb, pct(params.amount)), c.a);
}
