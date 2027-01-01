// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Turning Slats. Drawn for OverFlow.

struct Params { slats: f32, lag: f32, shade: f32, axis: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let lying = params.axis > 0.5;
    let d = select(uv, uv.yx, lying);
    let g = d.x * params.slats;
    let b = floor(g);
    let f = fract(g);
    let lag = 0.7 * pct(params.lag);
    let t = clamp((p - (b + 0.5) / params.slats * lag) / (1.0 - lag), 0.0, 1.0);
    let w = t * t * (3.0 - 2.0 * t) * 1.5707963;
    // Two faces at a right angle: one narrows as the other widens.
    let one = cos(w);
    let two = sin(w);
    let edge = one / (one + two);
    let next = f >= edge;
    let x = select(f / max(edge, 0.0001), (f - edge) / max(1.0 - edge, 0.0001), next);
    let turn = select(two, one, next);
    let y = (d.y - 0.5) * (1.0 + 0.12 * sin(w * 2.0) * select(x, 1.0 - x, next)) + 0.5;
    var at = vec2<f32>((b + clamp(x, 0.0, 1.0)) / params.slats, y);
    at = select(at, at.yx, lying);
    let c = select(from_at(clamp(at, vec2<f32>(0.0), vec2<f32>(1.0))), to_at(clamp(at, vec2<f32>(0.0), vec2<f32>(1.0))), next);
    let inside = step(0.0, y) * step(y, 1.0);
    let light = (1.0 - 0.85 * pct(params.shade) * turn * turn) * inside;
    return vec4<f32>(c.rgb * light, mix(1.0, c.a, inside));
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    var drawn = from_at(uv);
    if (progress >= 1.0) {
        drawn = to_at(uv);
    } else if (progress > 0.0) {
        drawn = crossing(uv, progress);
    }
    return drawn;
}
