// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Tile Flip. Drawn for OverFlow.

struct Params { tiles: f32, lag: f32, order_by: f32, axis: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let n = vec2<f32>(max(round(params.tiles / unit.x), 1.0), params.tiles);
    let g = uv * n;
    let b = floor(g);
    let mid = (b + vec2<f32>(0.5)) / n;
    let order = i32(params.order_by + 0.5);
    var late = (mid.x + mid.y) * 0.5;
    if (order == 1) {
        late = length(mid - vec2<f32>(0.5)) * 1.414;
    } else if (order == 2) {
        late = hash(b, 3.0);
    } else if (order == 3) {
        late = mid.x;
    }
    let lag = 0.75 * pct(params.lag);
    let t = clamp((p - late * lag) / (1.0 - lag), 0.0, 1.0);
    let ease = t * t * (3.0 - 2.0 * t);
    let w = ease * 3.14159265;
    let upright = params.axis > 0.5;
    var d = (fract(g) - vec2<f32>(0.5)) * 2.0;
    d = select(d, d.yx, upright);
    // The tile turning about its middle, seen from in front.
    let face = abs(cos(w));
    let x = d.x / max(face, 0.0001);
    let tall = 1.0 - 0.08 * sin(w);
    let y = d.y / tall;
    let inside = smoothstep(1.0, 1.0 - 3.0 * params.tiles / frame.size.y / max(face, 0.05) * step(0.0001, t) * step(t, 0.9999), abs(x)) * step(abs(y), 1.0);
    var at = clamp(vec2<f32>(x, y), vec2<f32>(-1.0), vec2<f32>(1.0));
    at = select(at, at.yx, upright) * 0.5 + vec2<f32>(0.5);
    let back = (b + at) / n;
    let c = select(from_at(back), to_at(back), w > 1.5707963);
    let light = 1.0 - 0.55 * sin(w) + 0.5 * pow(max(sin(w * 2.0 - 0.6), 0.0), 8.0);
    return vec4<f32>(c.rgb * light * inside, mix(1.0, c.a, inside));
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
