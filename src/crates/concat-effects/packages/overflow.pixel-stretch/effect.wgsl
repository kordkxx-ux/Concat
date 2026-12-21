// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Pixel Stretch. Drawn for OverFlow.

struct Params { amount: f32, line: f32, way: f32, sweep: f32, ripple: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let way = i32(params.way + 0.5);
    let flat = way < 2;
    var line = pct(params.line);
    if (params.sweep > 0.5) {
        let x = clamp(frame.clip_time * 30.0 / params.sweep, 0.0, 1.0);
        line = x * x * (3.0 - 2.0 * x);
    }
    let cross_at = select(uv.x, uv.y, flat);
    line += sin(cross_at * 23.0 + frame.clip_time * 5.0) * 0.03 * pct(params.ripple);
    let at = select(uv.y, uv.x, flat);
    let beyond = select(line - at, at - line, way == 0 || way == 2);
    let c = sample(uv);
    if (beyond <= 0.0) {
        return c;
    }
    let held = sample(select(vec2<f32>(uv.x, line), vec2<f32>(line, uv.y), flat));
    return mix(c, held, pct(params.amount));
}
