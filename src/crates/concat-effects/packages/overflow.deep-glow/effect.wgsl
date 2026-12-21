// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Deep Glow. Drawn for OverFlow.

struct Params { amount: f32, radius: f32, level: f32, warm: f32, pulse: f32, rate: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

const TAPS: i32 = 44;

fn bright(uv: vec2<f32>) -> vec3<f32> {
    let c = sample(uv).rgb;
    let y = max(c.r, max(c.g, c.b));
    return c * smoothstep(pct(params.level) * 0.95, pct(params.level) * 0.95 + 0.25, y);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let reach = mix(0.02, 0.32, pct(params.radius)) * frame.size.y / frame.size;
    let spin = hash(floor(uv * frame.size), 3.0) * 6.2831853;
    var sum = vec3<f32>(0.0);
    var weight = vec3<f32>(0.0);
    for (var k = 0; k < TAPS; k++) {
        let f = (f32(k) + 0.5) / f32(TAPS);
        let turn = f32(k) * 2.39996323 + spin;
        let r = f * f;
        let w = 1.0 / (0.03 + r);
        let tint = mix(vec3<f32>(1.0), vec3<f32>(0.55 + 0.9 * f, 1.0 - 0.15 * f, 1.35 - 0.7 * f), pct(params.warm));
        sum += bright(uv + vec2<f32>(cos(turn), sin(turn)) * r * reach) * w * tint * f;
        weight += vec3<f32>(w * f);
    }
    let beat = 1.0 - pct(params.pulse) * (0.5 + 0.5 * cos(frame.clip_time * params.rate * 6.2831853));
    let glow = sum / weight * 2.6 * pct(params.amount) * beat;
    return vec4<f32>(c.rgb + glow * (vec3<f32>(1.15) - 0.45 * clamp(c.rgb, vec3<f32>(0.0), vec3<f32>(1.0))), c.a);
}
