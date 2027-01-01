// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Brush Strokes. Drawn for OverFlow.

struct Params { rows: f32, rough: f32, angle: f32, back: f32 }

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

fn turned(p: vec2<f32>, w: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(w) + p.y * sin(w), p.y * cos(w) - p.x * sin(w));
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let q = (uv - vec2<f32>(0.5)) / unit;
    let s = turned(q, radians(params.angle));
    let w = radians(params.angle);
    let wide = 0.5 * (abs(cos(w)) / unit.x + abs(sin(w)));
    let tall = 0.5 * (abs(sin(w)) / unit.x + abs(cos(w)));
    let rough = pct(params.rough);
    var on = 0.0;
    var wet = 0.0;
    for (var k = 0; k < 12; k++) {
        if (f32(k) >= params.rows) {
            break;
        }
        let f = f32(k);
        // Each stroke takes its share of the time, and begins before the last is done.
        let t = clamp(p * (1.0 + (params.rows - 1.0) * 0.45) - f * 0.45, 0.0, 1.0);
        let gone = t * (2.0 - t);
        let high = tall * 2.0 / params.rows;
        let y = (s.y + tall) / high - f;
        let bow = (cloud(vec2<f32>(s.x * 1.6, f), 3.0) - 0.5) * 0.3;
        let side = smoothstep(0.66, 0.6, abs(y - 0.5 + bow) + (cloud(vec2<f32>(s.x * 9.0, y * 3.0 + f * 5.0), 4.0) - 0.5) * 0.14 * rough);
        let x = s.x * select(1.0, -1.0, params.back > 0.5 && k % 2 == 1);
        let hair = cloud(vec2<f32>(y * 34.0 + f * 7.0, 1.0), 5.0) * 0.6 + cloud(vec2<f32>(y * 90.0, f), 6.0) * 0.4;
        let tip = mix(-wide - 0.1, wide + 0.55, gone) - hair * 0.45 * rough * (1.0 - 0.6 * t) - 0.02;
        // Dry towards the end of it, where the bristles leave lines.
        let dry = step(mix(0.0, 0.62, rough * smoothstep(0.25, -0.05, tip - x)), cloud(vec2<f32>(x * 3.0, y * 46.0 + f * 11.0), 7.0));
        let m = side * smoothstep(0.0, 0.012, tip - x) * dry * step(0.0001, t);
        wet = max(wet * (1.0 - m), m * smoothstep(0.16, 0.0, tip - x));
        on = max(on, m);
    }
    // What the strokes left bare is filled in as the cut ends.
    on = max(on, smoothstep(0.9, 1.0, p));
    let fresh = to_at(uv);
    return mix(from_at(uv), vec4<f32>(fresh.rgb * (1.0 + 0.35 * wet), fresh.a), on);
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
