// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Rainbow Glow. Drawn for OverFlow.

struct Params { amount: f32, radius: f32, threshold: f32, turn: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = frame.size.y / 1080.0 / frame.size * mix(30.0, 190.0, pct(params.radius));
    let limit = mix(0.25, 0.9, pct(params.threshold));
    let spin = hash(floor(uv * frame.size), 4.0) * 6.2831853;
    var sum = vec3<f32>(0.0);
    for (var k = 0; k < 40; k++) {
        let f = (f32(k) + 0.5) / 40.0;
        let w = f32(k) * 2.39996323 + spin;
        let s = sample(uv + vec2<f32>(cos(w), sin(w)) * sqrt(f) * unit);
        sum += hue(params.turn / 360.0 + sqrt(f) * 0.85) * smoothstep(limit, limit + 0.25, luma(s.rgb)) * s.a * (1.0 - 0.5 * f);
    }
    return vec4<f32>(c.rgb + sum / 40.0 * 3.4 * pct(params.amount), c.a);
}
