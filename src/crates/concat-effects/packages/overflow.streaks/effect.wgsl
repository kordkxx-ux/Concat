// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Light Streaks. Drawn for OverFlow.

struct Params { amount: f32, length: f32, threshold: f32, angle: f32, hue: f32, tint: f32, star: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn arm(uv: vec2<f32>, w: f32, limit: f32) -> vec3<f32> {
    let way = vec2<f32>(cos(w) * frame.size.y / frame.size.x, sin(w)) * pct(params.length) * 0.5 / 22.0;
    let jump = hash(floor(uv * frame.size), 3.0) - 0.5;
    var sum = vec3<f32>(0.0);
    for (var k = -22; k <= 22; k++) {
        let s = sample(clamp(uv + way * (f32(k) + jump), vec2<f32>(0.001), vec2<f32>(0.999)));
        sum += max(s.rgb - vec3<f32>(limit), vec3<f32>(0.0)) * s.a * exp(-abs(f32(k)) * 0.11);
    }
    return sum * 0.55;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let limit = mix(0.3, 0.95, pct(params.threshold));
    let w = radians(params.angle);
    var light = arm(uv, w, limit);
    if (params.star > 0.5) {
        light += arm(uv, w + 1.5707963, limit) * pct(params.star);
    }
    let ink = mix(vec3<f32>(1.0), hue(params.hue / 360.0) * 1.3 + vec3<f32>(0.1), pct(params.tint));
    return vec4<f32>(c.rgb + light * ink * pct(params.amount), c.a);
}
