// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Hyperspace. Drawn for OverFlow.

struct Params { speed: f32, streaks: f32, split: f32, twist: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn turned(p: vec2<f32>, w: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(w) + p.y * sin(w), p.y * cos(w) - p.x * sin(w));
}

fn seen(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let old = from_at(uv);
    return select(old, to_at(uv), p >= 0.5);
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let q = (uv - vec2<f32>(0.5)) / unit;
    let r = length(q);
    // Gathers way to the cut and brakes after it.
    let x = 1.0 - abs(p - 0.5) * 2.0;
    let v = x * x * x;
    let fast = v * pct(params.speed);
    let side = select(-1.0, 1.0, p < 0.5);
    let w = v * pct(abs(params.twist)) * sign(params.twist) * 1.2 * side;
    let own = hash(floor(uv * frame.size), 5.0);
    var sum = vec4<f32>(0.0);
    for (var k = 0; k < 12; k++) {
        let f = (f32(k) + own) / 12.0;
        let zoom = select(1.0 + fast * (0.5 + f * 1.6), 1.0 / (1.0 + fast * (0.9 * f + 0.1)), p < 0.5);
        let d = turned(q, w * f) * zoom * unit;
        let s = 0.14 * fast * pct(params.split);
        let g = seen(fold(d + vec2<f32>(0.5)), p);
        sum += vec4<f32>(seen(fold(d * (1.0 - s) + vec2<f32>(0.5)), p).r, g.g, seen(fold(d * (1.0 + s) + vec2<f32>(0.5)), p).b, g.a) / 12.0;
    }
    // Lines of light out of the middle.
    let turn = atan2(q.y, q.x) / 6.2831853 + 0.5;
    var light = vec3<f32>(0.0);
    for (var k = 0; k < 3; k++) {
        let n = 60.0 + 50.0 * f32(k);
        let b = floor(turn * n);
        let on = step(0.55, hash(vec2<f32>(b, f32(k)), 1.0));
        let away = fract(log(r + 0.02) * 0.45 - p * 3.0 + hash(vec2<f32>(b, f32(k)), 2.0));
        let thin = smoothstep(0.5, 0.0, abs(fract(turn * n) - 0.5)) * smoothstep(0.05, 0.3, r);
        light += mix(vec3<f32>(1.0), vec3<f32>(0.45, 0.7, 1.0), hash(vec2<f32>(b, f32(k)), 3.0)) * thin * on * smoothstep(0.35, 0.95, away);
    }
    return vec4<f32>(sum.rgb + light * v * pct(params.streaks) * 1.5, sum.a);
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
