// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Grid. Drawn for OverFlow.

struct Params { amount: f32, count: f32, length: f32, way: f32, gap: f32, blur: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn wall(uv: vec2<f32>, n: f32) -> vec4<f32> {
    let p = (uv - vec2<f32>(0.5)) * n + vec2<f32>(0.5);
    let inside = fract(p);
    let edge = pct(params.gap) * 0.08 * clamp(n - 1.0, 0.0, 1.0);
    let c = sample(inside);
    let on = step(edge, inside.x) * step(edge, inside.y) * step(inside.x, 1.0 - edge) * step(inside.y, 1.0 - edge);
    return vec4<f32>(c.rgb * on, c.a);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(6, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let t = max(frame.clip_time + f32(k) / 5.0 * pct(params.blur) / 30.0, 0.0);
        var x = 1.0;
        if (params.length > 0.5) {
            x = clamp(t * 30.0 / params.length, 0.0, 1.0);
        }
        let e = 1.0 - pow(1.0 - x, 4.0);
        var many = mix(params.count, 1.0, e);
        if (params.way > 0.5) {
            many = mix(1.0, params.count, e);
        }
        if (params.way > 1.5) {
            many = params.count;
        }
        sum += wall(uv, many);
    }
    return mix(sample(uv), sum / f32(taps), pct(params.amount));
}
