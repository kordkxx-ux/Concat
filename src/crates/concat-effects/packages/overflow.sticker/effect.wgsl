// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Sticker. Drawn for OverFlow.

struct Params { amount: f32, width: f32, shadow: f32, angle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn spread(uv: vec2<f32>, r: vec2<f32>) -> f32 {
    var m = sample(uv).a;
    for (var ring = 1; ring <= 3; ring++) {
        for (var k = 0; k < 16; k++) {
            let w = (f32(k) + 0.33 * f32(ring)) * 0.39269908;
            m = max(m, sample(uv + vec2<f32>(cos(w), sin(w)) * r * f32(ring) / 3.0).a);
        }
    }
    return m;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = frame.size.y / 1080.0 / frame.size;
    let a = pct(params.amount);
    let r = unit * mix(4.0, 40.0, pct(params.width));
    let edge = smoothstep(0.3, 0.7, spread(uv, r)) * a;
    let w = radians(params.angle);
    let off = vec2<f32>(cos(w), sin(w)) * unit * 26.0;
    let dark = smoothstep(0.1, 0.9, spread(uv + off, r * 1.5)) * 0.5 * pct(params.shadow) * a;
    var rgb = vec3<f32>(0.0);
    var o = dark;
    rgb = mix(rgb, vec3<f32>(1.0), edge);
    o = edge + o * (1.0 - edge);
    rgb = mix(rgb, c.rgb, c.a);
    o = c.a + o * (1.0 - c.a);
    return vec4<f32>(rgb, o);
}
