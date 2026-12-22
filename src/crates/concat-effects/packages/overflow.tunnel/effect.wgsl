// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Tunnel. Drawn for OverFlow.

struct Params { amount: f32, speed: f32, twist: f32, depth: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let d = (uv - vec2<f32>(0.5)) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let r = max(length(d), 0.002);
    let z = mix(0.12, 0.5, pct(params.depth)) / r + frame.clip_time * params.speed * 0.5;
    let w = atan2(d.y, d.x) / 3.14159265 + z * pct(params.twist) * 0.6;
    let k = sample(fold(vec2<f32>(w * 1.0, z)));
    let shade = smoothstep(0.0, 0.32, r);
    return vec4<f32>(mix(c.rgb, k.rgb * shade, pct(params.amount)), c.a);
}
