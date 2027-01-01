// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Snow. Drawn for OverFlow.

struct Params { amount: f32, count: f32, size: f32, speed: f32, wind: f32, soft: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// `ink` laid on up to its own brightness: a highlight brighter than it stays.
fn lay(rgb: vec3<f32>, ink: vec3<f32>, m: f32) -> vec3<f32> {
    return rgb + max(ink - rgb, vec3<f32>(0.0)) * m;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let q = vec2<f32>((uv.x - 0.5) * frame.size.x / frame.size.y, uv.y);
    let t = frame.time + 20.0;
    var white = 0.0;
    for (var k = 0; k < 9; k++) {
        let f = f32(k);
        let near = f / 8.0;
        let n = mix(22.0, 3.5, sqrt(near));
        let down = t * mix(0.04, 0.9, pct(params.speed)) * mix(0.35, 1.3, near);
        var p = q - vec2<f32>(params.wind * 0.012 * down, down);
        p.x += sin(p.y * 4.0 + f * 1.7 + t * 0.5) * 0.035;
        let g = p * n + vec2<f32>(f * 13.7, f * 5.9);
        let b = floor(g);
        let on = step(hash(b, f + 1.0), mix(0.05, 0.9, pct(params.count)));
        let at = vec2<f32>(0.3) + 0.4 * vec2<f32>(hash(b, f + 11.0), hash(b, f + 21.0));
        let r = mix(0.05, 0.22, pct(params.size)) * (0.5 + 0.7 * hash(b, f + 31.0));
        let blur = mix(0.35, 0.95, near * pct(params.soft));
        let flake = smoothstep(r, r * (1.0 - blur), length(g - b - at)) * on * mix(0.95, 0.6, near * pct(params.soft));
        white = white + flake * (1.0 - white);
    }
    return vec4<f32>(lay(c.rgb, vec3<f32>(0.96, 0.98, 1.0), white * pct(params.amount)), c.a);
}
