// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Echo Clones. Drawn for OverFlow.

struct Params { amount: f32, copies: f32, spread: f32, angle: f32, grow: f32, hue: f32, tint: f32, sway: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    var rgb = c.rgb * c.a;
    var o = c.a;
    let w = radians(params.angle) + sin(frame.clip_time * 4.0) * 0.6 * pct(params.sway);
    let way = vec2<f32>(cos(w) * frame.size.y / frame.size.x, sin(w)) * 0.16 * pct(params.spread);
    for (var k = 1; k <= 8; k++) {
        if (f32(k) > params.copies) {
            break;
        }
        let f = f32(k);
        let s = 1.0 + f * 0.09 * pct(params.grow);
        let p = (uv - vec2<f32>(0.5) - way * f) / s + vec2<f32>(0.5);
        if (p.x < 0.0 || p.y < 0.0 || p.x > 1.0 || p.y > 1.0) {
            continue;
        }
        let q = sample(p);
        let ink = hue(params.hue / 360.0 + f * 0.05) * (0.35 + 0.9 * luma(q.rgb));
        let m = q.a * pct(params.amount) * (1.0 - f / (params.copies + 1.5));
        rgb += mix(q.rgb, ink, pct(params.tint)) * m * (1.0 - o);
        o += m * (1.0 - o);
    }
    return vec4<f32>(rgb / max(o, 0.0001), o);
}
