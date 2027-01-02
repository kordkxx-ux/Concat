// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Rain. Drawn for OverFlow.

struct Params { amount: f32, count: f32, long: f32, speed: f32, angle: f32, gloom: f32, strikes: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn turned(p: vec2<f32>, w: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(w) + p.y * sin(w), p.y * cos(w) - p.x * sin(w));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let q = (uv - vec2<f32>(0.5)) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let t = frame.time + 20.0;
    let s = turned(q, radians(params.angle));
    var wet = 0.0;
    for (var k = 0; k < 7; k++) {
        let f = f32(k);
        let near = f / 6.0;
        let n = vec2<f32>(mix(70.0, 14.0, near), mix(4.5, 1.2, near) * mix(2.2, 0.7, pct(params.long)));
        let lane = floor(s.x * n.x + f * 31.7);
        let g = vec2<f32>(s.x * n.x + f * 31.7, (s.y - t * mix(0.8, 3.6, pct(params.speed)) * mix(0.6, 1.2, near)) * n.y + hash(vec2<f32>(lane, 1.0), f) * 37.0);
        let b = floor(g);
        let on = step(hash(b, f + 1.0), mix(0.05, 0.6, pct(params.count)));
        let d = g - b;
        let thin = smoothstep(mix(0.3, 0.12, near), 0.0, abs(d.x - 0.5));
        wet += thin * smoothstep(0.0, 0.75, d.y) * smoothstep(1.0, 0.94, d.y) * on * mix(0.28, 0.5, near);
    }
    let gloom = pct(params.gloom);
    var rgb = mix(c.rgb, vec3<f32>(luma(c.rgb)), 0.4 * gloom) * mix(vec3<f32>(1.0), vec3<f32>(0.62, 0.72, 0.86), gloom);
    let beat = floor(t * 1.3);
    let flash = step(hash(vec2<f32>(beat, 7.0), 2.0), 0.6 * pct(params.strikes)) * exp(-fract(t * 1.3) * 7.0) * (0.6 + 0.4 * sin(t * 60.0));
    rgb = rgb * (1.0 + 0.9 * flash) + vec3<f32>(0.14, 0.17, 0.24) * flash;
    rgb += vec3<f32>(0.75, 0.85, 1.0) * wet * 0.75;
    return vec4<f32>(mix(c.rgb, rgb, pct(params.amount)), c.a);
}
