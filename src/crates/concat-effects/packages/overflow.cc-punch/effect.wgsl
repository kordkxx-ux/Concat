// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// CC Punch. Drawn for OverFlow.

struct Params { amount: f32, contrast: f32, colour: f32, cool: f32, crisp: f32, glow: f32, blacks: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let a = pct(params.amount);
    let u = 1.0 / frame.size * frame.size.y / 1080.0;
    var wide = vec3<f32>(0.0);
    for (var k = 0; k < 16; k++) {
        let w = f32(k) * 2.39996323;
        wide += sample(uv + vec2<f32>(cos(w), sin(w)) * sqrt((f32(k) + 0.5) / 16.0) * 22.0 * u).rgb;
    }
    wide /= 16.0;
    let near = (sample(uv + vec2<f32>(1.5, 0.0) * u).rgb + sample(uv - vec2<f32>(1.5, 0.0) * u).rgb + sample(uv + vec2<f32>(0.0, 1.5) * u).rgb + sample(uv - vec2<f32>(0.0, 1.5) * u).rgb) / 4.0;
    var o = c.rgb + (vec3<f32>(luma(c.rgb) - luma(wide)) * 0.75 + (c.rgb - near) * 0.9) * pct(params.crisp);
    let y = clamp(luma(o), 0.0, 1.0);
    let s = mix(y, y * y * (3.0 - 2.0 * y), pct(params.contrast) * 1.1);
    o *= (s + 0.004) / (y + 0.004);
    o *= mix(1.0, smoothstep(-0.02, 0.3, y), pct(params.blacks) * 0.85);
    let g = luma(o);
    let has = max(max(o.r, o.g), o.b) - min(min(o.r, o.g), o.b);
    o = vec3<f32>(g) + (o - vec3<f32>(g)) * (1.0 + pct(params.colour) * (0.95 - 0.55 * has));
    o *= vec3<f32>(1.0 + params.cool * 0.0016, 1.0, 1.0 - params.cool * 0.0018);
    o += wide * wide * 0.35 * pct(params.glow) * (1.0 - g * 0.5);
    return vec4<f32>(mix(c.rgb, max(o, vec3<f32>(0.0)), a), c.a);
}
