// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// God Rays. Drawn for OverFlow.

struct Params { amount: f32, length: f32, threshold: f32, across: f32, down: f32, hue: f32, tint: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let at = vec2<f32>(params.across, params.down) / 100.0;
    let way = (at - uv) * pct(params.length) * 0.9 / 30.0;
    let jump = hash(floor(uv * frame.size), 2.0);
    let limit = mix(0.2, 0.9, pct(params.threshold));
    var sum = vec3<f32>(0.0);
    for (var k = 0; k < 30; k++) {
        let s = sample(clamp(uv + way * (f32(k) + jump), vec2<f32>(0.001), vec2<f32>(0.999)));
        sum += s.rgb * smoothstep(limit, limit + 0.2, luma(s.rgb)) * s.a * (1.0 - f32(k) / 30.0);
    }
    let ink = mix(vec3<f32>(1.0), hue(params.hue / 360.0), pct(params.tint));
    let light = sum / 15.0 * 2.6 * pct(params.amount) * ink;
    // Light past white is no part of the screen blend: it goes on top as it came.
    let past = max(c.rgb - vec3<f32>(1.0), vec3<f32>(0.0));
    return vec4<f32>(vec3<f32>(1.0) - (vec3<f32>(1.0) - clamp(c.rgb, vec3<f32>(0.0), vec3<f32>(1.0))) * (vec3<f32>(1.0) - clamp(light, vec3<f32>(0.0), vec3<f32>(1.0))) + past, c.a);
}
