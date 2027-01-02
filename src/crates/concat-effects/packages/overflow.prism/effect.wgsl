// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Prism Lens. Drawn for OverFlow.

struct Params { amount: f32, ghosts: f32, spread: f32, spin: f32, clear: f32, split: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let d = (uv - vec2<f32>(0.5)) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    var sum = vec3<f32>(0.0);
    for (var k = 0; k < 10; k++) {
        if (f32(k) >= params.ghosts) {
            break;
        }
        let w = f32(k) / params.ghosts * 6.2831853 + frame.clip_time * params.spin * 0.03;
        let s = sample(fold(uv + vec2<f32>(cos(w) * frame.size.y / frame.size.x, sin(w)) * 0.24 * pct(params.spread))).rgb;
        sum += s * mix(vec3<f32>(1.0), hue(f32(k) / params.ghosts) * 1.6, 0.45);
    }
    // Light spread out into its colours, further the further from the middle.
    let apart = pct(params.split);
    var fan = vec3<f32>(0.0);
    for (var k = 0; k < 16; k++) {
        let f = f32(k) / 15.0;
        let tone = clamp(vec3<f32>(1.0) - abs(vec3<f32>(f) - vec3<f32>(0.0, 0.5, 1.0)) * 2.0, vec3<f32>(0.0), vec3<f32>(1.0));
        let zoom = 1.0 - (f - 0.35) * 0.55 * pct(params.spread);
        fan += sample(fold((uv - vec2<f32>(0.5)) * zoom + vec2<f32>(0.5))).rgb * tone / vec3<f32>(4.2666667, 7.4666667, 4.2666667);
    }
    let edge = smoothstep(mix(0.0, 0.45, pct(params.clear)) - 0.12, mix(0.0, 0.45, pct(params.clear)) + 0.2, length(d));
    let o = mix(mix(c.rgb, sum / params.ghosts, 0.75), fan * 1.08, apart);
    return vec4<f32>(mix(c.rgb, o, edge * pct(params.amount)), c.a);
}
