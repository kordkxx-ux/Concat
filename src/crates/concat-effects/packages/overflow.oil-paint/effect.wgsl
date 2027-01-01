// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Oil Paint. Drawn for OverFlow.

struct Params { amount: f32, size: f32, colour: f32, relief: f32 }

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

fn painted(uv: vec2<f32>, r: vec2<f32>) -> vec3<f32> {
    var best = vec4<f32>(0.0, 0.0, 0.0, 1000.0);
    // Four corners about the point: the calmest one is the stroke.
    for (var k = 0; k < 4; k++) {
        let way = vec2<f32>(f32(k % 2) * 2.0 - 1.0, f32(k / 2) * 2.0 - 1.0);
        var sum = vec3<f32>(0.0);
        var square = 0.0;
        for (var j = 0; j < 16; j++) {
            let s = sample(uv + way * vec2<f32>(f32(j % 4), f32(j / 4)) / 3.0 * r).rgb;
            sum += s;
            square += dot(s, s);
        }
        let mean = sum / 16.0;
        let rough = square / 16.0 - dot(mean, mean);
        best = select(best, vec4<f32>(mean, rough), rough < best.w);
    }
    return best.rgb;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let r = mix(0.003, 0.016, pct(params.size)) * unit;
    let paint = painted(uv, r);
    let grey = luma(paint);
    var rgb = max(vec3<f32>(grey) + (paint - vec3<f32>(grey)) * (1.0 + 0.9 * pct(params.colour)), vec3<f32>(0.0));
    // Paint stands up where the picture changes, and bristles run in it.
    let lift = luma(sample(uv + r * 0.35).rgb) - luma(sample(uv - r * 0.35).rgb);
    let q = uv / unit;
    let bend = cloud(q * 7.0, 2.0) * 3.0;
    let bristle = cloud(vec2<f32>(dot(q, vec2<f32>(cos(bend), sin(bend))) * 190.0, dot(q, vec2<f32>(-sin(bend), cos(bend))) * 16.0), 4.0) - 0.5;
    rgb = rgb * (1.0 + pct(params.relief) * (clamp(-lift * 1.2, -0.35, 0.35) + bristle * 0.22));
    return vec4<f32>(mix(c.rgb, rgb, pct(params.amount)), c.a);
}
