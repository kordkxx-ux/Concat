// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Edge Glow. Drawn for OverFlow.

struct Params { amount: f32, width: f32, glow: f32, dark: f32, hue: f32, cycle: f32, detail: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn edge(uv: vec2<f32>, r: vec2<f32>) -> f32 {
    let gx = sample(uv + vec2<f32>(r.x, 0.0)).rgb - sample(uv - vec2<f32>(r.x, 0.0)).rgb;
    let gy = sample(uv + vec2<f32>(0.0, r.y)).rgb - sample(uv - vec2<f32>(0.0, r.y)).rgb;
    let k = sqrt(dot(gx, gx) + dot(gy, gy));
    let floor_at = mix(0.34, 0.03, pct(params.detail));
    return smoothstep(floor_at, floor_at + 0.2, k);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = frame.size.y / 1080.0 / frame.size;
    let r = unit * mix(1.0, 4.5, pct(params.width));
    let line = edge(uv, r);
    var halo = 0.0;
    if (params.glow > 0.0) {
        for (var k = 0; k < 14; k++) {
            let f = (f32(k) + 0.5) / 14.0;
            let turn = f32(k) * 2.39996;
            let at = vec2<f32>(cos(turn), sin(turn)) * sqrt(f) * 26.0 * unit;
            halo += edge(uv + at, r) * (1.0 - 0.7 * f);
        }
        halo = halo / 14.0 * 1.9 * pct(params.glow);
    }
    let h = pct(params.hue) + frame.time * pct(params.cycle) + (uv.x + uv.y) * 0.35 * step(0.5, params.cycle);
    let tint = hue(h);
    let base = c.rgb * (1.0 - pct(params.dark));
    let lit = base + tint * halo * c.a + mix(tint, vec3<f32>(1.0), 0.45) * line * 1.15 * c.a;
    return vec4<f32>(mix(c.rgb, lit, pct(params.amount)), c.a);
}
